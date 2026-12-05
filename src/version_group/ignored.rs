use {
  super::{Dependencies, L1, L2},
  crate::{context::Context, instance::ValidInstance},
  log::debug,
};

#[cfg(test)]
#[path = "ignored_test.rs"]
mod ignored_test;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit ignored version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    for &idx in &dep.instances {
      let instance = &arena[idx.0];
      let actual_specifier = &instance.descriptor.specifier;
      debug!("{L2}visit instance '{}' ({actual_specifier:?})", instance.id);
      instance.mark_valid(ValidInstance::IsIgnored, &instance.descriptor.specifier);
    }
  }
}
