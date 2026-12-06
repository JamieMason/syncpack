use crate::{disk::YarnFlavour, pnpm_override_key::split_name_suffix};

/// A key of yarn's `resolutions`, read as the dependency it resolves.
#[derive(Debug, PartialEq)]
pub struct ResolutionKey<'a> {
  /// The dependency it resolves
  pub name: &'a str,
  /// Whether it applies only under a parent or to a range of the dependency
  pub is_scoped: bool,
}

/// Reads a `resolutions` key by the rules of the given Yarn. `None` means
/// that Yarn does not read the key and the raw key is kept as the name.
pub fn parse_resolution_key(raw: &str, flavour: YarnFlavour) -> Option<ResolutionKey<'_>> {
  is_well_formed(raw, flavour)
    .then_some(raw)
    .and_then(split_target)
    .and_then(|(target, has_scoping_parent)| {
      let (name, range) = split_name_suffix(target).map_or((target, None), |(name, range)| (name, Some(range)));
      (is_package_name(name) && range != Some("")).then_some(ResolutionKey {
        name,
        is_scoped: has_scoping_parent || range.is_some(),
      })
    })
}

fn is_well_formed(raw: &str, flavour: YarnFlavour) -> bool {
  !raw.contains(char::is_whitespace) && (flavour == YarnFlavour::Classic || is_yarn_2_key(raw))
}

/// Yarn 2+ ignores a key starting with a glob or with more than one parent.
fn is_yarn_2_key(raw: &str) -> bool {
  let has_more_than_one_parent = split_segment(raw)
    .and_then(|(_, rest)| rest)
    .and_then(split_segment)
    .is_some_and(|(_, rest)| rest.is_some());
  !raw.starts_with("*/") && !raw.starts_with("**/") && !has_more_than_one_parent
}

/// The last segment of `path` and whether any parent before it is other
/// than `**`.
fn split_target(path: &str) -> Option<(&str, bool)> {
  split_segment(path).and_then(|(segment, rest)| match rest {
    Some(rest) => split_target(rest).map(|(target, has_scoping_parent)| (target, has_scoping_parent || segment != "**")),
    None => Some((segment, false)),
  })
}

/// The first segment of `path`, an `@scope` joined with the segment after
/// it, and what follows it. `None` for an empty segment or a scope with no name.
fn split_segment(path: &str) -> Option<(&str, Option<&str>)> {
  let name_start = if path.starts_with('@') {
    path.find('/').filter(|&slash| slash > 1)? + 1
  } else {
    0
  };
  let (segment, rest) = match path[name_start..].find('/') {
    Some(slash) => (&path[..name_start + slash], Some(&path[name_start + slash + 1..])),
    None => (path, None),
  };
  (!segment.is_empty()).then_some((segment, rest))
}

/// Whether `name` is a single `@scope/name` or a name with no `/`.
fn is_package_name(name: &str) -> bool {
  !name.is_empty()
    && !name.contains('*')
    && match name.strip_prefix('@') {
      Some(scoped) => scoped
        .split_once('/')
        .is_some_and(|(scope, package)| !scope.is_empty() && !package.is_empty() && !package.contains('/')),
      None => !name.contains('/'),
    }
}
