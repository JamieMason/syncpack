use {
  crate::{
    catalog_name::CatalogName,
    dependency::{DependencyType, Strategy},
    disk::{Disk, PackageManager},
    errors::SyncpackError,
    source::SourceKind,
    specifier::Specifier,
  },
  log::debug,
  std::{rc::Rc, time::Instant},
};

mod bun;
mod pnpm;
mod yarn;

pub use pnpm::CatalogValues;

/// Where the project's package manager keeps its catalogs, and how they are
/// read and written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogStrategy {
  /// The package manager has no catalogs, could not be told, or there is no file to keep them in.
  None,
  /// Catalogs live in pnpm-workspace.yaml, and what they can hold depends on
  /// the project's pnpm.
  Pnpm { values: CatalogValues },
  /// Catalogs live in the root package.json, at the top or under `/workspaces`.
  Bun,
  /// Catalogs live in the root `.yarnrc.yml`, which can only be given new
  /// catalogs when the project's Yarn reads catalogs.
  Yarn { can_create_catalogs: bool },
}

impl CatalogStrategy {
  /// A Bun project without a root package.json has nowhere to keep catalogs.
  pub fn of(disk: &Disk) -> Self {
    match disk.package_manager {
      Some(PackageManager::Pnpm) => Self::Pnpm {
        values: pnpm::catalog_values(disk),
      },
      Some(PackageManager::Bun) if disk.package_json_root().is_some() => Self::Bun,
      Some(PackageManager::Yarn) => Self::Yarn {
        can_create_catalogs: yarn::supports_catalogs(disk),
      },
      _ => Self::None,
    }
  }

  /// One dependency type per catalog the project defines.
  pub fn dep_types(self, disk: &Disk) -> Result<Vec<DependencyType>, SyncpackError> {
    let start = Instant::now();
    match self {
      Self::None => Ok(vec![]),
      Self::Pnpm { .. } => pnpm::dep_types(disk),
      Self::Bun => bun::dep_types(disk),
      Self::Yarn { .. } => Ok(yarn::dep_types(disk)),
    }
    .inspect(|_| debug!("Catalog discovery completed in {:?}", start.elapsed()))
  }

  /// The dependency type which the catalog named by `name` would have if the
  /// project had it, such as `pnpmCatalog:react18`, and whether that catalog
  /// is a named one. `None` when `name` is no catalog of this package manager.
  pub fn dep_type_of_absent_catalog(self, name: &str) -> Option<(DependencyType, bool)> {
    let (prefix, _) = self.dep_type_naming()?;
    let reference = match name.strip_prefix(prefix)? {
      "" => None,
      rest => Some(rest.strip_prefix(':')?),
    };
    let dependency_type = self.dep_type_of_catalog(&self.resolve(reference))?;
    (dependency_type.name == name).then_some((dependency_type, reference.is_some()))
  }

  /// The dependency type of the catalog called `catalog_name`, whether or not
  /// the project has it yet. Nothing is read at its path.
  pub fn dep_type_of_catalog(self, catalog_name: &CatalogName) -> Option<DependencyType> {
    let (prefix, source) = self.dep_type_naming()?;
    Some(catalog_dep_type(catalog_name.clone(), prefix, source, String::new()))
  }

  /// How the dependency types of catalogs are named, and where they are read
  fn dep_type_naming(self) -> Option<(&'static str, SourceKind)> {
    match self {
      Self::None => None,
      Self::Pnpm { .. } => Some(("pnpmCatalog", SourceKind::PnpmWorkspace)),
      Self::Bun => Some(("bunCatalog", SourceKind::PackageJson)),
      Self::Yarn { .. } => Some(("yarnCatalog", SourceKind::YarnRc)),
    }
  }

  /// The catalog a `catalog:` / `catalog:{name}` reference points at.
  pub fn resolve(self, reference: Option<&str>) -> CatalogName {
    match self {
      Self::Yarn { .. } => yarn::resolve(reference),
      Self::None | Self::Pnpm { .. } | Self::Bun => reference.map_or(CatalogName::Default, pnpm_or_bun_catalog_name),
    }
  }

  /// Whether a catalog, default or named, can be created when the project lacks it.
  pub fn can_create_catalogs(self) -> bool {
    matches!(self, Self::Pnpm { .. } | Self::Bun | Self::Yarn { can_create_catalogs: true })
  }

  /// Whether the package manager can install from a catalog which defines a
  /// dependency as `specifier`. Only pnpm has been checked.
  pub fn can_hold(self, specifier: &Specifier) -> bool {
    match self {
      Self::Pnpm { values } => values.include(specifier),
      Self::None | Self::Bun | Self::Yarn { .. } => true,
    }
  }

  /// Define `dep_name` as `specifier` in the catalog called `catalog_name`,
  /// returning whether there was a file to write it to.
  pub fn define(self, disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
    match self {
      Self::None => false,
      Self::Pnpm { .. } => pnpm::define(disk, catalog_name, dep_name, specifier),
      Self::Bun => bun::define(disk, catalog_name, dep_name, specifier),
      Self::Yarn { .. } => yarn::define(disk, catalog_name, dep_name, specifier),
    }
  }
}

/// pnpm and Bun read the `catalogs.default` block as the default catalog.
const CATALOGS_DEFAULT: &str = "default";

pub(crate) fn pnpm_or_bun_catalog_name(key: &str) -> CatalogName {
  match key {
    CATALOGS_DEFAULT => CatalogName::Default,
    name => CatalogName::Named(name.to_string()),
  }
}

fn catalogs_default_block() -> CatalogName {
  CatalogName::Named(CATALOGS_DEFAULT.to_string())
}

/// The dep type of the catalog kept in `block`, named for the catalog it is.
fn pnpm_or_bun_catalog_dep_type(block: CatalogName, name_prefix: &str, source: SourceKind, path_prefix: &str) -> DependencyType {
  let path = block.json_pointer(path_prefix);
  let catalog_name = match block {
    CatalogName::Named(key) => pnpm_or_bun_catalog_name(&key),
    CatalogName::Default => CatalogName::Default,
  };
  catalog_dep_type(catalog_name, name_prefix, source, path)
}

/// The block a pnpm or Bun catalog is kept in, where the default catalog is
/// `catalogs.default` when that is the only default block in `blocks`.
fn pnpm_or_bun_block(catalog_name: &CatalogName, blocks: &[CatalogName]) -> CatalogName {
  let catalogs_default = catalogs_default_block();
  match catalog_name {
    CatalogName::Default if blocks.contains(&catalogs_default) => catalogs_default,
    name => name.clone(),
  }
}

/// pnpm and Bun cannot tell which of `catalog` and `catalogs.default` is the
/// default catalog when a project defines both.
fn reject_default_catalog_defined_twice(blocks: Vec<CatalogName>, file: &'static str) -> Result<Vec<CatalogName>, SyncpackError> {
  if blocks.contains(&CatalogName::Default) && blocks.contains(&catalogs_default_block()) {
    Err(SyncpackError::DefaultCatalogDefinedTwice(file))
  } else {
    Ok(blocks)
  }
}

/// Bypasses `DependencyType::new`, which normalises `.` → `/` in paths;
/// catalog names may legitimately contain dots.
fn catalog_dep_type(catalog_name: CatalogName, name_prefix: &str, source: SourceKind, path: String) -> DependencyType {
  DependencyType {
    name_path: None,
    name: catalog_name.dep_type_name(name_prefix),
    path,
    strategy: Strategy::VersionsByName,
    source,
    catalog: Some(catalog_name),
    is_custom: false,
  }
}
