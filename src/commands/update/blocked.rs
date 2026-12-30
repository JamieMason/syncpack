//! The newer versions of what a config dependency holds, which `update` lists
//! but cannot apply.

use crate::{
  commands::ui,
  context::Context,
  instance::{Instance, InstanceState, InvalidInstance, UnfixableInstance},
  version_group::{DependencyCore, VersionGroup},
};

/// A dependency with entries `update` cannot write
pub struct BlockedDependency<'a> {
  pub group: &'a VersionGroup,
  pub dependency: &'a DependencyCore,
  pub instances: Vec<&'a Instance>,
}

pub fn blocked_updates(ctx: &Context) -> Vec<BlockedDependency<'_>> {
  ctx
    .version_groups
    .iter()
    .flat_map(|group| {
      group
        .get_sorted_dependencies(&ctx.config.cli.sort)
        .map(move |dependency| (group, dependency))
    })
    .filter_map(|(group, dependency)| {
      let instances: Vec<&Instance> = dependency
        .get_sorted_instances(&ctx.instances, &ctx.sources.all)
        .map(|(_, instance)| instance)
        .filter(|instance| has_a_newer_version_it_cannot_take(instance))
        .collect();
      (!instances.is_empty()).then_some(BlockedDependency {
        group,
        dependency,
        instances,
      })
    })
    .collect()
}

fn has_a_newer_version_it_cannot_take(instance: &Instance) -> bool {
  matches!(
    *instance.state.borrow(),
    InstanceState::Invalid(InvalidInstance::Unfixable(
      UnfixableInstance::DiffersToNpmRegistryInConfigDependency
    ))
  )
}

/// Print them as `lint` prints issues, always with their instances, which say
/// where each entry is
pub fn print(ctx: &Context, blocked: &[BlockedDependency]) {
  let mut printed_group = None;
  for entry in blocked {
    let label = entry.group.variant_label();
    if printed_group != Some(std::ptr::from_ref(entry.group)) {
      ui::group::print_header(ctx, entry.group);
      printed_group = Some(std::ptr::from_ref(entry.group));
    }
    ui::dependency::print(ctx, entry.dependency, label);
    entry.instances.iter().for_each(|instance| ui::instance::print(ctx, instance));
  }
}
