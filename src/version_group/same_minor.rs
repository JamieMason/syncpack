use {
  super::{Dependencies, DependencyCore, L1, L2, L3, L4, L5, L6, L7, L8, PreferVersion, plainest},
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
    specifier::Specifier,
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

fn get_highest_or_lowest_minor_specifier(
  prefer_version: &Option<PreferVersion>,
  dep: &DependencyCore,
  arena: &[Instance],
) -> Option<Rc<Specifier>> {
  let prefer_highest = match prefer_version {
    Some(PreferVersion::HighestSemver) => true,
    Some(PreferVersion::LowestSemver) => false,
    None => return None,
  };
  let specifiers = dep
    .peers(arena)
    .filter(|instance| instance.descriptor.specifier.get_node_version().is_some())
    .map(|instance| {
      instance
        .preferred_semver_range
        .as_ref()
        .and_then(|range| {
          let safe_range = if is_safe_range(range) { range.clone() } else { SemverRange::Patch };
          instance.descriptor.specifier.with_range(&safe_range)
        })
        .unwrap_or_else(|| Rc::clone(&instance.descriptor.specifier))
    });
  if prefer_highest {
    plainest::highest(specifiers)
  } else {
    plainest::lowest(specifiers)
  }
}

pub(super) fn visit(dependencies: &Dependencies, prefer_version: &Option<PreferVersion>, ctx: &Context) {
  for dep in dependencies.values() {
    debug!("visit same minor version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    visit_dependency(prefer_version, dep, &ctx.instances);
  }
}

fn visit_dependency(prefer_version: &Option<PreferVersion>, dep: &DependencyCore, arena: &[Instance]) {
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
  if !dep.all_share_major(arena) {
    debug!("{L2}instances have differing MAJOR versions");
    mark_all_unfixable(dep, arena, 3, UnfixableInstance::SameMinorHasMajorMismatch);
    return;
  }
  debug!("{L2}all instances share the same MAJOR");
  if dep.all_share_minor(arena) {
    debug!("{L3}all instances share the same MAJOR.MINOR");
    for instance in dep.visit_peers(arena, 4) {
      visit_instance_at_correct_minor(instance, &instance.descriptor.specifier);
    }
    return;
  }
  debug!("{L3}instances have differing MAJOR.MINOR");
  if prefer_version.is_none() {
    debug!("{L4}preferVersion is not set");
    mark_all_unfixable(dep, arena, 5, UnfixableInstance::SameMinorMismatch);
    return;
  }
  let Some(fix_target) = get_highest_or_lowest_minor_specifier(prefer_version, dep, arena) else {
    debug!("{L4}could not determine a fix target");
    mark_all_unfixable(dep, arena, 5, UnfixableInstance::SameMinorMismatch);
    return;
  };
  debug!("{L4}fix target is {fix_target:?}");
  for instance in dep.visit_peers(arena, 5) {
    move_to_minor_of(instance, &fix_target);
  }
}

/// Mark an instance of a dependency whose instances are to be moved to
/// the major and minor version of `fix_target`.
fn move_to_minor_of(instance: &Instance, fix_target: &Rc<Specifier>) {
  let actual_specifier = &instance.descriptor.specifier;
  let fix_target_version = fix_target.get_node_version().unwrap();
  let Some(instance_version) = actual_specifier.get_node_version() else {
    debug!("{L6}instance has no semver version");
    instance.mark_unfixable(UnfixableInstance::NonSemverMismatch);
    return;
  };
  let is_at_target_minor = instance_version.major == fix_target_version.major && instance_version.minor == fix_target_version.minor;
  if is_at_target_minor {
    debug!("{L6}instance IS at the target MAJOR.MINOR");
    visit_instance_at_correct_minor(instance, actual_specifier);
  } else {
    debug!("{L6}instance is NOT at the target MAJOR.MINOR");
    let fix_specifier = determine_fix_specifier_for_wrong_minor(instance, actual_specifier, fix_target);
    debug!("{L7}fix target with range applied: {fix_specifier:?}");
    instance.mark_fixable(FixableInstance::DiffersToHighestOrLowestSemverMinor, &fix_specifier);
  }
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
        instance.mark_fixable(FixableInstance::SemverRangeMismatch, &corrected);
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
        instance.mark_fixable(FixableInstance::SameMinorOverridesSemverRange, &patched);
      } else {
        debug!("{L7}instance does not match preferred (unsafe) range");
        instance.mark_fixable(FixableInstance::SameMinorOverridesSemverRangeMismatch, &patched);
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
          instance.mark_fixable(FixableInstance::SameMinorOverridesSemverRange, &patched);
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

fn determine_fix_specifier_for_wrong_minor(
  instance: &Instance,
  actual_specifier: &Rc<Specifier>,
  fix_target: &Rc<Specifier>,
) -> Rc<Specifier> {
  let range_to_apply = match &instance.preferred_semver_range {
    Some(preferred_range) if is_safe_range(preferred_range) => {
      debug!("{L8}its semver group prefers a safe range ({preferred_range:?})");
      Some(preferred_range.clone())
    }
    _ if has_safe_range(actual_specifier) => {
      debug!("{L8}its own range is safe — preserving");
      None
    }
    _ => {
      debug!("{L8}its own range is unsafe or absent — forcing ~");
      Some(SemverRange::Patch)
    }
  };
  let fix_target_version = fix_target.get_node_version().unwrap();
  let at_target_version = actual_specifier.with_node_version(&fix_target_version);
  match range_to_apply {
    Some(range) => at_target_version.and_then(|specifier| specifier.with_range(&range)),
    None => at_target_version,
  }
  .unwrap_or_else(|| Rc::clone(fix_target))
}

/// Mark every instance of a dependency as one which cannot be fixed, for a
/// `reason` which applies to the dependency as a whole.
fn mark_all_unfixable(dep: &DependencyCore, arena: &[Instance], level: usize, reason: UnfixableInstance) {
  for instance in dep.visit_peers(arena, level) {
    instance.mark_unfixable(reason.clone());
  }
}
