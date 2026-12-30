//! Reads every instance of every dependency out of the sources.
//!
//! In three steps (`Sources::read_instances`):
//!
//! 1. `dependency_reads` lists what there is to read: each dependency type paired with each source it applies to, in the order instances
//!    are reported in.
//! 2. `find_on_threads` reads them. What one read finds depends on nothing but that read, so each thread takes a run of them.
//! 3. `share_names_and_specifiers` makes the instances. A monorepo has far fewer distinct names and specifiers than it has instances, so
//!    each is made once and shared by the instances which have it.

use {
  super::{SourceIdx, Sources},
  crate::{
    dependency::{DependencyType, Strategy},
    disk::{Disk, PnpmFileId, PnpmWorkspace, YarnFlavour, package_map_pointer, reads_in_root_terms, yarn_catalogs_view},
    instance::{InstanceDescriptor, Name, OverrideExemption},
    json_pointer,
    npm_override_key::{NpmOverride, visit_overrides},
    parallel::{chunk_size, par_map},
    pnpm_override_key::{OverrideKey, parse_override_key},
    source::{Source, SourceKind},
    specifier::Specifier,
    yarn_resolution_key::parse_resolution_key,
  },
  log::debug,
  serde_json::Value,
  std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
  },
};

/// Every instance found in the sources, see `Sources::read_instances`.
#[derive(Default)]
pub struct InstancesRead {
  /// One for each instance, in the order instances are reported in
  pub descriptors: Vec<InstanceDescriptor>,
  /// Each distinct dependency name once, in the order first met
  pub names: Vec<Name>,
  /// For each of `descriptors`, where its name is in `names`
  pub name_positions: Vec<usize>,
  /// Each custom type which read an entry a built-in type also reads
  pub shadowed_custom_types: BTreeSet<ShadowedCustomType>,
}

impl Sources {
  /// Read every instance of every dependency type from the sources. Each
  /// distinct name is also returned, with where each instance's name is
  /// among them.
  pub fn read_instances(&self, disk: &Disk, dep_types: &[DependencyType]) -> InstancesRead {
    // ONE yaml→json conversion per file per call, owned, borrowed by every read of it
    let yaml_json = YamlJson {
      pnpm_files: disk.pnpm_workspace.as_ref().map_or(vec![], |workspace| {
        workspace
          .files()
          .filter_map(|(id, _)| workspace.view_in_root_terms(id).map(|view| (id, view)))
          .collect()
      }),
      // Already read once when the disk was loaded, so it cannot fail here
      yarnrc: disk.yarnrc.as_ref().and_then(|file| yarn_catalogs_view(file).ok()),
    };
    let dep_types = at_real_locations(dep_types, disk);
    let reads = self.dependency_reads(disk, &dep_types, &yaml_json);
    let found = find_on_threads(&reads, disk.yarn_flavour);
    let mut read = share_names_and_specifiers(&found, &dep_types, &self.local_package_names());
    read.leave_entries_to_built_in_types();
    self.mark_where_they_were_read(disk, &mut read.descriptors);
    read
  }

