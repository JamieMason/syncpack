use {
  crate::{
    context::Context,
    parallel::par_map,
    rcfile::Rcfile,
    source::{
      FormatMismatch,
      FormatMismatchVariant::{self, *},
      Source,
    },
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
  let sorts_properties = rcfile.sort_packages || !rcfile.sort_first.is_empty();
  let sorts_exports = !rcfile.sort_exports.is_empty();

  let unsorted_properties = sorts_properties
    .then(|| format::get_sorted_first(rcfile, contents))
    .flatten()
    .map(|expected| mismatch(PackagePropertiesAreNotSorted, "/", expected));
  let unformatted_bugs = rcfile
    .format_bugs
    .then(|| format::get_formatted_bugs(contents))
    .flatten()
    .map(|expected| mismatch(BugsPropertyIsNotFormatted, "/bugs", expected));
  let unformatted_repository = rcfile
    .format_repository
    .then(|| format::get_formatted_repository(contents))
    .flatten()
    .map(|expected| mismatch(RepositoryPropertyIsNotFormatted, "/repository", expected));
  let unsorted_exports = sorts_exports
    .then(|| format::get_sorted_exports(rcfile, contents))
    .flatten()
    .map(|expected| mismatch(ExportsPropertyIsNotSorted, "/exports", expected));
  let unsorted_az = rcfile
    .sort_az
    .iter()
    .filter_map(|key| format::get_sorted_az(key, contents).map(|expected| mismatch(PropertyIsNotSortedAz, &format!("/{key}"), expected)));

  [unsorted_properties, unformatted_bugs, unformatted_repository, unsorted_exports]
    .into_iter()
    .flatten()
    .chain(unsorted_az)
    .collect()
}

/// The property at `property_path` breaks the rule `variant`, and should be
/// `expected`.
fn mismatch(variant: FormatMismatchVariant, property_path: &str, expected: Value) -> FormatMismatch {
  FormatMismatch {
    expected,
    property_path: property_path.to_string(),
    variant,
  }
}
