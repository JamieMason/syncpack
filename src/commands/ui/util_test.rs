use super::{get_formatted_path, status_code_link};

#[test]
fn a_status_code_links_to_its_page_named_in_kebab_case() {
  assert_eq!(
    status_code_link(false, "DiffersToHighestOrLowestSemver"),
    "\u{1b}]8;;https://syncpack.dev/status/differs-to-highest-or-lowest-semver/\u{1b}\\DiffersToHighestOrLowestSemver\u{1b}]8;;\u{1b}\\"
  );
  assert_eq!(
    status_code_link(false, "IsBanned"),
    "\u{1b}]8;;https://syncpack.dev/status/is-banned/\u{1b}\\IsBanned\u{1b}]8;;\u{1b}\\"
  );
}

#[test]
fn a_status_code_is_plain_text_without_ansi() {
  assert_eq!(
    status_code_link(true, "DiffersToHighestOrLowestSemver"),
    "DiffersToHighestOrLowestSemver"
  );
  assert_eq!(status_code_link(true, "IsBanned"), "IsBanned");
}

#[test]
fn a_property_path_is_shown_as_written_in_value_groups() {
  assert_eq!(get_formatted_path("/"), "root");
  assert_eq!(get_formatted_path("/scripts/build"), ".scripts.build");
  assert_eq!(get_formatted_path("/exports/.~1utils.js"), ".exports.\\./utils\\.js");
  assert_eq!(get_formatted_path("/a~0b/c\\d"), ".a~b.c\\\\d");
}
