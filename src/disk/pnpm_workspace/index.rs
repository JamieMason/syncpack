use {
  crate::disk::{
    PnpmFileId,
    pnpm_workspace::{
      PnpmWorkspaceError,
      selector::{SettingSlot, canonical_setting_name},
    },
  },
  std::{
    fmt,
    path::{Component, Path, PathBuf},
  },
  yaml_serde::{Mapping, Value as YamlValue},
};

/// Settings a config dependency can neither define nor be delegated
const SETTINGS_FORBIDDEN_TO_PACKAGES: &[&str] = &[
  "bootConfig",
  "cacheDir",
  "configDependencies",
  "globalBinDir",
  "globalDir",
  "globalPnpmfile",
  "globalVirtualStoreDir",
  "lockfileDir",
  "modulesDir",
  "npmrcAuthFile",
  "onlyBuiltDependenciesFile",
  "packages",
  "patchesDir",
  "pnpmfile",
  "scriptShell",
  "stateDir",
  "storeDir",
  "virtualStoreDir",
];

const UNRESTRICTED: &str = "*";

/// Where an included source lives
#[derive(Debug)]
pub enum IncludeSource {
  /// A yaml file, by its spec as written and the path it is joined to
  Local { spec: String, path: PathBuf },
  /// A config dependency, by name
  Package(String),
}

impl fmt::Display for IncludeSource {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Local { spec, .. } => f.write_str(spec),
      Self::Package(name) => f.write_str(name),
    }
  }
}

/// Which settings a source may define
#[derive(Debug)]
pub enum Delegation {
  /// `'*'`: any setting no other source owns
  Unrestricted,
  /// Exactly these, which the source owns even when it omits them
  Listed(Vec<SettingSlot>),
}

/// One entry of the include index
#[derive(Debug)]
pub struct Include {
  pub source: IncludeSource,
  pub delegation: Delegation,
  pub id: PnpmFileId,
}

impl Include {
  pub fn is_package(&self) -> bool {
    matches!(self.source, IncludeSource::Package(_))
  }

  /// Whether this source may define `slot` under the top-level `key`. A
  /// listed rule map also permits the `unused` policy nested in it when that
  /// policy judges only the source's own rules.
  pub fn permits(&self, key: &str, slot: &SettingSlot) -> bool {
    let Delegation::Listed(listed) = &self.delegation else {
      return true;
    };
    let lists_key = || {
      listed
        .iter()
        .any(|listed| matches!(listed, SettingSlot::Setting(name) if name == canonical_setting_name(key)))
    };
    listed.iter().any(|listed| listed.covers(slot)) || self.nested_policy_is_scoped(key, slot) && lists_key()
  }

  fn nested_policy_is_scoped(&self, key: &str, slot: &SettingSlot) -> bool {
    let SettingSlot::Setting(name) = slot else {
      return false;
    };
    name.strip_suffix(".unused") == Some(key)
      && match key {
        "overrides" | "permissions" => !self.is_package(),
        "patchedDependencies" => self.is_package(),
        _ => false,
      }
  }
}

/// Parse the `include` of the root, numbering local and package sources
/// separately in the order it lists them
pub fn parse_index(index: Option<&YamlValue>, base_dir: &Path) -> Result<Vec<Include>, PnpmWorkspaceError> {
  index
    .and_then(YamlValue::as_mapping)
    .ok_or(PnpmWorkspaceError::IndexNotAMapping)?
    .iter()
    .map(|(spec, delegation)| {
      let spec = spec.as_str().ok_or(PnpmWorkspaceError::IndexNotAMapping)?;
      parse_include(spec, delegation, base_dir)
    })
    .collect::<Result<Vec<_>, _>>()
    .map(numbered)
}

fn numbered(sources: Vec<(IncludeSource, Delegation)>) -> Vec<Include> {
  let (mut locals, mut packages) = (0.., 0..);
  sources
    .into_iter()
    .map(|(source, delegation)| {
      let id = match source {
        IncludeSource::Local { .. } => PnpmFileId::Local(locals.next().unwrap_or_default()),
        IncludeSource::Package(_) => PnpmFileId::ConfigDep(packages.next().unwrap_or_default()),
      };
      Include { source, delegation, id }
    })
    .collect()
}

/// Every package source must be declared in `configDependencies` of one of `settings`
pub fn check_package_sources<'a>(
  includes: &[Include],
  settings: impl Iterator<Item = &'a Mapping> + Clone,
) -> Result<(), PnpmWorkspaceError> {
  let is_declared = |name: &str| {
    settings
      .clone()
      .filter_map(|settings| settings.get("configDependencies").and_then(YamlValue::as_mapping))
      .any(|declared| declared.contains_key(name))
  };
  includes
    .iter()
    .filter_map(|include| match &include.source {
      IncludeSource::Package(name) => Some(name),
      IncludeSource::Local { .. } => None,
    })
    .find(|name| !is_declared(name))
    .map_or(Ok(()), |name| {
      Err(PnpmWorkspaceError::UndeclaredConfigDependency { name: name.clone() })
    })
}

