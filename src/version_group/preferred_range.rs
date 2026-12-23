//! What becomes of an instance which has the version its version group
//! wants, but whose semver group prefers a semver range other than the one
//! that version is written with.

use {
  super::indent,
  crate::{
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, ValidInstance},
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

/// Can `specifier` install the version `wanted_specifier` names? `*` is taken
/// to allow any, prereleases included, as it outranks them all.
pub(super) fn allows_version_of(specifier: &Specifier, wanted_specifier: &Specifier) -> bool {
  specifier.allows_any_version()
    || wanted_specifier
      .get_node_version()
      .zip(specifier.get_node_range())
      .is_some_and(|(version, range)| range.satisfies(&version))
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
