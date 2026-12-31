use crate::{commands::ui, context::Context, errors::SyncpackError, version_group::InstanceAction};

#[cfg(test)]
#[path = "lint_test.rs"]
mod lint_test;

/// Run the lint command side effects
pub fn run(ctx: Context) -> Result<Context, SyncpackError> {
  let mut is_invalid = false;
  let strict = ctx.config.rcfile.strict;

  for group in &ctx.version_groups {
    let mut has_printed_group = false;
    for dependency in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      // Most dependencies are valid and print nothing: find that out before
      // paying to sort their instances
      let has_issues = dependency.get_instances(&ctx.instances).fold(false, |has_issues, (_, instance)| {
        !matches!(group.resolve_action(instance, strict), InstanceAction::Valid) || has_issues
      });
      if !has_issues {
        continue;
      }
      if !has_printed_group {
        ui::group::print_header(&ctx, group);
        has_printed_group = true;
      }
      ui::dependency::print(&ctx, dependency, group.variant_label());
      for (_, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
        let action = group.resolve_action(instance, strict);
        if matches!(action, InstanceAction::Valid) {
          continue;
        }
        if ctx.config.cli.show_instances {
          ui::instance::print(&ctx, instance);
        }
        is_invalid |= action.is_issue();
      }
    }
  }

  if is_invalid {
    Err(ctx.issues_found())
  } else {
    ui::util::print_no_issues_found();
    Ok(ctx)
  }
}
