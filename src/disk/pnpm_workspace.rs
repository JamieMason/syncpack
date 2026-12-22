use {
  crate::{
    catalog_name::CatalogName,
    disk::{
      DiskIo, YamlFile, json_view,
      pnpm_workspace::{
        config_dependency::{LeftOut, read_config_dependencies},
        index::{Delegation, Include, IncludeSource, check_package_sources, parse_index},
        local::{LocalFile, read_local_files},
        ownership::{Claimant, Ownership},
        rebase::{RebasedSection, is_same_dir, rebase_glob, rebase_view},
        selector::{INCLUDE_KEY, SettingSlot},
        settings::{reject_default_catalog_defined_twice, settings_of},
      },
    },
  },
  std::path::{Component, Path},
  yaml_serde::Mapping,
};

mod config_dependency;
mod error;
mod index;
mod local;
mod ownership;
pub(super) mod rebase;
mod selector;
mod settings;

pub use error::PnpmWorkspaceError;

/// One of the files pnpm reads its workspace settings from. Local files and
/// config dependencies are each numbered in the order `include` lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PnpmFileId {
  Root,
  Local(usize),
  ConfigDep(usize),
}

impl PnpmFileId {
  pub fn is_config_dependency(self) -> bool {
    matches!(self, Self::ConfigDep(_))
  }
}

/// pnpm-workspace.yaml, the files its `include` names and which of them owns
/// each setting
#[derive(Debug)]
pub struct PnpmWorkspace {
  root: YamlFile,
  includes: Vec<Include>,
  local_files: Vec<YamlFile>,
  config_dependencies: Vec<YamlFile>,
  ownership: Ownership,
}

impl PnpmWorkspace {
  /// A workspace whose root includes nothing
  pub fn from_root(root: YamlFile) -> Self {
    Self {
      root,
      includes: vec![],
      local_files: vec![],
      config_dependencies: vec![],
      ownership: Ownership::default(),
    }
  }

  /// Read every file the root's `include` names and check that each setting
  /// has one owner, failing wherever pnpm fails
  pub fn load<T: DiskIo>(io: &T, root: YamlFile) -> Result<Self, PnpmWorkspaceError> {
    reject_default_catalog_defined_twice("pnpm-workspace.yaml", &root.contents)
      .and_then(|()| root_settings_with_include(&root))
      .and_then(|root_settings| match root_settings {
        Some(root_settings) => Self::load_includes(io, root, root_settings),
        None => Ok(Self::from_root(root)),
      })
  }

  fn load_includes<T: DiskIo>(io: &T, root: YamlFile, root_settings: Mapping) -> Result<Self, PnpmWorkspaceError> {
    let workspace_dir = dir_of(&root.filepath);
    let includes = parse_index(root_settings.get(INCLUDE_KEY), workspace_dir)?;
    let local_files = read_local_files(io, &root.filepath, &includes)?;
    let local_settings = || local_files.iter().map(|local| (local.position, &local.file.settings));
    let mut ownership = Ownership::build(&root_settings, &includes, local_settings())?;
    check_package_sources(
      &includes,
      std::iter::once(&root_settings).chain(local_settings().map(|(_, settings)| settings)),
    )?;
    let config_dependencies = read_config_dependencies(io, workspace_dir, &includes, &mut ownership)?;
    Ok(Self {
      root,
      local_files: local_files.into_iter().map(|LocalFile { file, .. }| file.yaml).collect(),
      includes,
      config_dependencies,
      ownership,
    })
  }

  pub fn root(&self) -> &YamlFile {
    &self.root
  }

  #[cfg(test)]
  pub fn root_mut(&mut self) -> &mut YamlFile {
    &mut self.root
  }

  /// The file `id` names when syncpack may write it: a config dependency is
  /// never written, pnpm installs it from a registry
  pub fn file_mut(&mut self, id: PnpmFileId) -> Option<&mut YamlFile> {
    match id {
      PnpmFileId::Root => Some(&mut self.root),
      PnpmFileId::Local(i) => self.local_files.get_mut(i),
      PnpmFileId::ConfigDep(_) => None,
    }
  }

  /// The root, then each local file in the order `include` lists them
  pub fn writable_files_mut(&mut self) -> impl Iterator<Item = &mut YamlFile> {
    std::iter::once(&mut self.root).chain(self.local_files.iter_mut())
  }

