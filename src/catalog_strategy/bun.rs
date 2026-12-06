use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{catalog_dep_type, pnpm_or_bun_catalog_name},
    dependency::DependencyType,
    disk::{Disk, ensure_object_path, set_nested_prop},
    errors::SyncpackError,
    source::SourceKind,
    specifier::Specifier,
  },
  serde_json::Value as JsonValue,
  std::rc::Rc,
};

/// One dependency type per catalog in the root package.json.
pub fn dep_types(disk: &Disk) -> Result<Vec<DependencyType>, SyncpackError> {
  disk
    .package_json_root()
    .map_or(Ok(None), |root| detect_catalogs(&root.contents))
    .map(|found| {
      found.map_or_else(Vec::new, |(prefix, names)| {
        names
          .into_iter()
          .map(|name| catalog_dep_type(name, "bunCatalog", SourceKind::PackageJson, prefix))
          .collect()
      })
    })
}

/// Define `dep_name` in the root package.json, wherever the project already
/// keeps its catalogs, or at the top when it has none yet.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  disk.package_json_root_idx.is_some_and(|root_idx| {
    let root = &mut disk.package_json_files[root_idx];
    let prefix = detect_catalogs(&root.contents).ok().flatten().map_or("", |(prefix, _)| prefix);
    let catalog_pointer = catalog_name.json_pointer(prefix);
    ensure_object_path(root, &catalog_pointer);
    set_nested_prop(root, &catalog_pointer, dep_name, JsonValue::String(specifier.get_raw().to_string()));
    true
  })
}

/// Scan top-level (`""`) and `/workspaces` for catalog blocks. Returns the
/// prefix and names of the location with content; errors if both have
/// content. Discovery and writes both use this so they agree.
fn detect_catalogs(root_contents: &JsonValue) -> Result<Option<(&'static str, Vec<CatalogName>)>, SyncpackError> {
  let top = catalog_names(root_contents, "");
  let nested = catalog_names(root_contents, "/workspaces");
  match (top.is_empty(), nested.is_empty()) {
    (true, true) => Ok(None),
    (false, true) => Ok(Some(("", top))),
    (true, false) => Ok(Some(("/workspaces", nested))),
    (false, false) => Err(SyncpackError::BunDualCatalogPath),
  }
}

/// Catalog names under `{prefix}/catalog` (default) and
/// `{prefix}/catalogs/{name}` (named).
fn catalog_names(contents: &JsonValue, prefix: &str) -> Vec<CatalogName> {
  let mut names = Vec::new();
  if matches!(
    contents.pointer(&CatalogName::Default.json_pointer(prefix)),
    Some(JsonValue::Object(_))
  ) {
    names.push(CatalogName::Default);
  }
  if let Some(JsonValue::Object(map)) = contents.pointer(&format!("{prefix}/catalogs")) {
    for key in map.keys() {
      names.push(pnpm_or_bun_catalog_name(key));
    }
  }
  names
}