  /// The descriptors of `read_instances` alone.
  #[cfg(test)]
  pub fn iter_instances<'a>(&'a self, disk: &'a Disk, dep_types: &'a [DependencyType]) -> impl Iterator<Item = InstanceDescriptor> + 'a {
    self.read_instances(disk, dep_types).descriptors.into_iter()
  }

  /// The names of the packages of this project. Derived from package.json
  /// sources only — the yaml's synthetic "name" must not poison
  /// `is_local_dependency`.
  fn local_package_names(&self) -> HashSet<&str> {
    self
      .all
      .iter()
      .filter_map(|s| match s {
        Source::Package { name, .. } => Some(name.as_str()),
        Source::PnpmYaml { .. } | Source::YarnRc => None,
      })
      .collect()
  }

  /// Every (dependency type, source) pair to read, in the order their
  /// instances are returned.
  ///
  /// Two-pass iteration: catalog dep types iterate the canonical source
  /// regardless of user pattern membership; non-catalog dep types iterate
  /// only `user_source_indices` (yaml is always included for PnpmWorkspace
  /// dep types when yaml exists).
  ///
  /// Pass 1 (catalog dep types): walk `dep_types` which have a `catalog`.
  /// PackageJson catalogs read from `disk.package_json_root_idx`'s slot;
  /// PnpmWorkspace catalogs read from the pnpm file which owns them; YarnRc
  /// catalogs from the yarnrc.
  ///
  /// Pass 2 (non-catalog dep types): walk `user_source_indices` for
  /// PackageJson dep types; walk yaml for PnpmWorkspace dep types.
  fn dependency_reads<'a>(&'a self, disk: &'a Disk, dep_types: &'a [DependencyType], yaml_json: &'a YamlJson) -> Vec<DependencyRead<'a>> {
    // A set, so that checking every source for membership is not quadratic
    let user_source_indices: HashSet<usize> = self.user_source_indices.iter().copied().collect();
    let indexed_dep_types = || dep_types.iter().enumerate();
    let mut reads: Vec<DependencyRead> = Vec::new();
    for (dep_type_idx, dep_type) in indexed_dep_types().filter(|(_, d)| d.catalog.is_some()) {
      reads.extend(self.catalog_read(disk, dep_type_idx, dep_type, yaml_json));
    }
    for (dep_type_idx, dep_type) in indexed_dep_types().filter(|(_, d)| d.catalog.is_none()) {
      match dep_type.source {
        SourceKind::PackageJson => reads.extend(self.user_package_reads(disk, dep_type_idx, dep_type, &user_source_indices)),
        SourceKind::PnpmWorkspace | SourceKind::YarnRc => reads.extend(self.yaml_read(disk, dep_type_idx, dep_type, yaml_json)),
      }
    }
    reads
  }

  /// Where a catalog dependency type is read: Bun catalogs always live in
  /// the root package.json, the others in their yaml file.
  fn catalog_read<'a>(
    &'a self,
    disk: &'a Disk,
    dep_type_idx: usize,
    dep_type: &'a DependencyType,
    yaml_json: &'a YamlJson,
  ) -> Option<DependencyRead<'a>> {
    match dep_type.source {
      SourceKind::PackageJson => self.root_package_read(disk, dep_type_idx, dep_type),
      SourceKind::PnpmWorkspace | SourceKind::YarnRc => self.yaml_read(disk, dep_type_idx, dep_type, yaml_json),
    }
  }

  fn root_package_read<'a>(&'a self, disk: &'a Disk, dep_type_idx: usize, dep_type: &'a DependencyType) -> Option<DependencyRead<'a>> {
    let root_idx = disk.package_json_root_idx?;
    let source_idx = self
      .all
      .iter()
      .position(|s| matches!(s, Source::Package { file_idx, .. } if *file_idx == root_idx))?;
    Some(DependencyRead {
      dep_type_idx,
      dep_type,
      contents: &disk.package_json_files[root_idx].contents,
      source_idx: SourceIdx(source_idx),
    })
  }

  /// A read of each package.json the user's source patterns match.
  fn user_package_reads<'a, 's>(
    &'a self,
    disk: &'a Disk,
    dep_type_idx: usize,
    dep_type: &'a DependencyType,
    user_source_indices: &'s HashSet<usize>,
  ) -> impl Iterator<Item = DependencyRead<'a>> + use<'a, 's> {
    self.all.iter().enumerate().filter_map(move |(source_idx, source)| {
      let Source::Package { file_idx, .. } = source else { return None };
      user_source_indices.contains(file_idx).then(|| DependencyRead {
        dep_type_idx,
        dep_type,
        contents: &disk.package_json_files[*file_idx].contents,
        source_idx: SourceIdx(source_idx),
      })
    })
  }

  /// The read of the yaml file a dependency type lives in, if the project has it.
  fn yaml_read<'a>(
    &self,
    disk: &Disk,
    dep_type_idx: usize,
    dep_type: &'a DependencyType,
    yaml_json: &'a YamlJson,
  ) -> Option<DependencyRead<'a>> {
    let (yaml, yaml_idx) = match dep_type.source {
      SourceKind::YarnRc => (yaml_json.yarnrc.as_ref()?, self.yarnrc_source_idx?),
      SourceKind::PnpmWorkspace | SourceKind::PackageJson => {
        let file = pnpm_file_of(disk.pnpm_workspace.as_ref()?, dep_type);
        (yaml_json.pnpm_file(file)?, self.pnpm_source_idx(file)?)
      }
    };
    Some(DependencyRead {
      dep_type_idx,
      dep_type,
      contents: yaml,
      source_idx: SourceIdx(yaml_idx),
    })
  }

  /// Flag each of `descriptors` whose paths were read from the workspace root,
  /// or which syncpack cannot write
  fn mark_where_they_were_read(&self, disk: &Disk, descriptors: &mut [InstanceDescriptor]) {
    if let Some(workspace) = &disk.pnpm_workspace {
      for descriptor in descriptors.iter_mut() {
        let section = descriptor.dependency_type.section();
        match &self.all[descriptor.source_idx.0] {
          Source::PnpmYaml { file, .. } => {
            descriptor.in_root_terms = reads_in_root_terms(&section);
            descriptor.is_in_config_dependency = file.is_config_dependency();
          }
          Source::Package { file_idx, .. } => {
            descriptor.from_root = disk.package_json_files[*file_idx]
              .filepath
              .parent()
              .and_then(|dir| workspace.specifier_from_dir(dir, &section, descriptor.specifier.get_raw()))
              .map(String::into_boxed_str);
          }
          Source::YarnRc => {}
        }
      }
    }
  }

  /// The slot in `all` of the pnpm file `file`
  fn pnpm_source_idx(&self, file: PnpmFileId) -> Option<usize> {
    let first = self.pnpm_yaml_source_idx?;
    self.all[first..]
      .iter()
      .position(|source| matches!(source, Source::PnpmYaml { file: id, .. } if *id == file))
      .map(|offset| first + offset)
  }
}