  /// The root and each local file, by the name each is shown by: the root,
  /// then each local file by its path from the workspace root. A config
  /// dependency has none, as none of its entries are reported.
  pub fn file_names(&self) -> impl Iterator<Item = (PnpmFileId, String)> + '_ {
    let workspace_dir = dir_of(&self.root.filepath);
    let root = std::iter::once((PnpmFileId::Root, "pnpm-workspace.yaml".to_string()));
    let locals = self
      .local_files
      .iter()
      .enumerate()
      .map(move |(i, file)| (PnpmFileId::Local(i), relative_name(workspace_dir, &file.filepath)));
    root.chain(locals)
  }

  /// The files whose catalogs and overrides syncpack checks: the root, then
  /// each local file in the order `include` lists them
  pub fn files(&self) -> impl Iterator<Item = (PnpmFileId, &YamlFile)> {
    let root = std::iter::once((PnpmFileId::Root, &self.root));
    let locals = self.local_files.iter().enumerate().map(|(i, file)| (PnpmFileId::Local(i), file));
    root.chain(locals)
  }

  /// The file `id` names, which for a config dependency is read only for its
  /// plain settings
  pub fn file(&self, id: PnpmFileId) -> Option<&YamlFile> {
    match id {
      PnpmFileId::Root => Some(&self.root),
      PnpmFileId::Local(i) => self.local_files.get(i),
      PnpmFileId::ConfigDep(i) => self.config_dependencies.get(i),
    }
  }

  /// The file which owns the setting named by its slot, such as `catalog`,
  /// `catalogs.<name>`, `catalogMode` or `nodeLinker`. `None` when no file
  /// delegates or defines it, or the root has no `include`.
  #[cfg(test)]
  pub fn owner(&self, slot: &str) -> Option<PnpmFileId> {
    SettingSlot::parse(slot).and_then(|slot| self.owner_of_slot(&slot))
  }

  fn owner_of_slot(&self, slot: &SettingSlot) -> Option<PnpmFileId> {
    self.ownership.owner(slot, &self.includes).map(|claimant| match claimant {
      Claimant::Root => PnpmFileId::Root,
      Claimant::Include(position) => self.includes[position].id,
    })
  }

  fn setting_owner(&self, name: &str) -> PnpmFileId {
    self
      .owner_of_slot(&SettingSlot::Setting(name.to_string()))
      .unwrap_or(PnpmFileId::Root)
  }

  /// The file which owns the catalog called `name`, the root when no file does
  pub fn catalog_owner(&self, name: &CatalogName) -> PnpmFileId {
    self.owner_of_slot(&SettingSlot::catalog(name)).unwrap_or(PnpmFileId::Root)
  }

  /// The file which owns the setting a JSON pointer is under, or its catalog
  /// for `/catalogs/<name>`, the root when no file does
  pub fn owner_of_path(&self, pointer: &str) -> PnpmFileId {
    SettingSlot::of_pointer(pointer)
      .and_then(|slot| self.owner_of_slot(&slot))
      .unwrap_or(PnpmFileId::Root)
  }

  /// The config dependency which owns the plain setting a JSON pointer is
  /// under, one which is neither a catalog nor `overrides`
  pub fn config_dependency_owning_plain_setting(&self, pointer: &str) -> Option<&str> {
    SettingSlot::of_pointer(pointer)
      .filter(SettingSlot::is_plain_setting)
      .and_then(|slot| self.ownership.owner(&slot, &self.includes))
      .and_then(|claimant| match claimant {
        Claimant::Include(position) => match &self.includes[position].source {
          IncludeSource::Package(name) => Some(name.as_str()),
          IncludeSource::Local { .. } => None,
        },
        Claimant::Root => None,
      })
  }

  /// The file which owns `packages`, the root when no file does
  pub fn packages_owner(&self) -> PnpmFileId {
    self.setting_owner("packages")
  }

  /// The file which owns the setting `name` and its value, `None` when that file leaves it out or `null`
  pub fn setting(&self, name: &str) -> Option<(&YamlFile, &yaml_serde::Value)> {
    self
      .file(self.setting_owner(name))
      .and_then(|file| file.contents.get(name).filter(|value| !value.is_null()).map(|value| (file, value)))
  }

  /// The `packages` globs of the file which owns them, re-expressed from the
  /// workspace root as pnpm reads them. `None` when that file has none.
  pub fn source_globs(&self) -> Option<Vec<String>> {
    let owner = self.file(self.packages_owner())?;
    let owner_dir = dir_of(&owner.filepath);
    let workspace_dir = dir_of(&self.root.filepath);
    let rebase = |glob: &str| rebase_glob(glob, owner_dir, workspace_dir).unwrap_or_else(|| glob.to_string());
    owner
      .contents
      .get("packages")
      .and_then(|packages| packages.as_sequence())
      .map(|globs| globs.iter().filter_map(|glob| glob.as_str()).map(rebase).collect())
  }

  /// The JSON of the file `id` names, with the paths in its catalogs and
  /// overrides read from the workspace root, as pnpm reads them
  pub fn view_in_root_terms(&self, id: PnpmFileId) -> Option<serde_json::Value> {
    self.file(id).map(|file| match self.rebased_from(id) {
      Some(file_dir) => rebase_view(&json_view(file), file_dir, self.workspace_dir()),
      None => json_view(file),
    })
  }

  /// `specifier`, read from the workspace root, as it is written under
  /// `section` of the file `id` names
  pub fn specifier_as_written(&self, id: PnpmFileId, section: &str, specifier: &str) -> String {
    self
      .rebased_from(id)
      .zip(RebasedSection::named(section))
      .and_then(|(file_dir, section)| section.rebase(specifier, self.workspace_dir(), file_dir))
      .unwrap_or_else(|| specifier.to_string())
  }

  /// `specifier`, written in `section` of a file in `dir`, as it would be
  /// written from the workspace root. `None` when it is the same from there.
  pub fn specifier_from_dir(&self, dir: &Path, section: &str, specifier: &str) -> Option<String> {
    RebasedSection::named(section)
      .unwrap_or(RebasedSection::Catalog)
      .rebase(specifier, dir, self.workspace_dir())
  }

  /// The directory of a local file outside the workspace root, which its
  /// paths are written from. Config dependencies are never rebased.
  fn rebased_from(&self, id: PnpmFileId) -> Option<&Path> {
    match id {
      PnpmFileId::Local(i) => self
        .local_files
        .get(i)
        .map(|file| dir_of(&file.filepath))
        .filter(|file_dir| !is_same_dir(file_dir, self.workspace_dir())),
      PnpmFileId::Root | PnpmFileId::ConfigDep(_) => None,
    }
  }

  fn workspace_dir(&self) -> &Path {
    dir_of(&self.root.filepath)
  }

  /// Whether a config dependency owns the catalog called `name`
  pub fn owns_catalog_via_config_dependency(&self, name: &CatalogName) -> bool {
    self
      .owner_of_slot(&SettingSlot::catalog(name))
      .is_some_and(PnpmFileId::is_config_dependency)
  }

  /// Whether `include` delegates any catalog to a config dependency
  pub fn has_config_dependency_catalogs(&self) -> bool {
    self.config_dependency_delegations().iter().any(|(_, left_out)| left_out.catalogs)
  }

  /// Each config dependency `include` names, with which of the settings it
  /// owns syncpack leaves out
  pub fn config_dependency_delegations(&self) -> Vec<(&str, LeftOut)> {
    self
      .includes
      .iter()
      .filter_map(|include| match (&include.source, &include.delegation) {
        (IncludeSource::Package(name), Delegation::Listed(slots)) => Some((name.as_str(), LeftOut::of(slots))),
        _ => None,
      })
      .collect()
  }
}

