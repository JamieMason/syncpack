use {
  super::{
    Dependencies, L1, L2, L3, L4,
    catalog_hold::CatalogHold,
    highest_eligible_for,
    registry_updates::{can_all_follow, written_on},
    snapped_to, sort_updates_desc,
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    rcfile::update_group::UpdatePolicy,
    registry::updates::RegistryUpdates,
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "semver_range_only_test.rs"]
mod semver_range_only_test;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit semver range only version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let sorted_desc = registry_updates
      .as_ref()
      .filter(|_| !dep.has_local_dependency(arena))
      .and_then(|r| r.updates_by_internal_name.get(&dep.internal_name))
      .map(|u| sort_updates_desc(u));
    for &idx in &dep.instances {
      visit_instance(&arena[idx.0], ctx, registry_updates.is_some(), sorted_desc.as_deref());
    }
  }
}

fn visit_instance(instance: &Instance, ctx: &Context, is_updating: bool, sorted_desc: Option<&[Rc<Specifier>]>) {
  debug!("{L2}visit instance '{}' ({:?})", instance.id, instance.descriptor.specifier);
  let can_update = is_updating
    && !instance.is_local_instance
    && !instance.is_alias_of_another_package()
    && instance.exemption_from_updates(ctx.config.cli.filters.as_ref()).is_none();
  if can_update && marked_by_update_policy(instance, ctx, sorted_desc) {
    return;
  }
  if marked_with_preferred_range(instance) {
    return;
  }
  mark_matching(instance);
}

/// Mark the instance ignored when its update group skips it, or with the
/// highest update its update target allows. Returns whether it was marked.
fn marked_by_update_policy(instance: &Instance, ctx: &Context, sorted_desc: Option<&[Rc<Specifier>]>) -> bool {
  let actual_specifier = &instance.descriptor.specifier;
  let effective = match &instance.preferred_update_policy {
    Some(UpdatePolicy::Skip) => {
      debug!("{L3}updateGroup policy is Skip; mark as ignored");
      instance.mark_valid(ValidInstance::IsIgnored, actual_specifier);
      return true;
    }
    Some(UpdatePolicy::UpTo(t)) => ctx.config.cli.target.stricter(*t),
    None => ctx.config.cli.target,
  };
  let hold = CatalogHold::of(instance, ctx);
  let effective = hold.limit(effective);
  let followers = snapped_to::followers_on_their_version(&[instance], ctx);
  // The highest it can take along with all which snap to it.
  let offered = sorted_desc.into_iter().flatten().find_map(|version| {
    highest_eligible_for(std::slice::from_ref(version), actual_specifier, &effective)?;
    written_on(instance, version).filter(|moved| {
      hold.allows(moved) && can_all_follow(&followers, version, &[instance], std::slice::from_ref(moved), ctx.config.cli.target)
    })
  });
  let Some(offered) = offered else {
    return false;
  };
  debug!("{L4}with semver group applied update becomes {offered:?}");
  instance.mark_fixable_or(
    FixableInstance::DiffersToNpmRegistry,
    UnfixableInstance::DiffersToNpmRegistryInConfigDependency,
    &offered,
  );
  true
}

/// Mark the instance fixable when its semver group prefers another range.
/// Returns whether it was marked.
fn marked_with_preferred_range(instance: &Instance) -> bool {
  if instance.must_match_preferred_semver_range()
    && !instance.matches_preferred_semver_range()
    && instance.descriptor.specifier.get_node_version().is_some()
    && let Some(corrected) = instance.get_specifier_with_preferred_semver_range()
  {
    debug!("{L3}semver group prefers a different range; mark as SemverRangeMismatch ({corrected:?})");
    instance.mark_fixable_or(
      FixableInstance::SemverRangeMismatch,
      UnfixableInstance::SemverRangeMismatchInConfigDependency,
      &corrected,
    );
    return true;
  }
  false
}

fn mark_matching(instance: &Instance) {
  let actual_specifier = &instance.descriptor.specifier;
  if instance.is_local_instance {
    debug!("{L3}local instance is valid");
    instance.mark_valid(ValidInstance::IsLocalAndValid, actual_specifier);
  } else {
    debug!("{L3}matches semver group");
    instance.mark_valid(ValidInstance::MatchesSemverGroup, actual_specifier);
  }
}
