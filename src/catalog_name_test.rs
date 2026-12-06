use crate::{catalog_name::CatalogName, specifier::Specifier};

fn named(name: &str) -> CatalogName {
  CatalogName::Named(name.to_string())
}

#[test]
fn dep_type_name_is_suffixed_only_for_named_catalogs() {
  assert_eq!(CatalogName::Default.dep_type_name("pnpmCatalog"), "pnpmCatalog");
  assert_eq!(named("react18").dep_type_name("pnpmCatalog"), "pnpmCatalog:react18");
}

#[test]
fn json_pointer_keeps_dots_in_the_name() {
  assert_eq!(named("react.18").json_pointer("/workspaces"), "/workspaces/catalogs/react.18");
}

#[test]
fn target_specifier_refers_to_the_catalog() {
  assert_eq!(CatalogName::Default.target_specifier(), Specifier::new("catalog:"));
  assert_eq!(named("react18").target_specifier(), Specifier::new("catalog:react18"));
}

#[test]
fn display_names_default_and_named_catalogs() {
  assert_eq!(format!("{} {}", CatalogName::Default, named("react18")), "default react18");
}
