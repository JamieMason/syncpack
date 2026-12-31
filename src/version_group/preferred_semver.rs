use {
  super::{
    Dependencies, DependencyCore, L1, L2, L3, L4, L5, L6, L7,
    catalog::{
      Missing, entries_in_catalogs, has_a_version_to_add, mark_reference, mark_to_be_added, missing_from_catalog_by_name,
      referenced_catalog, referenced_catalogs,
    },
    consumers::{consumer_peers, consumers, is_not_a_catalog_definition},
    local_package, plainest,
    preferred_range::{
      Wanted, allows_any_version_of_another_package, excludes_its_own_version, follows_any_version, its_own_specifier,
      its_specifier_with_preferred_range, mark_by_preferred_range, mark_to_be_moved, mark_unless_its_range_mismatches,
    },
    registry_updates::{can_all_follow, can_be_on, written_on},
    snapped_to::{self, Follower},
    sort_updates_desc,
  },
  crate::{
    catalog_name::CatalogName,
    cli::UpdateTarget,
    context::Context,
    instance::{
      FixableInstance, Instance, InstanceState, InvalidInstance, Name, SemverGroupAndVersionConflict, UnfixableInstance, ValidInstance,
    },
    rcfile::update_group::UpdatePolicy,
    registry::updates::RegistryUpdates,
    semver_range::SemverRange,
    specifier::Specifier,
  },
  log::debug,
  std::{collections::HashMap, rc::Rc},
};

#[cfg(test)]
#[path = "preferred_semver_test.rs"]
mod preferred_semver_test;

/// What decides the specifier which every instance of a dependency should
/// have. The first of these which applies to the dependency, in this order.
enum DecidedBy {
  /// The dependency is a package developed in this monorepo whose own
  /// version is not exact, so there is no version to match.
  InvalidLocalPackage,
  /// The dependency is a package developed in this monorepo: its own version.
  LocalPackage(Rc<Specifier>),
  /// An instance uses the `catalog:` protocol, which wins over semver when
  /// every such instance references the same catalog and it defines the dependency.
  CatalogProtocol,
  /// `update` found versions in the registry, here from highest to lowest.
  RegistryUpdates(Vec<Rc<Specifier>>),
  /// The highest or lowest semver version among the instances.
  PreferredSemver(Rc<Specifier>),
  /// No instance has a semver version, so no specifier can be preferred.
  Nothing,
}

const THE_PREFERRED_VERSION: Wanted = Wanted {
  name: "the highest semver version",
  satisfied: ValidInstance::SatisfiesHighestOrLowestSemver,
  expected_when_satisfied: its_own_specifier,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithHighestOrLowestSemver,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithHighestOrLowestSemver,
  is_the_local_version: false,
};

fn get_highest_or_lowest_specifier(prefer_highest: bool, dep: &DependencyCore, arena: &[Instance]) -> Option<Rc<Specifier>> {
  // `*` outranks every version. That is what highestSemver wants, and what
  // happens when every instance is to be written that way. Otherwise, under
  // lowestSemver, it would let any version count as lower than the one written
  // in front of a `*` semver group.
  let any_version_outranks = prefer_highest || consumer_peers(dep, arena).all(is_in_a_star_group);
  let specifiers = dep
    .peers(arena)
    .filter(|instance| instance.descriptor.specifier.get_node_version().is_some())
    .map(|instance| as_ranked(instance, any_version_outranks));
  let preferred_of: fn(Vec<Rc<Specifier>>) -> Option<Rc<Specifier>> = if prefer_highest { plainest::highest } else { plainest::lowest };
  preferred_of(specifiers.collect()).map(|preferred| with_range_from_a_semver_group(preferred, preferred_of, dep, arena))
}

