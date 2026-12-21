#[cfg(test)]
#[path = "exclude_test.rs"]
mod exclude_test;

use {
  crate::group_selector::pattern_matcher::PatternMatcher,
  node_semver::{Range, Version},
};

/// Packages, or versions of packages, the release age filter does not apply to
#[derive(Debug, Clone, Default)]
pub struct ReleaseAgeExclude {
  entries: Vec<ExcludeEntry>,
}

/// One `name`, `glob` or `name@<versions>` entry
#[derive(Debug, Clone)]
struct ExcludeEntry {
  name: PatternMatcher,
  /// `None` exempts every version
  versions: Option<Range>,
}

impl ReleaseAgeExclude {
  /// Compile every entry, or describe the first which is invalid
  pub fn parse(entries: &[String]) -> Result<Self, String> {
    entries
      .iter()
      .map(|entry| ExcludeEntry::parse(entry))
      .collect::<Result<Vec<_>, _>>()
      .map(|entries| Self { entries })
  }

  /// Bun's form, where each name is exact and any versions are exact, joined by `||`
  pub fn parse_exact_only(entries: &[String]) -> Result<Self, String> {
    Self::parse(entries).and_then(|exclude| entries.iter().try_for_each(|entry| check_exact(entry)).map(|_| exclude))
  }

  /// Every entry of `self` followed by every entry of `other`
  pub fn merge(mut self, other: Self) -> Self {
    self.entries.extend(other.entries);
    self
  }

  /// Whether `version` of `package_name` may be offered however recently it was published
  pub fn is_exempt(&self, package_name: &str, version: &str) -> bool {
    self
      .entries
      .iter()
      .any(|entry| entry.name.is_match(package_name) && entry.covers_version(version))
  }

  /// Whether every version of `package_name` may be offered however recently it was published
  pub fn exempts_every_version(&self, package_name: &str) -> bool {
    self
      .entries
      .iter()
      .any(|entry| entry.versions.is_none() && entry.name.is_match(package_name))
  }
}

impl ExcludeEntry {
  fn parse(entry: &str) -> Result<Self, String> {
    let entry = entry.trim();
    if entry.is_empty() {
      return Err("an entry cannot be empty".to_string());
    }
    let (name, versions) = split_versions(entry);
    parse_name(entry, name).and_then(|name| {
      versions
        .map(|versions| parse_versions(entry, versions))
        .transpose()
        .map(|versions| Self { name, versions })
    })
  }

  fn covers_version(&self, version: &str) -> bool {
    match &self.versions {
      None => true,
      Some(range) => Version::parse(version).is_ok_and(|version| range.satisfies(&version)),
    }
  }
}

fn check_exact(entry: &str) -> Result<(), String> {
  let (name, versions) = split_versions(entry);
  let is_exact_name = matches!(PatternMatcher::try_from_pattern(name), Ok(PatternMatcher::Exact(_)));
  let has_padding = entry.trim() != entry || versions.map_or(name.to_string(), |versions| format!("{name}@{versions}")) != entry;
  let is_exact_versions =
    versions.is_none_or(|versions| versions.split("||").all(|version| is_exact_version(trim_bun_whitespace(version))));
  match (has_padding, is_exact_name, is_exact_versions) {
    (true, _, _) => Err(format!(
      "{entry:?} has spaces around its name or versions, which Bun does not ignore"
    )),
    (false, false, _) => Err(format!("{entry:?} is a glob, which Bun does not support")),
    (false, true, false) => Err(format!(
      "{entry:?} is not a list of exact versions, which is all Bun supports, such as foo@1.0.0 || 1.0.1"
    )),
    (false, true, true) => Ok(()),
  }
}

/// node_semver reads `1.0.0x` as `1.0.0`, so the version must print back as written
fn is_exact_version(version: &str) -> bool {
  let version = version.strip_prefix(['=', 'v']).unwrap_or(version);
  Version::parse(version).is_ok_and(|parsed| parsed.to_string() == version)
}

/// Bun trims only ASCII whitespace, so Unicode whitespace must stay and fail the round-trip
fn trim_bun_whitespace(version: &str) -> &str {
  version.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\x0B')
}

/// Split `name@versions` at its first `@` after a leading scope `@`
fn split_versions(entry: &str) -> (&str, Option<&str>) {
  entry
    .get(1..)
    .and_then(|rest| rest.find('@'))
    .map(|index| index + 1)
    .map(|index| (entry[..index].trim(), Some(entry[index + 1..].trim())))
    .unwrap_or((entry, None))
}

fn parse_name(entry: &str, name: &str) -> Result<PatternMatcher, String> {
  if name.is_empty() || name == "@" {
    return Err(format!("{entry:?} does not have a name"));
  }
  PatternMatcher::try_from_pattern(name).map_err(|err| {
    let reason = escape_control_chars(&err.to_string());
    format!("{entry:?} is not a valid name or glob: {reason}")
  })
}

fn parse_versions(entry: &str, versions: &str) -> Result<Range, String> {
  let versions = versions.trim();
  if versions.is_empty() {
    return Err(format!("{entry:?} has an '@' but no versions after it"));
  }
  Range::parse(versions)
    .map_err(|err| {
      let reason = escape_control_chars(&err.to_string());
      format!("{entry:?} does not have valid versions: {reason}")
    })
    .and_then(|range| match first_unparsed_token(versions) {
      Some(token) => Err(format!(
        "{entry:?} does not have valid versions: {token:?} is not a version or range"
      )),
      None => Ok(range),
    })
}

/// Parser errors echo the entry, which may come from an untrusted config file
pub(crate) fn escape_control_chars(text: &str) -> String {
  text
    .chars()
    .map(|char| match char.is_control() {
      true => char.escape_debug().to_string(),
      false => char.to_string(),
    })
    .collect()
}

/// node_semver skips tokens it cannot parse, so `1.0.0 latest` would otherwise read as `1.0.0`
fn first_unparsed_token(versions: &str) -> Option<&str> {
  versions.split("||").find_map(|comparators| {
    let tokens = comparators.split_whitespace().collect::<Vec<_>>();
    tokens.iter().enumerate().find_map(|(index, token)| {
      let joins_next_token = index + 1 < tokens.len() && is_hyphen_or_operator(token);
      (!joins_next_token && Range::parse(token).is_err()).then_some(*token)
    })
  })
}

/// The `-` of `1.0.0 - 2.0.0` or a `>=` separated from its version by a space
fn is_hyphen_or_operator(token: &str) -> bool {
  token == "-" || token.chars().all(|char| matches!(char, '<' | '>' | '=' | '~' | '^'))
}
