use {
  super::{
    Dependencies, DependencyCore, L1, L2, L3, L4, L5, L6, L7, L8, L9, PreferVersion,
    dependency_core::all_identical,
    indent,
    preferred_range::{mark_differs_by_preferred_range, mark_unless_its_range_mismatches},
    read_only::{self, ReadOnlyEntries, THE_READ_ONLY_ENTRY},
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
    specifier::Specifier,
  },
  log::debug,
  node_semver::{Identifier, Range, Version},
  std::rc::Rc,
};

#[cfg(test)]
#[path = "same_minor_test.rs"]
mod same_minor_test;

fn is_safe_range(range: &SemverRange) -> bool {
  matches!(range, SemverRange::Exact | SemverRange::Patch)
}

/// Is every version `specifier` allows on one MAJOR.MINOR?
pub(crate) fn allows_only_one_minor(specifier: &Specifier) -> bool {
  node_range_of(specifier)
    .and_then(|range| minor_of_every_set(&range))
    .is_some_and(|minors| minors.windows(2).all(|pair| pair[0] == pair[1]))
}

/// Does `specifier` name versions a sameMinor group can be held to? `*`,
/// tags, urls and the like name none.
fn names_a_version(specifier: &Specifier) -> bool {
  node_range_of(specifier).is_some()
}

/// The versions `specifier` allows, when it names any
fn node_range_of(specifier: &Specifier) -> Option<Rc<Range>> {
  match specifier {
    Specifier::Alias(alias) => node_range_of(&alias.inner_specifier),
    Specifier::Latest(_) | Specifier::WorkspaceProtocol(_) => None,
    // Its own range is padded to `^19.999999.999999`, which reads as a single minor
    Specifier::RangeMajor(range_major) => Specifier::new_node_range(&range_major.raw),
    // node-semver reads x-ranges such as `19.1.x` which syncpack does not
    Specifier::Unsupported(raw) => Specifier::new_node_range(raw),
    _ => specifier.get_node_range(),
  }
}

/// The MAJOR.MINOR of each `||` alternative of `range`, `None` when one
/// reaches beyond a single minor
fn minor_of_every_set(range: &Range) -> Option<Vec<(u64, u64)>> {
  range
    .to_string()
    .split("||")
    .map(|set| Range::parse(set).ok().and_then(|set| minor_of_set(&set)))
    .collect()
}

/// The MAJOR.MINOR of a range with no `||`, `None` when it allows a version
/// of the next minor or later
fn minor_of_set(set: &Range) -> Option<(u64, u64)> {
  let floor = set.min_version()?;
  let next_minor = Version::from((floor.major, floor.minor + 1, 0));
  let first_prerelease_of_next_minor = Version {
    pre_release: vec![Identifier::Numeric(0)],
    ..next_minor.clone()
  };
  let reaches_next_minor = set.satisfies(&next_minor) || set.satisfies(&first_prerelease_of_next_minor);
  (!reaches_next_minor).then_some((floor.major, floor.minor))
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
    .filter(|instance| !instance.is_read_only && instance.descriptor.specifier.get_node_version().is_some())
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
  if prefer_highest { specifiers.max() } else { specifiers.min() }
}

