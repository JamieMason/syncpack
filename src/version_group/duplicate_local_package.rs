//! Two packages of one name leave no one local version for those which use
//! that name to follow.

use {
  super::Dependencies,
  crate::{
    context::Context,
    disk::NAME_IS_MISSING,
    instance::{Instance, SuspectInstance, UnfixableInstance},
  },
  log::debug,
};

#[cfg(test)]
#[path = "duplicate_local_package_test.rs"]
mod duplicate_local_package_test;

/// Mark every instance of a name which two packages share, which leaves it out
/// of its dependency's `peers`.
pub(super) fn mark(dependencies: &Dependencies, ctx: &Context) {
  for dep in dependencies.values() {
    let shared: Vec<&Instance> = dep
      .peers(&ctx.instances)
      .filter(|instance| names_two_packages(instance, ctx))
      .collect();
    for instance in shared {
      debug!("'{}' is of a name which two local packages share", instance.id);
      if instance.is_local_instance {
        instance.mark_suspect(SuspectInstance::DuplicateLocalPackage);
      } else {
        instance.mark_unfixable(UnfixableInstance::DependsOnDuplicateLocalPackage);
      }
    }
  }
}

fn names_two_packages(instance: &Instance, ctx: &Context) -> bool {
  let name: &str = &instance.descriptor.name;
  let has_a_name = name != NAME_IS_MISSING;
  let mut packages_so_named = ctx.sources.packages_iter().filter(|(_, source)| source.name() == name);
  has_a_name && !instance.is_catalog_instance() && instance.descriptor.is_local_dependency && packages_so_named.nth(1).is_some()
}