/// What an instance is ranked by: its specifier with the range its semver
/// group asks for. `workspace:*` would have no version left to rank, so then
/// it is ranked as it is written.
fn as_ranked(instance: &Instance, any_version_outranks: bool) -> Rc<Specifier> {
  instance
    .preferred_semver_range
    .as_ref()
    .and_then(|range| instance.descriptor.specifier.with_range(range))
    .filter(|with_range| {
      if any_version_outranks {
        with_range.get_node_version().is_some()
      } else {
        names_a_version(with_range)
      }
    })
    .unwrap_or_else(|| Rc::clone(&instance.descriptor.specifier))
}

/// Is there a version number in it? `*` allows every one of them.
fn names_a_version(specifier: &Specifier) -> bool {
  specifier.get_node_version().is_some() && !specifier.allows_any_version()
}

/// Does this instance already follow a `*` semver group, or will following its
/// group leave it with no version, as `workspace:*` does? Then its range is not
/// one which the version that wins should take. A plain `*` is ranked as it is,
/// and one which has to move is written as the preferred version would be.
fn is_left_without_a_version(instance: &Instance, range: &SemverRange, preferred: &Specifier) -> bool {
  let written = &instance.descriptor.specifier;
  let stays_on_its_version = written.has_same_version_number_as(preferred);
  let loses_it_there = || is_left_with_no_version_by(written, range);
  let already_allows_any = matches!(range, SemverRange::Any) && written.allows_any_version();
  already_allows_any || (stays_on_its_version && loses_it_there())
}

/// `workspace:1.0.0` written with the range `*` is `workspace:*`.
fn is_left_with_no_version_by(written: &Specifier, range: &SemverRange) -> bool {
  written
    .with_range(range)
    .is_some_and(|following| following.get_node_version().is_none())
}

/// Will following its `*` semver group take its version number away?
fn loses_its_version(instance: &Instance) -> bool {
  is_in_a_star_group(instance) && is_left_with_no_version_by(&instance.descriptor.specifier, &SemverRange::Any)
}

/// A semver group's range stays on its instances whichever version wins, and
/// among equal versions the greediest range is the highest and the least
/// greedy the lowest. So the preferred specifier takes such a range at once,
/// or `fix` would need a second run.
fn with_range_from_a_semver_group(
  preferred: Rc<Specifier>,
  preferred_of: fn(Vec<Rc<Specifier>>) -> Option<Rc<Specifier>>,
  dep: &DependencyCore,
  arena: &[Instance],
) -> Rc<Specifier> {
  let mut candidates: Vec<Rc<Specifier>> = dep
    .peers(arena)
    .filter(|instance| !instance.is_catalog_instance())
    .filter_map(|instance| Some((instance, instance.preferred_semver_range.as_ref()?)))
    .filter(|(instance, range)| !excludes_its_own_version(range) && !is_left_without_a_version(instance, range, &preferred))
    .filter_map(|(_, range)| preferred.with_range(range))
    // `workspace:*` has no version to be ranked by, so would count as lowest.
    .filter(|with_range| with_range.get_node_version().is_some())
    .collect();
  candidates.push(Rc::clone(&preferred));
  preferred_of(candidates).unwrap_or(preferred)
}

pub(super) fn visit(dependencies: &Dependencies, prefer_highest: bool, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
  let is_updating = registry_updates.is_some();
  for dep in dependencies.values() {
    debug!("visit standard version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    match what_decides(prefer_highest, dep, &ctx.instances, registry_updates) {
      DecidedBy::InvalidLocalPackage => local_package::visit_invalid(dep, &ctx.instances),
      DecidedBy::LocalPackage(local_specifier) => local_package::visit(dep, ctx, &local_specifier),
      DecidedBy::CatalogProtocol => visit_catalog_protocol(dep, ctx, prefer_highest),
      DecidedBy::RegistryUpdates(highest_first) => visit_registry_updates(dep, ctx, &highest_first),
      DecidedBy::PreferredSemver(preferred_specifier) => {
        visit_preferred_semver(dep, &ctx.instances, &preferred_specifier, prefer_highest, is_updating)
      }
      DecidedBy::Nothing => visit_non_semver(dep, &ctx.instances),
    }
  }
}

