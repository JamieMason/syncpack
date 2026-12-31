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
  // SnappedTo and sameMinor groups follow where `fix` or `update` will put
  // instances in other groups, so every other group is visited and resolved
  // first.
  let (followers, others): (Vec<_>, Vec<_>) = ctx
    .version_groups
    .iter()
    .partition(|group| matches!(group.rule(), Rule::SnappedTo { .. } | Rule::SameMinor { .. }));
  // Catalog entries go before the rest, which can be judged by what an entry
  // in another group will say.
  let (with_entries, without_entries): (Vec<_>, Vec<_>) =
    others.into_iter().partition(|group| group.judges_a_catalog_entry(&ctx.instances));
  visit_and_resolve(ctx, &with_entries, registry_updates);
  visit_and_resolve(ctx, &without_entries, registry_updates);
  // Only now is it settled which entries `fix` will leave something reading
  let judging_by_readers: Vec<&VersionGroup> = with_entries
    .iter()
    .copied()
    .filter(|group| group.rule().leaves_out_unread_entries())
    .collect();
  visit_and_resolve(ctx, &judging_by_readers, registry_updates);
  // A follower can follow an instance of another, or of its own group. The
  // first pass settles the targets they judge themselves, and each one after it
  // settles one more link of a chain.
  for _ in 0..=followers.len() {
    visit_and_resolve(ctx, &followers, registry_updates);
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
