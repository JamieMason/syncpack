use {
  super::{Dependencies, L1, L2, L3, L4, highest_eligible_for, read_only, sort_updates_desc},
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, ValidInstance},
    rcfile::update_group::UpdatePolicy,
    registry::updates::RegistryUpdates,
    semver_range::SemverRange,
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
  if instance.is_read_only {
    return read_only::mark_entry_valid(instance, 3);
  }
  let can_update = is_updating && !instance.is_local_instance && !instance.is_left_out_of_updates(ctx.config.cli.filters.as_ref());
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
  let Some(highest_update) = sorted_desc.and_then(|sorted_desc| highest_eligible_for(sorted_desc, actual_specifier, &effective)) else {
    return false;
  };
  debug!("{L3}an eligible update {highest_update:?} is available");
  let Some(with_preferred_range) = update_with_preferred_range(instance, highest_update) else {
    return false;
  };
  debug!("{L4}with semver group applied update becomes {with_preferred_range:?}");
  instance.mark_fixable(FixableInstance::DiffersToNpmRegistry, &with_preferred_range);
  true
}

/// The version of `update`, written with the range of the instance's semver
/// group, else its own range.
fn update_with_preferred_range(instance: &Instance, update: &Rc<Specifier>) -> Option<Rc<Specifier>> {
  let actual_specifier = &instance.descriptor.specifier;
  let range = &instance
    .preferred_semver_range
    .clone()
    .or_else(|| actual_specifier.get_semver_range())
    .unwrap_or(SemverRange::Exact);
  let update_version = update.get_node_version()?;
  actual_specifier.with_node_version(&update_version)?.with_range(range)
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
    instance.mark_fixable(FixableInstance::SemverRangeMismatch, &corrected);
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
