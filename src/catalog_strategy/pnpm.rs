use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{catalog_dep_type, pnpm_or_bun_catalog_name},
    dependency::DependencyType,
    disk::{Disk, YamlFile, empty_yaml_file, insert_catalog_definition},
    source::SourceKind,
    specifier::Specifier,
  },
  std::rc::Rc,
  yaml_serde::Value as YamlValue,
};

/// One dependency type per catalog in pnpm-workspace.yaml.
pub fn dep_types(disk: &Disk) -> Vec<DependencyType> {
  disk.pnpm_workspace.as_ref().map_or_else(Vec::new, |yaml| {
    catalog_names(yaml)
      .into_iter()
      .map(|name| catalog_dep_type(name, "pnpmCatalog", SourceKind::PnpmWorkspace, ""))
      .collect()
  })
}

/// Define `dep_name` in pnpm-workspace.yaml, which is created if the project
/// has none.
pub fn define(disk: &mut Disk, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let yaml = disk
    .pnpm_workspace
    .get_or_insert_with(|| empty_yaml_file(disk.cwd.join("pnpm-workspace.yaml")));
  insert_catalog_definition(yaml, catalog_name, dep_name, specifier);
  true
}

/// The catalog names (default + named) defined in a pnpm-workspace.yaml.
fn catalog_names(file: &YamlFile) -> Vec<CatalogName> {
  let mut names = Vec::new();
  if let Some(YamlValue::Mapping(map)) = file.contents.get("catalog")
    && !map.is_empty()
  {
    names.push(CatalogName::Default);
  }
  if let Some(YamlValue::Mapping(map)) = file.contents.get("catalogs") {
    for key in map.keys() {
      if let YamlValue::String(name) = key {
        names.push(pnpm_or_bun_catalog_name(name));
      }
    }
  }
  names
}
