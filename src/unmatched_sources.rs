//! Reports source patterns, such as npm workspaces, which do not lead to a
//! package.json file.

use {
  crate::{
    context::Config,
    disk::{Disk, DiskIo},
    errors::SyncpackError,
    glob::{Glob, has_magic, names_below},
    source_patterns::{get_declared_patterns, normalise_pattern},
  },
  log::warn,
  std::path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "unmatched_sources_test.rs"]
mod unmatched_sources_test;

#[derive(Debug, PartialEq)]
pub enum Unmatched {
  /// Some of what was declared leads nowhere
  Some(Vec<String>),
  /// Not one declared pattern matches a file
  All(Vec<String>),
}

/// Warn about each declared source pattern which leads nowhere, or fail
/// when not one of them matches a package.json file among `found`.
pub fn report_unmatched_sources<D: DiskIo>(io: &D, config: &Config, disk: &Disk, found: &[PathBuf]) -> Result<(), SyncpackError> {
  let declared = get_declared_patterns(config, disk);
  match check_sources(io, &config.cli.cwd, &declared, found) {
    Unmatched::All(patterns) => Err(SyncpackError::NoSourcesMatched(patterns)),
    Unmatched::Some(warnings) => {
      warnings.iter().for_each(|warning| warn!("{warning}"));
      Ok(())
    }
  }
}

/// What is wrong with the `declared` patterns, given the files `found` by
/// them under `root`. Negated patterns are never reported.
pub fn check_sources<D: DiskIo>(io: &D, root: &Path, declared: &[String], found: &[PathBuf]) -> Unmatched {
  let (excludes, includes): (Vec<&String>, Vec<&String>) = declared.iter().partition(|pattern| pattern.starts_with('!'));
  let unmatched = patterns_matching_nothing(root, &includes, found);
  if !includes.is_empty() && unmatched.len() == includes.len() {
    return Unmatched::All(unmatched);
  }
  let empty_dirs = dirs_without_package_json(io, root, &includes, &excludes, found);
  Unmatched::Some(warnings(root, &unmatched, &empty_dirs))
}

/// The `includes` which match none of the files `found`.
fn patterns_matching_nothing(root: &Path, includes: &[&String], found: &[PathBuf]) -> Vec<String> {
  includes
    .iter()
    .filter(|pattern| {
      let glob = source_glob(pattern);
      !found.iter().any(|path| is_match(&glob, root, path))
    })
    .map(|pattern| pattern.to_string())
    .collect()
}

/// The folders which an include such as `packages/*` says are packages, but
/// which hold no package.json, leaving out any the `excludes` rule out.
fn dirs_without_package_json<D: DiskIo>(
  io: &D,
  root: &Path,
  includes: &[&String],
  excludes: &[&String],
  found: &[PathBuf],
) -> Vec<PathBuf> {
  let excluded: Vec<Glob> = excludes.iter().map(|pattern| source_glob(&pattern[1..])).collect();
  let mut dirs: Vec<PathBuf> = includes
    .iter()
    .filter_map(|pattern| parent_of_packages(&normalise_pattern(pattern.to_string())))
    .flat_map(|parent| io.find_child_dirs(&root.join(parent)))
    .filter(|dir| !found.iter().any(|path| path.starts_with(dir)))
    .filter(|dir| !excluded.iter().any(|glob| is_match(glob, root, &dir.join("package.json"))))
    .collect();
  dirs.sort();
  dirs.dedup();
  dirs
}

fn warnings(root: &Path, unmatched: &[String], empty_dirs: &[PathBuf]) -> Vec<String> {
  let pattern_warnings = unmatched.iter().map(|pattern| format!("No package.json files match '{pattern}'"));
  let dir_warnings = empty_dirs.iter().map(|dir| {
    let relative = dir.strip_prefix(root).unwrap_or(dir);
    format!("No package.json in '{}'", relative.display())
  });
  pattern_warnings.chain(dir_warnings).collect()
}

/// `a/b` for `a/b/*/package.json`, the one shape of pattern which says that
/// every directory in it is a package.
fn parent_of_packages(pattern: &str) -> Option<String> {
  let parent = pattern.strip_suffix("*/package.json")?;
  let is_literal = !has_magic(parent);
  (is_literal && (parent.is_empty() || parent.ends_with('/'))).then(|| parent.trim_matches('/').to_string())
}

/// A source pattern as written, read as the walk reads it
fn source_glob(pattern: &str) -> Glob {
  Glob::for_paths(&normalise_pattern(pattern.to_string()))
}

fn is_match(glob: &Glob, root: &Path, path: &Path) -> bool {
  names_below(root, path).is_some_and(|names| glob.is_match(&names))
}
