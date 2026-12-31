use {
  super::{
    Dependencies, DependencyCore, L1, L2, L3, L5, L6, L7, L8, PreferVersion, Rule,
    catalog::{entries_held_elsewhere, entries_in_catalogs, mark_reference, reference_to, referenced_catalog, referenced_catalogs},
    dependency_core::every_specifier_is_identical,
    local_package,
    minor_target::{MinorTarget, all_named_majors_agree, minor_target},
    preferred_range::mark_unless_its_range_mismatches,
  },
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
    specifier::{HUGE, Specifier},
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "same_minor_catalog_test.rs"]
mod same_minor_catalog_test;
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

/// Must `update` leave a catalog entry on its minor? It must when a `sameMinor`
/// group holds instances of the dependency which read the entry through
/// `catalog:` beside others which do not, and so would be left behind.
pub(super) fn holds_to_its_minor(entry: &Instance, ctx: &Context) -> bool {
  let Some(catalog_name) = entry.catalog_name() else {
    return false;
  };
  let reads_the_entry = |instance: &Instance| referenced_catalog(instance, ctx).as_ref() == Some(catalog_name);
  let has_a_say =
    |instance: &Instance| instance.descriptor.specifier.is_catalog() || instance.descriptor.specifier.get_node_version().is_some();
  ctx
    .version_groups
    .iter()
    .filter(|group| matches!(group.rule(), Rule::SameMinor { .. }))
    .filter_map(|group| group.dependencies().get(entry.descriptor.internal_name.as_str()))
    .any(|dep| {
      dep.peers(&ctx.instances).any(reads_the_entry) && dep.peers(&ctx.instances).any(|other| !reads_the_entry(other) && has_a_say(other))
    })
}

pub(super) fn visit(dependencies: &Dependencies, prefer_version: &Option<PreferVersion>, ctx: &Context) {
  for dep in dependencies.values() {
    debug!("visit same minor version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    visit_dependency(prefer_version, dep, ctx);
  }
}

/// What decides the minor, the first of which applies: the local package, a
/// catalog in use, then the instances among themselves.
fn visit_dependency(prefer_version: &Option<PreferVersion>, dep: &DependencyCore, ctx: &Context) {
  let arena = &ctx.instances;
  if dep.has_local_instance_with_invalid_specifier(arena) {
    return local_package::visit_invalid(dep, arena);
  }
  let peers = mark_catalog_references(dep, ctx);
  let local_specifier = dep.get_local_specifier(arena);
  let in_use = referenced_catalogs(dep, ctx);
  let (peers, catalog_versions) = match local_specifier {
    Some(_) => (peers, vec![]),
    None => {
      let peers = set_aside_unused_entries(peers, &in_use);
      let catalog_versions = minors_of_entries(&in_use, &peers, dep, arena);
      (peers, catalog_versions)
    }
  };
  let elsewhere = reading_elsewhere(dep, ctx);
  if local_specifier.is_none() {
    report_disagreeing_catalogs(&elsewhere, prefer_version, &catalog_versions);
  }
  if catalog_versions.is_empty()
    && !peers
      .iter()
      .any(|instance| instance.descriptor.specifier.get_node_version().is_some())
  {
    return mark_without_versions(&peers);
  }
  if let Some(local_specifier) = &local_specifier {
    dep.set_expected_specifier(local_specifier);
  }
  let (versioned, unversioned): (Vec<&Instance>, Vec<&Instance>) = peers
    .into_iter()
    .partition(|instance| instance.descriptor.specifier.get_node_version().is_some());
  for instance in unversioned {
    visit_unversioned(instance, dep, ctx, local_specifier.is_some());
  }
  // Beside a local package, only the catalogs which other groups judge are
  // read: the rest are among the versioned.
  let read_elsewhere: Vec<Rc<Specifier>> = match local_specifier {
    Some(_) => elsewhere.iter().map(|(_, written)| Rc::clone(written)).collect(),
    None => vec![],
  };
  let every_version: Vec<Rc<Specifier>> = specifiers_of(&versioned)
    .into_iter()
    .chain(catalog_versions.clone())
    .chain(read_elsewhere)
    .collect();
  if !all_named_majors_agree(&every_version) {
    debug!("{L2}instances have differing MAJOR versions");
    match &local_specifier {
      Some(local_specifier) => report_majors_beside_local_package(versioned, &elsewhere, local_specifier),
      None => mark_each_unfixable(&versioned, UnfixableInstance::SameMinorHasMajorMismatch),
    }
    return;
  }
  debug!("{L2}all instances which name a MAJOR share it");
  match &local_specifier {
    Some(local_specifier) => {
      follow_the_local_package(versioned, local_specifier);
      move_references_to_minor_of(&elsewhere, local_specifier);
    }
    None if catalog_versions.is_empty() => agree_among_themselves(prefer_version, versioned),
    None => match minor_target(prefer_version, &catalog_versions) {
      MinorTarget::Found(target) => {
        dep.set_expected_specifier(&target);
        follow_the_catalogs(versioned, &target, &in_use, dep, ctx);
      }
      // The catalogs name different minors and nothing chooses between them.
      MinorTarget::NoneNamed | MinorTarget::Disagreed => mark_as_disagreeing(versioned),
    },
  }
}

/// Each instance which uses `catalog:` to read an entry which another group
/// judges, with the version that entry will give. This group cannot move such
/// an entry, so whatever is wrong with it has to be told here.
fn reading_elsewhere<'a>(dep: &'a DependencyCore, ctx: &'a Context) -> Vec<(&'a Instance, Rc<Specifier>)> {
  let arena = &ctx.instances;
  dep
    .peers(arena)
    .filter_map(|instance| {
      let catalog_name = referenced_catalog(instance, ctx)?;
      let written = entries_held_elsewhere(&[catalog_name], dep, arena)
        .find(|entry| entry.descriptor.name == instance.descriptor.name)
        .map(Instance::specifier_once_written)?;
      (written.get_node_version().is_some() && !written.names_no_minor()).then_some((instance, written))
    })
    .collect()
}

