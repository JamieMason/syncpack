use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{pnpm_or_bun_block, pnpm_or_bun_catalog_dep_type},
    dependency::DependencyType,
    disk::{Disk, PnpmFileId, PnpmWorkspace, YamlFile, empty_yaml_file, insert_pnpm_catalog_definition, package_map},
    errors::SyncpackError,
    source::SourceKind,
    specifier::Specifier,
  },
  std::rc::Rc,
  yaml_serde::Value as YamlValue,
};

/// One dependency type per catalog in each pnpm file which was read.
pub fn dep_types(disk: &Disk) -> Result<Vec<DependencyType>, SyncpackError> {
  let blocks = disk.pnpm_workspace.as_ref().map_or(vec![], |workspace| {
    workspace.files().flat_map(|(_, file)| catalog_blocks(file)).collect()
  });
  Ok(
    blocks
      .into_iter()
      .map(|block| pnpm_or_bun_catalog_dep_type(block, "pnpmCatalog", SourceKind::PnpmWorkspace, ""))
      .collect(),
  )
}

/// Define `dep_name` in the pnpm file which owns the catalog, where
/// pnpm-workspace.yaml is created if the project has none. Nothing is
/// written, and `false` returned, for a catalog a config dependency owns.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let workspace = disk
    .pnpm_workspace
    .get_or_insert_with(|| PnpmWorkspace::from_root(empty_yaml_file(disk.cwd.join("pnpm-workspace.yaml"))));
  let owner = workspace.catalog_owner(catalog_name);
  let written = as_written_in_catalog(workspace, owner, catalog_name, specifier);
  workspace.file_mut(owner).is_some_and(|yaml| {
    let block = pnpm_or_bun_block(catalog_name, &catalog_blocks(yaml));
    insert_pnpm_catalog_definition(yaml, &block, dep_name, &written);
    true
  })
}

/// `specifier`, read from the workspace root, as the file which owns the
/// catalog writes paths
fn as_written_in_catalog(
  workspace: &PnpmWorkspace,
  owner: PnpmFileId,
  catalog_name: &CatalogName,
  specifier: &Rc<Specifier>,
) -> Rc<Specifier> {
  let section = match catalog_name {
    CatalogName::Default => "catalog",
    CatalogName::Named(_) => "catalogs",
  };
  Specifier::new(&workspace.specifier_as_written(owner, section, specifier.get_raw()))
}

/// The catalog blocks in a pnpm file: `catalog` as the default when
/// it has packages, and each key of `catalogs` by its own name.
fn catalog_blocks(file: &YamlFile) -> Vec<CatalogName> {
  let mut blocks = Vec::new();
  if file
    .contents
    .get("catalog")
    .and_then(|catalog| package_map("catalog", catalog))
    .is_some_and(|packages| !packages.is_empty())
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
