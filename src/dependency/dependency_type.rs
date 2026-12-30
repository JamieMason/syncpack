use {
  crate::{
    catalog_name::CatalogName, disk::section_pointer, errors::UnsupportedConfigError, json_pointer, rcfile::CustomType, source::SourceKind,
  },
  serde::Serialize,
};

#[derive(Clone, Debug, Serialize)]
pub enum Strategy {
  /// "name~version"
  NameAndVersionProps,
  /// "name@version"
  NamedVersionString,
  /// "version"
  UnnamedVersionString,
  /// "versionsByName"
  VersionsByName,
}

impl Strategy {
  /// `None` when the configured strategy string is not recognised; the caller
  /// attaches the custom type name to build the config error.
  pub fn new(strategy: &str) -> Option<Strategy> {
    match strategy {
      "name~version" => Some(Strategy::NameAndVersionProps),
      "name@version" => Some(Strategy::NamedVersionString),
      "version" => Some(Strategy::UnnamedVersionString),
      "versionsByName" => Some(Strategy::VersionsByName),
      _ => None,
    }
  }
}

#[derive(Clone, Debug)]
pub struct DependencyType {
  /// JSON pointer to the property holding the dependency name.
  pub name_path: Option<String>,
  pub name: String,
  /// JSON pointer to the property holding the version string.
  pub path: String,
  pub strategy: Strategy,
  /// Defaults to `PackageJson` for user `customTypes`. Auto-generated
  /// catalog dep types set explicitly.
  pub source: SourceKind,
  /// The catalog whose block it reads: a built-in catalog dep type, or a
  /// customType pointed at the same block.
  pub catalog: Option<CatalogName>,
  /// Set for one from `customTypes`, which gives way to a built-in type where
  /// both read the same entry.
  pub is_custom: bool,
}

impl DependencyType {
  /// A custom type can read a catalog's block too, and what it finds there are
  /// that catalog's definitions, like any other.
  pub fn mark_those_which_read_a_catalog(dep_types: &mut [DependencyType], catalog_types: &[DependencyType]) {
    for dep_type in dep_types {
      let block = section_pointer(&dep_type.path);
      let reads_the_same_block = |catalog: &&DependencyType| catalog.source == dep_type.source && catalog.path == block;
      if let Some(catalog_type) = catalog_types.iter().find(reads_the_same_block) {
        dep_type.catalog = catalog_type.catalog.clone();
      }
    }
  }

  pub fn new(name: &str, config: &CustomType) -> Result<DependencyType, UnsupportedConfigError> {
    let strategy = Strategy::new(&config.strategy).ok_or_else(|| UnsupportedConfigError::InvalidStrategy {
      name: name.to_string(),
      value: config.strategy.clone(),
    })?;
    if matches!(strategy, Strategy::NameAndVersionProps) && config.name_path.is_none() {
      return Err(UnsupportedConfigError::MissingNamePath { name: name.to_string() });
    }
    let source = config
      .source
      .as_deref()
      .map(SourceKind::parse)
      .transpose()?
      .unwrap_or(SourceKind::PackageJson);
    Ok(DependencyType {
      name_path: config.name_path.clone().map(normalize_path),
      name: name.to_string(),
      path: normalize_path(config.path.clone()),
      strategy,
      source,
      catalog: None,
      is_custom: false,
    })
  }

  /// The top-level key of the file section this dependency type is read from
  pub fn section(&self) -> String {
    json_pointer::keys(&self.path).next().unwrap_or_default()
  }

  /// Whether the keys are pnpm overrides, such as `qar@1>zoo`, which name a
  /// target dependency and may scope it to a parent or a range.
  pub fn parses_pnpm_override_keys(&self) -> bool {
    matches!(self.strategy, Strategy::VersionsByName)
      && match self.source {
        SourceKind::PnpmWorkspace => self.path == "/overrides" || self.path == "/overrides/rules",
        SourceKind::PackageJson => self.path == "/pnpm/overrides",
        SourceKind::YarnRc => false,
      }
  }

  /// Whether this is npm's `overrides`, whose keys such as `zoo@^1` may
  /// scope a dependency to a range and whose objects nest under parents.
  pub fn parses_npm_override_keys(&self) -> bool {
    matches!(self.strategy, Strategy::VersionsByName) && matches!(self.source, SourceKind::PackageJson) && self.path == "/overrides"
  }

  /// Whether this is `resolutions`, whose keys such as `qar/zoo` or `zoo@^1`
  /// may scope a dependency to a parent or a range: read by yarn's rules in a
  /// yarn project and kept as written elsewhere.
  pub fn parses_yarn_resolution_keys(&self) -> bool {
    matches!(self.strategy, Strategy::VersionsByName) && matches!(self.source, SourceKind::PackageJson) && self.path == "/resolutions"
  }
}

/// Converts a "some.nested.prop.name" selector to "/some/nested/prop/name"
fn normalize_path(path: String) -> String {
  let mut normalized_path = String::from("/");
  normalized_path.push_str(&path.replace('.', "/"));
  normalized_path
}

#[cfg(test)]
mod dependency_type_test {
  use {
    crate::{rcfile::compute_all_dependency_types, source::SourceKind},
    std::collections::BTreeMap,
  };

  #[test]
  fn dependency_type_default_sources_are_correct() {
    let dep_types = compute_all_dependency_types(&BTreeMap::new()).expect("default dep types compute");
    assert!(!dep_types.is_empty());
    for dt in &dep_types {
      let expected_source = if dt.name == "pnpmOverrides" {
        SourceKind::PnpmWorkspace
      } else {
        SourceKind::PackageJson
      };
      assert_eq!(dt.source, expected_source, "{}: default dep type source mismatch", dt.name);
      assert!(dt.catalog.is_none(), "{}: default dep type must not be a catalog", dt.name);
    }
    let names: Vec<&str> = dep_types.iter().map(|dt| dt.name.as_str()).collect();
    for expected in ["dev", "prod", "peer", "local", "overrides", "pnpmOverrides", "resolutions"] {
      assert!(names.contains(&expected), "missing default dep type {expected}");
    }
  }
}
