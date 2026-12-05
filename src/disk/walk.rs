//! Finds the package.json files of a project.
//!
//! The file system is walked from the project's root for files matching
//! the source patterns, leaving out what `.gitignore` files and the like
//! leave out, and never entering `node_modules` or `.git`.

use std::path::{Path, PathBuf};

/// Every `.json` file under `root` which matches `patterns`.
pub(super) fn find_package_jsons(root: &Path, patterns: &[String]) -> Vec<PathBuf> {
  let mut builder = ignore::overrides::OverrideBuilder::new(root);
  for pattern in patterns {
    if let Err(err) = builder.add(pattern) {
      log::debug!("Invalid source pattern '{pattern}': {err}");
    }
  }
  let overrides = builder.build().unwrap_or_else(|err| {
    log::debug!("Failed to build source pattern overrides: {err}");
    ignore::overrides::Override::empty()
  });

  ignore::WalkBuilder::new(root)
    .require_git(false)
    .overrides(overrides)
    .filter_entry(|entry| {
      let name = entry.file_name();
      name != "node_modules" && name != ".git"
    })
    .build()
    .filter_map(|result| match result {
      Ok(entry) => Some(entry),
      Err(err) => {
        log::debug!("Walk error: {err}");
        None
      }
    })
    .filter(|entry| entry.file_type().is_some_and(|t| t.is_file()) && entry.file_name().to_string_lossy().ends_with(".json"))
    .map(|entry| entry.into_path())
    .collect()
}
