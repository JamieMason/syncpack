use {
  super::{
    DependencyCore, L1, L2, L3, L4, L5, L6, L7, L8, L9, highest_eligible_for, indent,
    preferred_range::{Wanted, its_own_specifier, its_specifier_with_preferred_range, mark_by_preferred_range},
    sort_updates_desc,
  },
  crate::{
    cli::UpdateTarget,
    context::Context,
    group_selector::GroupSelector,
    instance::{
      FixableInstance, Instance, SemverGroupAndVersionConflict, SuspectInstance, UnfixableInstance, ValidInstance, severity::SeverityMap,
    },
    rcfile::update_group::UpdatePolicy,
    registry::updates::RegistryUpdates,
    semver_range::SemverRange,
    specifier::Specifier,
  },
  log::debug,
  std::{collections::BTreeMap, rc::Rc},
};

#[cfg(test)]
#[path = "preferred_semver_test.rs"]
mod preferred_semver_test;

#[derive(Debug)]
pub struct PreferredSemverGroup {
  pub selector: GroupSelector,
  pub dependencies: BTreeMap<String, DependencyCore>,
  pub prefer_highest: bool,
  pub severity: SeverityMap,
}

/// What decides the specifier which every instance of a dependency should
/// have. The first of these which applies to the dependency, in this order.
enum DecidedBy {
  /// The dependency is a package developed in this monorepo whose own
  /// version is not exact, so there is no version to match.
  InvalidLocalPackage,
  /// The dependency is a package developed in this monorepo: its own version.
  LocalPackage(Rc<Specifier>),
  /// An instance uses the `catalog:` protocol, which wins over semver.
  CatalogProtocol(Rc<Specifier>),
  /// `update` found versions in the registry, here from highest to lowest.
  RegistryUpdates(Vec<Rc<Specifier>>),
  /// The highest or lowest semver version among the instances.
  PreferredSemver(Rc<Specifier>),
  /// No instance has a semver version, so no specifier can be preferred.
  Nothing,
}

const THE_LOCAL_VERSION: Wanted = Wanted {
  name: "the local version",
  satisfied: ValidInstance::SatisfiesLocal,
  expected_when_satisfied: its_specifier_with_preferred_range,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithLocal,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithLocal,
};

const THE_PREFERRED_VERSION: Wanted = Wanted {
  name: "the highest semver version",
  satisfied: ValidInstance::SatisfiesHighestOrLowestSemver,
  expected_when_satisfied: its_own_specifier,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithHighestOrLowestSemver,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithHighestOrLowestSemver,
};

impl PreferredSemverGroup {
  pub fn get_highest_or_lowest_specifier(&self, dep: &DependencyCore, arena: &[Instance]) -> Option<Rc<Specifier>> {
    let specifiers = dep
      .get_instances(arena)
      .filter(|(_, instance)| instance.descriptor.specifier.get_node_version().is_some())
      .map(|(_, instance)| {
        instance
          .preferred_semver_range
          .as_ref()
          .and_then(|range| instance.descriptor.specifier.with_range(range))
          .unwrap_or_else(|| Rc::clone(&instance.descriptor.specifier))
      });
    if self.prefer_highest { specifiers.max() } else { specifiers.min() }
  }

  pub fn visit(&self, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
    let is_updating = registry_updates.is_some();
    for dep in self.dependencies.values() {
      debug!("visit standard version group");
      debug!("{L1}visit dependency '{}'", dep.internal_name);
      match self.what_decides(dep, &ctx.instances, registry_updates) {
        DecidedBy::InvalidLocalPackage => visit_invalid_local_package(dep, &ctx.instances),
        DecidedBy::LocalPackage(local_specifier) => visit_local_package(dep, ctx, &local_specifier),
        DecidedBy::CatalogProtocol(catalog_specifier) => visit_catalog_protocol(dep, &ctx.instances, &catalog_specifier),
        DecidedBy::RegistryUpdates(highest_first) => visit_registry_updates(dep, ctx, &highest_first),
        DecidedBy::PreferredSemver(preferred_specifier) => visit_preferred_semver(dep, &ctx.instances, &preferred_specifier, is_updating),
        DecidedBy::Nothing => visit_non_semver(dep, &ctx.instances),
      }
    }
  }

