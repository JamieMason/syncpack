use crate::registry::release_age::exclude::ReleaseAgeExclude;

fn exclude(entries: &[&str]) -> ReleaseAgeExclude {
  let entries: Vec<String> = entries.iter().map(|entry| entry.to_string()).collect();
  ReleaseAgeExclude::parse(&entries).expect("entries are valid")
}

fn is_invalid(entry: &str) -> bool {
  ReleaseAgeExclude::parse(&[entry.to_string()]).is_err()
}

#[test]
fn an_exact_name_exempts_every_version_of_that_package_only() {
  let exclude = exclude(&["foo"]);
  assert!(exclude.is_exempt("foo", "1.2.3"));
  assert!(exclude.exempts_every_version("foo"));
  assert!(!exclude.is_exempt("foobar", "1.2.3"));
  assert!(!exclude.exempts_every_version("foobar"));
}

#[test]
fn a_glob_matches_names_within_its_scope() {
  let exclude = exclude(&["@myorg/*"]);
  assert!(exclude.is_exempt("@myorg/ui", "1.0.0"));
  assert!(exclude.exempts_every_version("@myorg/ui"));
  assert!(!exclude.is_exempt("@other/ui", "1.0.0"));
  assert!(!exclude.is_exempt("myorg", "1.0.0"));
}

#[test]
fn a_versioned_entry_exempts_only_matching_versions_and_not_every_version() {
  let exclude = exclude(&["foo@1.0.1 || 1.0.2"]);
  assert!(exclude.is_exempt("foo", "1.0.1"));
  assert!(exclude.is_exempt("foo", "1.0.2"));
  assert!(!exclude.is_exempt("foo", "1.0.3"));
  assert!(!exclude.exempts_every_version("foo"));
}

#[test]
fn a_range_exempts_versions_inside_it() {
  let exclude = exclude(&["foo@^1.2.0"]);
  assert!(exclude.is_exempt("foo", "1.9.0"));
  assert!(!exclude.is_exempt("foo", "2.0.0"));
  assert!(!exclude.is_exempt("foo", "1.1.0"));
}

#[test]
fn a_prerelease_matches_only_a_range_which_names_it() {
  assert!(!exclude(&["foo@^1.0.0"]).is_exempt("foo", "1.1.0-beta.1"));
  assert!(exclude(&["foo@>=1.1.0-beta.0"]).is_exempt("foo", "1.1.0-beta.1"));
  assert!(exclude(&["foo@1.1.0-beta.1"]).is_exempt("foo", "1.1.0-beta.1"));
}

#[test]
fn a_scoped_name_with_a_version_is_split_after_the_scope() {
  let exclude = exclude(&["@myorg/foo@1.0.0"]);
  assert!(exclude.is_exempt("@myorg/foo", "1.0.0"));
  assert!(!exclude.is_exempt("@myorg/foo", "1.0.1"));
}

#[test]
fn a_negated_entry_is_literal_and_matches_nothing() {
  let exclude = exclude(&["!foo"]);
  assert!(!exclude.is_exempt("foo", "1.0.0"));
  assert!(!exclude.is_exempt("bar", "1.0.0"));
}

#[test]
fn an_empty_list_exempts_nothing() {
  let exclude = exclude(&[]);
  assert!(!exclude.is_exempt("foo", "1.0.0"));
  assert!(!exclude.exempts_every_version("foo"));
}

#[test]
fn invalid_entries_are_rejected() {
  for entry in [
    "[",
    "foo@bogus",
    "",
    "foo@",
    "@",
    "foo@npm:bar@1",
    "foo@1 @2",
    "foo@1.0.0 bar",
    "foo@^1.0.0 latest",
    "foo@1.0.0 || latest",
    "foo@1.0.0 -",
    "foo@1.0.0 >=",
    "foo@latest 1.0.0",
  ] {
    assert!(is_invalid(entry), "{entry:?} should be rejected");
  }
}

#[test]
fn whitespace_around_the_separator_is_ignored() {
  let exclude = exclude(&["foo @ 1.0.0"]);
  assert!(exclude.is_exempt("foo", "1.0.0"));
  assert!(!exclude.is_exempt("foo", "1.0.1"));
}

#[test]
fn valid_version_range_shapes_are_accepted() {
  for entry in [
    "foo@1.0.0 || 1.0.1",
    "foo@>=1.0.0 <2.0.0",
    "foo@1.x",
    "foo@~1.2",
    "foo@1.0.0 - 2.0.0",
    "foo@*",
    "foo@v1.2.3",
  ] {
    assert!(!is_invalid(entry), "{entry} should parse");
  }
}

