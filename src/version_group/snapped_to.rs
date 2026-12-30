use {
  super::{
    Dependencies, DependencyCore, L1, L2, L5, L6, L7, Rule,
    alias_package_mismatch::package_it_installs,
    catalog::{mark_catalog_definition, referenced_catalog},
    local_package,
    preferred_range::{
      Wanted, allows_any_version_of_another_package, follows_any_version, its_own_specifier, mark_by_preferred_range, mark_to_be_moved,
      mark_unless_its_range_mismatches,
    },
  },
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{
      FixableInstance, Instance, InstanceIdx, InstanceState, InvalidInstance, SemverGroupAndVersionConflict, SuspectInstance,
      UnfixableInstance, ValidInstance,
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
  is_the_local_version: false,
};

fn get_target_entries<'a>(snap_to: &[SourceIdx], dep: &DependencyCore, all_instances: &'a [Instance]) -> Vec<&'a Instance> {
  let is_candidate = |instance: &&Instance| {
    *instance.descriptor.internal_name == *dep.internal_name
      && instance.descriptor.override_exemption.is_none()
      && !instance.is_missing_its_local_package()
      && !instance.will_be_removed()
  };
  let entries_in_package = |snapped_to_idx: &SourceIdx| {
    let in_package = |instance: &&Instance| instance.source_idx() == *snapped_to_idx;
    all_instances.iter().filter(is_candidate).filter(in_package).collect::<Vec<_>>()
  };
  snap_to
    .iter()
    .map(entries_in_package)
    .find(|entries| !entries.is_empty())
    .unwrap_or_default()
}

/// The entries of the target which could be meant for this follower. Its name
/// narrows them, which tells the members of a dependency group apart, and then
/// its dependency type. Either is passed over when no entry has it.
fn entries_for<'a>(follower: &Instance, entries: &[&'a Instance]) -> Vec<&'a Instance> {
  let of_its_name = narrowed(entries.to_vec(), |entry| entry.descriptor.name == follower.descriptor.name);
  narrowed(of_its_name, |entry| {
    entry.descriptor.dependency_type.name == follower.descriptor.dependency_type.name
  })
}

/// Those which match, or else all of them.
fn narrowed(entries: Vec<&Instance>, matches: impl Fn(&Instance) -> bool) -> Vec<&Instance> {
  let matching: Vec<&Instance> = entries.iter().copied().filter(|entry| matches(entry)).collect();
  if matching.is_empty() { entries } else { matching }
}

fn are_all_alike(specifiers: impl Iterator<Item = Rc<Specifier>>) -> bool {
  let mut written = specifiers.map(|specifier| specifier.get_raw().to_string());
  let first = written.next();
  written.all(|other| Some(other) == first)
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

/// The version this instance is judged against, when the entries which could
/// be meant for it all ask for one. An entry of the target is judged by what it
/// says now, not by what it will say. A relative path is given as this instance
/// would write it.
fn version_to_snap_to(instance: &Instance, entries: &[&Instance], ctx: &Context) -> Option<Rc<Specifier>> {
  let meant = entries_for(instance, entries);
  if !are_all_alike(meant.iter().map(|entry| specifier_of_target(entry))) {
    return None;
  }
  let is_one_of_them = meant.iter().any(|entry| std::ptr::eq(*entry, instance));
  if is_one_of_them {
    Some(Rc::clone(&instance.descriptor.specifier))
  } else {
    meant
      .first()
      .map(|entry| instance.as_written_here(&specifier_of_target(entry), entry, &ctx.sources.all, &ctx.disk))
  }
}

/// An instance of a `snapTo` group, and the entries of its target which could
/// be meant for it, at least one of which was asked about.
pub(super) struct Follower<'a> {
  idx: InstanceIdx,
  instance: &'a Instance,
  meant: Vec<&'a Instance>,
}

impl Follower<'_> {
  /// What `update` would write here, when it writes each of `outcomes` to the
  /// one of `targets` beside it. None unless every entry which could be meant
  /// for this instance would be left asking for the same.
  pub(super) fn outcome<'o>(&self, targets: &[&Instance], outcomes: &'o [Rc<Specifier>]) -> Option<&'o Rc<Specifier>> {
    let written_to = |entry: &&Instance| {
      let place = targets.iter().position(|target| std::ptr::eq(*target, *entry));
      place.map(|place| &outcomes[place])
    };
    let first = written_to(self.meant.first()?)?;
    let is_given_the_same = |entry: &&Instance| written_to(entry).is_some_and(|written| written.get_raw() == first.get_raw());
    self.meant.iter().all(is_given_the_same).then_some(first)
  }

  pub(super) fn instance(&self) -> &Instance {
    self.instance
  }

  /// Is it on the version it snaps to now?
  fn is_on_its_target_version(&self) -> bool {
    let Some(entry) = self.meant.first() else {
      return false;
    };
    are_all_alike(self.meant.iter().map(|entry| Rc::clone(&entry.descriptor.specifier)))
      && package_it_installs(self.instance) == package_it_installs(entry)
      && self
        .instance
        .descriptor
        .specifier
        .has_same_version_number_as(&entry.descriptor.specifier)
  }
}

