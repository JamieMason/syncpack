use {
  crate::glob::{self, has_magic},
  globset::{Glob, GlobMatcher},
  std::fmt,
};

/// Pattern matcher optimised for common npm package name patterns.
#[derive(Clone)]
pub enum PatternMatcher {
  /// Exact string match: "react" → value == "react"
  Exact(String),

  /// Prefix match: "@aws-sdk/**" → value.starts_with("@aws-sdk/")
  Prefix(String),

  /// Suffix match: "**-loader" → value.ends_with("-loader")
  Suffix(String),

  /// Last path segments: "**/zoo" → value == "zoo" || value.ends_with("/zoo")
  PathSuffix(String),

  /// Full glob matching for complex patterns, as minimatch matches them
  /// (see `glob::Glob::for_names`)
  Glob(glob::Glob),

  /// Full glob matching for complex patterns in `minimumReleaseAgeExclude`
  Globset(GlobMatcher),
}

impl PatternMatcher {
  /// Create a pattern matcher for dependency and package names. Patterns
  /// are read as minimatch reads them, except that `**` next to other
  /// characters matches anything, `/` included: `**react**` matches
  /// `@types/react`, `*react*` does not.
  ///
  /// Examples:
  /// - "react" → Exact("react")
  /// - "@aws-sdk/**" → Prefix("@aws-sdk/")
  /// - "**-loader" → Suffix("-loader")
  /// - "**/zoo" → PathSuffix("zoo")
  /// - "**/test/**" → Glob(...)
  pub fn from_pattern(pattern: &str) -> Self {
    let is_plain = |text: &str| !has_magic(text) && !text.contains('\\');
    if is_plain(pattern) {
      return Self::Exact(pattern.to_string());
    }
    if let Some(prefix) = pattern.strip_suffix("/**")
      && is_plain(prefix)
    {
      return Self::Prefix(format!("{prefix}/"));
    }
    if let Some(suffix) = pattern.strip_prefix("**/")
      && is_plain(suffix)
    {
      return Self::PathSuffix(suffix.to_string());
    }
    if let Some(suffix) = pattern.strip_prefix("**")
      && !suffix.is_empty()
      && !suffix.starts_with('/')
      && is_plain(suffix)
    {
      return Self::Suffix(suffix.to_string());
    }
    Self::Glob(glob::Glob::for_names(pattern))
  }

  /// For `minimumReleaseAgeExclude`, which copies pnpm's and Bun's settings
  /// and keeps matching as syncpack always has there: `*` matches a `/`.
  /// Returns an error for an invalid glob.
  pub fn try_from_pattern(pattern: &str) -> Result<Self, globset::Error> {
    // Exact match (no wildcards)
    if !pattern.contains('*') && !pattern.contains('?') && !pattern.contains('[') {
      return Ok(Self::Exact(pattern.to_string()));
    }

    // Prefix: "@aws-sdk/**", "foo/**"
    // Must end with /** and have no wildcards before that
    if let Some(prefix) = pattern.strip_suffix("/**")
      && !prefix.contains('*')
      && !prefix.contains('?')
      && !prefix.contains('[')
    {
      return Ok(Self::Prefix(format!("{prefix}/")));
    }

    // Path suffix: "**/test"
    // Must start with **/ and have no wildcards after
    if let Some(suffix) = pattern.strip_prefix("**/")
      && !suffix.contains('*')
      && !suffix.contains('?')
      && !suffix.contains('[')
    {
      return Ok(Self::PathSuffix(suffix.to_string()));
    }

    // Suffix: "**-loader"
    // Must start with ** and have no wildcards after
    if let Some(suffix) = pattern.strip_prefix("**")
      && !suffix.is_empty()
      && !suffix.contains('*')
      && !suffix.contains('?')
      && !suffix.contains('[')
    {
      return Ok(Self::Suffix(suffix.to_string()));
    }

    // Complex glob fallback
    Glob::new(pattern).map(|glob| Self::Globset(glob.compile_matcher()))
  }

  /// Check if a value matches this pattern.
  #[inline]
  pub fn is_match(&self, value: &str) -> bool {
    match self {
      Self::Exact(s) => value == s,
      Self::Prefix(p) => value.starts_with(p),
      Self::Suffix(s) => value.ends_with(s),
      Self::PathSuffix(s) => value
        .strip_suffix(s.as_str())
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/')),
      Self::Glob(g) => g.is_match_name(value),
      Self::Globset(g) => g.is_match(value),
    }
  }
}

impl fmt::Debug for PatternMatcher {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Exact(s) => write!(f, "Exact({s:?})"),
      Self::Prefix(p) => write!(f, "Prefix({p:?})"),
      Self::Suffix(s) => write!(f, "Suffix({s:?})"),
      Self::PathSuffix(s) => write!(f, "PathSuffix({s:?})"),
      Self::Glob(_) => write!(f, "Glob(...)"),
      Self::Globset(_) => write!(f, "Globset(...)"),
    }
  }
}

#[cfg(test)]
#[path = "pattern_matcher_test.rs"]
mod pattern_matcher_test;
