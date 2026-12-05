//! Works out, from the source patterns, which directories a walk for
//! package.json files need not enter.

use {
  globset::{GlobBuilder, GlobMatcher},
  std::path::{Path, PathBuf},
};

/// Which directories can hold a file matching the source patterns.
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
  /// `None` when some pattern is of a kind not reasoned about here, in
  /// which case every directory is entered.
  patterns: Option<Vec<ScopePattern>>,
}

#[derive(Debug)]
struct ScopePattern {
  is_exclude: bool,
  /// One per `/`-separated part of the pattern, the last being the file name
  segments: Vec<ScopeSegment>,
  /// The text of the last part
  file_name: String,
  /// For an exclude of the form `<dirs>/**/<file name>`: matches each
  /// directory `<dirs>` names, inside which it excludes every file with
  /// that name at any depth.
  excludes_all_inside: Option<ScopeDirs>,
}

#[derive(Debug)]
enum ScopeSegment {
  /// `**`: any number of directories
  AnyDepth,
  /// The exact name of one directory or file. Most parts of most patterns
  /// are plain names, and comparing text is far cheaper than building and
  /// running a glob.
  Literal(String),
  /// Matches the name of one directory or file
  Name(GlobMatcher),
}

impl ScopeSegment {
  fn matches(&self, name: &str) -> bool {
    match self {
      Self::AnyDepth => true,
      Self::Literal(literal) => literal == name,
      Self::Name(matcher) => matcher.is_match(name),
    }
  }
}

/// The directories an exclude covers everything inside of.
#[derive(Debug)]
enum ScopeDirs {
  /// `**/<name>`: any directory with this name
  Named(String),
  /// Anything else, matched against the path from the root
  Glob(GlobMatcher),
}

impl ScopeDirs {
  fn matches(&self, names: &[&str]) -> bool {
    match self {
      Self::Named(name) => names.last().is_some_and(|last| last == name),
      Self::Glob(matcher) => matcher.is_match(names.join("/")),
    }
  }
}

fn has_glob_syntax(text: &str) -> bool {
  text.contains(['*', '?', '['])
}

impl WalkScope {
  pub(super) fn new(root: &Path, patterns: &[String]) -> Self {
    let patterns = patterns
      .iter()
      .map(|pattern| ScopePattern::new(pattern))
      .collect::<Option<Vec<_>>>();
    // With nothing to include, the walk yields every file it is not told to
    // ignore, and no directory can be ruled out
    let patterns = patterns.filter(|patterns| patterns.iter().any(|pattern| !pattern.is_exclude));
    Self {
      root: root.to_path_buf(),
      patterns,
    }
  }

  /// A scope which rules nothing out.
  #[cfg(test)]
  pub(super) fn everything(root: &Path) -> Self {
    Self {
      root: root.to_path_buf(),
      patterns: None,
    }
  }

  /// Could a file inside the directory at `path` be in the result?
  pub(super) fn may_contain_matches(&self, path: &Path) -> bool {
    let Some(patterns) = &self.patterns else { return true };
    let Ok(relative) = path.strip_prefix(&self.root) else { return true };
    let Some(names) = relative.iter().map(|name| name.to_str()).collect::<Option<Vec<&str>>>() else {
      return true;
    };
    if names.is_empty() {
      return true;
    }
    // Per pattern: could it match a file somewhere inside this directory?
    let reaches_inside: Vec<bool> = patterns.iter().map(|pattern| pattern.reaches_inside(&names)).collect();
    let includes = || {
      patterns
        .iter()
        .zip(&reaches_inside)
        .enumerate()
        .filter(|(_, (pattern, _))| !pattern.is_exclude)
    };
    if !includes().any(|(_, (_, reaches))| *reaches) {
      return false;
    }
    // The last pattern to match a file decides whether it is included. So an
    // exclude rules the whole directory out when it excludes every file an
    // earlier include could find in here, and no later include reaches in.
    let is_ruled_out_by = |position: usize, exclude: &ScopePattern| {
      exclude.excludes_all_inside.as_ref().is_some_and(|dirs| dirs.matches(&names))
        && includes().all(|(include_position, (include, reaches))| {
          !*reaches || (include_position < position && include.file_name == exclude.file_name)
        })
    };
    !patterns
      .iter()
      .enumerate()
      .any(|(position, pattern)| pattern.is_exclude && is_ruled_out_by(position, pattern))
  }
}

impl ScopePattern {
  /// `None` for a pattern of a kind which is not reasoned about.
  fn new(pattern: &str) -> Option<Self> {
    let (is_exclude, pattern) = match pattern.strip_prefix('!') {
      Some(rest) => (true, rest),
      None => (false, pattern),
    };
    // A pattern with no `/` in it matches a name at any depth, braces can
    // hold a `/`, a backslash escapes, and a trailing `/` means directories
    // only. None of those are split into parts here.
    let is_anchored = pattern.contains('/');
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    if !is_anchored || pattern.ends_with('/') || pattern.contains(['{', '}', '\\']) {
      // An exclude which is not understood can only make this scope enter
      // more directories than it needs to
      return is_exclude.then(|| Self {
        is_exclude,
        segments: vec![ScopeSegment::AnyDepth],
        file_name: String::new(),
        excludes_all_inside: None,
      });
    }
    let glob = |text: &str| {
      GlobBuilder::new(text)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .ok()
        .map(|glob| glob.compile_matcher())
    };
    let parts: Vec<&str> = pattern.split('/').collect();
    let segments = parts
      .iter()
      .map(|part| {
        if part.contains("**") {
          Some(ScopeSegment::AnyDepth)
        } else if has_glob_syntax(part) {
          glob(part).map(ScopeSegment::Name)
        } else {
          Some(ScopeSegment::Literal(part.to_string()))
        }
      })
      .collect::<Option<Vec<ScopeSegment>>>();
    let Some(segments) = segments else {
      return is_exclude.then(|| Self {
        is_exclude,
        segments: vec![ScopeSegment::AnyDepth],
        file_name: String::new(),
        excludes_all_inside: None,
      });
    };
    let file_name = parts.last().copied().unwrap_or_default().to_string();
    // `<dirs>/**/<file name>`, where the file name is literal
    let dirs = &parts[..parts.len().saturating_sub(2)];
    let excludes_all_inside = if is_exclude && parts.len() >= 3 && parts[parts.len() - 2] == "**" && !has_glob_syntax(&file_name) {
      match dirs {
        ["**", name] if !has_glob_syntax(name) => Some(ScopeDirs::Named(name.to_string())),
        _ => glob(&dirs.join("/")).map(ScopeDirs::Glob),
      }
    } else {
      None
    };
    Some(Self {
      is_exclude,
      segments,
      file_name,
      excludes_all_inside,
    })
  }

  /// Could this pattern match a file inside the directory whose path from
  /// the root is `names`? Errs towards yes.
  fn reaches_inside(&self, names: &[&str]) -> bool {
    for (depth, name) in names.iter().enumerate() {
      match self.segments.get(depth) {
        Some(ScopeSegment::AnyDepth) => return true,
        // The last part of the pattern names a file, not a directory
        Some(segment) if depth + 1 < self.segments.len() => {
          if !segment.matches(name) {
            return false;
          }
        }
        _ => return false,
      }
    }
    true
  }
}
