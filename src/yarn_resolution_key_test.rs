use crate::{
  disk::YarnFlavour::{Berry, Classic},
  yarn_resolution_key::{ResolutionKey, parse_resolution_key},
};

fn unscoped(name: &str) -> Option<ResolutionKey<'_>> {
  Some(ResolutionKey { name, is_scoped: false })
}

fn scoped(name: &str) -> Option<ResolutionKey<'_>> {
  Some(ResolutionKey { name, is_scoped: true })
}

fn assert_in_both(cases: &[(&str, Option<ResolutionKey>)]) {
  for flavour in [Classic, Berry] {
    for (raw, expected) in cases {
      assert_eq!(&parse_resolution_key(raw, flavour), expected, "{raw:?} in {flavour:?}");
    }
  }
}

#[test]
fn a_name_applies_to_every_version() {
  let cases = [("zoo", unscoped("zoo")), ("@a/zoo", unscoped("@a/zoo"))];
  assert_in_both(&cases);
}

#[test]
fn a_single_parent_scopes_the_resolution() {
  let cases = [
    ("a/zoo", scoped("zoo")),
    ("@a/b/zoo", scoped("zoo")),
    ("@s/qar/@s/zoo", scoped("@s/zoo")),
    // only a key starting `*/` or `**/` is a glob
    ("***/zoo", scoped("zoo")),
    ("a@1/zoo", scoped("zoo")),
    ("a@npm:^1/zoo@^2", scoped("zoo")),
    ("a/@b/zoo@^1", scoped("@b/zoo")),
    ("zoo@npm:@a/b", scoped("b")),
    ("zoo@github:u/r", scoped("r")),
  ];
  assert_in_both(&cases);
}

#[test]
fn a_range_scopes_the_resolution_and_the_name_is_the_text_before_the_first_at() {
  let cases = [
    ("zoo@^1", scoped("zoo")),
    ("zoo@npm:^1", scoped("zoo")),
    ("@a/zoo@^1", scoped("@a/zoo")),
    ("@a/zoo@npm:^1", scoped("@a/zoo")),
    // yarn 2+ reads `*` as a range, yarn 1 rejects it
    ("zoo@*", scoped("zoo")),
    ("zoo@1@2", scoped("zoo")),
    ("@a/zoo@1@2", scoped("@a/zoo")),
  ];
  assert_in_both(&cases);
}

#[test]
fn globs_and_paths_of_more_than_one_parent_are_read_by_yarn_1_and_kept_as_written_in_yarn_2() {
  let cases = [
    ("**/zoo", unscoped("zoo")),
    ("**/**/zoo", unscoped("zoo")),
    ("**/@a/zoo", unscoped("@a/zoo")),
    ("*/zoo", scoped("zoo")),
    ("a/b/c", scoped("c")),
    ("a/**/zoo", scoped("zoo")),
    ("qar/**/zoo", scoped("zoo")),
    ("**/qar/zoo", scoped("zoo")),
    ("**/@a/zoo@1", scoped("@a/zoo")),
  ];
  for (raw, yarn_1) in cases {
    assert_eq!(parse_resolution_key(raw, Classic), yarn_1, "{raw} in Classic");
    assert_eq!(parse_resolution_key(raw, Berry), None, "{raw} in Berry");
  }
}

#[test]
fn keys_which_name_no_valid_package_are_kept_as_the_name() {
  let raw = [
    "zoo@", "**", "*", "zoo*", "foo*bar", "a/*", "a/**", "a//zoo", "/zoo", "zoo/", "a/zoo/", "a b/zoo", "", "@a", "@a/", "foo/@a", "@/zoo",
    "@/a/zoo",
  ];
  let cases: Vec<_> = raw.into_iter().map(|key| (key, None)).collect();
  assert_in_both(&cases);
}
