use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::pnpm_or_bun_catalog_name,
    disk::{
      DiskIo, YamlFile,
      pnpm_workspace::{
        config_dependency::{ConfigDependency, read_config_dependencies},
        index::{Delegation, Include, check_package_sources, parse_index},
        local::{LocalFile, read_local_files},
        ownership::{Claimant, Ownership},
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

/// pnpm-workspace.yaml, the files its `include` names and which of them owns
/// each setting
#[derive(Debug)]
pub struct PnpmWorkspace {
  root: YamlFile,
  includes: Vec<Include>,
  local_files: Vec<YamlFile>,
  config_dependencies: Vec<ConfigDependency>,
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
    let workspace_dir = root.filepath.parent().unwrap_or_else(|| Path::new("."));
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

  /// The file `id` names when syncpack may write it: pnpm installs config
  /// dependencies from a registry, so they are never written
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

  /// Every file which was read and the name it is shown by: the root, each
  /// local file by its path from the workspace root, then each installed
  /// config dependency by its package name
  pub fn file_names(&self) -> impl Iterator<Item = (PnpmFileId, String)> + '_ {
    let workspace_dir = self.root.filepath.parent().unwrap_or_else(|| Path::new("."));
    let root = std::iter::once((PnpmFileId::Root, "pnpm-workspace.yaml".to_string()));
    let locals = self
      .local_files
      .iter()
      .enumerate()
      .map(move |(i, file)| (PnpmFileId::Local(i), relative_name(workspace_dir, &file.filepath)));
    let config_dependencies = self
      .config_dependencies
      .iter()
      .enumerate()
      .filter(|(_, dependency)| dependency.file.is_some())
      .map(|(i, dependency)| (PnpmFileId::ConfigDep(i), dependency.name.clone()));
    root.chain(locals).chain(config_dependencies)
  }

  /// Every file which was read: the root, each local file in the order
  /// `include` lists them, then each installed config dependency
  pub fn files(&self) -> impl Iterator<Item = (PnpmFileId, &YamlFile)> {
    let root = std::iter::once((PnpmFileId::Root, &self.root));
    let locals = self.local_files.iter().enumerate().map(|(i, file)| (PnpmFileId::Local(i), file));
    let config_dependencies = self
      .config_dependencies
      .iter()
      .enumerate()
      .filter_map(|(i, dependency)| dependency.file.as_ref().map(|file| (PnpmFileId::ConfigDep(i), file)));
    root.chain(locals).chain(config_dependencies)
  }

  /// The file `id` names, `None` for a config dependency which is not installed
  pub fn file(&self, id: PnpmFileId) -> Option<&YamlFile> {
    match id {
      PnpmFileId::Root => Some(&self.root),
      PnpmFileId::Local(i) => self.local_files.get(i),
      PnpmFileId::ConfigDep(i) => self.config_dependencies.get(i).and_then(|dependency| dependency.file.as_ref()),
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

  /// The file which owns the catalog called `name`, the root when no file does
  pub fn catalog_owner(&self, name: &CatalogName) -> PnpmFileId {
    self.owner_of_slot(&SettingSlot::catalog(name)).unwrap_or(PnpmFileId::Root)
  }

  /// The config dependency which owns the catalog called `name`, installed
  /// or not, whose entries syncpack never writes
  pub fn read_only_catalog_owner(&self, name: &CatalogName) -> Option<&str> {
    match self.catalog_owner(name) {
      PnpmFileId::ConfigDep(i) => self.config_dependencies.get(i).map(|dependency| dependency.name.as_str()),
      PnpmFileId::Root | PnpmFileId::Local(_) => None,
    }
  }

  /// The config dependency which owns the catalog called `name` when it is
  /// not installed, so what the catalog defines is unknown
  pub fn catalog_is_unavailable(&self, name: &CatalogName) -> Option<&str> {
    match self.catalog_owner(name) {
      PnpmFileId::ConfigDep(i) => self
        .config_dependencies
        .get(i)
        .filter(|dependency| dependency.file.is_none())
        .map(|dependency| dependency.name.as_str()),
      PnpmFileId::Root | PnpmFileId::Local(_) => None,
    }
  }

  /// The catalogs `include` delegates by name to config dependencies which
  /// are not installed, where delegating every catalog names the default one
  pub fn unavailable_catalogs(&self) -> Vec<CatalogName> {
    self
      .includes
      .iter()
      .filter(|include| matches!(include.id, PnpmFileId::ConfigDep(i) if self.file(PnpmFileId::ConfigDep(i)).is_none()))
      .filter_map(|include| match &include.delegation {
        Delegation::Listed(slots) => Some(slots.iter().filter_map(catalog_of_slot)),
        Delegation::Unrestricted => None,
      })
      .flatten()
      .collect()
  }

  /// The config dependencies `include` names which are not installed, whose
  /// settings are therefore unknown
  pub fn unavailable_packages(&self) -> Vec<&str> {
    self
      .config_dependencies
      .iter()
      .filter(|dependency| dependency.file.is_none())
      .map(|dependency| dependency.name.as_str())
      .collect()
  }
}

/// The catalog a delegated slot names, if it names one
fn catalog_of_slot(slot: &SettingSlot) -> Option<CatalogName> {
  match slot {
    SettingSlot::Catalog(name) => Some(pnpm_or_bun_catalog_name(name)),
    SettingSlot::AllCatalogs => Some(CatalogName::Default),
    SettingSlot::Setting(_) => None,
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
