//! The catalog definitions which a `catalog:` specifier names. One of these
//! cannot be removed without leaving that specifier naming nothing.

use {
  super::Context,
  crate::{
    catalog_name::CatalogName,
    instance::{Instance, Name},
    specifier::Specifier,
  },
  std::{
    collections::{HashMap, HashSet},
    rc::Rc,
  },
};

/// A dependency, and a catalog which defines it or is to.
pub type Definition = (CatalogName, Name);

impl Context {
  /// The definitions in `defined` which are named by what `specifier_of` says
  /// each instance holds. It says `None` for one which holds nothing.
  pub fn definitions_named_by(
    &self,
    defined: &HashMap<String, Vec<CatalogName>>,
    specifier_of: impl Fn(&Instance) -> Option<Rc<Specifier>>,
  ) -> HashSet<Definition> {
    self
      .instances
      .iter()
      .filter_map(|instance| match &*specifier_of(instance)? {
        Specifier::Catalog(catalog) => Some((
          self.catalog_strategy.resolve(catalog.name.as_deref()),
          instance.descriptor.name.clone(),
        )),
        _ => None,
      })
      .filter(|(catalog_name, name)| defined.get(name.as_str()).is_some_and(|catalogs| catalogs.contains(catalog_name)))
      .collect()
  }

  /// Is this catalog definition named by a `catalog:` specifier which will
  /// still be there after `fix`?
  pub fn is_in_use(&self, definition: &Instance) -> bool {
    definition.descriptor.dependency_type.catalog.as_ref().is_some_and(|catalog_name| {
      let as_named = (catalog_name.clone(), definition.descriptor.name.clone());
      self.definitions_in_use.contains(&as_named)
    })
  }
}
