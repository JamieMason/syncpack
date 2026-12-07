use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::catalog_dep_type,
    dependency::DependencyType,
    disk::{Disk, empty_yaml_file, insert_catalog_definition, pinned_yarn_version, yarn_catalogs_view},
    source::SourceKind,
    specifier::Specifier,
  },
  node_semver::Version,
  serde_json::Value as JsonValue,
  std::rc::Rc,
};

/// Yarn bundles its catalog plugin from this release on.
const FIRST_RELEASE_WITH_CATALOGS: Version = Version::new(4, 10, 0);

/// Whether the project's Yarn reads catalogs: `packageManager` pins a release
/// which does, or the `.yarnrc.yml` already has them.
pub fn supports_catalogs(disk: &Disk) -> bool {
  pins_a_release_with_catalogs(disk) || yarnrc_has_catalogs(disk)
}

/// One dependency type per catalog in the root `.yarnrc.yml`.
pub fn dep_types(disk: &Disk) -> Vec<DependencyType> {
  disk
    .yarnrc
    .as_ref()
    .and_then(|yarnrc| yarn_catalogs_view(yarnrc).ok())
    .map_or_else(Vec::new, |catalogs| {
      catalog_names(&catalogs)
        .into_iter()
        .map(|name| {
          let path = name.json_pointer("");
          catalog_dep_type(name, "yarnCatalog", SourceKind::YarnRc, path)
        })
        .collect()
    })
}

/// Define `dep_name` in the root `.yarnrc.yml`, which is created if the
/// project has none.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let yarnrc = disk.yarnrc.get_or_insert_with(|| empty_yaml_file(disk.cwd.join(".yarnrc.yml")));
  insert_catalog_definition(yarnrc, catalog_name, dep_name, specifier);
  true
}

/// Yarn reads `catalog:default` from `catalogs.default`, not from `catalog`.
pub fn resolve(reference: Option<&str>) -> CatalogName {
  reference.map_or(CatalogName::Default, |name| CatalogName::Named(name.to_string()))
}

/// The catalog names (default + named) in the catalogs of a `.yarnrc.yml`.
fn catalog_names(catalogs: &JsonValue) -> Vec<CatalogName> {
  let has_default = catalogs
    .get("catalog")
    .and_then(JsonValue::as_object)
    .is_some_and(|map| !map.is_empty());
  let named = catalogs
    .get("catalogs")
    .and_then(JsonValue::as_object)
    .into_iter()
    .flat_map(|map| map.keys().map(|name| CatalogName::Named(name.clone())));
  has_default.then_some(CatalogName::Default).into_iter().chain(named).collect()
}

/// Partial versions such as `yarn@4` are rejected, as they name no release.
fn pins_a_release_with_catalogs(disk: &Disk) -> bool {
  disk
    .package_json_root()
    .and_then(|root| pinned_yarn_version(&root.contents))
    .and_then(|version| Version::parse(version).ok())
    .is_some_and(|version| version.pre_release.is_empty() && version >= FIRST_RELEASE_WITH_CATALOGS)
}

fn yarnrc_has_catalogs(disk: &Disk) -> bool {
  disk
    .yarnrc
    .as_ref()
    .is_some_and(|yarnrc| ["catalog", "catalogs"].iter().any(|key| yarnrc.contents.get(key).is_some()))
}
