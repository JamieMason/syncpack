//! Find and apply updates from the npm registry.
//!
//! - `run` (this file) shows the updates which were found, asks which to apply when `--interactive`, and writes those to disk.
//! - `rows` is the table of updates which is shown.
//! - `blocked` lists newer versions of entries in config dependencies.
//! - `failures` is what is said about the lookups which went wrong.

use {
  crate::{
    cli::Cli,
    commands::ui::{self, update_row},
    context::Context,
    disk::DiskIo,
    errors::SyncpackError,
    instance::InstanceIdx,
    registry::updates::RegistryUpdates,
    tui::{Tui, TuiReadiness, UpdateRow},
  },
  log::{Level, info, log, warn},
  std::borrow::Cow,
};

mod blocked;
mod failures;
mod rows;
#[cfg(test)]
#[path = "update_test.rs"]
mod update_test;

pub use {
  blocked::blocked_updates,
  failures::{is_auth_failure, render_failures, render_untimed_hosts, render_warnings},
  rows::{build_update_rows, filter_rows_for_display},
};

pub fn run<D: DiskIo>(mut ctx: Context, registry_updates: RegistryUpdates, io: &D, tui: &dyn Tui) -> Result<Context, SyncpackError> {
  print(&render_warnings(&ctx.config_warnings));
  print(&render_untimed_hosts(&registry_updates.untimed_hosts));
  let failures = render_failures(&registry_updates.failed, &ctx.registry_config, ctx.package_manager());
  let auth_failed = registry_updates.failed.iter().any(|failure| is_auth_failure(&failure.reason));
  let rows = build_update_rows(&ctx, &registry_updates, update_row::unix_now());
  let was_outdated = !rows.is_empty();
  let nothing_checked = !registry_updates.failed.is_empty() && registry_updates.updates_by_internal_name.is_empty();

  let rows_to_apply = match choose_rows_to_apply(&ctx.config.cli, &rows, tui) {
    Ok(rows_to_apply) => rows_to_apply,
    Err(cancelled) => {
      print(&failures);
      return Err(cancelled);
    }
  };

  let rows_to_show = rows_to_apply.rows_to_show(&rows);
  update_row::render_rows(&rows_to_show, None);
  update_row::render_summary(update_row::count_diffs(&rows_to_show));
  let blocked = blocked_updates(&ctx);
  if !blocked.is_empty() {
    info!(" ");
    blocked::print(&ctx, &blocked);
  }
  let was_outdated = was_outdated || !blocked.is_empty();

  for idx in rows_to_apply.instances(&rows) {
    ctx.write_expected_specifier(idx);
  }

  if !failures.is_empty() {
    info!(" ");
    print(&failures);
  } else if !was_outdated {
    ui::util::print_no_issues_found();
  }

  if !ctx.config.cli.check && !ctx.config.cli.dry_run {
    ctx.disk.write_dirty(io, ctx.config.rcfile.indent.as_deref())?;
  }

  // An auth failure wins over `--check` finding updates, as fixing it can reveal more
  match (auth_failed, ctx.config.cli.check && (was_outdated || nothing_checked)) {
    (true, _) => Err(SyncpackError::RegistryAuthFailed),
    (false, true) => Err(SyncpackError::IssuesFound),
    (false, false) => Ok(ctx),
  }
}

/// Which rows of the table of updates are written to disk.
enum RowsToApply {
  /// None: there is nothing to update, `--check` only reports, or
  /// `--interactive` could not ask.
  None,
  All,
  /// Those the user picked with `--interactive`, by position in the table.
  Picked(Vec<usize>),
}

impl RowsToApply {
  /// The rows of the table to print: all of them, unless the user picked
  /// some, when only those are printed.
  fn rows_to_show<'a>(&self, rows: &'a [UpdateRow]) -> Cow<'a, [UpdateRow]> {
    match self {
      Self::None | Self::All => Cow::Borrowed(rows),
      Self::Picked(picked) => {
        let is_picked: Vec<bool> = (0..rows.len()).map(|row_idx| picked.contains(&row_idx)).collect();
        Cow::Owned(filter_rows_for_display(rows, &is_picked))
      }
    }
  }

  /// Every instance in the rows to apply.
  fn instances(&self, rows: &[UpdateRow]) -> Vec<InstanceIdx> {
    let rows_to_apply: Vec<&UpdateRow> = match self {
      Self::None => vec![],
      Self::All => rows.iter().collect(),
      Self::Picked(picked) => picked.iter().map(|&row_idx| &rows[row_idx]).collect(),
    };
    rows_to_apply
      .into_iter()
      .flat_map(|row| row.instance_indices.iter().copied())
      .collect()
  }
}

/// Decide which rows to apply, asking the user when `--interactive`. An
/// error if the user cancels.
fn choose_rows_to_apply(cli: &Cli, rows: &[UpdateRow], tui: &dyn Tui) -> Result<RowsToApply, SyncpackError> {
  if rows.is_empty() || cli.check {
    return Ok(RowsToApply::None);
  }
  if !cli.interactive {
    return Ok(RowsToApply::All);
  }
  match tui.readiness(rows.len()) {
    TuiReadiness::Ready { cols, rows: terminal_rows } => tui
      .pick(rows, cols, terminal_rows)
      .map(|picked| RowsToApply::Picked(picked.into_iter().filter(|&row_idx| row_idx < rows.len()).collect()))
      .ok_or(SyncpackError::Cancelled),
    TuiReadiness::Empty => Ok(RowsToApply::None),
    TuiReadiness::NotTty => {
      warn!("--interactive requires a TTY");
      Ok(RowsToApply::None)
    }
    TuiReadiness::CannotMeasure => {
      warn!("--interactive cannot measure terminal size");
      Ok(RowsToApply::None)
    }
    TuiReadiness::TooSmall { min_cols, min_rows, .. } => {
      warn!("--interactive needs at least {min_rows} rows and {min_cols} columns");
      Ok(RowsToApply::None)
    }
  }
}

fn print(lines: &[(Level, String)]) {
  lines.iter().for_each(|(level, line)| log!(*level, "{line}"));
}
