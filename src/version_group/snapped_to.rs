use {
  super::{
    Dependencies, DependencyCore, L1, L2, L5, L6, L7, Rule,
    alias_package_mismatch::package_it_installs,
    local_package,
    preferred_range::{
      Wanted, allows_any_version_of_another_package, follows_any_version, its_own_specifier, mark_by_preferred_range, mark_to_be_moved,
      mark_unless_its_range_mismatches,
    },
  },
  crate::{
    context::Context,
    instance::{
      FixableInstance, Instance, InstanceIdx, InstanceState, InvalidInstance, SemverGroupAndVersionConflict, SuspectInstance, ValidInstance,
    },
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

/// The instance to snap to: the first one of the dependency in the earliest
/// package of `snap_to` which has one. Later packages are fallbacks for
/// earlier ones.
fn get_target<'a>(snap_to: &[SourceIdx], dep: &DependencyCore, all_instances: &'a [Instance]) -> Option<&'a Instance> {
  let is_candidate = |instance: &&Instance| {
    *instance.descriptor.internal_name == *dep.internal_name
      && instance.descriptor.override_exemption.is_none()
      && !instance.is_missing_its_local_package()
      && !instance.will_be_removed()
  };
  let first_in_package = |snapped_to_idx: &SourceIdx| {
    let mut candidates = all_instances.iter().filter(is_candidate);
    candidates.find(|instance| instance.source_idx() == *snapped_to_idx)
  };
  snap_to.iter().find_map(first_in_package)
}

/// What the target is to be snapped to: its specifier, or the one `fix` or
/// `update` will give it, so that those which snap to it move along with it.
fn specifier_of_target(target: &Instance) -> Rc<Specifier> {
  target
    .expected_specifier
    .borrow()
    .as_ref()
    .filter(|_| target.is_outdated() || target.will_be_fixed())
    .map_or_else(|| Rc::clone(&target.descriptor.specifier), Rc::clone)
}

/// An instance of a `snapTo` group, and which of the instances asked about it
/// snaps to.
struct Follower<'a> {
  idx: InstanceIdx,
  instance: &'a Instance,
  target: &'a Instance,
}

/// The instances of every `snapTo` group which snap to one of `targets`, all
/// of which are instances of one dependency.
fn snapping_to<'a>(targets: &[&'a Instance], ctx: &'a Context) -> Vec<Follower<'a>> {
  let arena = &ctx.instances;
  let Some(dependency) = targets.first().map(|target| &target.descriptor.internal_name) else {
    return vec![];
  };
  let mut followers = vec![];
  for group in ctx.version_groups.iter() {
    let Rule::SnappedTo { snap_to } = group.rule() else {
      continue;
    };
    let Some(dep) = group.dependencies().get(&**dependency) else {
      continue;
    };
    let is_asked_about = |found: &&Instance| targets.iter().any(|target| std::ptr::eq(*target, *found));
    let target = get_target(snap_to, dep, arena).filter(is_asked_about);
    // A local package decides instead of the snap target.
    let Some(target) = target.filter(|_| dep.get_local_specifier(arena).is_none()) else {
      continue;
    };
    let others = dep
      .get_instances(arena)
      .filter(|(_, instance)| !std::ptr::eq(*instance, target) && instance.descriptor.override_exemption.is_none());
    followers.extend(others.map(|(idx, instance)| Follower { idx, instance, target }));
  }
  followers
}

/// Those which snap to one of `targets` and are on its version now, so would
/// differ from it if `update` moved it without them.
pub(super) fn followers_on_their_version<'a>(targets: &[&'a Instance], ctx: &'a Context) -> Vec<&'a Instance> {
  snapping_to(targets, ctx)
    .into_iter()
    .filter(|follower| {
      let version = &follower.instance.descriptor.specifier;
      package_it_installs(follower.instance) == package_it_installs(follower.target)
        && version.has_same_version_number_as(&follower.target.descriptor.specifier)
    })
    .map(|follower| follower.instance)
    .collect()
}

/// The instances which `update` writes along with `targets`, which are
/// outdated instances of one dependency.
pub fn to_update_with<'a>(targets: &[&'a Instance], ctx: &'a Context) -> Vec<(InstanceIdx, &'a Instance)> {
  snapping_to(targets, ctx)
    .into_iter()
    .filter(|follower| {
      matches!(
        *follower.instance.state.borrow(),
        InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::DiffersToSnapTarget))
      )
    })
    .map(|follower| (follower.idx, follower.instance))
    .collect()
}

pub(super) fn visit(dependencies: &Dependencies, snap_to: &[SourceIdx], ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit snapped to version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    // A package developed in this monorepo outranks the snap target.
    if dep.has_local_instance_with_invalid_specifier(arena) {
      local_package::visit_invalid(dep, arena);
    } else if let Some(local_specifier) = dep.get_local_specifier(arena) {
      local_package::visit(dep, ctx, &local_specifier);
    } else {
      visit_snap_target(dep, snap_to, arena);
    }
  }
}

fn visit_snap_target(dep: &DependencyCore, snap_to: &[SourceIdx], arena: &[Instance]) {
  match get_target(snap_to, dep, arena) {
    Some(target) => {
      let snapped_to_specifier = specifier_of_target(target);
      debug!("{L2}a target version was found ({snapped_to_specifier:?})");
      dep.set_expected_specifier(&snapped_to_specifier);
      for instance in dep.visit_peers(arena, 3) {
        // The target is judged by what it says now, not by what it will say.
        if std::ptr::eq(instance, target) {
          visit_instance(instance, &target.descriptor.specifier);
        } else {
          visit_instance(instance, &snapped_to_specifier);
        }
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

fn visit_instance(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  if instance.is_written_as_unnumbered(snapped_to_specifier) {
    debug!("{L5}it is identical to the target version, which has no version number");
    mark_unless_its_range_mismatches(instance, ValidInstance::IsIdenticalToSnapTarget, 6);
    return;
  }
  if follows_any_version(instance, snapped_to_specifier) {
    debug!("{L5}it allows any version, as its semver group prefers");
    debug!("{L6}mark as satisfying the target version");
    instance.mark_valid(ValidInstance::SatisfiesSnapTarget, &instance.descriptor.specifier);
    return;
  }
  debug!("{L5}its version number (without a range):");
  let is_to_be_moved = !instance.descriptor.specifier.has_same_version_number_as(snapped_to_specifier)
    || allows_any_version_of_another_package(instance, snapped_to_specifier);
  if is_to_be_moved {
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

/// An instance of another version is fixed to the target version, with the
/// range of its semver group when it has one.
fn move_to_target_version(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  debug!("{L6}differs to the target version");
  debug!("{L7}mark as error");
  mark_to_be_moved(
    instance,
    FixableInstance::DiffersToSnapTarget,
    snapped_to_specifier,
    &THE_TARGET_VERSION,
  );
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