fn report_disagreeing_catalogs(
  elsewhere: &[(&Instance, Rc<Specifier>)],
  prefer_version: &Option<PreferVersion>,
  catalog_versions: &[Rc<Specifier>],
) {
  let disagree = catalog_versions.iter().any(|version| !shares_minor(version, &catalog_versions[0]));
  if !disagree {
    return;
  }
  match minor_target(prefer_version, catalog_versions) {
    MinorTarget::Found(target) if all_named_majors_agree(catalog_versions) => {
      for instance in off_the_minor_of(elsewhere, &target) {
        instance.mark_unfixable_expecting(UnfixableInstance::SameMinorCatalogsDisagree, &target);
      }
    }
    _ => {
      for (instance, _) in elsewhere {
        instance.mark_unfixable_expecting(UnfixableInstance::SameMinorCatalogsDisagree, &instance.descriptor.specifier);
      }
    }
  }
}

fn off_the_minor_of<'a, 'b>(
  elsewhere: &'b [(&'a Instance, Rc<Specifier>)],
  target: &'b Specifier,
) -> impl Iterator<Item = &'a Instance> + 'b {
  elsewhere
    .iter()
    .filter(|(_, written)| !shares_minor(written, target))
    .map(|(instance, _)| *instance)
}

/// A `catalog:` which reads another minor than the local package's is written
/// as that minor instead.
fn move_references_to_minor_of(elsewhere: &[(&Instance, Rc<Specifier>)], local_specifier: &Rc<Specifier>) {
  for instance in off_the_minor_of(elsewhere, local_specifier) {
    instance.mark_fixable_or(
      FixableInstance::DiffersToLocalMinor,
      UnfixableInstance::DiffersToLocalMinorInConfigDependency,
      &specifier_at_minor_of(instance, local_specifier),
    );
  }
}

/// Mark each instance which uses `catalog:`, and give back the rest.
fn mark_catalog_references<'a>(dep: &'a DependencyCore, ctx: &'a Context) -> Vec<&'a Instance> {
  let mut others = vec![];
  for instance in dep.visit_peers(&ctx.instances, 3) {
    match referenced_catalog(instance, ctx) {
      Some(catalog_name) => mark_reference(instance, &catalog_name, ctx),
      None => others.push(instance),
    }
  }
  others
}

/// The entries of catalogs which nothing uses have no one to agree with, when
/// another catalog is in use.
fn set_aside_unused_entries<'a>(peers: Vec<&'a Instance>, in_use: &[CatalogName]) -> Vec<&'a Instance> {
  let (unused, others): (Vec<&Instance>, Vec<&Instance>) = peers
    .into_iter()
    .partition(|instance| !in_use.is_empty() && instance.catalog_name().is_some_and(|name| !in_use.contains(name)));
  for instance in unused {
    mark_unless_its_range_mismatches(instance, ValidInstance::IsCatalogDefinition, 3);
  }
  others
}

/// The versions which the catalogs in use give, those naming a minor. An entry
/// which another group judges is taken as `fix` or `update` will leave it.
fn minors_of_entries(in_use: &[CatalogName], peers: &[&Instance], dep: &DependencyCore, arena: &[Instance]) -> Vec<Rc<Specifier>> {
  let is_judged_here = |entry: &Instance| peers.iter().any(|peer| std::ptr::eq(*peer, entry));
  entries_in_catalogs(in_use, dep, arena)
    .map(|entry| match is_judged_here(entry) {
      true => Rc::clone(&entry.descriptor.specifier),
      false => entry.specifier_once_written(),
    })
    .filter(|specifier| specifier.get_node_version().is_some() && !specifier.names_no_minor())
    .collect()
}

