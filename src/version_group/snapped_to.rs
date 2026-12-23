use {
  super::{
    Dependencies, DependencyCore, L1, L2, L4, L5, L6, L7,
    preferred_range::{Wanted, follows_any_version, its_own_specifier, mark_by_preferred_range, mark_unless_its_range_mismatches},
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, SuspectInstance, ValidInstance},
    sources::SourceIdx,
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "snapped_to_test.rs"]
mod snapped_to_test;

const THE_TARGET_VERSION: Wanted = Wanted {
  name: "the target version",
  satisfied: ValidInstance::SatisfiesSnapTarget,
  expected_when_satisfied: its_own_specifier,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithSnapTarget,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithSnapTarget,
};

/// The specifier to snap to: that of the first instance of the dependency in
/// the earliest package of `snap_to` which has one. Later packages are
/// fallbacks for earlier ones.
fn get_snapped_to_specifier(snap_to: &[SourceIdx], dep: &DependencyCore, all_instances: &[Instance]) -> Option<Rc<Specifier>> {
  let is_candidate =
    |instance: &&Instance| *instance.descriptor.internal_name == *dep.internal_name && instance.descriptor.override_exemption.is_none();
  let first_in_package = |snapped_to_idx: &SourceIdx| {
    let mut candidates = all_instances.iter().filter(is_candidate);
    candidates.find(|instance| instance.source_idx() == *snapped_to_idx)
  };
  let target = snap_to.iter().find_map(first_in_package);
  target.map(|instance| Rc::clone(&instance.descriptor.specifier))
}

pub(super) fn visit(dependencies: &Dependencies, snap_to: &[SourceIdx], ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit snapped to version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    match get_snapped_to_specifier(snap_to, dep, arena) {
      Some(snapped_to_specifier) => {
        debug!("{L2}a target version was found ({snapped_to_specifier:?})");
        dep.set_expected_specifier(&snapped_to_specifier);
        for instance in dep.visit_peers(arena, 3) {
          visit_instance(instance, &snapped_to_specifier);
        }
      }
      None => {
        debug!("{L2}no target version was found");
        for instance in dep.visit_peers(arena, 3) {
          instance.mark_suspect(SuspectInstance::DependsOnMissingSnapTarget);
        }
      }
    }
  }
}

fn visit_instance(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  if instance.is_local_instance && !instance.already_equals(snapped_to_specifier) {
    return refuse_to_snap_local(instance, snapped_to_specifier);
  }
  debug!("{L4}it is not a local instance of a package developed locally in this monorepo");
  if follows_any_version(instance, snapped_to_specifier) {
    debug!("{L5}it allows any version, as its semver group prefers");
    debug!("{L6}mark as satisfying the target version");
    instance.mark_valid(ValidInstance::SatisfiesSnapTarget, &instance.descriptor.specifier);
    return;
  }
  if instance.is_written_as_unnumbered(snapped_to_specifier) {
    debug!("{L5}it is identical to the target version, which has no version number");
    mark_unless_its_range_mismatches(instance, ValidInstance::IsIdenticalToSnapTarget, 6);
    return;
  }
  debug!("{L5}its version number (without a range):");
  if !instance.descriptor.specifier.has_same_version_number_as(snapped_to_specifier) {
    return move_to_target_version(instance, snapped_to_specifier);
  }
  debug!("{L6}is the same as the target version");
  let range_of_snapped_to_specifier = snapped_to_specifier.get_semver_range().unwrap();
  if instance.must_match_preferred_semver_range_which_is_not(&range_of_snapped_to_specifier) {
    debug!(
      "{L7}it is in a semver group which prefers a different semver range to the target version ({:?})",
      instance.preferred_semver_range.as_ref().unwrap()
    );
    mark_by_preferred_range(instance, snapped_to_specifier, &THE_TARGET_VERSION, 8);
  } else {
    match_target_version(instance, snapped_to_specifier);
  }
}

/// Syncpack refuses to change a package's own /version property.
fn refuse_to_snap_local(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  debug!("{L4}it is the local instance of a package developed locally in this monorepo");
  debug!("{L5}refuse to change it");
  debug!("{L6}mark as error, user should change their config");
  instance.mark_suspect_with_expected(SuspectInstance::RefuseToSnapLocal, snapped_to_specifier);
}

/// An instance of another version is fixed to the target version, with the
/// range of its semver group when it has one.
fn move_to_target_version(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  debug!("{L6}differs to the target version");
  debug!("{L7}mark as error");
  let fix_target = instance
    .preferred_semver_range
    .as_ref()
    .and_then(|range| snapped_to_specifier.with_range(range))
    .unwrap_or_else(|| Rc::clone(snapped_to_specifier));
  instance.mark_fixable(FixableInstance::DiffersToSnapTarget, &fix_target);
}

/// With no semver group in the way, an instance must be identical to the target.
fn match_target_version(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  debug!("{L5}it is not in a semver group which prefers a different semver range to the target version");
  if instance.already_equals(snapped_to_specifier) {
    debug!("{L6}it is identical to the target version");
    debug!("{L7}mark as valid");
    instance.mark_valid(ValidInstance::IsIdenticalToSnapTarget, snapped_to_specifier);
  } else {
    debug!("{L6}it is different to the target version");
    debug!("{L7}mark as error");
    instance.mark_fixable(FixableInstance::DiffersToSnapTarget, snapped_to_specifier);
  }
}
