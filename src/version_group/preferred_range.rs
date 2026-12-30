//! What becomes of an instance which has the version its version group
//! wants, but whose semver group prefers a semver range other than the one
//! that version is written with.

use {
  super::indent,
  crate::{
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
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
  /// Is it a local package's version? A `<` or `>` range which accepts it is
  /// then enough, and a conflicting instance is expected to have it.
  pub is_the_local_version: bool,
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

/// What an instance moved to `wanted_specifier` is written as: with the range
/// its semver group asks for, unless that specifier has it already or cannot
/// take one.
pub(super) fn moved_to(instance: &Instance, wanted_specifier: &Rc<Specifier>) -> Rc<Specifier> {
  instance
    .preferred_semver_range
    .as_ref()
    .filter(|range| wanted_specifier.get_semver_range().as_ref() != Some(range))
    .and_then(|range| wanted_specifier.with_range(range))
    .unwrap_or_else(|| Rc::clone(wanted_specifier))
}

/// `<1.0.0` and `>1.0.0` do not allow 1.0.0, so writing either range on a
/// version rules that version out.
pub(super) fn excludes_its_own_version(range: &SemverRange) -> bool {
  matches!(range, SemverRange::Lt | SemverRange::Gt)
}

/// Would writing `range` on the wanted specifier, giving `moved`, rule that
/// specifier out? `<` and `>` never allow the version they are written on. Any
/// other range may still miss all that a wanted range such as `<1.1.0` allows.
fn rules_out(range: &SemverRange, moved: &Specifier, wanted_specifier: &Specifier) -> bool {
  let misses_all_of_it = moved
    .get_node_range()
    .zip(wanted_specifier.get_node_range())
    .is_some_and(|(moved, wanted)| !moved.allows_any(&wanted));
  excludes_its_own_version(range) || (misses_all_of_it && !moved.allows_any_version())
}

/// Mark an instance which is not on the wanted version: it is to be moved
/// there, unless the range its semver group would write on the wanted version
/// rules that version out, which `fix` cannot settle.
pub(super) fn mark_to_be_moved(
  instance: &Instance,
  fixable: FixableInstance,
  blocked: UnfixableInstance,
  wanted_specifier: &Rc<Specifier>,
  wanted: &Wanted,
) {
  let moved = moved_to(instance, wanted_specifier);
  let takes_a_new_range = moved.get_raw() != wanted_specifier.get_raw();
  let would_rule_it_out = takes_a_new_range
    && instance
      .preferred_semver_range
      .as_ref()
      .is_some_and(|range| rules_out(range, &moved, wanted_specifier));
  if !would_rule_it_out {
    instance.mark_fixable_or(fixable, blocked, &moved);
  } else if !instance.matches_preferred_semver_range() {
    mark_conflict(instance, wanted.mismatch_conflicts.clone(), wanted_specifier, wanted);
  } else if wanted.is_the_local_version && instance.already_satisfies_all(std::slice::from_ref(wanted_specifier)) {
    instance.mark_valid(wanted.satisfied.clone(), &instance.descriptor.specifier);
  } else {
    mark_conflict(instance, wanted.match_conflicts.clone(), wanted_specifier, wanted);
  }
}

/// Mark an instance whose semver group and version group ask for things which
/// cannot both be had.
fn mark_conflict(instance: &Instance, conflict: SemverGroupAndVersionConflict, wanted_specifier: &Rc<Specifier>, wanted: &Wanted) {
  if wanted.is_the_local_version {
    instance.mark_conflict_with_expected(conflict, wanted_specifier);
  } else {
    instance.mark_conflict(conflict);
  }
}

/// Is this instance written to allow any version of the wanted package, as
/// its semver group prefers? Then there is nothing more to ask of it.
pub(super) fn follows_any_version(instance: &Instance, wanted_specifier: &Specifier) -> bool {
  let written = &instance.descriptor.specifier;
  instance.preferred_semver_range_is(&SemverRange::Any)
    && written.allows_any_version()
    && wanted_specifier.get_node_version().is_some()
    && installed_package(instance, written) == installed_package(instance, wanted_specifier)
}

/// Will this instance in a `*` semver group still install a different package
/// once it allows any version? Then adding the range is not enough.
pub(super) fn allows_any_version_of_another_package(instance: &Instance, wanted_specifier: &Specifier) -> bool {
  let written = &instance.descriptor.specifier;
  instance.preferred_semver_range_is(&SemverRange::Any)
    && installed_package(instance, written) != installed_package(instance, wanted_specifier)
}

/// The package which `specifier` installs where `instance` is: the one its
/// `npm:` alias names, or else the dependency's own.
fn installed_package<'a>(instance: &'a Instance, specifier: &'a Specifier) -> &'a str {
  specifier.get_alias_name().unwrap_or(&instance.descriptor.name)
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
    instance.mark_fixable_or(
      FixableInstance::SemverRangeMismatch,
      UnfixableInstance::SemverRangeMismatchInConfigDependency,
      &corrected,
    );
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
      mark_conflict(instance, wanted.match_conflicts.clone(), wanted_specifier, wanted);
    }
  } else {
    debug!("{}its semver range does not match its semver group", indent(level));
    if instance.specifier_with_preferred_semver_range_will_satisfy(wanted_specifier) {
      debug!("{}the preferred semver range will satisfy {name}", indent(level + 1));
      debug!("{}mark as fixable error", indent(level + 2));
      instance.mark_fixable_or(
        FixableInstance::SemverRangeMismatch,
        UnfixableInstance::SemverRangeMismatchInConfigDependency,
        &its_specifier_with_preferred_range(instance),
      );
    } else {
      debug!("{}the preferred semver range will not satisfy {name}", indent(level + 1));
      debug!("{}mark as unfixable error", indent(level + 2));
      mark_conflict(instance, wanted.mismatch_conflicts.clone(), wanted_specifier, wanted);
    }
  }
}