/// The pnpm file a dependency type is read from: the file which owns the
/// catalog or setting it lives under, the root when no file does.
fn pnpm_file_of(workspace: &PnpmWorkspace, dep_type: &DependencyType) -> PnpmFileId {
  match &dep_type.catalog {
    Some(catalog_name) => workspace.catalog_owner(catalog_name),
    None => workspace.owner_of_path(&dep_type.path),
  }
}

/// Each dependency type, where one read from a pnpm file has the path of the
/// packages of a section in its nested form, such as `/catalog/entries`.
fn at_real_locations(dep_types: &[DependencyType], disk: &Disk) -> Vec<DependencyType> {
  let pnpm_file_contents = |dep_type| {
    disk
      .pnpm_workspace
      .as_ref()
      .and_then(|workspace| workspace.file(pnpm_file_of(workspace, dep_type)))
      .map(|file| &file.contents)
  };
  dep_types
    .iter()
    .map(
      |dep_type| match (&dep_type.source, &dep_type.strategy, pnpm_file_contents(dep_type)) {
        (SourceKind::PnpmWorkspace, Strategy::VersionsByName, Some(contents)) => DependencyType {
          path: package_map_pointer(contents, &dep_type.path),
          ..dep_type.clone()
        },
        _ => dep_type.clone(),
      },
    )
    .collect()
}

/// The contents of each yaml file as JSON.
struct YamlJson {
  /// Each pnpm file which was read, by which file it is
  pnpm_files: Vec<(PnpmFileId, Value)>,
  yarnrc: Option<Value>,
}

impl YamlJson {
  fn pnpm_file(&self, file: PnpmFileId) -> Option<&Value> {
    self.pnpm_files.iter().find(|(id, _)| *id == file).map(|(_, contents)| contents)
  }
}

/// One dependency type to look for in the contents of one source.
struct DependencyRead<'a> {
  /// Index of `dep_type` in the list of all dependency types
  dep_type_idx: usize,
  dep_type: &'a DependencyType,
  contents: &'a Value,
  source_idx: SourceIdx,
}

