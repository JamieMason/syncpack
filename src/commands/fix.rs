#[cfg(test)]
#[path = "fix_test.rs"]
mod fix_test;

use {
  crate::{
    commands::reporter::FixReporter,
    context::Context,
    disk::DiskIo,
    errors::SyncpackError,
    instance::{FixableInstance, Instance, InstanceIdx, InstanceState, InvalidInstance, Severity},
    specifier::Specifier,
    version_group::InstanceAction,
  },
  std::rc::Rc,
};

pub fn run<D: DiskIo>(mut ctx: Context, reporter: &dyn FixReporter, io: &D) -> Result<Context, SyncpackError> {
  let mut contains_unfixable_issues = false;
  let mut was_invalid = false;
  let strict = ctx.config.rcfile.strict;
  // Each instance to fix, and whether it is banned and so is removed
  let mut fix_actions: Vec<(InstanceIdx, bool)> = vec![];

  ctx
    .version_groups
    .iter()
    .filter(|group| !group.dependencies().is_empty() && !group.is_ignored())
    .for_each(|group| {
      let mut has_printed_group = false;
      group.get_sorted_dependencies(&ctx.config.cli.sort).for_each(|dependency| {
        let mut has_printed_dependency = false;
        // Most dependencies have nothing to fix and print nothing: find that
        // out before paying to sort their instances
        let mut has_fixes = false;
        for (_, instance) in dependency.get_instances(&ctx.instances) {
          match group.resolve_action(instance, strict) {
            InstanceAction::Render(Severity::Error) => contains_unfixable_issues = true,
            InstanceAction::Fix(_) => has_fixes = true,
            _ => {}
          }
        }
        if !has_fixes {
          return;
        }
        dependency
          .get_sorted_instances(&ctx.instances, &ctx.sources.all)
          .for_each(|(idx, instance)| {
            let action = group.resolve_action(instance, strict);
            // `Render(Error)` from non-fixable states (Unfixable, Conflict,
            // strict-Suspect, user-configured Error on Fixable) cannot be
            // auto-fixed in this pass.
            if matches!(action, InstanceAction::Render(Severity::Error)) {
              contains_unfixable_issues = true;
            }
            // Only `Fix(_)` instances are applied. `Render(Warn)` surfaces but
            // does not change state; `Skip` is silent.
            if !matches!(action, InstanceAction::Fix(_)) {
              return;
            }
            was_invalid = true;
            if !has_printed_group {
              reporter.on_group_header(&ctx, group);
              has_printed_group = true;
            }
            if !has_printed_dependency {
              reporter.on_dependency(&ctx, dependency, group.variant_label());
              has_printed_dependency = true;
            }
            reporter.on_instance(&ctx, instance, group.variant_label());
            fix_actions.push((idx, instance.is_banned()));
          });
      })
    });

  apply_fix_actions(&mut ctx, &fix_actions);

  if !ctx.config.cli.dry_run {
    ctx.disk.write_dirty(io, ctx.config.rcfile.indent.as_deref())?;
  }

  if contains_unfixable_issues {
    reporter.on_unfixable_warning();
  }

  if !contains_unfixable_issues && !was_invalid {
    reporter.on_no_issues();
  }

  if contains_unfixable_issues {
    Err(ctx.issues_found())
  } else {
    Ok(ctx)
  }
}

/// Apply the recorded fix actions in the order they were collected. An
/// instance which should use a catalog its dependency is missing from is
/// defined there first, so that an empty pnpm-workspace.yaml can be created
/// on the way through.
fn apply_fix_actions(ctx: &mut Context, actions: &[(InstanceIdx, bool)]) {
  for &(idx, is_banned) in actions {
    if let Some((catalog_name, winning_specifier)) = missing_catalog_definition(&ctx.instances[idx.0]) {
      ctx.define_in_catalog(idx, &catalog_name, &winning_specifier);
    }
    if is_banned {
      ctx.remove_instance(idx);
    } else {
      ctx.write_expected_specifier(idx);
    }
  }
}

/// The catalog this instance's dependency should be defined in and is not,
/// and the specifier to define it as.
fn missing_catalog_definition(instance: &Instance) -> Option<(String, Rc<Specifier>)> {
  match &*instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::MissingFromCatalog {
      catalog_name,
      winning_specifier,
    })) => Some((catalog_name.clone(), Rc::clone(winning_specifier))),
    _ => None,
  }
}
