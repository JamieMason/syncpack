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
    disk::{Disk, json_view},
    instance::{InstanceDescriptor, Name},
    parallel::{chunk_size, par_map},
    source::{Source, SourceKind},
    specifier::Specifier,
  },
  serde_json::Value,
  std::{
    collections::{HashMap, HashSet},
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
}

impl Sources {
  /// Read every instance of every dependency type from the sources. Each
  /// distinct name is also returned, with where each instance's name is
  /// among them.
  pub fn read_instances(&self, disk: &Disk, dep_types: &[DependencyType]) -> InstancesRead {
    // ONE yaml→json conversion per call, owned, borrowed by every read of it
    let yaml_json: Option<Value> = disk.pnpm_workspace.as_ref().map(json_view);
    let reads = self.dependency_reads(disk, dep_types, yaml_json.as_ref());
    let found = find_on_threads(&reads);
    share_names_and_specifiers(&found, dep_types, &self.local_package_names())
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
        Source::PnpmYaml => None,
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
  /// Pass 1 (catalog dep types): walk `dep_types` where
  /// `is_catalog_definition`. PackageJson catalogs read from
  /// `disk.package_json_root_idx`'s slot; PnpmWorkspace catalogs read from
  /// the pnpm yaml.
  ///
  /// Pass 2 (non-catalog dep types): walk `user_source_indices` for
  /// PackageJson dep types; walk yaml for PnpmWorkspace dep types.
  fn dependency_reads<'a>(
    &'a self,
    disk: &'a Disk,
    dep_types: &'a [DependencyType],
    yaml_json: Option<&'a Value>,
  ) -> Vec<DependencyRead<'a>> {
    // A set, so that checking every source for membership is not quadratic
    let user_source_indices: HashSet<usize> = self.user_source_indices.iter().copied().collect();
    let read_of_yaml = |dep_type_idx: usize, dep_type: &'a DependencyType| {
      let (yaml, yaml_idx) = (yaml_json?, self.pnpm_yaml_source_idx?);
      Some(DependencyRead {
        dep_type_idx,
        dep_type,
        contents: yaml,
        source_idx: SourceIdx(yaml_idx),
      })
    };
    let mut reads: Vec<DependencyRead> = Vec::new();

    // Pass 1: catalog dep types iterate the canonical source.
    for (dep_type_idx, dep_type) in dep_types.iter().enumerate().filter(|(_, d)| d.is_catalog_definition) {
      match dep_type.source {
        SourceKind::PackageJson => {
          // Bun catalogs always live in the root pkg.json.
          if let Some(root_idx) = disk.package_json_root_idx
            && let Some(source_idx) = self
              .all
              .iter()
              .position(|s| matches!(s, Source::Package { file_idx, .. } if *file_idx == root_idx))
          {
            reads.push(DependencyRead {
              dep_type_idx,
              dep_type,
              contents: &disk.package_json_files[root_idx].contents,
              source_idx: SourceIdx(source_idx),
            });
          }
        }
        SourceKind::PnpmWorkspace => reads.extend(read_of_yaml(dep_type_idx, dep_type)),
      }
    }

    // Pass 2: non-catalog dep types iterate user_source_indices (or yaml
    // when source is PnpmWorkspace).
    for (dep_type_idx, dep_type) in dep_types.iter().enumerate().filter(|(_, d)| !d.is_catalog_definition) {
      match dep_type.source {
        SourceKind::PackageJson => {
          for (source_idx, source) in self.all.iter().enumerate() {
            let Source::Package { file_idx, .. } = source else { continue };
            if !user_source_indices.contains(file_idx) {
              continue;
            }
            reads.push(DependencyRead {
              dep_type_idx,
              dep_type,
              contents: &disk.package_json_files[*file_idx].contents,
              source_idx: SourceIdx(source_idx),
            });
          }
        }
        SourceKind::PnpmWorkspace => reads.extend(read_of_yaml(dep_type_idx, dep_type)),
      }
    }
    reads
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
  rows: Vec<FoundDependency>,
}

/// One dependency, as indexes into the `FoundDependencies` it is in.
struct FoundDependency {
  name: u32,
  specifier: u32,
  read: u32,
}

/// Find the dependencies of every read, on several threads. Each thread
/// takes a run of the reads, numbers the names and specifiers it meets in
/// the order it first meets them, and makes nothing for a dependency but a
/// row of those numbers. The results are in the order of `reads`.
fn find_on_threads<'a>(reads: &'a [DependencyRead<'a>]) -> Vec<FoundDependencies<'a>> {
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
      find_dependencies(read.dep_type, read.contents, |name, raw_specifier| {
        found.rows.push(FoundDependency {
          name: number_of(&mut name_numbers, &mut found.names, name),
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
        key: name.clone(),
        name: name.clone(),
        source_idx: read.source_idx,
        specifier: Rc::clone(&specifiers[specifier_positions[dependency.specifier as usize]]),
      });
      out.name_positions.push(name_position);
    }
  }
  out
}

/// Call `found` with the name and specifier of every dependency of one
/// dependency type in one source's contents. Reads `contents` via JSON
/// pointers per the dep type's strategy.
fn find_dependencies<'a>(dep_type: &'a DependencyType, contents: &'a Value, mut found: impl FnMut(&'a str, &'a str)) {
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
        found(name, raw_specifier);
      }
    }
    Strategy::NamedVersionString => {
      if let Some(Value::String(specifier)) = contents.pointer(&dep_type.path)
        && let Some((name, raw_specifier)) = specifier.split_once('@')
      {
        found(name, raw_specifier);
      }
    }
    Strategy::UnnamedVersionString => {
      if let Some(Value::String(raw_specifier)) = contents.pointer(&dep_type.path) {
        found(&dep_type.name, raw_specifier);
      }
    }
    Strategy::VersionsByName => {
      if let Some(Value::Object(versions_by_name)) = contents.pointer(&dep_type.path) {
        for (name, raw_specifier) in versions_by_name {
          if let Value::String(raw_specifier) = raw_specifier {
            found(name, raw_specifier);
          }
        }
      }
    }
  }
}