/// Fewest (dependency type, source) pairs worth giving a thread of their own.
const MIN_READS_PER_THREAD: usize = 256;

/// The dependencies one thread found in its share of the reads, as plain
/// data which can be handed back from it (an `InstanceDescriptor` holds
/// `Rc`s and cannot).
struct FoundDependencies<'a> {
  /// The reads this thread was given
  reads: &'a [DependencyRead<'a>],
  /// Each distinct name once, in the order first met
  names: Vec<&'a str>,
  /// Each distinct specifier once, in the order first met
  specifiers: Vec<&'a str>,
  rows: Vec<FoundDependency<'a>>,
}

/// One dependency, as indexes into the `FoundDependencies` it is in.
struct FoundDependency<'a> {
  name: u32,
  /// `None` when the key is the name
  key: Option<Cow<'a, str>>,
  /// `None` when the key is a property of the dependency type's path
  write_pointer: Option<String>,
  override_exemption: Option<OverrideExemption>,
  specifier: u32,
  read: u32,
}

/// The name of a dependency and the key it is written under.
struct DependencyKey<'a> {
  key: Cow<'a, str>,
  name: &'a str,
  write_pointer: Option<String>,
  override_exemption: Option<OverrideExemption>,
}

impl<'a> DependencyKey<'a> {
  /// A key which is the name of the dependency.
  fn of_name(name: &'a str) -> Self {
    Self {
      key: Cow::Borrowed(name),
      name,
      write_pointer: None,
      override_exemption: None,
    }
  }

  /// A pnpm override key, such as `qar@1>zoo`, read as the dependency it
  /// overrides. A key which names no single dependency is kept as its name.
  fn of_pnpm_override(key: &'a str) -> Self {
    match parse_override_key(key) {
      Ok(parsed) => Self::of_override_key(key, parsed),
      Err(err) => {
        debug!("pnpm override '{key}' names no single dependency, keeping the key as its name: {err}");
        Self::of_name(key)
      }
    }
  }

  fn of_override_key(key: &'a str, parsed: OverrideKey<'a>) -> Self {
    if parsed.target.name.contains('*') {
      debug!("pnpm override '{key}' names no single dependency, keeping the key as its name");
      Self::of_name(key)
    } else {
      Self {
        key: Cow::Borrowed(key),
        name: parsed.target.name,
        write_pointer: None,
        override_exemption: parsed.is_scoped().then_some(OverrideExemption::Scoped),
      }
    }
  }

  /// A `resolutions` key in a yarn project, which yarn writes as `qar/zoo`.
  /// A pnpm key with a parent, such as `qar>zoo`, is read as pnpm's.
  fn of_yarn_project_resolution(key: &'a str, flavour: YarnFlavour) -> Self {
    Self::of_pnpm_override_with_parent(key).unwrap_or_else(|| Self::of_yarn_resolution(key, flavour))
  }

  /// Only a parent marks a key as pnpm's: yarn reads a bare `zoo:peer` as a dependency of that name.
  fn of_pnpm_override_with_parent(key: &'a str) -> Option<Self> {
    parse_override_key(key)
      .ok()
      .filter(|parsed| parsed.parent.is_some())
      .map(|parsed| Self::of_override_key(key, parsed))
  }

  /// A yarn resolution key, such as `zoo` or `qar/zoo@^1`, read as the
  /// dependency it resolves by the rules of the given Yarn. A key which that
  /// Yarn does not read is kept as its name.
  fn of_yarn_resolution(key: &'a str, flavour: YarnFlavour) -> Self {
    match parse_resolution_key(key, flavour) {
      Some(parsed) => Self {
        key: Cow::Borrowed(key),
        name: parsed.name,
        write_pointer: None,
        override_exemption: parsed.is_scoped.then_some(OverrideExemption::Scoped),
      },
      None => {
        debug!("yarn resolution '{key}' is not read by {flavour:?} yarn, keeping the key as its name");
        Self::of_name(key)
      }
    }
  }

