use {
  super::{
    Dependencies, DependencyCore, L1, L3, L4, L5,
    read_only::{self, ReadOnlyTarget, editable_peers},
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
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
    match dep.get_local_specifier(arena) {
      Some(local_specifier) => {
        visit_ranges(dep, ctx);
        read_only::mark_entries_which_differ_to_local(dep, arena, &local_specifier);
      }
      None => visit_without_local(dep, ctx),
    }
  }
}

fn visit_without_local(dep: &DependencyCore, ctx: &Context) {
  if let Some(reason) = read_only::undecided_by_catalogs(dep, ctx) {
    debug!("{L1}its catalog users leave it no version to match");
    return read_only::direct_peers(dep, ctx, 2).for_each(|instance| read_only::mark_undecided(instance, reason, 3));
  }
  match read_only::target_of(dep, &ctx.instances) {
    Some(ReadOnlyTarget::Specifier(target)) => visit_read_only(dep, ctx, &target),
    Some(ReadOnlyTarget::Mismatch) => read_only::direct_peers(dep, ctx, 2).for_each(|instance| read_only::mark_mismatch(instance, 3)),
    None => visit_ranges(dep, ctx),
  }
}

fn visit_ranges(dep: &DependencyCore, ctx: &Context) {
  let peer_specifiers = read_only::specifiers_in_use(dep, ctx);
  for instance in editable_peers(dep, ctx, 2) {
    if instance.already_satisfies_all(&peer_specifiers) {
      debug!("{L3}its specifier satisfies all other instances in the group");
      mark_satisfying(instance);
    } else {
      debug!("{L3}its specifier does not satisfy all other instances in the group");
      instance.mark_unfixable(UnfixableInstance::SameRangeMismatch);
    }
  }
}

/// The read-only entries agree on `target`: a range which overlaps it, and
/// still will once its semver group is followed, is left as it is, and any
/// other is fixed to it.
fn visit_read_only(dep: &DependencyCore, ctx: &Context, target: &Rc<Specifier>) {
  debug!("{L1}it has read-only entries which agree on {target:?}");
  for instance in read_only::direct_peers(dep, ctx, 2) {
    if read_only::is_identical_to_entry(instance, target) {
      debug!("{L3}it is identical to the read-only entry");
      instance.mark_valid(ValidInstance::IsIdenticalToReadOnly, target);
    } else if !instance.already_satisfies_all(std::slice::from_ref(target)) {
      debug!("{L3}its specifier does not satisfy the read-only entry");
      read_only::mark_differs(instance, dep, ctx, target, read_only::mark_copy_of_entry, 4);
    } else if its_semver_group_would_break_the_overlap(instance, target) {
      debug!("{L3}its semver group prefers a range which does not satisfy the read-only entry");
      read_only::match_to_entry(instance, dep, ctx, target, 4);
    } else {
      debug!("{L3}its specifier satisfies the read-only entry");
      mark_satisfying(instance);
    }
  }
}

fn its_semver_group_would_break_the_overlap(instance: &Instance, target: &Rc<Specifier>) -> bool {
  instance.must_match_preferred_semver_range()
    && !instance.matches_preferred_semver_range()
    && !instance.specifier_with_preferred_semver_range_will_satisfy(target)
}

/// Mark an instance whose range satisfies the others, unless its semver
/// group prefers a different range.
fn mark_satisfying(instance: &Instance) {
  let actual_specifier = &instance.descriptor.specifier;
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
}
