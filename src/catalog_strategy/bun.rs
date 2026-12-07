use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{pnpm_or_bun_block, pnpm_or_bun_catalog_dep_type, reject_default_catalog_defined_twice},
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
      found.map_or_else(Vec::new, |(prefix, blocks)| {
        blocks
          .into_iter()
          .map(|block| pnpm_or_bun_catalog_dep_type(block, "bunCatalog", SourceKind::PackageJson, prefix))
          .collect()
      })
    })
}

/// Define `dep_name` in the root package.json, wherever the project already
/// keeps its catalogs, or at the top when it has none yet.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  disk.package_json_root_idx.is_some_and(|root_idx| {
    let root = &mut disk.package_json_files[root_idx];
    let (prefix, blocks) = detect_catalogs(&root.contents).ok().flatten().unwrap_or(("", vec![]));
    let catalog_pointer = pnpm_or_bun_block(catalog_name, &blocks).json_pointer(prefix);
    ensure_object_path(root, &catalog_pointer);
    set_nested_prop(root, &catalog_pointer, dep_name, JsonValue::String(specifier.get_raw().to_string()));
    true
  })
}

/// Scan top-level (`""`) and `/workspaces` for catalog blocks. Returns the
/// prefix and blocks of the location with content; errors if both have
/// content, or if it defines the default catalog twice. Discovery and writes
/// both use this so they agree.
fn detect_catalogs(root_contents: &JsonValue) -> Result<Option<(&'static str, Vec<CatalogName>)>, SyncpackError> {
  let top = catalog_blocks(root_contents, "");
  let nested = catalog_blocks(root_contents, "/workspaces");
  let (prefix, blocks) = match (top.is_empty(), nested.is_empty()) {
    (true, true) => return Ok(None),
    (false, true) => ("", top),
    (true, false) => ("/workspaces", nested),
    (false, false) => return Err(SyncpackError::BunDualCatalogPath),
  };
  reject_default_catalog_defined_twice(blocks, "package.json").map(|blocks| Some((prefix, blocks)))
}

/// Catalog blocks under `{prefix}/catalog` (default) and
/// `{prefix}/catalogs/{name}`, each by its own name.
fn catalog_blocks(contents: &JsonValue, prefix: &str) -> Vec<CatalogName> {
  let mut blocks = Vec::new();
  if matches!(
    contents.pointer(&CatalogName::Default.json_pointer(prefix)),
    Some(JsonValue::Object(_))
  ) {
    blocks.push(CatalogName::Default);
  }
  if let Some(JsonValue::Object(map)) = contents.pointer(&format!("{prefix}/catalogs")) {
    blocks.extend(map.keys().cloned().map(CatalogName::Named));
  }
  blocks
}