  /// An npm override, such as `zoo@^1` or `qar@1>zoo` for a nested one.
  fn of_npm_override(npm_override: NpmOverride<'a>) -> Self {
    Self {
      key: npm_override.key,
      name: npm_override.name,
      write_pointer: npm_override.write_pointer,
      override_exemption: npm_override.is_scoped.then_some(OverrideExemption::Scoped),
    }
  }

  /// Exempt an override whose value is an instruction rather than a
  /// version. A scoped key stays scoped whatever its value.
  fn with_override_value(self, raw_specifier: &str, key_rules: KeyRules) -> Self {
    Self {
      override_exemption: self.override_exemption.or_else(|| key_rules.exemption_of_value(raw_specifier)),
      ..self
    }
  }
}

/// How the keys and values of one dependency type are read.
#[derive(Clone, Copy)]
enum KeyRules {
  /// Each key is the name of a dependency
  Name,
  /// pnpm's `overrides`
  PnpmOverride,
  /// npm's `overrides`
  NpmOverride,
  /// `resolutions` in a yarn project, by the rules of its Yarn
  YarnResolution(YarnFlavour),
}

impl KeyRules {
  /// `yarn_flavour` is `Some` in a yarn project.
  fn of(dep_type: &DependencyType, yarn_flavour: Option<YarnFlavour>) -> Self {
    if dep_type.parses_pnpm_override_keys() {
      Self::PnpmOverride
    } else if dep_type.parses_npm_override_keys() {
      Self::NpmOverride
    } else if let Some(flavour) = yarn_flavour.filter(|_| dep_type.parses_yarn_resolution_keys()) {
      Self::YarnResolution(flavour)
    } else {
      Self::Name
    }
  }

  fn read_key(self, key: &str) -> DependencyKey<'_> {
    match self {
      Self::Name | Self::NpmOverride => DependencyKey::of_name(key),
      Self::PnpmOverride => DependencyKey::of_pnpm_override(key),
      Self::YarnResolution(flavour) => DependencyKey::of_yarn_project_resolution(key, flavour),
    }
  }

  /// The exemption of an override whose value is an instruction rather than a version.
  fn exemption_of_value(self, raw: &str) -> Option<OverrideExemption> {
    let is_pnpm = matches!(self, Self::PnpmOverride);
    let is_root_reference = raw.len() > 1 && raw.starts_with('$') && !raw.contains(char::is_whitespace);
    match raw {
      "-" if is_pnpm => Some(OverrideExemption::Removal),
      _ if (is_pnpm || matches!(self, Self::NpmOverride)) && is_root_reference => Some(OverrideExemption::RootReference),
      _ => None,
    }
  }
}

/// Find the dependencies of every read, on several threads. Each thread
/// takes a run of the reads, numbers the names and specifiers it meets in
/// the order it first meets them, and makes nothing for a dependency but a
/// row of those numbers. The results are in the order of `reads`.
fn find_on_threads<'a>(reads: &'a [DependencyRead<'a>], yarn_flavour: Option<YarnFlavour>) -> Vec<FoundDependencies<'a>> {
  let shares: Vec<&[DependencyRead]> = reads.chunks(chunk_size(reads.len(), MIN_READS_PER_THREAD)).collect();
  par_map(&shares, 1, |reads| {
    let mut found = FoundDependencies {
      reads,
      names: vec![],
      specifiers: vec![],
      rows: vec![],
    };
    let mut name_numbers: HashMap<&str, u32> = HashMap::new();
    let mut specifier_numbers: HashMap<&str, u32> = HashMap::new();
    for (read_idx, read) in reads.iter().enumerate() {
      let key_rules = KeyRules::of(read.dep_type, yarn_flavour);
      find_dependencies(read.dep_type, key_rules, read.contents, |dependency, raw_specifier| {
        found.rows.push(FoundDependency {
          name: number_of(&mut name_numbers, &mut found.names, dependency.name),
          key: (dependency.key != dependency.name).then_some(dependency.key),
          write_pointer: dependency.write_pointer,
          override_exemption: dependency.override_exemption,
          specifier: number_of(&mut specifier_numbers, &mut found.specifiers, raw_specifier),
          read: read_idx as u32,
        });
      });
    }
    found
  })
}

/// The number given to `value` in `values`, added to them if it is new.
fn number_of<'a>(numbers: &mut HashMap<&'a str, u32>, values: &mut Vec<&'a str>, value: &'a str) -> u32 {
  *numbers.entry(value).or_insert_with(|| {
    values.push(value);
    (values.len() - 1) as u32
  })
}

