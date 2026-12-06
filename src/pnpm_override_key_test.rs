use crate::pnpm_override_key::{OverrideKey, OverrideKeyError, OverrideTypeSuffix, PackageSelector, parse_override_key};

fn sel<'a>(name: &'a str, range: Option<&'a str>) -> PackageSelector<'a> {
  PackageSelector { name, range }
}

fn key<'a>(parent: Option<PackageSelector<'a>>, target: PackageSelector<'a>, type_suffix: Option<OverrideTypeSuffix>) -> OverrideKey<'a> {
  OverrideKey {
    parent,
    target,
    type_suffix,
  }
}

fn target_only<'a>(name: &'a str, range: Option<&'a str>) -> OverrideKey<'a> {
  key(None, sel(name, range), None)
}

fn is_invalid_selector(raw: &str) -> bool {
  matches!(parse_override_key(raw), Err(OverrideKeyError::InvalidSelector(_)))
}

#[test]
fn parses_a_target_without_parent_or_range() {
  assert_eq!(parse_override_key("foo"), Ok(target_only("foo", None)));
}

#[test]
fn parses_target_ranges_including_operators() {
  for (raw, range) in [("foo@>2", ">2"), ("foo@3 || >=2", "3 || >=2")] {
    assert_eq!(parse_override_key(raw), Ok(target_only("foo", Some(range))), "{raw}");
  }
}

#[test]
fn parses_parent_and_target_selectors() {
  let cases = [
    ("bar>foo", sel("bar", None), sel("foo", None)),
    ("bar@1>foo", sel("bar", Some("1")), sel("foo", None)),
    ("bar>foo@1", sel("bar", None), sel("foo", Some("1"))),
    ("bar@1>foo@1", sel("bar", Some("1")), sel("foo", Some("1"))),
    ("qar@1>zoo", sel("qar", Some("1")), sel("zoo", None)),
  ];
  for (raw, parent, target) in cases {
    assert_eq!(parse_override_key(raw), Ok(key(Some(parent), target, None)), "{raw}");
  }
}

#[test]
fn splits_on_the_first_greater_than_not_preceded_by_a_space_pipe_or_at() {
  assert_eq!(
    parse_override_key("foo@>2>bar@>2"),
    Ok(key(Some(sel("foo", Some(">2"))), sel("bar", Some(">2")), None))
  );
  assert_eq!(
    parse_override_key("foo@1||>2>bar"),
    Ok(key(Some(sel("foo", Some("1||>2"))), sel("bar", None), None))
  );
  assert_eq!(
    parse_override_key("foo@1 || 2>bar"),
    Ok(key(Some(sel("foo", Some("1 || 2"))), sel("bar", None), None))
  );
}

#[test]
fn rejects_a_second_parent_delimiter_in_the_child() {
  assert_eq!(
    parse_override_key("outer>middle@^2>leaf"),
    Err(OverrideKeyError::InvalidSelector("middle@^2>leaf".to_string()))
  );
}

#[test]
fn rejects_invalid_names_and_spaced_delimiters() {
  for raw in ["%", "%:peer", "foo > bar"] {
    assert_eq!(
      parse_override_key(raw),
      Err(OverrideKeyError::InvalidSelector(raw.to_string())),
      "{raw}"
    );
  }
}

#[test]
fn trims_surrounding_whitespace() {
  assert_eq!(parse_override_key("foo\r\n"), Ok(target_only("foo", None)));
  assert_eq!(
    parse_override_key("  bar@1>foo@2  "),
    Ok(key(Some(sel("bar", Some("1"))), sel("foo", Some("2")), None))
  );
  assert_eq!(parse_override_key("  foo@  "), Ok(target_only("foo", Some(""))));
}

#[test]
fn parses_convergence_keys_as_an_empty_range() {
  assert_eq!(parse_override_key("foo@"), Ok(target_only("foo", Some(""))));
  assert_eq!(parse_override_key("@scope/foo@"), Ok(target_only("@scope/foo", Some(""))));
}

#[test]
fn rejects_an_empty_range_combined_with_a_parent() {
  assert_eq!(
    parse_override_key("bar>foo@"),
    Err(OverrideKeyError::EmptyRangeWithParent("bar>foo@".to_string()))
  );
}

#[test]
fn rejects_a_wildcard_name_in_a_convergence_key() {
  assert_eq!(parse_override_key("*@"), Err(OverrideKeyError::InvalidSelector("*@".to_string())));
}

#[test]
fn parses_type_suffixes_on_the_target() {
  use OverrideTypeSuffix::*;
  let cases = [
    ("foo:prod", None, sel("foo", None), Prod),
    ("bar@^2:optional", None, sel("bar", Some("^2")), Optional),
    ("@esbuild/*:optional", None, sel("@esbuild/*", None), Optional),
    ("@babel/*:peer", None, sel("@babel/*", None), Peer),
    (
      "button@2>react@16:peer",
      Some(sel("button", Some("2"))),
      sel("react", Some("16")),
      Peer,
    ),
    ("@mui/*>react:peer", Some(sel("@mui/*", None)), sel("react", None), Peer),
  ];
  for (raw, parent, target, suffix) in cases {
    assert_eq!(parse_override_key(raw), Ok(key(parent, target, Some(suffix))), "{raw}");
  }
}

#[test]
fn rejects_unknown_type_suffixes_and_suffixed_parents() {
  for raw in [
    "foo:unknown",
    "foo:dev",
    "foo@1:unknown",
    "foo:peer>bar",
    "foo@1:peer>bar",
    "foo@:peer",
    "bar>foo@:peer",
  ] {
    assert!(is_invalid_selector(raw), "{raw}");
  }
}

#[test]
fn parses_scoped_package_names() {
  assert_eq!(parse_override_key("@scope/foo@^1"), Ok(target_only("@scope/foo", Some("^1"))));
  assert_eq!(
    parse_override_key("@scope/foo@1>@scope/bar@^2"),
    Ok(key(Some(sel("@scope/foo", Some("1"))), sel("@scope/bar", Some("^2")), None))
  );
}

#[test]
fn accepts_wildcard_mixed_case_and_tilde_names() {
  for name in ["*", "Foo", "a~b"] {
    assert_eq!(parse_override_key(name), Ok(target_only(name, None)), "{name}");
  }
}

#[test]
fn rejects_invalid_package_names() {
  for raw in [
    "",
    "@",
    "@scope@1",
    "@/foo",
    "@scope/",
    ".foo",
    "node_modules",
    "foo bar",
    "foo>",
    ">foo",
    "foo@npm:bar@1",
  ] {
    assert!(is_invalid_selector(raw), "{raw:?}");
  }
}