pub(super) fn visit(dependencies: &Dependencies, prefer_version: &Option<PreferVersion>, ctx: &Context) {
  for dep in dependencies.values() {
    debug!("visit same minor version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    visit_dependency(prefer_version, dep, ctx);
    if let Some(local_specifier) = dep.get_local_specifier(&ctx.instances) {
      read_only::mark_entries_which_differ_to_local_among(dep, &ctx.instances, &local_specifier, names_a_version);
    }
  }
}

/// Whether the read-only entries of `dep` which name a version share one
/// MAJOR.MINOR
fn entries_of(dep: &DependencyCore, arena: &[Instance]) -> Option<ReadOnlyEntries> {
  let is_of_the_dependency = |specifier: &Specifier| !aliases_another_package(specifier, dep, arena);
  read_only::entries_among(dep, arena, names_a_version, |a, b| {
    is_of_the_dependency(a) && is_of_the_dependency(b) && share_a_minor(a, b)
  })
}

/// Is `specifier` an `npm:` alias of a package other than `dep`?
fn aliases_another_package(specifier: &Specifier, dep: &DependencyCore, arena: &[Instance]) -> bool {
  match specifier {
    Specifier::Alias(alias) => !dep.peers(arena).any(|instance| *instance.descriptor.name == alias.name),
    _ => false,
  }
}

fn share_a_minor(a: &Specifier, b: &Specifier) -> bool {
  match (floor_of(a), floor_of(b)) {
    (Some(a), Some(b)) => a.major == b.major && a.minor == b.minor,
    _ => false,
  }
}

/// The read-only entry which allows other minors, which a sameMinor group
/// cannot be held to
fn blocking_entry_of(entries: Option<&ReadOnlyEntries>) -> Option<Rc<Specifier>> {
  match entries {
    Some(ReadOnlyEntries::Agree(entries)) => entries.iter().find(|entry| !allows_only_one_minor(entry)).cloned(),
    _ => None,
  }
}

/// What to fix an instance on another minor to: the highest or lowest floor
/// of the entries as the group prefers, or the lowest, as a plain version or
/// under the name of a lone alias entry
fn entry_to_fix_to(entries: &[Rc<Specifier>], prefer_version: &Option<PreferVersion>) -> Rc<Specifier> {
  floor_to_fix_to(entries, prefer_version)
    .map(|floor| written_as(lone_alias_name(entries), &floor))
    .unwrap_or_else(|| Rc::clone(&entries[0]))
}

/// The package name of the only entry, when it is an `npm:` alias
fn lone_alias_name(entries: &[Rc<Specifier>]) -> Option<&str> {
  match entries {
    [entry] => match &**entry {
      Specifier::Alias(alias) => Some(&alias.name),
      _ => None,
    },
    _ => None,
  }
}

/// `version` as a plain version, or as an `npm:` alias of `alias_name`
fn written_as(alias_name: Option<&str>, version: &Version) -> Rc<Specifier> {
  match alias_name {
    Some(name) => Specifier::new(&format!("npm:{name}@{version}")),
    None => Specifier::new(&version.to_string()),
  }
}

/// The highest or lowest floor of `entries` as the group prefers, or else
/// the lowest, a prerelease chosen only when every floor is one
fn floor_to_fix_to(entries: &[Rc<Specifier>], prefer_version: &Option<PreferVersion>) -> Option<Version> {
  let all_floors: Vec<Version> = entries.iter().filter_map(|entry| floor_of(entry)).collect();
  let has_a_stable_floor = all_floors.iter().any(|floor| floor.pre_release.is_empty());
  let floors = all_floors
    .into_iter()
    .filter(|floor| !has_a_stable_floor || floor.pre_release.is_empty());
  match prefer_version {
    Some(PreferVersion::HighestSemver) => floors.max(),
    _ => floors.min(),
  }
}

fn visit_dependency(prefer_version: &Option<PreferVersion>, dep: &DependencyCore, ctx: &Context) {
  let arena = &ctx.instances;
  let has_local = dep.get_local_specifier(arena).is_some();
  if !has_local && let Some(reason) = read_only::undecided_by_catalogs_among(dep, ctx, names_a_version) {
    debug!("{L2}its catalog users leave it no version to match");
    return read_only::direct_peers(dep, ctx, 3).for_each(|instance| read_only::mark_undecided(instance, reason, 3));
  }
  let entries = entries_of(dep, arena);
  if let Some(entry) = blocking_entry_of(entries.as_ref()) {
    return mark_all_blocked(dep, ctx, &entry);
  }
  if !has_local && let Some(entries) = entries {
    return visit_read_only(dep, ctx, &entries, prefer_version);
  }
  let specifiers = read_only::specifiers_in_use_among(dep, ctx, names_a_version);
  if !specifiers.iter().any(|specifier| specifier.get_node_version().is_some()) {
    debug!("{L2}no instances have a semver version");
    if all_identical(&specifiers) {
      debug!("{L3}but all are identical");
      for instance in peers_in_group(dep, ctx, 4) {
        instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
      }
    } else {
      debug!("{L3}and they differ");
      mark_all_unfixable(dep, ctx, 4, UnfixableInstance::NonSemverMismatch);
    }
    return;
  }
  if !all_versions_agree(&specifiers, |a, b| a.major == b.major) {
    debug!("{L2}instances have differing MAJOR versions");
    mark_all_unfixable(dep, ctx, 3, UnfixableInstance::SameMinorHasMajorMismatch);
    return;
  }
  debug!("{L2}all instances share the same MAJOR");
  if all_versions_agree(&specifiers, |a, b| a.major == b.major && a.minor == b.minor) {
    debug!("{L3}all instances share the same MAJOR.MINOR");
    for instance in peers_in_group(dep, ctx, 4) {
      visit_instance_at_correct_minor(instance, &instance.descriptor.specifier);
    }
    return;
  }
  debug!("{L3}instances have differing MAJOR.MINOR");
  if prefer_version.is_none() {
    debug!("{L4}preferVersion is not set");
    mark_all_unfixable(dep, ctx, 5, UnfixableInstance::SameMinorMismatch);
    return;
  }
  let Some(fix_target) = get_highest_or_lowest_minor_specifier(prefer_version, dep, arena) else {
    debug!("{L4}could not determine a fix target");
    mark_all_unfixable(dep, ctx, 5, UnfixableInstance::SameMinorMismatch);
    return;
  };
  debug!("{L4}fix target is {fix_target:?}");
  for instance in peers_in_group(dep, ctx, 5) {
    move_to_minor_of(instance, &fix_target);
  }
}

/// Catalog users and catalog definitions are left as they are. When the
/// read-only entries agree on a minor, an instance at that major and minor
/// is left to the same minor policy, and any other is fixed to it.
fn visit_read_only(dep: &DependencyCore, ctx: &Context, entries: &ReadOnlyEntries, prefer_version: &Option<PreferVersion>) {
  debug!("{L2}it has read-only entries");
  let direct: Vec<&Instance> = read_only::direct_peers(dep, ctx, 3).collect();
  match entries {
    ReadOnlyEntries::Mismatch => direct.into_iter().for_each(|instance| read_only::mark_mismatch(instance, 3)),
    ReadOnlyEntries::Agree(entries) => {
      let target = entry_to_fix_to(entries, prefer_version);
      if crosses_a_major(&direct, &target) {
        debug!("{L3}instances have differing MAJOR versions");
        for instance in direct {
          instance.mark_unfixable(UnfixableInstance::SameMinorHasMajorMismatch);
        }
      } else {
        direct
          .into_iter()
          .for_each(|instance| match_to_entry(instance, dep, ctx, entries, &target));
      }
    }
  }
}

/// Mark every instance of `dep` as held back by the read-only `entry`, which
/// allows other minors and which syncpack cannot change
fn mark_all_blocked(dep: &DependencyCore, ctx: &Context, entry: &Rc<Specifier>) {
  debug!("{L2}its read-only entry allows more than one MAJOR.MINOR");
  for instance in dep.visit_peers(&ctx.instances, 3) {
    if instance.is_read_only && instance.descriptor.specifier.get_raw() != entry.get_raw() {
      read_only::mark_entry_valid(instance, 4);
    } else if !instance.is_read_only && instance.is_catalog_instance() {
      mark_unless_its_range_mismatches(instance, ValidInstance::IsCatalogDefinition, 4);
    } else if read_only::marked_as_user_of_entry_left_out(instance, dep, ctx, names_a_version) {
      debug!("{L4}it uses a read-only entry left out of the group");
    } else {
      debug!("{L4}mark as SameMinorBlockedByReadOnly");
      instance.mark_unfixable(UnfixableInstance::SameMinorBlockedByReadOnly);
    }
  }
}

/// Do the `direct` instances and a semver `target` not share one MAJOR?
fn crosses_a_major(direct: &[&Instance], target: &Rc<Specifier>) -> bool {
  floor_of(target).is_some_and(|floor| {
    !direct
      .iter()
      .all(|instance| major_of(&instance.descriptor.specifier) == Some(floor.major))
  })
}

/// Does every specifier have a semver version which `agrees` with that of
/// the first? Not so when there are none.
fn all_versions_agree(specifiers: &[Rc<Specifier>], agrees: impl Fn(&Version, &Version) -> bool) -> bool {
  let mut versions = specifiers.iter().map(|specifier| specifier.get_node_version());
  match versions.next() {
    Some(Some(first)) => versions.all(|version| version.is_some_and(|version| agrees(&first, &version))),
    _ => false,
  }
}

fn match_to_entry(instance: &Instance, dep: &DependencyCore, ctx: &Context, entries: &[Rc<Specifier>], target: &Rc<Specifier>) {
  if let Some(entry) = entries.iter().find(|entry| is_identical_to(instance, entry)) {
    debug!("{L4}it is identical to the read-only entry");
    instance.mark_valid(ValidInstance::IsIdenticalToReadOnly, entry);
  } else if shares_minor_with(instance, target) {
    debug!("{L4}it has the major and minor of the read-only entry");
    visit_instance_at_correct_minor(instance, &instance.descriptor.specifier);
  } else {
    read_only::mark_differs_among(instance, dep, ctx, target, mark_copy_of_entry_minor, names_a_version, 4);
  }
}

fn is_identical_to(instance: &Instance, entry: &Rc<Specifier>) -> bool {
  // A git entry is copied exactly, so no semver group can range it
  let is_copy_of_git_entry = matches!(&**entry, Specifier::Git(_)) && instance.already_equals(entry);
  is_copy_of_git_entry || read_only::is_identical_to_entry(instance, entry)
}

/// Mark an instance to be fixed to the version `target` in the form of the
/// instance and a range which keeps it to that minor, or, when `target`
/// has no version, as it is written when its semver group allows it
fn mark_copy_of_entry_minor(instance: &Instance, target: &Rc<Specifier>, level: usize) {
  let expected = match &**target {
    // Dropping the `npm:` name would install a different package
    Specifier::Alias(_) => target.with_range(&safe_range_for(instance, &instance.descriptor.specifier)),
    _ => target.get_node_version().and_then(|version| in_the_form_of(instance, &version)),
  };
  match expected {
    Some(expected) => {
      debug!("{}it differs to the read-only entry; mark as DiffersToReadOnlyMinor", indent(level));
      instance.mark_fixable(FixableInstance::DiffersToReadOnlyMinor, &expected);
    }
    None => mark_differs_by_preferred_range(
      instance,
      target,
      FixableInstance::DiffersToReadOnlyMinor,
      &THE_READ_ONLY_ENTRY,
      level,
    ),
  }
}

/// `version` written in the form of `instance` and the range it should have
/// in a sameMinor group, or as a plain version when that form cannot hold it
fn in_the_form_of(instance: &Instance, version: &Version) -> Option<Rc<Specifier>> {
  let actual_specifier = &instance.descriptor.specifier;
  let in_its_form = actual_specifier
    .with_node_version(version)
    .filter(|specifier| specifier.get_node_version().as_deref() == Some(version));
  with_safe_range(instance, actual_specifier, in_its_form)
    .or_else(|| Specifier::new(&version.to_string()).with_range(&safe_range_for(instance, actual_specifier)))
}

/// The MAJOR of `specifier`, read from the lowest version it allows when
/// it has no version of its own
fn major_of(specifier: &Specifier) -> Option<u64> {
  specifier
    .get_node_version()
    .map(|version| version.major)
    .or_else(|| floor_of(specifier).map(|floor| floor.major))
}

/// The lowest version `specifier` allows, when it names any
fn floor_of(specifier: &Specifier) -> Option<Version> {
  node_range_of(specifier).and_then(|range| range.min_version())
}

fn shares_minor_with(instance: &Instance, target: &Rc<Specifier>) -> bool {
  match (instance.descriptor.specifier.get_node_version(), floor_of(target)) {
    (Some(version), Some(target_version)) => version.major == target_version.major && version.minor == target_version.minor,
    _ => false,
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
  let fix_target_version = fix_target.get_node_version().unwrap();
  with_safe_range(instance, actual_specifier, actual_specifier.with_node_version(&fix_target_version))
    .unwrap_or_else(|| Rc::clone(fix_target))
}

/// `specifier` in the range an instance written as `actual_specifier` should
/// have in a sameMinor group
fn with_safe_range(instance: &Instance, actual_specifier: &Rc<Specifier>, specifier: Option<Rc<Specifier>>) -> Option<Rc<Specifier>> {
  match range_to_apply(instance, actual_specifier) {
    Some(range) => specifier.and_then(|specifier| specifier.with_range(&range)),
    None => specifier,
  }
}

/// The range an instance written as `actual_specifier` should have in a
/// sameMinor group
fn safe_range_for(instance: &Instance, actual_specifier: &Rc<Specifier>) -> SemverRange {
  range_to_apply(instance, actual_specifier)
    .or_else(|| actual_specifier.get_semver_range())
    .unwrap_or(SemverRange::Patch)
}

/// The range to write onto an instance written as `actual_specifier`,
/// `None` when the safe range it has on disk is to be kept
fn range_to_apply(instance: &Instance, actual_specifier: &Rc<Specifier>) -> Option<SemverRange> {
  if let Some(preferred_range) = &instance.preferred_semver_range {
    debug!("{L8}instance has semver group preferring {preferred_range:?}");
    if is_safe_range(preferred_range) {
      debug!("{L9}preferred range is safe — applying to fix target");
      Some(preferred_range.clone())
    } else {
      debug!("{L9}preferred range is unsafe — forcing ~ on fix target");
      Some(SemverRange::Patch)
    }
  } else {
    match actual_specifier.get_semver_range() {
      Some(ref range) if is_safe_range(range) => {
        debug!("{L8}no semver group, on-disk range is safe ({range:?}) — preserving");
        None
      }
      _ => {
        debug!("{L8}no semver group, on-disk range is unsafe or absent — forcing ~");
        Some(SemverRange::Patch)
      }
    }
  }
}

/// Each instance of `dep` which syncpack can change, the rest marked on the
/// way past, a read-only entry left out of the group never compared to a
/// local package
fn peers_in_group<'a>(dep: &'a DependencyCore, ctx: &'a Context, level: usize) -> impl Iterator<Item = &'a Instance> {
  read_only::editable_peers_among(dep, ctx, level, names_a_version)
}

/// Mark every instance of a dependency as one which cannot be fixed, for a
/// `reason` which applies to the dependency as a whole.
fn mark_all_unfixable(dep: &DependencyCore, ctx: &Context, level: usize, reason: UnfixableInstance) {
  for instance in peers_in_group(dep, ctx, level) {
    instance.mark_unfixable(reason.clone());
  }
}