  fn what_decides(&self, dep: &DependencyCore, arena: &[Instance], registry_updates: &Option<RegistryUpdates>) -> DecidedBy {
    if dep.has_local_instance_with_invalid_specifier(arena) {
      DecidedBy::InvalidLocalPackage
    } else if let Some(local_specifier) = dep.get_local_specifier(arena) {
      DecidedBy::LocalPackage(local_specifier)
    } else if let Some(catalog_specifier) = dep.get_catalog_protocol_specifier(arena) {
      DecidedBy::CatalogProtocol(catalog_specifier)
    } else if let Some(updates) = updates_from_registry(dep, arena, registry_updates) {
      DecidedBy::RegistryUpdates(sort_updates_desc(updates))
    } else if let Some(preferred_specifier) = self.get_highest_or_lowest_specifier(dep, arena) {
      DecidedBy::PreferredSemver(preferred_specifier)
    } else {
      DecidedBy::Nothing
    }
  }
}

/// The versions `update` found in the registry for this dependency. A
/// package developed in this monorepo is never updated from the registry.
fn updates_from_registry<'a>(
  dep: &DependencyCore,
  arena: &[Instance],
  registry_updates: &'a Option<RegistryUpdates>,
) -> Option<&'a Vec<Rc<Specifier>>> {
  registry_updates
    .as_ref()
    .filter(|_| !dep.has_local_dependency(arena))
    .and_then(|registry_updates| registry_updates.updates_by_internal_name.get(&dep.internal_name))
}

/// Each instance of `dep` which is not a catalog definition, named in the
/// debug log `level` steps in as it is reached. A catalog definition is
/// marked on the way past and left out: what decides the specifier of the
/// instances which use a dependency does not apply to where it is defined.
fn consumers<'a>(dep: &'a DependencyCore, arena: &'a [Instance], level: usize) -> impl Iterator<Item = &'a Instance> {
  dep.visit_instances(arena, level).filter(move |instance| {
    if instance.is_catalog_instance() {
      debug!("{}it is a catalog definition (defensive short-circuit)", indent(level + 1));
      mark_catalog_definition(instance);
    }
    !instance.is_catalog_instance()
  })
}

/// A catalog definition is valid unless its semver group prefers a different range.
fn mark_catalog_definition(instance: &Instance) {
  if instance.must_match_preferred_semver_range()
    && !instance.matches_preferred_semver_range()
    && let Some(corrected) = instance.get_specifier_with_preferred_semver_range()
  {
    debug!("{L5}semver group prefers a different range; mark as SemverRangeMismatch ({corrected:?})");
    instance.mark_fixable(FixableInstance::SemverRangeMismatch, &corrected);
    return;
  }
  debug!("{L5}mark as catalog definition");
  instance.mark_valid(ValidInstance::IsCatalogDefinition, &instance.descriptor.specifier);
}

fn visit_invalid_local_package(dep: &DependencyCore, arena: &[Instance]) {
  debug!("{L2}it has an invalid local instance");
  for instance in dep.visit_instances(arena, 3) {
    if instance.is_local_instance {
      debug!("{L4}it is the invalid local instance");
      debug!("{L5}mark as suspect");
      instance.mark_suspect(SuspectInstance::InvalidLocalVersion);
    } else {
      debug!("{L4}it depends on an unknowable version of an invalid local instance");
      debug!("{L5}mark as error");
      instance.mark_unfixable(UnfixableInstance::DependsOnInvalidLocalPackage);
    }
  }
}

fn visit_local_package(dep: &DependencyCore, ctx: &Context, local_specifier: &Rc<Specifier>) {
  debug!("{L2}it is a package developed locally in this monorepo");
  dep.set_expected_specifier(local_specifier);
  for instance in consumers(dep, &ctx.instances, 3) {
    match_to_local_package(instance, dep, ctx, local_specifier);
  }
}

