//! Glob patterns, read as minimatch reads them and so as node-glob, npm,
//! Yarn and pnpm do.
//!
//! - Braces are expanded first: `{a,b}`, nested braces and `{1..3}` or `{a..c}` ranges. They can hold a `/`.
//! - Each `/`-separated part then matches one name. Empty parts and `.` are dropped, and `<name>/..` is resolved.
//! - A part which is exactly `**` matches any number of names. Anywhere else `**` is `*`.
//! - `*` and `?` never match `/`, nor a name starting with `.` unless the part itself starts with `.`.
//! - `[...]` classes (with `!` or `^` to negate, and `[:alpha:]` and the like), and the extglobs `@(a|b)`, `?(a|b)`, `*(a|b)`,
//!   `+(a|b)` and `!(a|b)`.
//! - A backslash escapes the character after it.
//!
//! Unlike node-glob, a leading `/` is read from the project's root.

use {
  braces::expand_braces,
  name_match::tokens_match,
  parse::{Part, Token, parse_path, parse_whole},
};

mod braces;
mod name_match;
mod parse;

#[cfg(test)]
#[path = "glob_test.rs"]
mod glob_test;

/// A glob pattern, matched against a path split into names.
#[derive(Clone, Debug)]
pub struct Glob {
  /// One per pattern the braces expand to
  expanded: Vec<Vec<Part>>,
  /// Patterns the braces expand to which are matched against a whole name
  /// at once, see `for_names`
  whole: Vec<Vec<Token>>,
  nocase: bool,
}

impl Glob {
  /// A pattern for paths on this file system: names are compared ignoring
  /// case on macOS and Windows, as node-glob does there.
  pub fn for_paths(pattern: &str) -> Self {
    Self::new(pattern, cfg!(any(target_os = "macos", target_os = "windows")))
  }

  /// A pattern compared exactly, as minimatch does by default.
  pub fn new(pattern: &str, nocase: bool) -> Self {
    let expanded = expand_braces(pattern).iter().flat_map(|pattern| parse_path(pattern)).collect();
    Self {
      expanded,
      whole: Vec::new(),
      nocase,
    }
  }

  /// A pattern for dependency and package names, such as `@types/*`, read
  /// as minimatch reads them but for one addition: `**` next to other
  /// characters, as in `**react**`, matches anything, `/` included. In
  /// minimatch that is the same as `*`, which never matches a `/`.
  pub fn for_names(pattern: &str) -> Self {
    let mut expanded = Vec::new();
    let mut whole = Vec::new();
    for pattern in expand_braces(pattern) {
      if has_double_star_beside_text(&pattern) {
        whole.push(parse_whole(&pattern));
      } else {
        expanded.extend(parse_path(&pattern));
      }
    }
    Self {
      expanded,
      whole,
      nocase: false,
    }
  }

  /// Does this name, which may hold a `/`, match?
  pub fn is_match_name(&self, name: &str) -> bool {
    let names: Vec<&str> = name.split('/').collect();
    self.is_match(&names) || self.whole.iter().any(|tokens| tokens_match(tokens, name, self.nocase, true))
  }

  /// Does the path made of these names match?
  pub fn is_match(&self, names: &[&str]) -> bool {
    self.expanded.iter().any(|parts| self.match_parts(parts, names))
  }

  /// Could a path starting with these names match? `false` only when no
  /// path inside the directory they name can.
  pub fn may_match_inside(&self, names: &[&str]) -> bool {
    self.expanded.iter().any(|parts| self.reach_parts(parts, names))
  }

  /// The last part of each pattern the braces expand to, when that part is
  /// a plain name.
  pub fn file_names(&self) -> Vec<Option<&str>> {
    self
      .expanded
      .iter()
      .map(|parts| match parts.last() {
        Some(Part::Literal(name)) => Some(name.as_str()),
        _ => None,
      })
      .collect()
  }

