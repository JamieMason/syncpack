use {
  crate::{catalog_name::CatalogName, disk::is_nested, json_pointer},
  std::fmt,
  yaml_serde::{Mapping, Value as YamlValue},
};

/// The unit of ownership: a setting, or one catalog. Ordered so that the
/// narrower of two overlapping slots is the one named in an error.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingSlot {
  /// A top-level setting by its canonical name, or an option slot
  Setting(String),
  /// One catalog by name, where the default catalog is `default`
  Catalog(String),
  /// Every catalog, including those defined later; only a delegation reserves it
  AllCatalogs,
}

const DEFAULT_CATALOG: &str = "default";

/// Not a setting: an editor's schema association
const SCHEMA_DIRECTIVE_KEY: &str = "$schema";

pub const INCLUDE_KEY: &str = "include";

impl SettingSlot {
  /// The slot of one catalog, built directly so an empty name stays a catalog
  pub fn catalog(name: &CatalogName) -> Self {
    match name {
      CatalogName::Default => Self::Catalog(DEFAULT_CATALOG.to_string()),
      CatalogName::Named(name) => Self::Catalog(name.to_string()),
    }
  }

  /// The slot a selector of a delegation, or a slot name, stands for
  pub fn parse(selector: &str) -> Option<Self> {
    match selector {
      "" | INCLUDE_KEY => None,
      "catalog" => Some(Self::Catalog(DEFAULT_CATALOG.to_string())),
      "catalogs" => Some(Self::AllCatalogs),
      "catalog.mode" => Some(Self::setting("catalogMode")),
      "catalog.defaultSaveTarget" => Some(Self::setting("saveCatalogName")),
      "catalog.unused" => Some(Self::setting("catalogPrune")),
      "permissions.unused" | "overrides.unused" | "patchedDependencies.unused" => Some(Self::setting(selector)),
      _ => match selector.strip_prefix("catalogs.") {
        Some("") => None,
        Some(name) => Some(Self::Catalog(name.to_string())),
        None if selector.contains('.') => None,
        None => Some(Self::setting(canonical_setting_name(selector))),
      },
    }
  }

  /// The slot a JSON pointer into the settings is under: its catalog for
  /// `/catalogs/<name>`, otherwise the setting its first segment names
  pub fn of_pointer(pointer: &str) -> Option<Self> {
    let mut segments = json_pointer::keys(pointer);
    match (segments.next(), segments.next()) {
      (Some(first), Some(name)) if first == "catalogs" => Some(Self::Catalog(name)),
      (Some(setting), _) => Self::parse(&setting),
      (None, _) => None,
    }
  }

  /// A setting which is neither a catalog nor `overrides`
  pub fn is_plain_setting(&self) -> bool {
    matches!(self, Self::Setting(name) if name != "overrides")
  }

  /// Does a delegation of `self` permit defining `slot`?
  pub fn covers(&self, slot: &SettingSlot) -> bool {
    self == slot || matches!((self, slot), (Self::AllCatalogs, Self::Catalog(_)))
  }

  fn setting(name: &str) -> Self {
    Self::Setting(name.to_string())
  }
}

impl fmt::Display for SettingSlot {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Setting(name) => f.write_str(name),
      Self::Catalog(name) if name == DEFAULT_CATALOG => f.write_str("catalog"),
      Self::Catalog(name) => write!(f, "catalogs.{name}"),
      Self::AllCatalogs => f.write_str("catalogs"),
    }
  }
}

/// The setting a spelling stands for, so a legacy spelling cannot evade a delegation
pub fn canonical_setting_name(key: &str) -> &str {
  match key {
    "enableGlobalVirtualStore" => "virtualStoreType",
    "nodeExperimentalPackageMap" | "nodePackageMapType" => "nodePackageMap",
    "noproxy" => "noProxy",
    "proxy" => "httpsProxy",
    "permissions" => "allowBuilds",
    "auditConfig" | "auditLevel" => "audit",
    "cleanupUnusedCatalogs" => "catalogPrune",
    "maxsockets" => "maxSockets",
    "namedRegistries" => "registries",
    "updateConfig" => "update",
    "warnUnusedOverrides" => "overrides.unused",
    "allowUnusedPatches" => "patchedDependencies.unused",
    _ => key,
  }
}

/// The slots each top-level key of a settings file defines, with its key
pub fn defined_slots(settings: &Mapping) -> impl Iterator<Item = (&str, SettingSlot)> {
  settings
    .iter()
    .filter_map(|(key, value)| key.as_str().map(|key| (key, value)))
    .filter(|(key, _)| *key != INCLUDE_KEY)
    .flat_map(|(key, value)| slots_of(key, value).into_iter().map(move |slot| (key, slot)))
}

/// The slots one top-level key of a settings file defines
pub fn slots_of(key: &str, value: &YamlValue) -> Vec<SettingSlot> {
  let slots = match key {
    SCHEMA_DIRECTIVE_KEY => vec![],
    "catalog" => vec![SettingSlot::Catalog(DEFAULT_CATALOG.to_string())],
    "catalogs" => value
      .as_mapping()
      .map(|catalogs| {
        catalogs
          .keys()
          .filter_map(YamlValue::as_str)
          .map(|name| SettingSlot::Catalog(name.to_string()))
          .collect()
      })
      .unwrap_or_default(),
    _ => vec![SettingSlot::setting(canonical_setting_name(key))],
  };
  slots.into_iter().chain(option_slots(key, value)).collect()
}

/// The policies nested beside a section's `entries` or `rules`, which are
/// settings of their own
fn option_slots(key: &str, value: &YamlValue) -> Vec<SettingSlot> {
  let options: &[(&str, &str)] = match key {
    "catalog" => &[
      ("unused", "catalogPrune"),
      ("mode", "catalogMode"),
      ("defaultSaveTarget", "saveCatalogName"),
    ],
    "overrides" => &[("unused", "overrides.unused")],
    "permissions" => &[("unused", "permissions.unused")],
    "patchedDependencies" => &[("unused", "patchedDependencies.unused")],
    _ => return vec![],
  };
  if !is_nested(key, value) {
    return vec![];
  }
  options
    .iter()
    .filter(|(field, _)| value.get(field).is_some_and(|option| key == "catalog" || option.is_string()))
    .map(|(_, slot)| SettingSlot::setting(slot))
    .collect()
}