/// The instances of every `snapTo` group which could snap to one of `targets`,
/// all of which are instances of one dependency.
fn snapping_to<'a>(targets: &[&'a Instance], ctx: &'a Context) -> Vec<Follower<'a>> {
  let arena = &ctx.instances;
  let Some(dependency) = targets.first().map(|target| &target.descriptor.internal_name) else {
    return vec![];
  };
  let is_asked_about = |entry: &&Instance| targets.iter().any(|target| std::ptr::eq(*target, *entry));
  let mut followers = vec![];
  for group in ctx.version_groups.iter() {
    let Rule::SnappedTo { snap_to } = group.rule() else {
      continue;
    };
    let Some(dep) = group.dependencies().get(&**dependency) else {
      continue;
    };
    // A local package decides instead of the snap target.
    if dep.get_local_specifier(arena).is_some() {
      continue;
    }
    let entries = get_target_entries(snap_to, dep, arena);
    let others = dep
      .get_instances(arena)
      .filter(|(_, instance)| instance.descriptor.override_exemption.is_none());
    for (idx, instance) in others {
      let meant = entries_for(instance, &entries);
      let is_one_of_them = meant.iter().any(|entry| std::ptr::eq(*entry, instance));
      if !is_one_of_them && meant.iter().any(is_asked_about) {
        followers.push(Follower { idx, instance, meant });
      }
    }
  }
  followers
}

/// Those which could snap to one of `targets` and are on its version now, so
/// would differ from it if `update` moved it without them.
pub(super) fn followers_on_their_version<'a>(targets: &[&'a Instance], ctx: &'a Context) -> Vec<Follower<'a>> {
  snapping_to(targets, ctx)
    .into_iter()
    .filter(Follower::is_on_its_target_version)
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
      visit_snap_target(dep, snap_to, ctx);
    }
  }
}

fn visit_snap_target(dep: &DependencyCore, snap_to: &[SourceIdx], ctx: &Context) {
  let arena = &ctx.instances;
  let entries = get_target_entries(snap_to, dep, arena);
  let Some(first_entry) = entries.first() else {
    debug!("{L2}no target version was found");
    let status = SuspectInstance::DependsOnMissingSnapTarget;
    for instance in dep.visit_peers(arena, 3) {
      instance.mark_suspect(status.clone());
    }
    return;
  };
  dep.set_expected_specifier(&specifier_of_target(first_entry));
  for instance in dep.visit_peers(arena, 3) {
    match version_to_snap_to(instance, &entries, ctx) {
      Some(snapped_to_specifier) => {
        debug!("{L2}a target version was found ({snapped_to_specifier:?})");
        visit_instance(instance, &snapped_to_specifier, ctx);
      }
      None => {
        debug!("{L5}the target lists different versions which could each be meant");
        instance.mark_suspect(SuspectInstance::DependsOnAmbiguousSnapTarget);
      }
    }
  }
}

fn visit_instance(instance: &Instance, snapped_to_specifier: &Rc<Specifier>, ctx: &Context) {
  if instance.is_a_definition_which_cannot_take(snapped_to_specifier) {
    return mark_catalog_definition(instance);
  }
  if let Some(catalog_name) = undefined_catalog_of(snapped_to_specifier, instance, ctx) {
    return target_an_undefined_catalog(instance, snapped_to_specifier, &catalog_name, ctx);
  }
  let is_unversioned_workspace = snapped_to_specifier.is_workspace_protocol() && snapped_to_specifier.get_node_version().is_none();
  if is_unversioned_workspace {
    return match_unversioned_workspace(instance, snapped_to_specifier);
  }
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

/// The catalog `specifier` names, when it lacks the instance's dependency and
/// `fix` is not going to add it.
fn undefined_catalog_of(specifier: &Specifier, instance: &Instance, ctx: &Context) -> Option<CatalogName> {
  let Specifier::Catalog(catalog) = specifier else {
    return None;
  };
  let catalog_name = ctx.catalog_strategy.resolve(catalog.name.as_deref());
  let name = &instance.descriptor.name;
  let is_defined = instance.is_catalog_instance()
    || ctx.catalogs_defining(name).contains(&catalog_name)
    || ctx.entries_to_add.contains_key(&(catalog_name.clone(), name.clone()));
  (!is_defined).then_some(catalog_name)
}

/// Writing the target's `catalog:` would leave it naming nothing.
fn target_an_undefined_catalog(instance: &Instance, snapped_to_specifier: &Rc<Specifier>, catalog_name: &CatalogName, ctx: &Context) {
  if referenced_catalog(instance, ctx).as_ref() == Some(catalog_name) {
    debug!("{L5}it names catalog '{catalog_name}', which lacks it");
    instance.mark_suspect(SuspectInstance::DependsOnMissingCatalogDefinition);
  } else {
    debug!("{L5}the target names catalog '{catalog_name}', which lacks it");
    instance.mark_unfixable_expecting(UnfixableInstance::DiffersToSnapTargetAndMissingFromCatalog, snapped_to_specifier);
  }
}

/// A `workspace:` target with no version has nothing for a semver group to
/// write its range on, so it wins over the group, as a pin does.
fn match_unversioned_workspace(instance: &Instance, snapped_to_specifier: &Rc<Specifier>) {
  if !instance.already_equals(snapped_to_specifier) {
    debug!("{L5}it differs to the target, which has no version number");
    instance.mark_fixable_or(
      FixableInstance::DiffersToSnapTarget,
      UnfixableInstance::DiffersToSnapTargetInConfigDependency,
      snapped_to_specifier,
    );
  } else if instance.goes_against_its_semver_group() {
    debug!("{L5}it is identical to the target, whatever its semver group asks");
    instance.mark_valid(ValidInstance::IsIdenticalToSnapTargetOverSemverRange, snapped_to_specifier);
  } else {
    debug!("{L5}it is identical to the target");
    instance.mark_valid(ValidInstance::IsIdenticalToSnapTarget, snapped_to_specifier);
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
    UnfixableInstance::DiffersToSnapTargetInConfigDependency,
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
    instance.mark_fixable_or(
      FixableInstance::DiffersToSnapTarget,
      UnfixableInstance::DiffersToSnapTargetInConfigDependency,
      snapped_to_specifier,
    );
  }
}