/// With no version among them, specifiers can only be told to be the same as
/// each other or not.
fn mark_without_versions(instances: &[&Instance]) {
  debug!("{L2}no instances have a semver version");
  if every_specifier_is_identical(instances) {
    debug!("{L3}but all are identical");
    for instance in instances {
      instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
    }
  } else {
    debug!("{L3}and they differ");
    mark_each_unfixable(instances, UnfixableInstance::NonSemverMismatch);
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

/// Nothing moves across a major, but the local package's version is still the
/// one everything which depends on it is expected to have.
fn report_majors_beside_local_package(
  versioned: Vec<&Instance>,
  elsewhere: &[(&Instance, Rc<Specifier>)],
  local_specifier: &Rc<Specifier>,
) {
  for instance in versioned.into_iter().chain(off_the_minor_of(elsewhere, local_specifier)) {
    if instance.is_local_instance {
      instance.mark_unfixable(UnfixableInstance::SameMinorHasMajorMismatch);
    } else {
      instance.mark_unfixable_expecting(UnfixableInstance::SameMinorHasMajorMismatch, local_specifier);
    }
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
  match minor_target(prefer_version, &specifiers_of(&named)) {
    MinorTarget::NoneNamed => {
      debug!("{L3}no instance names a MINOR");
      mark_each_unfixable(&unnamed, UnfixableInstance::SameMinorNeedsMinorNumber);
    }
    MinorTarget::Disagreed => mark_as_disagreeing(named.into_iter().chain(unnamed).collect()),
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

fn mark_as_disagreeing(versioned: Vec<&Instance>) {
  debug!("{L3}instances have differing MAJOR.MINOR and preferVersion is not set");
  let (unnamed, named): (Vec<&Instance>, Vec<&Instance>) = versioned
    .into_iter()
    .partition(|instance| instance.descriptor.specifier.names_no_minor());
  mark_each_unfixable(&named, UnfixableInstance::SameMinorMismatch);
  mark_each_unfixable(&unnamed, UnfixableInstance::SameMinorNeedsMinorNumber);
}

/// Every instance should have the minor of the catalog entries. An entry which
/// this group judges is moved there itself, and the rest are sent to it.
fn follow_the_catalogs(versioned: Vec<&Instance>, target: &Rc<Specifier>, in_use: &[CatalogName], dep: &DependencyCore, ctx: &Context) {
  let reference = match in_use {
    [catalog_name] => Some(reference_to(catalog_name, dep, &ctx.instances)),
    _ => None,
  };
  for instance in versioned {
    let written = &instance.descriptor.specifier;
    if written.names_no_minor() {
      name_minor_of(instance, target);
    } else if instance.is_catalog_instance() {
      move_to_minor_of(
        instance,
        target,
        FixableInstance::DiffersToHighestOrLowestSemverMinor,
        UnfixableInstance::BreaksSameMinorInConfigDependency,
      );
    } else if shares_minor(written, target) {
      visit_instance_at_correct_minor(instance, written);
    } else {
      mark_outside_the_catalogs_minor(instance, target, reference.as_ref(), in_use, ctx);
    }
  }
}

/// `reference` is how to write `catalog:`, when only one catalog is in use.
fn mark_outside_the_catalogs_minor(
  instance: &Instance,
  target: &Rc<Specifier>,
  reference: Option<&Rc<Specifier>>,
  in_use: &[CatalogName],
  ctx: &Context,
) {
  let at_target = specifier_at_minor_of(instance, target);
  let defining = ctx.catalogs_defining(&instance.descriptor.name);
  if !defining.iter().any(|catalog_name| in_use.contains(catalog_name)) {
    instance.mark_fixable_or(
      FixableInstance::DiffersToCatalogMinorAndMissingFromCatalog,
      UnfixableInstance::DiffersToCatalogMinorInConfigDependency,
      &at_target,
    );
  } else if let Some(reference) = reference {
    instance.mark_fixable_or(
      FixableInstance::DiffersToCatalogMinor,
      UnfixableInstance::DiffersToCatalogMinorInConfigDependency,
      reference,
    );
  } else {
    instance.mark_unfixable_expecting(UnfixableInstance::DiffersToCatalogMinorAndCatalogsDisagree, &at_target);
  }
}

fn specifiers_of(instances: &[&Instance]) -> Vec<Rc<Specifier>> {
  instances.iter().map(|instance| Rc::clone(&instance.descriptor.specifier)).collect()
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

fn mark_each_unfixable(instances: &[&Instance], reason: UnfixableInstance) {
  for instance in instances {
    instance.mark_unfixable(reason.clone());
  }
}
