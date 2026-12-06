#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSelector<'a> {
  pub name: &'a str,
  /// `Some("")` is a convergence key such as `foo@`
  pub range: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideTypeSuffix {
  Prod,
  Optional,
  Peer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideKey<'a> {
  pub parent: Option<PackageSelector<'a>>,
  pub target: PackageSelector<'a>,
  pub type_suffix: Option<OverrideTypeSuffix>,
}

impl OverrideKey<'_> {
  /// Whether the override applies only under a parent, to a range of the
  /// target or with a `:prod`, `:optional` or `:peer` suffix, rather than to
  /// every version of the target.
  pub fn is_scoped(&self) -> bool {
    // pnpm before the suffix existed reads `zoo:prod` as a dependency of that name
    self.parent.is_some() || self.target.range.is_some() || self.type_suffix.is_some()
  }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum OverrideKeyError {
  #[error("Cannot parse the \"{0}\" selector")]
  InvalidSelector(String),
  #[error(
    "Cannot use an empty range in the \"{0}\" selector: convergence overrides (\"pkg@\") cannot be combined with parent>child selectors"
  )]
  EmptyRangeWithParent(String),
}

/// Parse a key of pnpm's `overrides`, such as `foo`, `foo@^1`, `bar@1>foo`,
/// `foo@` or `@scope/*:peer`.
pub fn parse_override_key(raw: &str) -> Result<OverrideKey<'_>, OverrideKeyError> {
  let key = raw.trim();
  parse_parent_and_target(key).and_then(|override_key| check_convergence(key, override_key))
}

fn parse_parent_and_target(key: &str) -> Result<OverrideKey<'_>, OverrideKeyError> {
  match find_parent_delimiter(key).map(|index| (&key[..index], &key[index + 1..])) {
    Some((_, child)) if find_parent_delimiter(child).is_some() => Err(invalid_selector(child)),
    Some((parent, child)) => parse_parent_selector(parent).and_then(|parent| {
      parse_target_selector(child).map(|(target, type_suffix)| OverrideKey {
        parent: Some(parent),
        target,
        type_suffix,
      })
    }),
    None => parse_target_selector(key).map(|(target, type_suffix)| OverrideKey {
      parent: None,
      target,
      type_suffix,
    }),
  }
}

/// The index of the first `>` whose preceding byte is not ` `, `|` or `@`,
/// as the regex `/[^ |@]>/` finds it.
fn find_parent_delimiter(key: &str) -> Option<usize> {
  key
    .as_bytes()
    .windows(2)
    .position(|pair| !matches!(pair[0], b' ' | b'|' | b'@') && pair[1] == b'>')
    .map(|index| index + 1)
}

/// A convergence key (`foo@`) cannot have a parent, a wildcard name or a type
/// suffix.
fn check_convergence<'a>(key: &str, override_key: OverrideKey<'a>) -> Result<OverrideKey<'a>, OverrideKeyError> {
  let target_converges = is_convergence(&override_key.target);
  if override_key
    .parent
    .as_ref()
    .is_some_and(|parent| is_convergence(parent) || target_converges)
  {
    Err(OverrideKeyError::EmptyRangeWithParent(key.to_string()))
  } else if target_converges && (override_key.target.name.contains('*') || override_key.type_suffix.is_some()) {
    Err(invalid_selector(key))
  } else {
    Ok(override_key)
  }
}

fn is_convergence(selector: &PackageSelector) -> bool {
  selector.range == Some("")
}

/// A parent is a target selector without a type suffix.
fn parse_parent_selector(selector: &str) -> Result<PackageSelector<'_>, OverrideKeyError> {
  parse_target_selector(selector).and_then(|(parent, type_suffix)| match type_suffix {
    Some(_) => Err(invalid_selector(selector)),
    None => Ok(parent),
  })
}

fn parse_target_selector(selector: &str) -> Result<(PackageSelector<'_>, Option<OverrideTypeSuffix>), OverrideKeyError> {
  let (without_suffix, type_suffix) = strip_type_suffix(selector.trim());
  parse_wanted_dependency(without_suffix)
    .filter(|(_, range)| range.is_none_or(|range| !range.contains(':')))
    .map(|(name, range)| (PackageSelector { name, range }, type_suffix))
    .ok_or_else(|| invalid_selector(selector))
}

/// Strip a trailing `:prod`, `:optional` or `:peer`, unless it would leave
/// nothing or a convergence key behind.
fn strip_type_suffix(selector: &str) -> (&str, Option<OverrideTypeSuffix>) {
  [
    (":prod", OverrideTypeSuffix::Prod),
    (":optional", OverrideTypeSuffix::Optional),
    (":peer", OverrideTypeSuffix::Peer),
  ]
  .into_iter()
  .find_map(|(suffix, type_suffix)| {
    selector
      .strip_suffix(suffix)
      .filter(|rest| !rest.is_empty() && !rest.ends_with('@'))
      .map(|rest| (rest, Some(type_suffix)))
  })
  .unwrap_or((selector, None))
}

pub(crate) fn parse_wanted_dependency(selector: &str) -> Option<(&str, Option<&str>)> {
  match split_name_suffix(selector) {
    Some((name, range)) => is_valid_old_npm_package_name(name).then_some((name, Some(range))),
    None => is_valid_old_npm_package_name(selector).then_some((selector, None)),
  }
}

// Skips the first character so a scope's `@` stays in the name.
pub(crate) fn split_name_suffix(selector: &str) -> Option<(&str, &str)> {
  selector
    .char_indices()
    .skip(1)
    .find(|(_, character)| *character == '@')
    .map(|(index, _)| (&selector[..index], &selector[index + 1..]))
}

/// Whether npm's `validate-npm-package-name` accepts `name` for existing
/// packages, which allows uppercase letters and characters such as `~` and `*`.
fn is_valid_old_npm_package_name(name: &str) -> bool {
  !name.is_empty()
    && !name.starts_with(['.', '-', '_'])
    && name.trim() == name
    && !is_excluded_name(name)
    && (is_url_friendly(name) || is_valid_scoped_name(name))
}

fn is_excluded_name(name: &str) -> bool {
  name.eq_ignore_ascii_case("node_modules") || name.eq_ignore_ascii_case("favicon.ico")
}

/// Whether `encodeURIComponent` would leave `text` unchanged.
fn is_url_friendly(text: &str) -> bool {
  text
    .chars()
    .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')'))
}

/// Whether `name` matches `@scope/name` with URL friendly halves, as the regex
/// `/^(?:@([^/]+?)[/])?([^/]+?)$/` finds it.
fn is_valid_scoped_name(name: &str) -> bool {
  name
    .strip_prefix('@')
    .and_then(|rest| rest.split_once('/'))
    .is_some_and(|(scope, package)| {
      !scope.is_empty()
        && !package.is_empty()
        && !package.contains('/')
        && !package.starts_with('.')
        && is_url_friendly(scope)
        && is_url_friendly(package)
    })
}

fn invalid_selector(selector: &str) -> OverrideKeyError {
  OverrideKeyError::InvalidSelector(selector.to_string())
}
