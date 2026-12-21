//! What becomes of an instance which has the version its version group
//! wants, but whose semver group prefers a semver range other than the one
//! that version is written with.

use {
  super::indent,
  crate::{
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, ValidInstance},
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

/// The version a kind of version group wants, and the states it gives an
/// instance according to whether that instance's semver group can be
/// followed as well.
pub(super) struct Wanted {
  /// How the debug log refers to the version which is wanted.
  pub name: &'static str,
  /// The instance follows its semver group, and still satisfies the version.
  pub satisfied: ValidInstance,
  /// The specifier an instance in the `satisfied` state should have.
  pub expected_when_satisfied: fn(&Instance) -> Rc<Specifier>,
  /// The instance follows its semver group, which rules the version out.
  pub match_conflicts: SemverGroupAndVersionConflict,
  /// The instance does not follow its semver group, and doing so would rule
  /// the version out.
  pub mismatch_conflicts: SemverGroupAndVersionConflict,
}

/// The specifier the instance already has.
pub(super) fn its_own_specifier(instance: &Instance) -> Rc<Specifier> {
  Rc::clone(&instance.descriptor.specifier)
}

/// The specifier the instance has, written with the semver range its semver
/// group prefers.
pub(super) fn its_specifier_with_preferred_range(instance: &Instance) -> Rc<Specifier> {
  instance.get_specifier_with_preferred_semver_range().unwrap()
}

/// Mark an instance whose version no version group decides as `state`,
/// unless its semver group prefers a different semver range. Debug lines
/// start `level` steps in.
pub(super) fn mark_unless_its_range_mismatches(instance: &Instance, state: ValidInstance, level: usize) {
  if instance.must_match_preferred_semver_range()
    && !instance.matches_preferred_semver_range()
    && let Some(corrected) = instance.get_specifier_with_preferred_semver_range()
  {
    debug!(
      "{}semver group prefers a different range; mark as SemverRangeMismatch ({corrected:?})",
      indent(level)
    );
    instance.mark_fixable(FixableInstance::SemverRangeMismatch, &corrected);
  } else {
    debug!("{}mark as {state:?}", indent(level));
    instance.mark_valid(state, &instance.descriptor.specifier);
  }
}

/// Mark an instance which has the wanted version, and is in a semver group
/// which prefers a different semver range to the one `wanted_specifier` has.
/// Following the semver group is right if the result still satisfies the
/// wanted version, and otherwise the two groups ask for things which cannot
/// both be had. Debug lines start `level` steps in.
pub(super) fn mark_by_preferred_range(instance: &Instance, wanted_specifier: &Rc<Specifier>, wanted: &Wanted, level: usize) {
  let name = wanted.name;
  if instance.matches_preferred_semver_range() {
    debug!("{}its semver range matches its semver group", indent(level));
    if instance.specifier_with_preferred_semver_range_will_satisfy(wanted_specifier) {
      debug!("{}the semver range satisfies {name}", indent(level + 1));
      debug!("{}mark as suspect (the config is asking for an inexact match)", indent(level + 2));
      instance.mark_valid(wanted.satisfied.clone(), &(wanted.expected_when_satisfied)(instance));
    } else {
      debug!("{}the preferred semver range will not satisfy {name}", indent(level + 1));
      debug!("{}mark as unfixable error", indent(level + 2));
      instance.mark_conflict(wanted.match_conflicts.clone());
    }
  } else {
    debug!("{}its semver range does not match its semver group", indent(level));
    if instance.specifier_with_preferred_semver_range_will_satisfy(wanted_specifier) {
      debug!("{}the preferred semver range will satisfy {name}", indent(level + 1));
      debug!("{}mark as fixable error", indent(level + 2));
      instance.mark_fixable(FixableInstance::SemverRangeMismatch, &its_specifier_with_preferred_range(instance));
    } else {
      debug!("{}the preferred semver range will not satisfy {name}", indent(level + 1));
      debug!("{}mark as unfixable error", indent(level + 2));
      instance.mark_conflict(wanted.mismatch_conflicts.clone());
    }
  }
}

/// Mark an instance whose version differs to `wanted_specifier`: `differs`
/// with `wanted_specifier` written in the range its semver group prefers,
/// valid when it already is, or a conflict when that range rules the
/// wanted version out. With no semver group, or one whose range cannot be
/// written onto `wanted_specifier`, it is copied as written. Debug lines
/// start `level` steps in.
pub(super) fn mark_differs_by_preferred_range(
  instance: &Instance,
  wanted_specifier: &Rc<Specifier>,
  differs: FixableInstance,
  wanted: &Wanted,
  level: usize,
) {
  let name = wanted.name;
  let Some(range) = &instance.preferred_semver_range else {
    debug!("{}it differs to {name}; mark as {differs:?}", indent(level));
    instance.mark_fixable(differs, wanted_specifier);
    return;
  };
  let Some(ranged) = wanted_specifier.with_range(range) else {
    debug!("{}its semver group cannot range {name}; mark as {differs:?}", indent(level));
    instance.mark_fixable(differs, wanted_specifier);
    return;
  };
  if !allows_version_of(&ranged, wanted_specifier) {
    mark_its_range_conflicts(instance, wanted, level);
  } else if instance.already_equals(&ranged) {
    debug!("{}it is {name} in the range its semver group prefers", indent(level));
    instance.mark_valid(wanted.satisfied.clone(), &ranged);
  } else {
    debug!("{}it differs to {name}; mark as {differs:?} ({ranged:?})", indent(level));
    instance.mark_fixable(differs, &ranged);
  }
}

/// Mark an instance which has the wanted version as `mark_by_preferred_range`
/// does, unless the range its semver group prefers does not satisfy
/// `wanted_specifier`, which conflicts with it. Debug lines start `level`
/// steps in.
pub(super) fn mark_by_preferred_range_satisfying(instance: &Instance, wanted_specifier: &Rc<Specifier>, wanted: &Wanted, level: usize) {
  let ruled_out = instance
    .get_specifier_with_preferred_semver_range()
    .is_some_and(|ranged| !allows_version_of(&ranged, wanted_specifier));
  if ruled_out {
    mark_its_range_conflicts(instance, wanted, level);
  } else {
    mark_by_preferred_range(instance, wanted_specifier, wanted, level);
  }
}

fn mark_its_range_conflicts(instance: &Instance, wanted: &Wanted, level: usize) {
  debug!("{}the range of its semver group rules out {}", indent(level), wanted.name);
  let conflict = if instance.matches_preferred_semver_range() {
    &wanted.match_conflicts
  } else {
    &wanted.mismatch_conflicts
  };
  instance.mark_conflict(conflict.clone());
}

fn allows_version_of(ranged: &Specifier, wanted_specifier: &Specifier) -> bool {
  ranged
    .get_node_range()
    .zip(wanted_specifier.get_node_version())
    .is_some_and(|(range, version)| range.satisfies(&version))
}
