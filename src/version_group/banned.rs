use {
  super::{Dependencies, L1, L2, L3, L4, L5},
  crate::{
    context::Context,
    instance::{FixableInstance, SuspectInstance, UnfixableInstance},
    specifier::Specifier,
  },
  log::debug,
};

#[cfg(test)]
#[path = "banned_test.rs"]
mod banned_test;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit banned version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    for &idx in &dep.instances {
      let instance = &arena[idx.0];
      let actual_specifier = &instance.descriptor.specifier;
      debug!("{L2}visit instance '{}' ({actual_specifier:?})", instance.id);
      if instance.is_local_instance {
        debug!("{L3}it is the local instance of a package developed locally in this monorepo");
        debug!("{L4}refuse to change it");
        debug!("{L5}mark as suspect, user should change their config");
        instance.mark_suspect(SuspectInstance::RefuseToBanLocal);
      } else if instance.can_be_written() && ctx.is_in_use(instance) {
        debug!("{L3}it is a catalog definition which a catalog: specifier names");
        debug!("{L4}mark as unfixable: removing it would leave that naming nothing");
        instance.mark_unfixable(UnfixableInstance::IsBannedCatalogDefinitionInUse);
      } else {
        debug!("{L3}it should be removed");
        debug!("{L4}mark as error");
        instance.mark_fixable_or(
          FixableInstance::IsBanned,
          UnfixableInstance::IsBannedInConfigDependency,
          &Specifier::new(""),
        );
      }
    }
  }
}
