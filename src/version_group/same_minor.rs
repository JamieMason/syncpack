use {
  super::{
    Dependencies, DependencyCore, L1, L2, L3, L5, L6, L7, L8, PreferVersion, local_package,
    minor_target::{MinorTarget, all_named_majors_agree, minor_target},
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
    specifier::{HUGE, Specifier},
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "same_minor_test.rs"]
mod same_minor_test;

fn is_safe_range(range: &SemverRange) -> bool {
  matches!(range, SemverRange::Exact | SemverRange::Patch)
}

/// Is it written with a range which cannot install another minor?
fn has_safe_range(specifier: &Specifier) -> bool {
  specifier.get_semver_range().as_ref().is_some_and(is_safe_range)
}

pub(super) fn visit(dependencies: &Dependencies, prefer_version: &Option<PreferVersion>, ctx: &Context) {
  for dep in dependencies.values() {
    debug!("visit same minor version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    visit_dependency(prefer_version, dep, ctx);
  }
}

fn visit_dependency(prefer_version: &Option<PreferVersion>, dep: &DependencyCore, ctx: &Context) {
  let arena = &ctx.instances;
  if dep.has_local_instance_with_invalid_specifier(arena) {
    return local_package::visit_invalid(dep, arena);
  }
  if !dep.any_has_semver(arena) {
    debug!("{L2}no instances have a semver version");
    if dep.every_specifier_is_already_identical(arena) {
      debug!("{L3}but all are identical");
      for instance in dep.visit_peers(arena, 4) {
        instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
      }
    } else {
      debug!("{L3}and they differ");
      mark_all_unfixable(dep, arena, 4, UnfixableInstance::NonSemverMismatch);
    }
    return;
  }
  // A package developed in this monorepo decides the minor.
  let local_specifier = dep.get_local_specifier(arena);
  if let Some(local_specifier) = &local_specifier {
    dep.set_expected_specifier(local_specifier);
  }
  let (versioned, unversioned): (Vec<&Instance>, Vec<&Instance>) = dep
    .visit_peers(arena, 3)
    .partition(|instance| instance.descriptor.specifier.get_node_version().is_some());
  for instance in unversioned {
    visit_unversioned(instance, dep, ctx, local_specifier.is_some());
  }
  if !all_named_majors_agree(&versioned) {
    debug!("{L2}instances have differing MAJOR versions");
    mark_each_unfixable(&versioned, UnfixableInstance::SameMinorHasMajorMismatch);
    return;
  }
  debug!("{L2}all instances which name a MAJOR share it");
  match &local_specifier {
    Some(local_specifier) => follow_the_local_package(versioned, local_specifier),
    None => agree_among_themselves(prefer_version, versioned),
  }
}

/// An instance with no version number cannot be compared, unless it is
/// written to install whatever the local package is.
fn visit_unversioned(instance: &Instance, dep: &DependencyCore, ctx: &Context, has_local_package: bool) {
  if has_local_package && local_package::is_installed_as_written(instance, dep, ctx) {
    debug!("{L5}it installs the local package");
    instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
  } else {
    debug!("{L5}it has no version number");
    instance.mark_unfixable(UnfixableInstance::SameMinorNonSemverMismatch);
  }
}

/// Every dependant should have the minor of the local package, whose own
/// version is never changed.
fn follow_the_local_package(versioned: Vec<&Instance>, local_specifier: &Rc<Specifier>) {
  for instance in versioned {
    if instance.is_local_instance {
      instance.mark_valid(ValidInstance::IsLocalAndValid, local_specifier);
    } else if instance.descriptor.specifier.names_no_minor() {
      name_minor_of(instance, local_specifier);
    } else {
      move_to_minor_of(
        instance,
        local_specifier,
        FixableInstance::DiffersToLocalMinor,
        UnfixableInstance::DiffersToLocalMinorInConfigDependency,
      );
    }
  }
}

fn agree_among_themselves(prefer_version: &Option<PreferVersion>, versioned: Vec<&Instance>) {
  let (unnamed, named): (Vec<&Instance>, Vec<&Instance>) = versioned
    .into_iter()
    .partition(|instance| instance.descriptor.specifier.names_no_minor());
  match minor_target(prefer_version, &named) {
    MinorTarget::NoneNamed => {
      debug!("{L3}no instance names a MINOR");
      mark_each_unfixable(&unnamed, UnfixableInstance::SameMinorNeedsMinorNumber);
    }
    MinorTarget::Disagreed => {
      debug!("{L3}instances have differing MAJOR.MINOR and preferVersion is not set");
      mark_each_unfixable(&named, UnfixableInstance::SameMinorMismatch);
      mark_each_unfixable(&unnamed, UnfixableInstance::SameMinorNeedsMinorNumber);
    }
    MinorTarget::Found(target) => {
      debug!("{L3}every instance should have the MAJOR.MINOR of {target:?}");
      for instance in named {
        move_to_minor_of(
          instance,
          &target,
          FixableInstance::DiffersToHighestOrLowestSemverMinor,
          UnfixableInstance::BreaksSameMinorInConfigDependency,
        );
      }
      for instance in unnamed {
        name_minor_of(instance, &target);
      }
    }
  }
}

/// Mark an instance which names a minor, when the instances of its dependency
/// are to have the major and minor version of `target`. One which does not is
/// marked as `differs`.
fn move_to_minor_of(instance: &Instance, target: &Rc<Specifier>, differs: FixableInstance, blocked: UnfixableInstance) {
  let actual_specifier = &instance.descriptor.specifier;
  if shares_minor(actual_specifier, target) {
    debug!("{L6}instance IS at the target MAJOR.MINOR");
    visit_instance_at_correct_minor(instance, actual_specifier);
  } else {
    debug!("{L6}instance is NOT at the target MAJOR.MINOR");
    let fix_specifier = specifier_at_minor_of(instance, target);
    debug!("{L7}fix target with range applied: {fix_specifier:?}");
    instance.mark_fixable_or(differs, blocked, &fix_specifier);
  }
}

/// Mark an instance which names no minor, such as `^1`.
fn name_minor_of(instance: &Instance, target: &Rc<Specifier>) {
  let fix_specifier = specifier_at_minor_of(instance, target);
  debug!("{L6}instance names no MINOR, write it as {fix_specifier:?}");
  instance.mark_fixable_or(
    FixableInstance::SameMinorMissingMinorNumber,
    UnfixableInstance::BreaksSameMinorInConfigDependency,
    &fix_specifier,
  );
}

fn shares_minor(specifier: &Specifier, target: &Specifier) -> bool {
  let minor_of = |specifier: &Specifier| specifier.get_node_version().map(|version| (version.major, version.minor));
  minor_of(specifier) == minor_of(target)
}

/// The instance's specifier moved to the minor of `target`. One which names a
/// minor keeps its own short form, and one which names none is written as far
/// as the target is.
fn at_version_of(specifier: &Specifier, target: &Specifier) -> Option<Rc<Specifier>> {
  let version = target.get_node_version()?;
  if version.patch == HUGE {
    // A git URL is only read back as a version with all three numbers
    let patch = if matches!(specifier, Specifier::Git(_)) { ".0" } else { "" };
    specifier.with_written_version(&format!("{}.{}{patch}", version.major, version.minor))
  } else if specifier.names_no_minor() {
    specifier.with_written_version(&version.to_string())
  } else {
    specifier.with_node_version(&version)
  }
}

/// The specifier of an entry `fix` adds to a catalog this group judges, as the
/// group would have it. `entry` is not one of the project's instances yet.
pub(super) fn specifier_of_new_entry(entry: &Instance) -> Rc<Specifier> {
  let actual_specifier = &entry.descriptor.specifier;
  visit_instance_at_correct_minor(entry, actual_specifier);
  let expected = entry.expected_specifier.borrow().clone();
  expected.unwrap_or_else(|| Rc::clone(actual_specifier))
}

fn visit_instance_at_correct_minor(instance: &Instance, actual_specifier: &Rc<Specifier>) {
  if instance.must_match_preferred_semver_range() {
    debug!("{L5}it belongs to a semver group");
    let preferred_range = instance.preferred_semver_range.as_ref().unwrap();
    if is_safe_range(preferred_range) {
      debug!("{L6}preferred range is safe ({preferred_range:?})");
      if instance.matches_preferred_semver_range() {
        debug!("{L7}instance already matches preferred range");
        instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
      } else if let Some(corrected) = instance.get_specifier_with_preferred_semver_range() {
        debug!("{L7}instance does not match preferred range");
        instance.mark_fixable_or(
          FixableInstance::SemverRangeMismatch,
          UnfixableInstance::SemverRangeMismatchInConfigDependency,
          &corrected,
        );
      } else {
        debug!("{L7}instance mismatches its semver group but cannot take the preferred range");
        instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
      }
    } else if has_safe_range(actual_specifier) {
      debug!("{L6}preferred range is unsafe ({preferred_range:?}) but the instance's own range is safe");
      instance.mark_valid(ValidInstance::SatisfiesSameMinorOverSemverRange, actual_specifier);
    } else if let Some(patched) = actual_specifier.with_range(&SemverRange::Patch) {
      debug!("{L6}preferred range is unsafe ({preferred_range:?})");
      if instance.matches_preferred_semver_range() {
        debug!("{L7}instance matches preferred (unsafe) range");
        instance.mark_fixable_or(
          FixableInstance::SameMinorOverridesSemverRange,
          UnfixableInstance::BreaksSameMinorInConfigDependency,
          &patched,
        );
      } else {
        debug!("{L7}instance does not match preferred (unsafe) range");
        instance.mark_fixable_or(
          FixableInstance::SameMinorOverridesSemverRangeMismatch,
          UnfixableInstance::BreaksSameMinorInConfigDependency,
          &patched,
        );
      }
    } else {
      debug!("{L6}preferred range is unsafe but the specifier cannot take a patch range");
      instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
    }
  } else {
    debug!("{L5}it does not belong to a semver group");
    let on_disk_range = actual_specifier.get_semver_range();
    match on_disk_range {
      Some(ref range) if is_safe_range(range) => {
        debug!("{L6}on-disk range is safe ({range:?})");
        instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
      }
      Some(ref range) => {
        debug!("{L6}on-disk range is unsafe ({range:?})");
        if let Some(patched) = actual_specifier.with_range(&SemverRange::Patch) {
          instance.mark_fixable_or(
            FixableInstance::SameMinorOverridesSemverRange,
            UnfixableInstance::BreaksSameMinorInConfigDependency,
            &patched,
          );
        } else {
          instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
        }
      }
      None => {
        debug!("{L6}no semver range on disk");
        instance.mark_valid(ValidInstance::SatisfiesSameMinorGroup, actual_specifier);
      }
    }
  }
}

/// The specifier of an instance moved to the minor of `target`, with a range
/// which cannot leave it.
fn specifier_at_minor_of(instance: &Instance, target: &Rc<Specifier>) -> Rc<Specifier> {
  let actual_specifier = &instance.descriptor.specifier;
  // One with no version to write on, like a `v` tag, takes the target's.
  let at_target_version = at_version_of(actual_specifier, target).unwrap_or_else(|| Rc::clone(target));
  let range_to_apply = match &instance.preferred_semver_range {
    Some(preferred_range) if is_safe_range(preferred_range) => {
      debug!("{L8}its semver group prefers a safe range ({preferred_range:?})");
      Some(preferred_range.clone())
    }
    // What is written may be the target's own specifier, `^` and all
    _ if has_safe_range(actual_specifier) && has_safe_range(&at_target_version) => {
      debug!("{L8}its own range is safe — preserving");
      None
    }
    _ => {
      debug!("{L8}its own range is unsafe or absent — forcing ~");
      Some(SemverRange::Patch)
    }
  };
  range_to_apply
    .and_then(|range| at_target_version.with_range(&range))
    .unwrap_or(at_target_version)
}

/// Mark every instance of a dependency as one which cannot be fixed, for a
/// `reason` which applies to the dependency as a whole.
fn mark_all_unfixable(dep: &DependencyCore, arena: &[Instance], level: usize, reason: UnfixableInstance) {
  for instance in dep.visit_peers(arena, level) {
    instance.mark_unfixable(reason.clone());
  }
}

fn mark_each_unfixable(instances: &[&Instance], reason: UnfixableInstance) {
  for instance in instances {
    instance.mark_unfixable(reason.clone());
  }
}
