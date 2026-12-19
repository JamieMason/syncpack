use crate::{
  commands::reporter::FormatReporter,
  context::Context,
  disk::{self, DiskIo},
  errors::SyncpackError,
  instance::Severity,
  source::Source,
};

pub fn run<D: DiskIo>(ctx: Context, reporter: &dyn FormatReporter, io: &D) -> Result<Context, SyncpackError> {
  if ctx.config.cli.check {
    check_formatting(ctx, reporter)
  } else {
    fix_formatting(ctx, reporter, io)
  }
}

fn check_formatting(ctx: Context, reporter: &dyn FormatReporter) -> Result<Context, SyncpackError> {
  let mut has_mismatches = false;
  let mut is_invalid = false;
  for source in ctx.sources.all.iter() {
    let Source::Package {
      file_idx,
      name,
      formatting_mismatches,
    } = source
    else {
      continue;
    };
    if formatting_mismatches.is_empty() {
      continue;
    }
    has_mismatches = true;
    is_invalid |= formatting_mismatches.iter().any(|mismatch| mismatch.severity != Severity::Warn);
    let file = &ctx.disk.package_json_files[*file_idx];
    reporter.on_package_header(&ctx, name, &file.filepath, formatting_mismatches.len());
    formatting_mismatches.iter().for_each(|mismatch| {
      let actual = file.contents.pointer(&mismatch.property_path);
      reporter.on_mismatch_unfixed(&ctx, name, &file.filepath, mismatch, actual);
    });
  }
  if !has_mismatches {
    reporter.on_no_issues();
  }
  if is_invalid { Err(ctx.issues_found()) } else { Ok(ctx) }
}

fn fix_formatting<D: DiskIo>(mut ctx: Context, reporter: &dyn FormatReporter, io: &D) -> Result<Context, SyncpackError> {
  let fix_targets = report_fixes(&ctx, reporter);
  let was_invalid = !fix_targets.is_empty();
  for (source_idx, file_idx) in fix_targets {
    apply_fixes(&mut ctx, source_idx, file_idx);
  }
  if !ctx.config.cli.dry_run {
    ctx.disk.write_dirty(io, ctx.config.rcfile.indent.as_deref())?;
  }
  if !was_invalid {
    reporter.on_no_issues();
  }
  Ok(ctx)
}

/// Report each package's mismatches as fixed, and return each package to
/// fix, as its position in `sources.all` and its file's in
/// `disk.package_json_files`, so the immutable borrow of sources ends before
/// they are fixed.
fn report_fixes(ctx: &Context, reporter: &dyn FormatReporter) -> Vec<(usize, usize)> {
  let mut fix_targets: Vec<(usize, usize)> = vec![];
  for (i, source) in ctx.sources.all.iter().enumerate() {
    let Source::Package {
      file_idx,
      name,
      formatting_mismatches,
    } = source
    else {
      continue;
    };
    if formatting_mismatches.is_empty() {
      continue;
    }
    let file = &ctx.disk.package_json_files[*file_idx];
    reporter.on_package_header(ctx, name, &file.filepath, formatting_mismatches.len());
    for mismatch in formatting_mismatches.iter() {
      reporter.on_mismatch_fixed(ctx, name, &file.filepath, mismatch);
    }
    fix_targets.push((i, *file_idx));
  }
  fix_targets
}

/// Drain the source's mismatches first, so no borrow of it is held while
/// its package.json is changed.
fn apply_fixes(ctx: &mut Context, source_idx: usize, file_idx: usize) {
  let mismatches = match &mut ctx.sources.all[source_idx] {
    Source::Package { formatting_mismatches, .. } => std::mem::take(formatting_mismatches),
    Source::PnpmYaml { .. } | Source::YarnRc => return,
  };
  let file = &mut ctx.disk.package_json_files[file_idx];
  let mut fixed = file.contents.clone();
  for mismatch in &mismatches {
    mismatch.apply_to(&mut fixed);
  }
  disk::set_prop(file, "/", fixed);
}