fn match_to_local_package(instance: &Instance, dep: &DependencyCore, ctx: &Context, local_specifier: &Rc<Specifier>) {
  if instance.is_local_instance {
    debug!("{L4}it is the valid local instance");
    instance.mark_valid(ValidInstance::IsLocalAndValid, local_specifier);
    return;
  }
  debug!("{L4}it depends on the local instance");
  if instance.descriptor.specifier.is_link() {
    debug!("{L5}it is using the link specifier");
    let local_instance = *dep.local_instance.borrow();
    if let Some(local_idx) = local_instance {
      match_link_to_local_package(instance, &ctx.instances[local_idx.0], ctx, local_specifier);
      return;
    }
  }
  if instance.descriptor.specifier.is_workspace_protocol() {
    debug!("{L5}it is using the workspace protocol");
    if !ctx.config.rcfile.strict {
      debug!("{L6}strict mode is off");
      debug!("{L7}mark as satisfying local");
      instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
      return;
    }
    debug!("{L6}strict mode is on");
  } else {
    debug!("{L5}it is not using the workspace protocol");
  }
  debug!("{L5}its version number (without a range):");
  if !instance.descriptor.specifier.has_same_version_number_as(local_specifier) {
    debug!("{L6}differs to the local instance");
    debug!("{L7}mark as error");
    instance.mark_fixable(FixableInstance::DiffersToLocal, local_specifier);
    return;
  }
  debug!("{L6}is the same as the local instance");
  if instance.must_match_preferred_semver_range_which_is_not(&SemverRange::Exact) {
    debug!(
      "{L7}it is in a semver group which prefers a different semver range to the local instance ({:?})",
      instance.preferred_semver_range.as_ref().unwrap()
    );
    mark_by_preferred_range(instance, local_specifier, &THE_LOCAL_VERSION, 8);
    return;
  }
  debug!("{L7}it is not in a semver group which prefers a different semver range to the local instance");
  if instance.already_equals(local_specifier) {
    debug!("{L8}its semver range matches the local instance");
    debug!("{L9}mark as valid");
    instance.mark_valid(ValidInstance::IsIdenticalToLocal, local_specifier);
  } else {
    debug!("{L8}its semver range differs to the local instance");
    debug!("{L9}mark as error");
    instance.mark_fixable(FixableInstance::DiffersToLocal, local_specifier);
  }
}

/// A `link:` to the directory of the local package is as good as its
/// version, and a link to anywhere else is not.
fn match_link_to_local_package(instance: &Instance, local_instance: &Instance, ctx: &Context, local_specifier: &Rc<Specifier>) {
  if instance.link_resolves_to_local_package(local_instance, &ctx.sources.all, &ctx.disk) {
    debug!("{L6}link resolves to local package directory");
    debug!("{L7}mark as satisfying local");
    instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
  } else {
    debug!("{L6}link resolves to a different directory");
    debug!("{L7}mark as differs to local");
    instance.mark_fixable(FixableInstance::DiffersToLocal, local_specifier);
  }
}

fn visit_catalog_protocol(dep: &DependencyCore, arena: &[Instance], catalog_specifier: &Rc<Specifier>) {
  debug!("{L2}one or more instances use the catalog: protocol which wins over semver");
  dep.set_expected_specifier(catalog_specifier);
  for instance in consumers(dep, arena, 3) {
    if instance.descriptor.specifier.is_catalog() {
      debug!("{L4}it uses the catalog: protocol");
      debug!("{L5}mark as valid");
      instance.mark_valid(ValidInstance::IsCatalog, catalog_specifier);
    } else {
      debug!("{L4}it does not use the catalog: protocol");
      debug!("{L5}mark as error");
      instance.mark_fixable(FixableInstance::DiffersToCatalog, catalog_specifier);
    }
  }
}

fn visit_registry_updates(dep: &DependencyCore, ctx: &Context, highest_first: &[Rc<Specifier>]) {
  debug!(
    "{L2}registry updates available for '{}' ({} versions)",
    dep.internal_name,
    highest_first.len()
  );
  for instance in consumers(dep, &ctx.instances, 3) {
    offer_highest_eligible_update(instance, ctx.config.cli.target, highest_first);
  }
}

/// Mark the instance as differing to the highest version in the registry
/// which the user's `--target` and the instance's update group allow it to
/// be updated to, if there is one.
fn offer_highest_eligible_update(instance: &Instance, cli_target: UpdateTarget, highest_first: &[Rc<Specifier>]) {
  let actual_specifier = &instance.descriptor.specifier;
  let target = match &instance.preferred_update_policy {
    Some(UpdatePolicy::Skip) => {
      debug!("{L4}updateGroup policy is Skip; mark as ignored");
      instance.mark_valid(ValidInstance::IsIgnored, actual_specifier);
      return;
    }
    Some(UpdatePolicy::UpTo(most_allowed)) => cli_target.stricter(*most_allowed),
    None => cli_target,
  };
  let Some(highest_update) = highest_eligible_for(highest_first, actual_specifier, &target) else {
    return;
  };
  debug!("{L4}an eligible update {highest_update:?} is available");
  let range = &instance
    .preferred_semver_range
    .clone()
    .or_else(|| actual_specifier.get_semver_range())
    .unwrap_or(SemverRange::Exact);
  if let Some(update_version) = highest_update.get_node_version()
    && let Some(with_updated_version) = actual_specifier.with_node_version(&update_version)
    && let Some(with_preferred_range) = with_updated_version.with_range(range)
  {
    debug!("{L4}with semver group applied update becomes {with_preferred_range:?}");
    instance.mark_fixable(FixableInstance::DiffersToNpmRegistry, &with_preferred_range);
  }
}