fn what_decides(prefer_highest: bool, dep: &DependencyCore, arena: &[Instance], registry_updates: &Option<RegistryUpdates>) -> DecidedBy {
  if dep.has_local_instance_with_invalid_specifier(arena) {
    DecidedBy::InvalidLocalPackage
  } else if let Some(local_specifier) = dep.get_local_specifier(arena) {
    DecidedBy::LocalPackage(local_specifier)
  } else if dep.uses_catalog_protocol(arena) {
    DecidedBy::CatalogProtocol
  } else if let Some(updates) = updates_from_registry(dep, arena, registry_updates) {
    DecidedBy::RegistryUpdates(sort_updates_desc(updates))
  } else if let Some(preferred_specifier) = get_highest_or_lowest_specifier(prefer_highest, dep, arena) {
    DecidedBy::PreferredSemver(preferred_specifier)
  } else {
    DecidedBy::Nothing
  }
}

/// Will every instance of `name` which `fix` can change use a catalog? It will
/// when the others' `catalog:` references decide, and the one catalog they
/// name defines it or will have it added.
pub(super) fn follows_a_catalog(name: &str, dep: &DependencyCore, ctx: &Context, prefer_highest: bool) -> bool {
  if !matches!(what_decides(prefer_highest, dep, &ctx.instances, &None), DecidedBy::CatalogProtocol) {
    return false;
  }
  let [catalog_name] = &referenced_catalogs(dep, ctx)[..] else {
    return false;
  };
  ctx.catalogs_defining(name).contains(catalog_name)
    || ctx.catalog_strategy.can_create_catalogs() && has_a_version_to_add(name, catalog_name, dep, ctx, prefer_highest)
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

fn visit_catalog_protocol(dep: &DependencyCore, ctx: &Context, prefer_highest: bool) {
  debug!("{L2}one or more instances use the catalog: protocol which wins over semver");
  let referenced_catalogs = referenced_catalogs(dep, ctx);
  let single_reference = match &referenced_catalogs[..] {
    [catalog_name] => Some((catalog_name, reference_to(catalog_name, dep, &ctx.instances))),
    _ => None,
  };
  if let Some((_, reference)) = &single_reference {
    dep.set_expected_specifier(reference);
  }
  let undefined_others_should_be = what_undefined_others_should_be(dep, ctx, &referenced_catalogs, prefer_highest);
  for instance in consumers(dep, &ctx.instances, 3) {
    let defining_catalogs = ctx.catalogs_defining(&instance.descriptor.name);
    match referenced_catalog(instance, ctx) {
      Some(catalog_name) => mark_reference(instance, &catalog_name, ctx),
      None => {
        debug!("{L4}it does not use the catalog: protocol");
        debug!("{L5}mark as error");
        match &single_reference {
          Some((catalog_name, reference)) if defining_catalogs.contains(catalog_name) => {
            instance.mark_fixable_or(
              FixableInstance::DiffersToCatalog,
              UnfixableInstance::DiffersToCatalogInConfigDependency,
              reference,
            );
          }
          _ => mark_as_the_others_without_a_catalog(
            instance,
            &undefined_others_should_be,
            &referenced_catalogs,
            dep,
            ctx,
            prefer_highest,
          ),
        }
      }
    }
  }
}

/// Mark an instance whose dependency the referenced catalog does not define.
fn mark_as_the_others_without_a_catalog(
  instance: &Instance,
  others: &Result<HashMap<Name, Missing>, UnfixableInstance>,
  referenced_catalogs: &[CatalogName],
  dep: &DependencyCore,
  ctx: &Context,
  prefer_highest: bool,
) {
  match others.as_ref().map(|by_name| &by_name[&instance.descriptor.name]) {
    Ok(Ok((fixable, expected))) => {
      let when_added = UnfixableInstance::DiffersToCatalogInConfigDependency;
      mark_to_be_added(instance, fixable, expected, when_added, dep, ctx, prefer_highest);
    }
    Ok(Err(unfixable)) | Err(unfixable) => {
      let catalogs_version = matches!(unfixable, UnfixableInstance::DiffersToCatalogAndCatalogsDisagree)
        .then(|| preferred_version_in_catalogs(referenced_catalogs, dep, &ctx.instances, prefer_highest))
        .flatten();
      match catalogs_version {
        Some(expected) => instance.mark_unfixable_expecting(unfixable.clone(), &expected),
        None => instance.mark_unfixable(unfixable.clone()),
      };
    }
  }
}

/// The highest, or lowest, version which `catalog_names` give the dependency.
fn preferred_version_in_catalogs(
  catalog_names: &[CatalogName],
  dep: &DependencyCore,
  arena: &[Instance],
  prefer_highest: bool,
) -> Option<Rc<Specifier>> {
  let versions = entries_in_catalogs(catalog_names, dep, arena)
    .map(Instance::specifier_once_written)
    .filter(|specifier| specifier.get_node_version().is_some())
    .collect::<Vec<_>>();
  match prefer_highest {
    true => plainest::highest(versions),
    false => plainest::lowest(versions),
  }
}

/// What each instance which does not use the `catalog:` protocol should be,
/// per real package name, when the catalog the others reference does not
/// define it.
fn what_undefined_others_should_be(
  dep: &DependencyCore,
  ctx: &Context,
  referenced_catalogs: &[CatalogName],
  prefer_highest: bool,
) -> Result<HashMap<Name, Missing>, UnfixableInstance> {
  match referenced_catalogs {
    [_] if !ctx.catalog_strategy.can_create_catalogs() => Err(UnfixableInstance::CannotInferCatalogFile),
    [catalog_name] => {
      let reference = reference_to(catalog_name, dep, &ctx.instances);
      Ok(
        missing_from_catalog_by_name(catalog_name, dep, ctx, prefer_highest)
          .into_iter()
          .map(|(name, missing)| (name, missing.map(|(fixable, _)| (fixable, Rc::clone(&reference)))))
          .collect(),
      )
    }
    _ => Err(UnfixableInstance::DiffersToCatalogAndCatalogsDisagree),
  }
}

/// How to reference `catalog_name`, which every `catalog:` instance of `dep`
/// resolves to: as they all write it, or else in its canonical form.
fn reference_to(catalog_name: &CatalogName, dep: &DependencyCore, arena: &[Instance]) -> Rc<Specifier> {
  let references: Vec<&Rc<Specifier>> = dep
    .peers(arena)
    .map(|instance| &instance.descriptor.specifier)
    .filter(|specifier| specifier.is_catalog())
    .collect();
  match references.split_first() {
    Some((first, rest)) if rest.iter().all(|other| other.get_raw() == first.get_raw()) => Rc::clone(first),
    _ => catalog_name.target_specifier(),
  }
}

fn visit_registry_updates(dep: &DependencyCore, ctx: &Context, highest_first: &[Rc<Specifier>]) {
  debug!(
    "{L2}registry updates available for '{}' ({} versions)",
    dep.internal_name,
    highest_first.len()
  );
  let mut instances = vec![];
  let not_catalog_definitions = dep
    .visit_instances(&ctx.instances, 3)
    .filter(|instance| !instance.is_left_out_of_comparisons() && is_not_a_catalog_definition(instance, 3));
  for instance in not_catalog_definitions {
    if let Some(exemption) = instance.exemption_from_updates(ctx.config.cli.filters.as_ref()) {
      mark_unless_its_range_mismatches(instance, exemption.status(), 4);
    } else {
      instances.push(instance);
    }
  }
  // Those which differ already are left no worse off by going separate ways.
  for on_one_version in by_current_version(instances) {
    offer_what_all_can_take(&on_one_version, ctx, highest_first);
  }
}

/// The instances gathered by the version number each has now. An override
/// which is exempt from version groups need not agree with anything, so is by
/// itself.
fn by_current_version(instances: Vec<&Instance>) -> Vec<Vec<&Instance>> {
  let mut gathered: Vec<Vec<&Instance>> = vec![];
  let is_exempt = |instance: &Instance| instance.descriptor.override_exemption.is_some();
  for instance in instances {
    let version = &instance.descriptor.specifier;
    let agrees_with =
      |other: &Instance| !is_exempt(instance) && !is_exempt(other) && other.descriptor.specifier.has_same_version_number_as(version);
    match gathered.iter_mut().find(|others| agrees_with(others[0])) {
      Some(others) => others.push(instance),
      None => gathered.push(vec![instance]),
    }
  }
  gathered
}

/// Mark each instance as differing to the highest version in the registry
/// which every one of them can take, along with all which snap to them. One
/// which others could not follow would leave them differing from it, so when
/// one of them cannot be written it is reported and none of the rest is offered.
fn offer_what_all_can_take(instances: &[&Instance], ctx: &Context, highest_first: &[Rc<Specifier>]) {
  let cli_target = ctx.config.cli.target;
  let followers = snapped_to::followers_on_their_version(instances, ctx);
  let outcomes = highest_first
    .iter()
    .find_map(|version| all_on(version, instances, &followers, cli_target));
  let is_held_back = outcomes.as_ref().is_some_and(|outcomes| {
    instances
      .iter()
      .zip(outcomes)
      .any(|(instance, outcome)| !instance.can_be_written() && differs(instance, outcome))
  });
  for (idx, instance) in instances.iter().enumerate() {
    if matches!(instance.preferred_update_policy, Some(UpdatePolicy::Skip)) {
      debug!("{L4}updateGroup policy is Skip; mark as ignored");
      instance.mark_valid(ValidInstance::IsIgnored, &instance.descriptor.specifier);
    } else if let Some(outcomes) = &outcomes
      && differs(instance, &outcomes[idx])
      && !(is_held_back && instance.can_be_written())
    {
      debug!("{L4}an eligible update {:?} is available", outcomes[idx]);
      instance.mark_fixable_or(
        FixableInstance::DiffersToNpmRegistry,
        UnfixableInstance::DiffersToNpmRegistryInConfigDependency,
        &outcomes[idx],
      );
    }
  }
}

fn differs(instance: &Instance, outcome: &Specifier) -> bool {
  outcome.get_raw() != instance.descriptor.specifier.get_raw()
}

/// What each instance is written as if all of them go to `version`, when they
/// and their followers can.
fn all_on(
  version: &Rc<Specifier>,
  instances: &[&Instance],
  followers: &[Follower],
  cli_target: UpdateTarget,
) -> Option<Vec<Rc<Specifier>>> {
  if !instances.iter().all(|instance| can_be_on(instance, version, cli_target)) {
    return None;
  }
  let outcomes: Vec<Rc<Specifier>> = instances
    .iter()
    .map(|instance| written_on(instance, version))
    .collect::<Option<_>>()?;
  can_all_follow(followers, version, instances, &outcomes, cli_target).then_some(outcomes)
}

fn visit_preferred_semver(
  dep: &DependencyCore,
  arena: &[Instance],
  preferred_specifier: &Rc<Specifier>,
  prefer_highest: bool,
  is_updating: bool,
) {
  debug!("{L2}a highest semver version was found ({preferred_specifier:?})");
  match_all_to(preferred_specifier, dep, arena, is_updating);
  if !would_take_the_version_away(preferred_specifier, dep, arena) {
    return;
  }
  // Under highestSemver `*` outranks every version, so only a rewrite which
  // leaves no version number, such as to `workspace:*`, can take it away.
  let is_preferred_version = |instance: &Instance| instance.descriptor.specifier.has_same_version_number_as(preferred_specifier);
  let is_taken_away = |instance: &Instance| is_preferred_version(instance) && loses_its_version(instance);
  if !prefer_highest {
    keep_it_in_star_groups(preferred_specifier, dep, arena);
  } else if consumer_peers(dep, arena).any(is_taken_away) {
    let will_keep_it = consumer_peers(dep, arena)
      .filter(|instance| !is_taken_away(instance))
      .filter_map(what_it_will_be)
      .filter(|specifier| specifier.has_same_version_number_as(preferred_specifier));
    match plainest::highest(will_keep_it) {
      Some(as_it_will_be_written) => match_all_to(&as_it_will_be_written, dep, arena, is_updating),
      None => keep_it_in_star_groups(preferred_specifier, dep, arena),
    }
  }
}

fn match_all_to(preferred_specifier: &Rc<Specifier>, dep: &DependencyCore, arena: &[Instance], is_updating: bool) {
  dep.set_expected_specifier(preferred_specifier);
  for instance in consumers(dep, arena, 3) {
    match_to_preferred_semver(instance, preferred_specifier, is_updating);
  }
}

/// `fix` leaves such an instance allowing any version.
fn is_in_a_star_group(instance: &Instance) -> bool {
  instance.preferred_semver_range_is(&SemverRange::Any)
}

/// Would writing `*` on every instance in a `*` semver group leave the others
/// to be judged against something else on the next run? They are not when one
/// of them will be written as the preferred version is, or all of them alike
/// with its version number. With no others, the group's own instances may still
/// be left to differ.
fn would_take_the_version_away(preferred: &Rc<Specifier>, dep: &DependencyCore, arena: &[Instance]) -> bool {
  let others: Vec<&Instance> = consumer_peers(dep, arena)
    .filter(|instance| !is_in_a_star_group(instance))
    .collect();
  let outcomes: Vec<Option<Rc<Specifier>>> = others.iter().map(|instance| what_it_will_be(instance)).collect();
  let one_has_it = outcomes.iter().flatten().any(|outcome| outcome.get_raw() == preferred.get_raw());
  let all_alike_on_its_version = written_alike(&outcomes).is_some_and(|outcome| outcome.has_same_version_number_as(preferred));
  let others_would_be_left_to_differ = !others.is_empty() && !one_has_it && !all_alike_on_its_version;
  // One which allows any version without naming one, such as `#semver:*`, is
  // left as it is, and so differs from whatever the rest are rewritten to.
  let one_stays_unnumbered = || {
    consumer_peers(dep, arena)
      .any(|instance| instance.descriptor.specifier.get_node_version().is_none() && follows_any_version(instance, preferred))
  };
  let a_definition_is_left_to_differ =
    || others.is_empty() && consumer_peers(dep, arena).any(loses_its_version) && only_definitions_without_a_version(dep, arena);
  names_a_version(preferred)
    && (others_would_be_left_to_differ || (others.is_empty() && one_stays_unnumbered()) || a_definition_is_left_to_differ())
}

/// Is `dep` defined in a catalog, and by no version number in any? A definition
/// is not rewritten to match the instances which use the dependency.
fn only_definitions_without_a_version(dep: &DependencyCore, arena: &[Instance]) -> bool {
  let mut definitions = dep.peers(arena).filter(|instance| instance.is_catalog_instance()).peekable();
  definitions.peek().is_some() && definitions.all(|instance| instance.descriptor.specifier.get_node_version().is_none())
}

/// The specifier they all have, when every one is known and written alike.
fn written_alike(outcomes: &[Option<Rc<Specifier>>]) -> Option<&Rc<Specifier>> {
  let first = outcomes.first()?.as_ref()?;
  let is_like_it = |outcome: &Option<Rc<Specifier>>| outcome.as_ref().is_some_and(|other| other.get_raw() == first.get_raw());
  outcomes.iter().all(is_like_it).then_some(first)
}

/// The specifier `fix` leaves a marked instance with, unless it is in a
/// conflict which `fix` cannot settle.
fn what_it_will_be(instance: &Instance) -> Option<Rc<Specifier>> {
  match *instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Conflict(_)) => None,
    InstanceState::Invalid(InvalidInstance::Unfixable(_)) => Some(Rc::clone(&instance.descriptor.specifier)),
    _ => instance.expected_specifier.borrow().clone(),
  }
}

