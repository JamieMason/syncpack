mod catalogs_after_fix;
pub mod proposed_entries;
mod removed_definitions;

use {
  crate::{
    context::Context,
    registry::updates::RegistryUpdates,
    version_group::{Rule, VersionGroup},
  },
  catalogs_after_fix::judge_catalogs_as_fix_leaves_them,
};

/// Assign an `InstanceState` to every instance via each version group's
/// `visit()`, and an `instance.severity` so reporters, JSON output and test
/// assertions can read it without re-invoking the resolver. Takes ownership of
/// `Context` and returns it.
pub fn visit_packages(mut ctx: Context, registry_updates: &Option<RegistryUpdates>) -> Context {
  match registry_updates {
    // `update` adds no catalog entries and removes none
    Some(_) => visit_every_group(&ctx, registry_updates),
    None => judge_catalogs_as_fix_leaves_them(&mut ctx, |ctx| visit_every_group(ctx, registry_updates)),
  }
  ctx
}

fn visit_every_group(ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
  // SnappedTo groups follow where `fix` or `update` will put the instances
  // they snap to, so every other group is visited and resolved first.
  let (snapped_to, others): (Vec<_>, Vec<_>) = ctx
    .version_groups
    .iter()
    .partition(|group| matches!(group.rule(), Rule::SnappedTo { .. }));
  visit_and_resolve(ctx, &others, registry_updates);
  // One of them can snap to an instance of another, or of its own. The first
  // pass settles the targets they judge themselves, and each one after it
  // settles one more link of a chain.
  for _ in 0..=snapped_to.len() {
    visit_and_resolve(ctx, &snapped_to, registry_updates);
  }
}

/// Judge every instance of the groups, then decide what each command does with
/// it.
fn visit_and_resolve(ctx: &Context, groups: &[&VersionGroup], registry_updates: &Option<RegistryUpdates>) {
  for group in groups {
    group.visit(ctx, registry_updates);
  }
  let strict = ctx.config.rcfile.strict;
  for group in groups {
    for dep in group.dependencies().values() {
      for &idx in &dep.instances {
        group.resolve_action(&ctx.instances[idx.0], strict);
      }
    }
  }
}
