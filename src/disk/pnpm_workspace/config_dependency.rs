use {
  crate::disk::{
    DiskIo, DiskIoError, YamlFile,
    pnpm_workspace::{
      PnpmWorkspaceError,
      index::{Include, IncludeSource, has_yaml_extension},
      ownership::Ownership,
      selector::SettingSlot,
      settings::{SettingsFile, parse_included, read_included_text},
    },
  },
  std::path::{Path, PathBuf},
};

/// A config dependency named by the include index. Never written: pnpm
/// installs it from a registry.
#[derive(Debug)]
pub struct ConfigDependency {
  pub name: String,
  /// `None` when it is not installed, so its settings are unknown
  pub file: Option<YamlFile>,
}

/// Which settings a config dependency owns that syncpack neither checks nor
/// writes. Everything else it owns is a plain setting, which is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOut {
  pub catalogs: bool,
  pub overrides: bool,
}

impl LeftOut {
  /// What of the `slots` a config dependency is delegated is left out
  pub fn of(slots: &[SettingSlot]) -> Self {
    Self {
      catalogs: slots
        .iter()
        .any(|slot| matches!(slot, SettingSlot::Catalog(_) | SettingSlot::AllCatalogs)),
      overrides: slots
        .iter()
        .any(|slot| matches!(slot, SettingSlot::Setting(name) if name == "overrides")),
    }
  }
}

/// Read the config entry of every config dependency the index names, after
/// the local files, and record what each defines
pub fn read_config_dependencies<T: DiskIo>(
  io: &T,
  workspace_dir: &Path,
  includes: &[Include],
  ownership: &mut Ownership,
) -> Result<Vec<ConfigDependency>, PnpmWorkspaceError> {
  package_sources(includes)
    .map(|(position, name)| {
      read_entry(io, workspace_dir, name)
        .and_then(|entry| {
          entry
            .map(|file| {
              ownership
                .define_package_entry(position, &file.settings, includes)
                .map(|()| file.yaml)
            })
            .transpose()
        })
        .map(|file| ConfigDependency {
          name: name.to_string(),
          file,
        })
    })
    .collect()
}

fn package_sources(includes: &[Include]) -> impl Iterator<Item = (usize, &str)> {
  includes.iter().enumerate().filter_map(|(position, include)| match &include.source {
    IncludeSource::Package(name) => Some((position, name.as_str())),
    IncludeSource::Local { .. } => None,
  })
}

/// The settings file `name`'s package.json names as `pnpm.config`, or
/// `None` when the package is not installed
fn read_entry<T: DiskIo>(io: &T, workspace_dir: &Path, name: &str) -> Result<Option<SettingsFile>, PnpmWorkspaceError> {
  let package_dir = workspace_dir.join("node_modules").join(".pnpm-config").join(name);
  let Some(manifest) = io.read_json_file::<serde_json::Value>(&package_dir.join("package.json")) else {
    return Ok(None);
  };
  manifest
    .map_err(|source| read_error(name, source))
    .and_then(|manifest| declared_entry(name, &manifest.contents))
    .and_then(|entry| resolve_entry(io, name, &package_dir, &entry))
    .and_then(|path| read_settings(io, name, path))
    .map(Some)
}

fn declared_entry(name: &str, manifest: &serde_json::Value) -> Result<String, PnpmWorkspaceError> {
  manifest
    .pointer("/pnpm/config")
    .and_then(serde_json::Value::as_str)
    .map(str::to_string)
    .ok_or_else(|| PnpmWorkspaceError::MissingPackageEntry { name: name.to_string() })
}

/// The entry file, which must be a yaml file inside the installed package
/// once every symbolic link is followed
fn resolve_entry<T: DiskIo>(io: &T, name: &str, package_dir: &Path, entry: &str) -> Result<PathBuf, PnpmWorkspaceError> {
  let invalid = |reason| PnpmWorkspaceError::InvalidPackageEntry {
    name: name.to_string(),
    entry: entry.to_string(),
    reason,
  };
  let relative = Path::new(entry);
  if relative.is_absolute() || entry.contains(':') {
    return Err(invalid("it must be a path relative to the package"));
  }
  if !has_yaml_extension(relative) {
    return Err(invalid("it must be a .yaml or .yml file"));
  }
  let canonical = |path: &Path| {
    io.canonicalize(path)
      .map_err(|error| read_error(name, DiskIoError::FileRead(error)))
  };
  let package_root = canonical(package_dir)?;
  let path = canonical(&package_dir.join(relative))?;
  if !path.starts_with(&package_root) {
    return Err(invalid("it resolves outside the package"));
  }
  if !io.is_file(&path) {
    return Err(invalid("it is not a file"));
  }
  Ok(path)
}

fn read_settings<T: DiskIo>(io: &T, name: &str, path: PathBuf) -> Result<SettingsFile, PnpmWorkspaceError> {
  read_included_text(io, &path)
    .map_err(|source| read_error(name, source))
    .and_then(|text| parse_included(name, text.contents, path))
}

fn read_error(name: &str, source: DiskIoError) -> PnpmWorkspaceError {
  PnpmWorkspaceError::ReadPackage {
    name: name.to_string(),
    source,
  }
}