/// The version group wins over a `*` semver group whose instances alone have
/// the version it prefers.
fn keep_it_in_star_groups(preferred: &Rc<Specifier>, dep: &DependencyCore, arena: &[Instance]) {
  let holders = consumer_peers(dep, arena)
    .filter(|instance| is_in_a_star_group(instance) && instance.descriptor.specifier.has_same_version_number_as(preferred));
  for instance in holders {
    debug!("{L4}its `*` semver group would leave nothing with the preferred semver version");
    if instance.already_equals(preferred) {
      instance.mark_valid(ValidInstance::IsHighestOrLowestSemverOverSemverRange, preferred);
    } else {
      instance.mark_fixable_or(
        FixableInstance::DiffersToHighestOrLowestSemver,
        UnfixableInstance::DiffersToHighestOrLowestSemverInConfigDependency,
        preferred,
      );
    }
  }
}

fn match_to_preferred_semver(instance: &Instance, preferred_specifier: &Rc<Specifier>, is_updating: bool) {
  if is_updating && matches!(instance.preferred_update_policy, Some(UpdatePolicy::Skip)) {
    debug!("{L4}updateGroup policy is Skip; mark as ignored");
    instance.mark_valid(ValidInstance::IsIgnored, &instance.descriptor.specifier);
    return;
  }
  if instance.is_written_as_unnumbered(preferred_specifier) {
    debug!("{L4}it is identical to the highest semver version, which has no version number");
    mark_unless_its_range_mismatches(instance, ValidInstance::IsHighestOrLowestSemver, 5);
    return;
  }
  if follows_any_version(instance, preferred_specifier) {
    debug!("{L4}it allows any version, as its semver group prefers");
    debug!("{L5}mark as satisfying the highest semver version");
    instance.mark_valid(ValidInstance::SatisfiesHighestOrLowestSemver, &instance.descriptor.specifier);
    return;
  }
  debug!("{L4}its version number (without a range):");
  let is_to_be_moved = !instance.descriptor.specifier.has_same_version_number_as(preferred_specifier)
    || allows_any_version_of_another_package(instance, preferred_specifier);
  if is_to_be_moved {
    debug!("{L5}differs to the highest semver version");
    debug!("{L6}mark as error");
    mark_to_be_moved(
      instance,
      FixableInstance::DiffersToHighestOrLowestSemver,
      UnfixableInstance::DiffersToHighestOrLowestSemverInConfigDependency,
      preferred_specifier,
      &THE_PREFERRED_VERSION,
    );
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
      mark_range_or_version_mismatch(instance, preferred_specifier);
    } else {
      instance.mark_conflict(THE_PREFERRED_VERSION.mismatch_conflicts.clone());
    }
  } else if instance.already_equals(preferred_specifier) {
    debug!("{L5}it is identical to the highest semver version");
    debug!("{L6}mark as valid");
    instance.mark_valid(ValidInstance::IsHighestOrLowestSemver, preferred_specifier);
  } else {
    debug!("{L5}it is different to the highest semver version");
    debug!("{L6}mark as error");
    instance.mark_fixable_or(
      FixableInstance::DiffersToHighestOrLowestSemver,
      UnfixableInstance::DiffersToHighestOrLowestSemverInConfigDependency,
      preferred_specifier,
    );
  }
}

/// Adding its semver group's range is only enough if the result is written as
/// the preferred specifier is. It may differ by more, such as by `workspace:`.
fn mark_range_or_version_mismatch(instance: &Instance, preferred_specifier: &Rc<Specifier>) {
  let with_its_range = its_specifier_with_preferred_range(instance);
  if with_its_range.get_raw() == preferred_specifier.get_raw() {
    instance.mark_fixable_or(
      FixableInstance::SemverRangeMismatch,
      UnfixableInstance::SemverRangeMismatchInConfigDependency,
      &with_its_range,
    );
  } else {
    instance.mark_fixable_or(
      FixableInstance::DiffersToHighestOrLowestSemver,
      UnfixableInstance::DiffersToHighestOrLowestSemverInConfigDependency,
      preferred_specifier,
    );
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