fn visit_preferred_semver(dep: &DependencyCore, arena: &[Instance], preferred_specifier: &Rc<Specifier>, is_updating: bool) {
  debug!("{L2}a highest semver version was found ({preferred_specifier:?})");
  dep.set_expected_specifier(preferred_specifier);
  for instance in consumers(dep, arena, 3) {
    match_to_preferred_semver(instance, preferred_specifier, is_updating);
  }
}

fn match_to_preferred_semver(instance: &Instance, preferred_specifier: &Rc<Specifier>, is_updating: bool) {
  if is_updating && matches!(instance.preferred_update_policy, Some(UpdatePolicy::Skip)) {
    debug!("{L4}updateGroup policy is Skip; mark as ignored");
    instance.mark_valid(ValidInstance::IsIgnored, &instance.descriptor.specifier);
    return;
  }
  debug!("{L4}its version number (without a range):");
  if !instance.descriptor.specifier.has_same_version_number_as(preferred_specifier) {
    debug!("{L5}differs to the highest semver version");
    debug!("{L6}mark as error");
    let fix_target = instance
      .preferred_semver_range
      .as_ref()
      .and_then(|range| preferred_specifier.with_range(range))
      .unwrap_or_else(|| Rc::clone(preferred_specifier));
    instance.mark_fixable(FixableInstance::DiffersToHighestOrLowestSemver, &fix_target);
    return;
  }
  debug!("{L5}is the same as the highest semver version");
  let range_of_preferred_specifier = preferred_specifier.get_semver_range().unwrap();
  if instance.must_match_preferred_semver_range_which_is_not(&range_of_preferred_specifier) {
    debug!(
      "{L6}it is in a semver group which prefers a different semver range to the highest semver version ({:?})",
      instance.preferred_semver_range.as_ref().unwrap()
    );
    mark_by_preferred_range(instance, preferred_specifier, &THE_PREFERRED_VERSION, 7);
    return;
  }
  debug!("{L4}it is not in a semver group which prefers a different semver range to the highest semver version");
  if instance.must_match_preferred_semver_range() && !instance.matches_preferred_semver_range() {
    debug!(
      "{L5}but its actual range does not match its semver group's preferred range ({:?})",
      instance.preferred_semver_range.as_ref().unwrap()
    );
    if instance.specifier_with_preferred_semver_range_will_satisfy(preferred_specifier) {
      debug!("{L6}the preferred semver range will satisfy the highest semver version");
      debug!("{L7}mark as fixable error");
      instance.mark_fixable(FixableInstance::SemverRangeMismatch, &its_specifier_with_preferred_range(instance));
    }
  } else if instance.already_equals(preferred_specifier) {
    debug!("{L5}it is identical to the highest semver version");
    debug!("{L6}mark as valid");
    instance.mark_valid(ValidInstance::IsHighestOrLowestSemver, preferred_specifier);
  } else {
    debug!("{L5}it is different to the highest semver version");
    debug!("{L6}mark as error");
    instance.mark_fixable(FixableInstance::DiffersToHighestOrLowestSemver, preferred_specifier);
  }
}

/// With no semver version among them, the instances can only be told to be
/// the same as each other or not.
fn visit_non_semver(dep: &DependencyCore, arena: &[Instance]) {
  debug!("{L2}no instances have a semver version");
  if dep.every_specifier_is_already_identical(arena) {
    debug!("{L3}but all are identical");
    for instance in consumers(dep, arena, 4) {
      debug!("{L5}it is identical to every other instance");
      debug!("{L6}mark as valid");
      instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
    }
  } else {
    debug!("{L3}and they differ");
    for instance in consumers(dep, arena, 4) {
      debug!("{L5}it depends on a currently unknowable correct version from a set of unsupported version specifiers");
      debug!("{L6}mark as error");
      instance.mark_unfixable(UnfixableInstance::NonSemverMismatch);
    }
  }
}
