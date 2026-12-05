use {
  crate::{
    context::Context,
    parallel::par_map,
    rcfile::Rcfile,
    source::{FormatMismatch, FormatMismatchVariant::*, Source},
  },
  serde_json::Value,
};

mod format;

#[cfg(test)]
#[path = "visit_formatting_test.rs"]
mod visit_formatting_test;

/// Fewest package.json files worth giving a thread of their own.
const MIN_FILES_PER_THREAD: usize = 16;

pub fn visit_formatting(mut ctx: Context) -> Context {
  let rcfile = &ctx.config.rcfile;
  let files = &ctx.disk.package_json_files;
  // How one package.json should be formatted depends on that file and the
  // config alone, so each is checked on one of several threads. The results
  // are in source order.
  let mismatches_by_source: Vec<Vec<FormatMismatch>> = par_map(&ctx.sources.all, MIN_FILES_PER_THREAD, |source| match source {
    Source::Package { file_idx, .. } => get_mismatches(rcfile, &files[*file_idx].contents),
    Source::PnpmYaml => vec![],
  });
  for (source, mismatches) in ctx.sources.all.iter_mut().zip(mismatches_by_source) {
    if let Source::Package { formatting_mismatches, .. } = source {
      formatting_mismatches.extend(mismatches);
    }
  }
  ctx
}

/// Every way in which a package.json is not formatted as the config asks,
/// in the order they are reported and fixed.
fn get_mismatches(rcfile: &Rcfile, contents: &Value) -> Vec<FormatMismatch> {
  let mut mismatches: Vec<FormatMismatch> = Vec::new();
  if (rcfile.sort_packages || !rcfile.sort_first.is_empty())
    && let Some(expected) = format::get_sorted_first(rcfile, contents)
  {
    mismatches.push(FormatMismatch {
      expected,
      property_path: "/".to_string(),
      variant: PackagePropertiesAreNotSorted,
    });
  }
  if rcfile.format_bugs
    && let Some(expected) = format::get_formatted_bugs(contents)
  {
    mismatches.push(FormatMismatch {
      expected,
      property_path: "/bugs".to_string(),
      variant: BugsPropertyIsNotFormatted,
    });
  }
  if rcfile.format_repository
    && let Some(expected) = format::get_formatted_repository(contents)
  {
    mismatches.push(FormatMismatch {
      expected,
      property_path: "/repository".to_string(),
      variant: RepositoryPropertyIsNotFormatted,
    });
  }
  if !rcfile.sort_exports.is_empty()
    && let Some(expected) = format::get_sorted_exports(rcfile, contents)
  {
    mismatches.push(FormatMismatch {
      expected,
      property_path: "/exports".to_string(),
      variant: ExportsPropertyIsNotSorted,
    });
  }
  if !rcfile.sort_az.is_empty() {
    for key in rcfile.sort_az.iter() {
      if let Some(expected) = format::get_sorted_az(key, contents) {
        mismatches.push(FormatMismatch {
          expected,
          property_path: format!("/{key}"),
          variant: PropertyIsNotSortedAz,
        });
      }
    }
  }
  mismatches
}
