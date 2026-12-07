use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{pnpm_or_bun_block, pnpm_or_bun_catalog_dep_type, reject_default_catalog_defined_twice},
    dependency::DependencyType,
    disk::{Disk, YamlFile, empty_yaml_file, insert_catalog_definition},
    errors::SyncpackError,
    source::SourceKind,
    specifier::Specifier,
  },
  std::rc::Rc,
  yaml_serde::Value as YamlValue,
};

/// One dependency type per catalog in pnpm-workspace.yaml.
pub fn dep_types(disk: &Disk) -> Result<Vec<DependencyType>, SyncpackError> {
  disk
    .pnpm_workspace
    .as_ref()
    .map_or(Ok(vec![]), |yaml| {
      reject_default_catalog_defined_twice(catalog_blocks(yaml), "pnpm-workspace.yaml")
    })
    .map(|blocks| {
      blocks
        .into_iter()
        .map(|block| pnpm_or_bun_catalog_dep_type(block, "pnpmCatalog", SourceKind::PnpmWorkspace, ""))
        .collect()
    })
}

/// Define `dep_name` in pnpm-workspace.yaml, which is created if the project
/// has none.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let yaml = disk
    .pnpm_workspace
    .get_or_insert_with(|| empty_yaml_file(disk.cwd.join("pnpm-workspace.yaml")));
  let block = pnpm_or_bun_block(catalog_name, &catalog_blocks(yaml));
  insert_catalog_definition(yaml, &block, dep_name, specifier);
  true
}

/// The catalog blocks in a pnpm-workspace.yaml: `catalog` as the default, and
/// each key of `catalogs` by its own name.
fn catalog_blocks(file: &YamlFile) -> Vec<CatalogName> {
  let mut blocks = Vec::new();
  if let Some(YamlValue::Mapping(map)) = file.contents.get("catalog")
    && !map.is_empty()
  {
    blocks.push(CatalogName::Default);
  }
  if let Some(YamlValue::Mapping(map)) = file.contents.get("catalogs") {
    for key in map.keys() {
      if let YamlValue::String(name) = key {
        blocks.push(CatalogName::Named(name.clone()));
      }
    }
  }
  blocks
}