/// Make an instance of every dependency the threads found, in order.
///
/// Names and specifiers are shared through `Rc`s, which cannot leave the
/// thread they are made on, so the threads' results are put together here.
/// Only what is distinct within a thread's share is looked up: a name
/// becomes one `Name`, and a specifier is parsed (or found in the cache)
/// once, however many instances have it.
fn share_names_and_specifiers(
  found: &[FoundDependencies],
  dep_types: &[DependencyType],
  local_package_names: &HashSet<&str>,
) -> InstancesRead {
  // Wrap each dep type in an Rc once. Descriptors share the Rc allocation;
  // the rcfile's `Vec<DependencyType>` is never converted in place.
  let dep_types: Vec<Rc<DependencyType>> = dep_types.iter().map(|dt| Rc::new(dt.clone())).collect();
  let total = found.iter().map(|found| found.rows.len()).sum();
  let mut out = InstancesRead {
    descriptors: Vec::with_capacity(total),
    names: vec![],
    name_positions: Vec::with_capacity(total),
    shadowed_custom_types: BTreeSet::new(),
  };
  let mut name_is_local: Vec<bool> = vec![];
  let mut position_of_name: HashMap<&str, usize> = HashMap::new();
  let mut specifiers: Vec<Rc<Specifier>> = vec![];
  let mut position_of_specifier: HashMap<&str, usize> = HashMap::new();
  for found in found {
    let name_positions: Vec<usize> = found
      .names
      .iter()
      .map(|name| {
        *position_of_name.entry(name).or_insert_with(|| {
          out.names.push(Name::from(*name));
          name_is_local.push(local_package_names.contains(name));
          out.names.len() - 1
        })
      })
      .collect();
    let specifier_positions: Vec<usize> = found
      .specifiers
      .iter()
      .map(|raw_specifier| {
        *position_of_specifier.entry(raw_specifier).or_insert_with(|| {
          specifiers.push(Specifier::new(raw_specifier));
          specifiers.len() - 1
        })
      })
      .collect();
    for dependency in &found.rows {
      let read = &found.reads[dependency.read as usize];
      let name_position = name_positions[dependency.name as usize];
      let name = &out.names[name_position];
      out.descriptors.push(InstanceDescriptor {
        dependency_type: Rc::clone(&dep_types[read.dep_type_idx]),
        internal_name: name.clone(),
        is_local_dependency: name_is_local[name_position],
        override_exemption: dependency.override_exemption,
        key: dependency.key.as_deref().map_or_else(|| name.clone(), Name::from),
        write_pointer: dependency.write_pointer.as_deref().map(Name::from),
        name: name.clone(),
        source_idx: read.source_idx,
        specifier: Rc::clone(&specifiers[specifier_positions[dependency.specifier as usize]]),
        in_root_terms: false,
        from_root: None,
        is_in_config_dependency: false,
      });
      out.name_positions.push(name_position);
    }
  }
  out
}

/// A custom type which read an entry a built-in type also reads.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ShadowedCustomType {
  pub custom_type: String,
  pub built_in_type: String,
}

