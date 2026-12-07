use {
  crate::{json_pointer, specifier::Specifier},
  std::{fmt, rc::Rc},
};

/// The name of a catalog: the unnamed default catalog, or a named one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CatalogName {
  Default,
  Named(String),
}

impl CatalogName {
  /// `pnpmCatalog` / `pnpmCatalog:react18` for the prefix `pnpmCatalog`.
  pub fn dep_type_name(&self, prefix: &str) -> String {
    match self {
      CatalogName::Default => prefix.to_string(),
      CatalogName::Named(name) => format!("{prefix}:{name}"),
    }
  }

  /// `{prefix}/catalog` / `{prefix}/catalogs/{name}`, with the name escaped
  /// and dots in it kept as they are.
  pub fn json_pointer(&self, prefix: &str) -> String {
    match self {
      CatalogName::Default => format!("{prefix}/catalog"),
      CatalogName::Named(name) => json_pointer::child(&format!("{prefix}/catalogs"), name),
    }
  }

  /// The `catalog:` / `catalog:{name}` specifier which refers to this catalog.
  pub fn target_specifier(&self) -> Rc<Specifier> {
    match self {
      CatalogName::Default => Specifier::new("catalog:"),
      CatalogName::Named(name) => Specifier::new(&format!("catalog:{name}")),
    }
  }
}

impl fmt::Display for CatalogName {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      CatalogName::Default => write!(f, "default"),
      CatalogName::Named(name) => write!(f, "{name}"),
    }
  }
}