  /// Could any name starting with `.` be matched, other than by a literal
  /// file name at the end of the pattern?
  pub fn names_a_dot_directory(&self) -> bool {
    self.expanded.iter().any(|parts| {
      parts[..parts.len().saturating_sub(1)].iter().any(|part| match part {
        Part::Literal(name) => name.starts_with('.'),
        Part::Magic { may_match_dot, .. } => *may_match_dot,
        Part::GlobStar => false,
      })
    })
  }

  fn match_parts(&self, parts: &[Part], names: &[&str]) -> bool {
    match (parts.first(), names.first()) {
      (None, _) => names.is_empty(),
      // A `**` at the end matches at least one name
      (Some(Part::GlobStar), _) if parts.len() == 1 => !names.is_empty() && names.iter().all(|name| !name.starts_with('.')),
      (Some(Part::GlobStar), _) => {
        self.match_parts(&parts[1..], names)
          || names
            .first()
            .is_some_and(|name| !name.starts_with('.') && self.match_parts(parts, &names[1..]))
      }
      (Some(part), Some(name)) => self.match_part(part, name) && self.match_parts(&parts[1..], &names[1..]),
      (Some(_), None) => false,
    }
  }

  fn reach_parts(&self, parts: &[Part], names: &[&str]) -> bool {
    match (parts.first(), names.first()) {
      // Something must be left to match the file inside
      (_, None) => !parts.is_empty(),
      (None, Some(_)) => false,
      (Some(Part::GlobStar), Some(name)) => {
        self.reach_parts(&parts[1..], names) || (!name.starts_with('.') && self.reach_parts(parts, &names[1..]))
      }
      (Some(part), Some(name)) => self.match_part(part, name) && self.reach_parts(&parts[1..], &names[1..]),
    }
  }

  fn match_part(&self, part: &Part, name: &str) -> bool {
    match part {
      Part::GlobStar => !name.starts_with('.'),
      Part::Literal(literal) if self.nocase => literal.to_lowercase() == name.to_lowercase(),
      Part::Literal(literal) => literal == name,
      Part::Magic { tokens, .. } => tokens_match(tokens, name, self.nocase, false),
    }
  }
}

/// Patterns in order, those starting with `!` excluding what they match.
/// The last pattern to match a path decides whether it is included.
#[derive(Debug)]
pub struct GlobSet {
  globs: Vec<(bool, Glob)>,
}

impl GlobSet {
  pub fn for_paths(patterns: &[String]) -> Self {
    let globs = patterns
      .iter()
      .map(|pattern| match pattern.strip_prefix('!') {
        Some(rest) => (true, Glob::for_paths(rest)),
        None => (false, Glob::for_paths(pattern)),
      })
      .collect();
    Self { globs }
  }

  pub fn is_match(&self, names: &[&str]) -> bool {
    self
      .globs
      .iter()
      .rev()
      .find(|(_, glob)| glob.is_match(names))
      .is_some_and(|(is_exclude, _)| !is_exclude)
  }
}

/// The names of `path` below `root`, or `None` if it is not below it or a
/// name is not valid UTF-8.
pub fn names_below<'a>(root: &std::path::Path, path: &'a std::path::Path) -> Option<Vec<&'a str>> {
  path.strip_prefix(root).ok()?.iter().map(|name| name.to_str()).collect()
}

/// Is `**` next to other characters in some part, as in `**react**`?
fn has_double_star_beside_text(pattern: &str) -> bool {
  pattern.split('/').any(|part| part != "**" && part.contains("**"))
}

/// Does `pattern` hold any glob syntax, braces included?
pub fn has_magic(pattern: &str) -> bool {
  expand_braces(pattern).len() > 1
    || expand_braces(pattern)
      .iter()
      .flat_map(|pattern| parse_path(pattern))
      .flatten()
      .any(|part| !matches!(part, Part::Literal(_)))
}
