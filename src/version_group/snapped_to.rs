use {
  super::{
    Dependencies, DependencyCore, L1, L2, L4, L5, L6, L7,
    preferred_range::{Wanted, its_own_specifier, mark_by_preferred_range},
  },
  crate::{
    context::Context,
    instance::{Exemption, FixableInstance, Instance, SemverGroupAndVersionConflict, SuspectInstance, ValidInstance},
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

fn get_snapped_to_specifier(snap_to: &[SourceIdx], dep: &DependencyCore, all_instances: &[Instance]) -> Option<Rc<Specifier>> {
  all_instances
    .iter()
    .find(|instance| is_in_snapped_to_package(instance, snap_to, dep) && instance.descriptor.exemption.is_none())
    .map(|instance| Rc::clone(&instance.descriptor.specifier))
}

fn is_in_snapped_to_package(instance: &Instance, snap_to: &[SourceIdx], dep: &DependencyCore) -> bool {
  *instance.descriptor.internal_name == *dep.internal_name && snap_to.contains(&instance.source_idx())
}

fn get_missing_target_status(snap_to: &[SourceIdx], dep: &DependencyCore, all_instances: &[Instance]) -> SuspectInstance {
  let target_uses_config_dependency_catalog = all_instances.iter().any(|instance| {
    is_in_snapped_to_package(instance, snap_to, dep) && instance.descriptor.exemption == Some(Exemption::ConfigDependencyCatalog)
  });
  if target_uses_config_dependency_catalog {
    SuspectInstance::SnapTargetUsesConfigDependencyCatalog
  } else {
    SuspectInstance::DependsOnMissingSnapTarget
  }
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
        let status = get_missing_target_status(snap_to, dep, arena);
        for instance in dep.visit_peers(arena, 3) {
          instance.mark_suspect(status.clone());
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
