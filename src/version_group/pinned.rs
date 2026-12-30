use {
  super::{Dependencies, L1, L2, L3, L4, L5, L6, L7, L8, catalog::mark_catalog_definition},
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, SuspectInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "pinned_test.rs"]
mod pinned_test;

pub(super) fn visit(dependencies: &Dependencies, pinned_specifier: &Rc<Specifier>, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit pinned version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    dep.set_expected_specifier(pinned_specifier);
    for &idx in &dep.instances {
      visit_instance(&arena[idx.0], pinned_specifier);
    }
  }
}

fn visit_instance(instance: &Instance, pinned_specifier: &Rc<Specifier>) {
  debug!("{L2}visit instance '{}' ({:?})", instance.id, instance.descriptor.specifier);
  if instance.is_local_instance {
    return refuse_to_pin_local(instance, pinned_specifier);
  }
  if instance.already_equals(pinned_specifier) {
    return accept_the_pinned_specifier(instance, pinned_specifier);
  }
  if instance.is_a_definition_which_cannot_take(pinned_specifier) {
    return mark_catalog_definition(instance);
  }
  debug!("{L3}it depends on the local instance");
  debug!("{L4}its version number (without a range):");
  if !instance.descriptor.specifier.has_same_version_number_as(pinned_specifier) {
    debug!("{L5}differs to the pinned version");
    debug!("{L6}mark as error");
    instance.mark_fixable_or(
      FixableInstance::DiffersToPin,
      UnfixableInstance::DiffersToPinInConfigDependency,
      pinned_specifier,
    );
    return;
  }
  debug!("{L5}is the same as the pinned version");
  if instance.must_match_preferred_semver_range_which_differs_to(pinned_specifier) {
    return pin_over_semver_group(instance, pinned_specifier);
  }
  debug!("{L6}it is not in a semver group which prefers a different semver range to the pinned version");
  debug!("{L7}it differs to the pinned version");
  debug!("{L8}mark as error");
  instance.mark_fixable_or(
    FixableInstance::DiffersToPin,
    UnfixableInstance::DiffersToPinInConfigDependency,
    pinned_specifier,
  );
}

/// The pin wins over a semver group which asks for it to be written with
/// another range, so there is nothing to change.
fn accept_the_pinned_specifier(instance: &Instance, pinned_specifier: &Rc<Specifier>) {
  debug!("{L3}it is identical to the pinned version");
  let state = if instance.goes_against_its_semver_group() {
    ValidInstance::IsIdenticalToPinOverSemverRange
  } else {
    ValidInstance::IsIdenticalToPin
  };
  debug!("{L4}mark as {state:?}");
  instance.mark_valid(state, pinned_specifier);
}

/// Syncpack refuses to change a package's own /version property.
fn refuse_to_pin_local(instance: &Instance, pinned_specifier: &Rc<Specifier>) {
  debug!("{L3}it is the local instance of a package developed locally in this monorepo");
  debug!("{L4}refuse to change it");
  debug!("{L5}mark as error, user should change their config");
  instance.mark_suspect_with_expected(SuspectInstance::RefuseToPinLocal, pinned_specifier);
}

/// The pin wins over a semver group which prefers a different range.
fn pin_over_semver_group(instance: &Instance, pinned_specifier: &Rc<Specifier>) {
  let preferred_semver_range = &instance.preferred_semver_range.clone().unwrap();
  debug!("{L6}it is in a semver group which prefers a different semver range to the pinned version ({preferred_semver_range:?})");
  if instance.matches_preferred_semver_range() {
    debug!("{L7}its semver range matches its semver group");
    debug!("{L8}1. pin it and ignore the semver group");
    debug!("{L8}2. mark as suspect (the config is asking for a different range AND they want to pin it)");
    instance.mark_fixable_or(
      FixableInstance::PinOverridesSemverRange,
      UnfixableInstance::DiffersToPinInConfigDependency,
      pinned_specifier,
    );
  } else {
    debug!("{L7}its semver range does not match its semver group or the pinned version's");
    debug!("{L8}1. pin it and ignore the semver group");
    debug!("{L8}2. mark as suspect (the config is asking for a different range AND they want to pin it)");
    instance.mark_fixable_or(
      FixableInstance::PinOverridesSemverRangeMismatch,
      UnfixableInstance::DiffersToPinInConfigDependency,
      pinned_specifier,
    );
  }
}