fn parse_include(spec: &str, delegation: &YamlValue, base_dir: &Path) -> Result<(IncludeSource, Delegation), PnpmWorkspaceError> {
  let source = parse_source(spec, base_dir)?;
  let delegation = parse_delegation(spec, delegation)?;
  match (&source, &delegation) {
    (IncludeSource::Package(name), Delegation::Unrestricted) => Err(PnpmWorkspaceError::UnrestrictedPackage { name: name.clone() }),
    (IncludeSource::Package(name), Delegation::Listed(slots)) => reject_forbidden_package_slots(name, slots),
    (IncludeSource::Local { .. }, _) => Ok(()),
  }
  .map(|()| (source, delegation))
}

fn parse_source(spec: &str, base_dir: &Path) -> Result<IncludeSource, PnpmWorkspaceError> {
  if !(spec.starts_with("./") || spec.starts_with("../")) {
    return if is_package_name_shaped(spec) {
      Ok(IncludeSource::Package(spec.to_string()))
    } else {
      Err(PnpmWorkspaceError::InvalidSource { spec: spec.to_string() })
    };
  }
  let invalid = |reason| PnpmWorkspaceError::InvalidLocalPath {
    spec: spec.to_string(),
    reason,
  };
  if spec.contains(['*', '?', '[', ']', '{', '}']) {
    return Err(invalid("globs are not supported"));
  }
  let path = join_without_cur_dir(base_dir, spec);
  if !has_yaml_extension(&path) {
    return Err(invalid("the file must have a .yaml or .yml extension"));
  }
  Ok(IncludeSource::Local {
    spec: spec.to_string(),
    path,
  })
}

/// Keeps `..` so the same-file and escape checks see the path as written
fn join_without_cur_dir(base_dir: &Path, spec: &str) -> PathBuf {
  base_dir
    .join(spec)
    .components()
    .filter(|component| !matches!(component, Component::CurDir))
    .collect()
}

pub fn has_yaml_extension(path: &Path) -> bool {
  path
    .extension()
    .and_then(|extension| extension.to_str())
    .is_some_and(|extension| matches!(extension, "yaml" | "yml"))
}

/// A spec which can only be a package name: no path, url or protocol syntax in its scope or name
fn is_package_name_shaped(spec: &str) -> bool {
  match spec.strip_prefix('@') {
    Some(scoped) => scoped
      .split_once('/')
      .is_some_and(|(scope, name)| is_path_segment_shaped(scope) && is_path_segment_shaped(name)),
    None => is_path_segment_shaped(spec),
  }
}

/// A part which stays one directory deep when joined onto a path
fn is_path_segment_shaped(part: &str) -> bool {
  !part.is_empty() && !part.contains(['/', '\\', ':']) && !part.starts_with('.')
}

fn parse_delegation(spec: &str, delegation: &YamlValue) -> Result<Delegation, PnpmWorkspaceError> {
  match delegation {
    YamlValue::String(value) if value == UNRESTRICTED => Ok(Delegation::Unrestricted),
    YamlValue::Sequence(selectors) => parse_selectors(spec, selectors).map(Delegation::Listed),
    _ => Err(PnpmWorkspaceError::InvalidDelegation { spec: spec.to_string() }),
  }
}

fn parse_selectors(spec: &str, selectors: &[YamlValue]) -> Result<Vec<SettingSlot>, PnpmWorkspaceError> {
  selectors
    .iter()
    .try_fold(Vec::with_capacity(selectors.len()), |mut slots, selector| {
      let selector = selector
        .as_str()
        .ok_or_else(|| PnpmWorkspaceError::InvalidDelegation { spec: spec.to_string() })?;
      let slot = SettingSlot::parse(selector).ok_or_else(|| PnpmWorkspaceError::InvalidSelector {
        spec: spec.to_string(),
        selector: selector.to_string(),
      })?;
      if slots.contains(&slot) {
        return Err(PnpmWorkspaceError::RepeatedSelector {
          spec: spec.to_string(),
          selector: selector.to_string(),
        });
      }
      slots.push(slot);
      Ok(slots)
    })
}

fn reject_forbidden_package_slots(name: &str, slots: &[SettingSlot]) -> Result<(), PnpmWorkspaceError> {
  slots
    .iter()
    .find_map(|slot| match slot {
      SettingSlot::Setting(setting) if SETTINGS_FORBIDDEN_TO_PACKAGES.contains(&setting.as_str()) => Some(setting),
      _ => None,
    })
    .map_or(Ok(()), |setting| {
      Err(PnpmWorkspaceError::ForbiddenPackageSetting {
        name: name.to_string(),
        setting: setting.clone(),
      })
    })
}