/// The root's settings as pnpm reads them, when they hold `include`. A root
/// pnpm cannot read is left to the settings readers unless it names `include`.
fn root_settings_with_include(root: &YamlFile) -> Result<Option<Mapping>, PnpmWorkspaceError> {
  match settings_of(&root.contents) {
    Ok(settings) => Ok(settings.filter(|settings| settings.contains_key(INCLUDE_KEY))),
    Err(problem) if root.contents.get(INCLUDE_KEY).is_some() => Err(PnpmWorkspaceError::ParseRoot {
      problem: problem.to_string(),
    }),
    Err(_) => Ok(None),
  }
}

/// `path` from `workspace_dir` with `/` separators and without `./`, worked
/// out from the path as written so that a symbolic link is shown as named
fn relative_name(workspace_dir: &Path, path: &Path) -> String {
  path.strip_prefix(workspace_dir).map_or_else(
    |_| path.display().to_string(),
    |relative| {
      relative
        .components()
        .filter(|component| !matches!(component, Component::CurDir))
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
    },
  )
}

/// The directory holding `path`, or the current directory when it has none
fn dir_of(path: &Path) -> &Path {
  path.parent().unwrap_or_else(|| Path::new("."))
}

/// Are the values under `section` of a pnpm file read as paths from the
/// workspace root?
pub fn reads_in_root_terms(section: &str) -> bool {
  RebasedSection::named(section).is_some()
}

/// `specifier` as pnpm writes it from the workspace root, such as `link:x`
/// for `link:./x`, read as a path the way every one of `sections` reads it:
/// a `workspace:` path only when all are overrides. `None` when it is not one.
pub fn root_form_of(sections: &[impl AsRef<str>], specifier: &str) -> Option<String> {
  sections
    .iter()
    .filter_map(|section| RebasedSection::named(section.as_ref()))
    .reduce(RebasedSection::stricter)
    .and_then(|section| section.root_form(specifier))
}
