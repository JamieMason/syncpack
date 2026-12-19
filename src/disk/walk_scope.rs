//! Decides, from the source patterns, which files a walk for package.json
//! files yields and which directories it need not enter.

use {
  crate::glob::{Glob, GlobSet, has_magic, names_below},
  std::path::{Path, PathBuf},
};

/// Which files match the source patterns, and which directories can hold
/// one.
///
/// The walk tests every file it meets against the patterns, but left to
/// itself it meets every file under the root: every `src`, `dist` and
/// `test` tree of every package. Most patterns rule most of those
/// directories out before they are opened. `packages/*/package.json` can
/// only match two levels down inside `packages`, and a file excluded by
/// `!**/src/**/package.json` is not worth looking for inside any `src`.
///
/// Pruning is only ever a shortcut: a directory is skipped when no file
/// inside it could be in the result, and entered whenever that is not
/// certain, so the files found are the same.
#[derive(Debug)]
pub(super) struct WalkScope {
  root: PathBuf,
  files: GlobSet,
  /// Empty when every directory is entered
  patterns: Vec<ScopePattern>,
  prune: bool,
}

#[derive(Debug)]
struct ScopePattern {
  is_exclude: bool,
  glob: Glob,
  /// For an exclude of the form `<dirs>/**/<file name>`: matches each
  /// directory `<dirs>` names, inside which it excludes every file with
  /// that name at any depth.
  excludes_all_inside: Option<(Glob, String)>,
}

impl WalkScope {
  pub(super) fn new(root: &Path, patterns: &[String]) -> Self {
    Self {
      root: root.to_path_buf(),
      files: GlobSet::for_paths(patterns),
      patterns: patterns.iter().map(|pattern| ScopePattern::new(pattern)).collect(),
      prune: true,
    }
  }

  /// A scope which matches the same files but enters every directory.
  #[cfg(test)]
  pub(super) fn everything(root: &Path, patterns: &[String]) -> Self {
    Self {
      prune: false,
      ..Self::new(root, patterns)
    }
  }

  /// Is the file at `path` one the patterns match?
  pub(super) fn matches_file(&self, path: &Path) -> bool {
    names_below(&self.root, path).is_some_and(|names| self.files.is_match(&names))
  }

  /// Could a file inside the directory at `path` be in the result?
  pub(super) fn may_contain_matches(&self, path: &Path) -> bool {
    if !self.prune {
      return true;
    }
    let Some(names) = names_below(&self.root, path) else { return true };
    if names.is_empty() {
      return true;
    }
    let reaching_includes = || {
      self
        .patterns
        .iter()
        .enumerate()
        .filter(|(_, pattern)| !pattern.is_exclude && pattern.glob.may_match_inside(&names))
    };
    if reaching_includes().next().is_none() {
      return false;
    }
    // The last pattern to match a file decides whether it is included. So an
    // exclude rules the whole directory out when it excludes every file an
    // earlier include could find in here, and no later include reaches in.
    let is_ruled_out_by = |position: usize, (dirs, file_name): &(Glob, String)| {
      dirs.is_match(&names)
        && reaching_includes().all(|(include_position, include)| {
          include_position < position
            // `**` in the exclude does not enter a dot directory, which an
            // include naming one could find files in
            && !include.glob.names_a_dot_directory()
            && include.glob.file_names().iter().all(|name| *name == Some(file_name.as_str()))
        })
    };
    !self.patterns.iter().enumerate().any(|(position, pattern)| {
      pattern
        .excludes_all_inside
        .as_ref()
        .is_some_and(|exclude| is_ruled_out_by(position, exclude))
    })
  }
}

impl ScopePattern {
  fn new(pattern: &str) -> Self {
    let (is_exclude, pattern) = match pattern.strip_prefix('!') {
      Some(rest) => (true, rest),
      None => (false, pattern),
    };
    Self {
      is_exclude,
      glob: Glob::for_paths(pattern),
      excludes_all_inside: is_exclude.then(|| excludes_all_inside(pattern)).flatten(),
    }
  }
}

/// For `<dirs>/**/<file name>`, where the file name is a plain name: the
/// directories and the file name.
fn excludes_all_inside(pattern: &str) -> Option<(Glob, String)> {
  let (rest, file_name) = pattern.rsplit_once('/')?;
  let dirs = rest.strip_suffix("/**")?;
  (!dirs.is_empty() && !has_magic(file_name)).then(|| (Glob::for_paths(dirs), file_name.to_string()))
}
