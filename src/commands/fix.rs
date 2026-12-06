#[cfg(test)]
#[path = "fix_test.rs"]
mod fix_test;

use {
  crate::{
    catalog_name::CatalogName,
    commands::reporter::FixReporter,
    context::Context,
    disk::DiskIo,
    errors::SyncpackError,
    instance::{FixableInstance, Instance, InstanceIdx, InstanceState, InvalidInstance},
    specifier::Specifier,
  },
  std::rc::Rc,
};

pub fn run<D: DiskIo>(mut ctx: Context, reporter: &dyn FixReporter, io: &D) -> Result<Context, SyncpackError> {
  let found = find_and_report_fixes(&ctx, reporter);

  let has_unfixable_issues = found.has_unfixable_issues | apply_fix_actions(&mut ctx, &found.fixes);

  if !ctx.config.cli.dry_run {
    ctx.disk.write_dirty(io, ctx.config.rcfile.indent.as_deref())?;
  }

  if has_unfixable_issues {
    reporter.on_unfixable_warning();
  } else if found.fixes.is_empty() {
    reporter.on_no_issues();
  }

  if has_unfixable_issues { Err(ctx.issues_found()) } else { Ok(ctx) }
}

/// What `fix` found to do in the project.
struct Found {
  /// Each instance to fix, and whether it is banned and so is removed.
  /// Apply-time dispatch reads `instance.descriptor.source_idx`; no
  /// SourceIdx is duplicated into the action tuple.
  fixes: Vec<(InstanceIdx, bool)>,
  /// Whether any instance is wrong in a way which cannot be fixed here:
  /// `Render(Error)` from non-fixable states (Unfixable, Conflict,
  /// strict-Suspect, user-configured Error on Fixable).
  has_unfixable_issues: bool,
}

/// Find every instance to fix, reporting each under its group and
/// dependency. Only `Fix(_)` instances are applied: `Render(Warn)` surfaces
/// but does not change state, and `Skip` is silent.
fn find_and_report_fixes(ctx: &Context, reporter: &dyn FixReporter) -> Found {
  let strict = ctx.config.rcfile.strict;
  let mut found = Found {
    fixes: vec![],
    has_unfixable_issues: false,
  };
  let fixable_groups = ctx
    .version_groups
    .iter()
    .filter(|group| !group.dependencies().is_empty() && !group.is_ignored());

  for group in fixable_groups {
    let mut has_printed_group = false;
    for dependency in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      // Most dependencies have nothing to fix and print nothing: find that
      // out before paying to sort their instances
      let mut has_fixes = false;
      for (_, instance) in dependency.get_instances(&ctx.instances) {
        let action = group.resolve_action(instance, strict);
        found.has_unfixable_issues |= action.is_unfixable();
        has_fixes |= action.is_fix();
      }
      if !has_fixes {
        continue;
      }
      if !has_printed_group {
        reporter.on_group_header(ctx, group);
        has_printed_group = true;
      }
      reporter.on_dependency(ctx, dependency, group.variant_label());
      let instances_to_fix = dependency
        .get_sorted_instances(&ctx.instances, &ctx.sources.all)
        .filter(|(_, instance)| group.resolve_action(instance, strict).is_fix());
      for (idx, instance) in instances_to_fix {
        reporter.on_instance(ctx, instance, group.variant_label());
        found.fixes.push((idx, instance.is_banned()));
      }
    }
  }
  found
}

/// Apply the recorded fix actions in the order they were collected. An
/// instance which should use a catalog its dependency is missing from is
/// defined there first, so that an empty pnpm-workspace.yaml can be created
/// on the way through. An instance whose catalog has no file to be defined
/// in is left as it is, and reported by returning true.
fn apply_fix_actions(ctx: &mut Context, actions: &[(InstanceIdx, bool)]) -> bool {
  let mut has_unfixable_catalogs = false;
  for &(idx, is_banned) in actions {
    if let Some((catalog_name, winning_specifier)) = missing_catalog_definition(&ctx.instances[idx.0])
      && !ctx.define_in_catalog(idx, &catalog_name, &winning_specifier)
    {
      has_unfixable_catalogs = true;
      continue;
    }
    if is_banned {
      ctx.remove_instance(idx);
    } else {
      ctx.write_expected_specifier(idx);
    }
  }
  has_unfixable_catalogs
}

/// The catalog this instance's dependency should be defined in and is not,
/// and the specifier to define it as.
fn missing_catalog_definition(instance: &Instance) -> Option<(CatalogName, Rc<Specifier>)> {
  match &*instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::MissingFromCatalog {
      catalog_name,
      winning_specifier,
    })) => Some((catalog_name.clone(), Rc::clone(winning_specifier))),
    _ => None,
  }
}
