use {
  super::{Dependencies, L1, L2, L3, L4, L5, catalog_hold::CatalogHold, highest_eligible_for, sort_updates_desc},
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    rcfile::update_group::UpdatePolicy,
    registry::updates::RegistryUpdates,
    semver_range::SemverRange,
    specifier::update_target::UpdateTarget,
  },
  log::debug,
  std::rc::Rc,
};

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit catalog defs version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let sorted_desc = registry_updates
      .as_ref()
      .filter(|_| !dep.has_local_dependency(arena))
      .and_then(|r| r.updates_by_internal_name.get(&dep.internal_name))
      .map(|updates| sort_updates_desc(updates));
    for &idx in &dep.instances {
      let instance = &arena[idx.0];
      let def_specifier = &instance.descriptor.specifier;
      debug!("{L2}visit instance '{}' ({def_specifier:?})", instance.id);

      let effective_target = match &instance.preferred_update_policy {
        Some(UpdatePolicy::UpTo(t)) => Some(ctx.config.cli.target.stricter(*t)),
        Some(UpdatePolicy::Skip) => None,
        None => Some(ctx.config.cli.target),
      };
      let target = effective_target.filter(|_| !instance.is_alias_of_another_package()).and_then(|t| {
        let updates = sorted_desc.as_deref()?;
        let hold = CatalogHold::of(instance, ctx);
        pick_outdated_target(instance, &updates_it_can_take(instance, updates, &hold), hold.limit(t))
      });

      if let Some(target) = target {
        debug!("{L3}an eligible registry update applies; mark as DiffersToNpmRegistry ({target:?})");
        instance.mark_fixable_or(
          FixableInstance::DiffersToNpmRegistry,
          UnfixableInstance::DiffersToNpmRegistryInConfigDependency,
          &target,
        );
        dep.set_expected_specifier(&target);
      } else if instance.must_match_preferred_semver_range() && !instance.matches_preferred_semver_range() {
        // a semver group prefers a range different to the def's actual range
        if let Some(corrected) = instance.get_specifier_with_preferred_semver_range() {
          debug!("{L3}semver group prefers a different range; mark as SemverRangeMismatch ({corrected:?})");
          instance.mark_fixable_or(
            FixableInstance::SemverRangeMismatch,
            UnfixableInstance::SemverRangeMismatchInConfigDependency,
            &corrected,
          );
          dep.set_expected_specifier(&corrected);
        } else {
          debug!("{L3}semver group's preferred range cannot be applied to this specifier; mark as catalog definition");
          instance.mark_valid(ValidInstance::IsCatalogDefinition, def_specifier);
          dep.set_expected_specifier(def_specifier);
        }
      } else {
        debug!("{L3}mark as catalog definition");
        instance.mark_valid(ValidInstance::IsCatalogDefinition, def_specifier);
        dep.set_expected_specifier(def_specifier);
      }
    }
  }
}

/// Find the highest eligible registry update for a catalog def's actual
/// specifier and apply the def's existing semver range to it. Returns `None`
/// when no update is eligible or the new specifier can't be reconstructed.
fn pick_outdated_target(
  instance: &Instance,
  sorted_desc: &[Rc<crate::specifier::Specifier>],
  target: UpdateTarget,
) -> Option<Rc<crate::specifier::Specifier>> {
  let actual_specifier = &instance.descriptor.specifier;
  let highest_update = highest_eligible_for(sorted_desc, actual_specifier, &target)?;
  debug!("{L4}an eligible update {highest_update:?} is available");
  written_as(instance, highest_update)
}

/// The registry versions which the entry could be given and still leave what
/// reads it valid.
fn updates_it_can_take(
  instance: &Instance,
  updates: &[Rc<crate::specifier::Specifier>],
  hold: &CatalogHold,
) -> Vec<Rc<crate::specifier::Specifier>> {
  updates
    .iter()
    .filter(|update| written_as(instance, update).is_some_and(|written| hold.allows(&written)))
    .cloned()
    .collect()
}

/// `update` as the entry would write it, with the range it has or is asked for.
fn written_as(instance: &Instance, update: &Rc<crate::specifier::Specifier>) -> Option<Rc<crate::specifier::Specifier>> {
  let actual_specifier = &instance.descriptor.specifier;
  let range = instance
    .preferred_semver_range
    .clone()
    .or_else(|| actual_specifier.get_semver_range())
    .unwrap_or(SemverRange::Exact);
  let update_version = update.get_node_version()?;
  let with_updated_version = actual_specifier.with_node_version(&update_version)?;
  let with_preferred_range = with_updated_version.with_range(&range)?;
  debug!("{L5}with semver range applied update becomes {with_preferred_range:?}");
  Some(with_preferred_range)
}
