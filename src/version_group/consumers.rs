//! The instances which use a dependency, as opposed to defining it in a
//! catalog.

use {
  super::{DependencyCore, indent, preferred_range::mark_unless_its_range_mismatches},
  crate::instance::{Instance, ValidInstance},
  log::debug,
};

/// Each of the `peers` of `dep` which is not a catalog definition.
pub(super) fn consumers<'a>(dep: &'a DependencyCore, arena: &'a [Instance], level: usize) -> impl Iterator<Item = &'a Instance> {
  dep
    .visit_peers(arena, level)
    .filter(move |instance| is_not_a_catalog_definition(instance, level))
}

/// A catalog definition is marked on the way past and left out: what
/// decides the specifier of the instances which use a dependency does not
/// apply to where it is defined.
pub(super) fn is_not_a_catalog_definition(instance: &Instance, level: usize) -> bool {
  if instance.is_catalog_instance() {
    debug!("{}it is a catalog definition (defensive short-circuit)", indent(level + 1));
    mark_unless_its_range_mismatches(instance, ValidInstance::IsCatalogDefinition, level + 2);
  }
  !instance.is_catalog_instance()
}

/// Every peer which is not a catalog definition.
pub(super) fn consumer_peers<'a>(dep: &'a DependencyCore, arena: &'a [Instance]) -> impl Iterator<Item = &'a Instance> {
  dep.peers(arena).filter(|instance| !instance.is_catalog_instance())
}
