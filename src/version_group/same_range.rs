use {
  super::{Dependencies, L1, L3, L4, L5},
  crate::{
    context::Context,
    instance::{FixableInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "same_range_test.rs"]
mod same_range_test;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit same range version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let peer_specifiers: Vec<Rc<Specifier>> = dep.peers(arena).map(|instance| Rc::clone(&instance.descriptor.specifier)).collect();
    for instance in dep.visit_peers(arena, 2) {
      let actual_specifier = &instance.descriptor.specifier;
      if instance.already_satisfies_all(&peer_specifiers) {
        debug!("{L3}its specifier satisfies all other instances in the group");
        if instance.must_match_preferred_semver_range() {
          debug!("{L4}it belongs to a semver group");
          if instance.matches_preferred_semver_range() {
            debug!("{L5}its specifier matches its semver group");
            instance.mark_valid(ValidInstance::SatisfiesSameRangeGroup, actual_specifier);
          } else if let Some(corrected) = instance.get_specifier_with_preferred_semver_range() {
            debug!("{L5}its specifier mismatches its semver group");
            instance.mark_fixable(FixableInstance::SemverRangeMismatch, &corrected);
          } else {
            debug!("{L5}its specifier mismatches its semver group but cannot take the preferred range");
            instance.mark_valid(ValidInstance::SatisfiesSameRangeGroup, actual_specifier);
          }
        } else {
          debug!("{L4}it does not belong to a semver group");
          instance.mark_valid(ValidInstance::SatisfiesSameRangeGroup, actual_specifier);
        }
      } else {
        debug!("{L3}its specifier does not satisfy all other instances in the group");
        instance.mark_unfixable(UnfixableInstance::SameRangeMismatch);
      }
    }
  }
}