impl InstancesRead {
  /// One entry of one file is one instance: a custom type gets none where a
  /// built-in type has read the entry already, or two version groups could each
  /// rewrite it in turn.
  fn leave_entries_to_built_in_types(&mut self) {
    if !self.descriptors.iter().any(|descriptor| descriptor.dependency_type.is_custom) {
      return;
    }
    let built_in_entries: HashMap<(usize, String), &str> = self
      .descriptors
      .iter()
      .filter(|descriptor| !descriptor.dependency_type.is_custom)
      .map(|descriptor| (entry_of(descriptor), descriptor.dependency_type.name.as_str()))
      .collect();
    let shadowed: Vec<Option<ShadowedCustomType>> = self
      .descriptors
      .iter()
      .map(|descriptor| {
        let built_in_type = descriptor
          .dependency_type
          .is_custom
          .then(|| built_in_entries.get(&entry_of(descriptor)))
          .flatten()?;
        Some(ShadowedCustomType {
          custom_type: descriptor.dependency_type.name.clone(),
          built_in_type: built_in_type.to_string(),
        })
      })
      .collect();
    let mut is_shadowed = shadowed.iter().map(Option::is_some);
    self.descriptors.retain(|_| !is_shadowed.next().unwrap_or_default());
    let mut is_shadowed = shadowed.iter().map(Option::is_some);
    self.name_positions.retain(|_| !is_shadowed.next().unwrap_or_default());
    self.shadowed_custom_types = shadowed.into_iter().flatten().collect();
  }
}

/// Which file an instance was read from, and where in it.
fn entry_of(descriptor: &InstanceDescriptor) -> (usize, String) {
  let dependency_type = &descriptor.dependency_type;
  let pointer = match &descriptor.write_pointer {
    Some(write_pointer) => write_pointer.to_string(),
    None if matches!(dependency_type.strategy, Strategy::VersionsByName) => json_pointer::child(&dependency_type.path, &descriptor.key),
    None => dependency_type.path.clone(),
  };
  (descriptor.source_idx.0, pointer)
}

/// Call `found` with the name and specifier of every dependency of one
/// dependency type in one source's contents. Reads `contents` via JSON
/// pointers per the dep type's strategy.
fn find_dependencies<'a>(
  dep_type: &'a DependencyType,
  key_rules: KeyRules,
  contents: &'a Value,
  mut found: impl FnMut(DependencyKey<'a>, &'a str),
) {
  match dep_type.strategy {
    Strategy::NameAndVersionProps => {
      let name_path = dep_type.name_path.as_ref().expect("NameAndVersionProps requires name_path");
      let name_val = contents.pointer(name_path);
      let version_val = contents.pointer(&dep_type.path);
      let resolved_specifier: Option<&str> = match version_val {
        Some(Value::String(s)) => Some(s.as_str()),
        None if dep_type.name == "local" => Some(""),
        _ => None,
      };
      if let (Some(Value::String(name)), Some(raw_specifier)) = (name_val, resolved_specifier) {
        found(DependencyKey::of_name(name), raw_specifier);
      }
    }
    Strategy::NamedVersionString => {
      if let Some(Value::String(specifier)) = contents.pointer(&dep_type.path)
        && let Some((name, raw_specifier)) = specifier.split_once('@')
      {
        found(DependencyKey::of_name(name), raw_specifier);
      }
    }
    Strategy::UnnamedVersionString => {
      if let Some(Value::String(raw_specifier)) = contents.pointer(&dep_type.path) {
        found(DependencyKey::of_name(&dep_type.name), raw_specifier);
      }
    }
    Strategy::VersionsByName => {
      if let Some(Value::Object(versions_by_name)) = contents.pointer(&dep_type.path) {
        if matches!(key_rules, KeyRules::NpmOverride) {
          visit_overrides(versions_by_name, &dep_type.path, &mut |npm_override| {
            let raw_specifier = npm_override.value;
            found(
              DependencyKey::of_npm_override(npm_override).with_override_value(raw_specifier, key_rules),
              raw_specifier,
            );
          });
        } else {
          for (key, raw_specifier) in versions_by_name {
            if let Value::String(raw_specifier) = raw_specifier {
              found(key_rules.read_key(key).with_override_value(raw_specifier, key_rules), raw_specifier);
            }
          }
        }
      }
    }
  }
}
