//! The catalog definitions `fix` is about to remove. A catalog group, and the
//! rules which point an instance at a catalog, no longer count them.

use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance, Instance, InstanceState, InvalidInstance},
    specifier::Specifier,
    version_group::Rule,
  },
  std::{collections::HashMap, rc::Rc},
};

/// A banned definition goes, unless something will still name it.
pub fn leave_out(ctx: &mut Context, as_read: &HashMap<String, Vec<CatalogName>>) {
  let removed: Vec<(String, CatalogName)> = ctx
    .version_groups
    .iter()
    .filter(|group| matches!(group.rule(), Rule::Banned))
    .flat_map(|group| group.dependencies().values())
    .flat_map(|dep| &dep.instances)
    .map(|idx| &ctx.instances[idx.0])
    .filter(|instance| instance.can_be_written() && !ctx.is_in_use(instance))
    .filter_map(|instance| {
      let catalog_name = instance.descriptor.dependency_type.catalog.clone()?;
      Some((instance.descriptor.name.to_string(), catalog_name))
    })
    .collect();
  let mut catalogs = as_read.clone();
  for (name, catalog_name) in removed {
    if let Some(defining) = catalogs.get_mut(&name) {
      defining.retain(|defines| *defines != catalog_name);
    }
  }
  ctx.catalogs_by_dependency = catalogs;
}

/// What an instance will hold after `fix`, or `None` when it will be gone. One
/// which is waiting for an entry to be added refers to no definition there now.
pub fn specifier_after_fix(instance: &Instance) -> Option<Rc<Specifier>> {
  match &*instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::IsBanned | FixableInstance::MissingFromCatalog { .. })) => None,
    InstanceState::Invalid(InvalidInstance::Fixable(_)) => instance.expected_specifier.borrow().clone(),
    _ => Some(Rc::clone(&instance.descriptor.specifier)),
  }
}