fn exact_only(entries: &[&str]) -> Result<ReleaseAgeExclude, String> {
  let entries: Vec<String> = entries.iter().map(|entry| entry.to_string()).collect();
  ReleaseAgeExclude::parse_exact_only(&entries)
}

#[test]
fn exact_only_entries_may_lead_the_version_with_an_equals_sign_or_v() {
  for entry in ["foo@=1.0.0", "foo@v1.0.0"] {
    let exclude = exact_only(&[entry]).unwrap_or_else(|error| panic!("{entry:?} should be accepted: {error}"));
    assert!(exclude.is_exempt("foo", "1.0.0"), "{entry:?}");
    assert!(!exclude.is_exempt("foo", "1.0.1"), "{entry:?}");
    assert!(!exclude.exempts_every_version("foo"), "{entry:?}");
  }
}

#[test]
fn exact_only_entries_reject_a_version_with_trailing_junk() {
  assert!(exact_only(&["foo@1.0.0x"]).is_err());
}

#[test]
fn exact_only_names_are_compared_byte_for_byte() {
  for entry in [" foo", "foo ", "foo @1.0.0", "foo@ 1.0.0"] {
    assert!(exact_only(&[entry]).is_err(), "{entry:?} should be rejected");
  }
  assert!(exact_only(&[""]).is_err());
}

#[test]
fn exact_only_version_lists_ignore_only_ascii_whitespace_around_the_separator() {
  for entry in ["foo@1.0.0\u{3000}|| 1.0.1", "foo@1.0.0\u{a0}||1.0.1", "foo@1.0.0 ||\u{3000}1.0.1"] {
    assert!(exact_only(&[entry]).is_err(), "{entry:?} should be rejected");
  }
  for entry in ["foo@1.0.0 || 1.0.1", "foo@1.0.0\t||\t1.0.1"] {
    let exclude = exact_only(&[entry]).unwrap_or_else(|error| panic!("{entry:?} should be accepted: {error}"));
    assert!(exclude.is_exempt("foo", "1.0.0"), "{entry:?}");
    assert!(exclude.is_exempt("foo", "1.0.1"), "{entry:?}");
  }
}

#[test]
fn whitespace_around_an_entry_is_ignored() {
  for entry in [" foo ", "\tfoo\n", " foo@1.0.0 "] {
    let exclude = exclude(&[entry]);
    assert!(exclude.is_exempt("foo", "1.0.0"), "{entry:?}");
  }
  assert!(!exclude(&[" foo@1.0.0 "]).is_exempt("foo", "1.0.1"));
}

#[test]
fn a_spaced_operator_reads_as_one_comparator() {
  let exclude = exclude(&["foo@>= 1.0.0"]);
  assert!(exclude.is_exempt("foo", "1.0.0"));
  assert!(exclude.is_exempt("foo", "2.0.0"));
  assert!(!exclude.is_exempt("foo", "0.9.0"));
}

#[test]
fn a_version_which_cannot_be_parsed_is_never_covered_by_a_versioned_entry() {
  for entry in ["foo@*", "foo@>=0.0.0", "foo@1.0.0 || 2.0.0"] {
    assert!(!exclude(&[entry]).is_exempt("foo", "not-a-version"), "{entry:?}");
  }
  assert!(exclude(&["foo"]).is_exempt("foo", "not-a-version"));
}

#[test]
fn control_characters_in_a_rejected_entry_are_escaped_in_the_error() {
  for entry in ["[\u{1b}[31m", "foo@\u{1b}[31mbogus", "foo@\u{1b}[31m"] {
    let error = ReleaseAgeExclude::parse(&[entry.to_string()]).expect_err(entry);
    assert!(!error.chars().any(char::is_control), "{entry:?}: {error:?}");
    assert!(error.contains("\\u{1b}"), "{entry:?}: {error}");
  }
}

#[test]
fn exact_only_accepts_a_vertical_tab_on_one_side_of_the_separator() {
  for entry in ["foo@1.0.0\u{0B}|| 1.0.1", "foo@1.0.0 ||\u{0B}1.0.1"] {
    assert!(exact_only(&[entry]).is_ok(), "{entry:?} should be accepted");
  }
  assert!(exact_only(&["foo@1.0.0\u{0B}||\u{0B}1.0.1"]).is_err());
}

#[test]
fn a_rejected_entry_gives_the_parsers_reason_with_control_characters_escaped() {
  let error = |entry: &str| ReleaseAgeExclude::parse(&[entry.to_string()]).expect_err(entry);
  let glob = error("[\u{1b}[31m");
  assert!(
    glob.ends_with("glob '[\\u{1b}[31m': unclosed character class; missing ']'"),
    "{glob}"
  );
  let versions = error("foo@bogus");
  assert!(
    versions.ends_with("does not have valid versions: No valid ranges could be parsed"),
    "{versions}"
  );
}
