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

/// Where the project's package manager keeps its catalogs, and how they are
/// read and written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogStrategy {
  /// The package manager has no catalogs, could not be told, or there is no file to keep them in.
  None,
  /// Catalogs live in pnpm-workspace.yaml.
  Pnpm,
  /// Catalogs live in the root package.json, at the top or under `/workspaces`.
  Bun,
  /// Catalogs live in the root `.yarnrc.yml`, which can only be given a default
  /// catalog when the project's Yarn reads catalogs.
  Yarn { can_create_default: bool },
}

impl CatalogStrategy {
  /// A Bun project without a root package.json has nowhere to keep catalogs.
  pub fn of(disk: &Disk) -> Self {
    match disk.package_manager {
      Some(PackageManager::Pnpm) => Self::Pnpm,
      Some(PackageManager::Bun) if disk.package_json_root().is_some() => Self::Bun,
      Some(PackageManager::Yarn) => Self::Yarn {
        can_create_default: yarn::supports_catalogs(disk),
      },
      _ => Self::None,
    }
  }

  /// One dependency type per catalog the project defines.
  pub fn dep_types(self, disk: &Disk) -> Result<Vec<DependencyType>, SyncpackError> {
    let start = Instant::now();
    match self {
      Self::None => Ok(vec![]),
      Self::Pnpm => Ok(pnpm::dep_types(disk)),
      Self::Bun => bun::dep_types(disk),
      Self::Yarn { .. } => Ok(yarn::dep_types(disk)),
    }
    .inspect(|_| debug!("Catalog discovery completed in {:?}", start.elapsed()))
  }

  /// The catalog a `catalog:` / `catalog:{name}` reference points at.
  pub fn resolve(self, reference: Option<&str>) -> CatalogName {
    match self {
      Self::Yarn { .. } => yarn::resolve(reference),
      Self::None | Self::Pnpm | Self::Bun => reference.map_or(CatalogName::Default, pnpm_or_bun_catalog_name),
    }
  }

  /// Whether a default catalog can be created when the project has none.
  pub fn can_create_default(self) -> bool {
    matches!(self, Self::Pnpm | Self::Bun | Self::Yarn { can_create_default: true })
  }

  /// Define `dep_name` as `specifier` in the catalog called `catalog_name`,
  /// returning whether there was a file to write it to.
  pub fn define(self, disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
    match self {
      Self::None => false,
      Self::Pnpm => pnpm::define(disk, catalog_name, dep_name, specifier),
      Self::Bun => bun::define(disk, catalog_name, dep_name, specifier),
      Self::Yarn { .. } => yarn::define(disk, catalog_name, dep_name, specifier),
    }
  }
}

pub(crate) fn pnpm_or_bun_catalog_name(key: &str) -> CatalogName {
  match key {
    "default" => CatalogName::Default,
    name => CatalogName::Named(name.to_string()),
  }
}

/// Bypasses `DependencyType::new`, which normalises `.` → `/` in paths;
/// catalog names may legitimately contain dots.
fn catalog_dep_type(catalog_name: CatalogName, name_prefix: &str, source: SourceKind, path_prefix: &str) -> DependencyType {
  DependencyType {
    name_path: None,
    name: catalog_name.dep_type_name(name_prefix),
    path: catalog_name.json_pointer(path_prefix),
    strategy: Strategy::VersionsByName,
    source,
    catalog: Some(catalog_name),
  }
}
