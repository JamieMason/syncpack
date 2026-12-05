use crate::{
  commands::ui::{self, instance_lines::InstanceLines},
  context::Context,
  errors::SyncpackError,
  instance::Severity,
  logger::info_line,
  version_group::InstanceAction,
};

#[cfg(test)]
#[path = "list_test.rs"]
mod list_test;

/// Print every version group, the dependencies in it and, with
/// `--show instances`, the instances of each dependency.
pub fn run(ctx: Context) -> Result<Context, SyncpackError> {
  let mut is_invalid = false;
  let strict = ctx.config.rcfile.strict;
  let show_instances = ctx.config.cli.show_instances;
  let mut instance_lines = show_instances.then(|| InstanceLines::new(&ctx));
  let visible_groups = ctx
    .version_groups
    .iter()
    .filter(|group| !group.is_ignored() || ctx.config.cli.show_ignored);

  for group in visible_groups {
    ui::group::print_header(&ctx, group);
    for dependency in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      ui::dependency::print(&ctx, dependency, group.variant_label());
      if let Some(instance_lines) = &mut instance_lines {
        instance_lines.next_dependency();
      }
      // The order of the instances only shows if their lines are printed
      for (_, instance) in dependency.get_instances_sorted_if(show_instances, &ctx.instances, &ctx.sources.all) {
        let action = group.resolve_action(instance, strict);
        if let Some(instance_lines) = &mut instance_lines {
          match instance_lines.line(instance) {
            Some(line) => info_line!("{line}"),
            // An unknown state is a bug, which this reports and stops at
            None => ui::instance::print(&ctx, instance),
          }
        }
        if matches!(action, InstanceAction::Render(Severity::Error) | InstanceAction::Fix(_)) {
          is_invalid = true;
        }
      }
    }
  }

  if !is_invalid {
    ui::util::print_no_issues_found();
  }

  if is_invalid { Err(ctx.issues_found()) } else { Ok(ctx) }
}
