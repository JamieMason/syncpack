use {
  super::{FIX_MISMATCHES, LINT_SEMVER_RANGES, LIST_MISMATCHES, PROMPT, SET_SEMVER_RANGES, render},
  crate::test::log_capture::without_colours,
};

const FIX_COMMANDS_WERE_MERGED: &[&str] = &[
  "fix-mismatches and set-semver-ranges have been merged into a single fix command which autofixes",
  "issues found by syncpack lint. The fix command no longer fixes formatting, which is now handled",
  "by syncpack format.",
];

const LINT_COMMANDS_WERE_MERGED: &[&str] = &[
  "list-mismatches and lint-semver-ranges have been merged into a single lint command which checks",
  "whether every specifier matches the semver group and version group they belong to.",
  "The lint command no longer checks formatting, which is now handled by syncpack format --check.",
];

const RANGES_AND_VERSIONS_ARE_CHECKED_TOGETHER: &[&str] = &[
  "It's no longer possible to manage semver ranges without also checking version mismatches,",
  "because the two things are so closely linked. Changes to semver ranges affect which",
  "versions are considered valid and can indirectly cause version mismatches, so they are",
  "now always checked and changed together via the lint and fix commands.",
];

const PROMPT_IS_NOT_YET_AVAILABLE: &[&str] = &[
  "The prompt command is an interactive prompt which lists all current issues which syncpack",
  "can't fix automatically. It is not yet available in v14 and will be added at a later date.",
];

const WHAT_PROMPT_WAS_FOR: &[&str] = &[
  "Syncpack can't automatically fix mismatches between specifiers it does not support,",
  "which are usually specifiers which are not semver, such as pnpm overrides, or complex",
  "semver specifiers like ^1.2.3 || ^2.0.0.",
];

/// The whole text of a notice, with a blank line after each part of it
fn text(title: &str, explanation: &[&[&str]], heading: &str, v13: &str, v14: &str, url: &str) -> String {
  let mut lines = vec!["Deprecated in syncpack v14", "", title, ""];
  for paragraph in explanation {
    lines.extend_from_slice(paragraph);
    lines.push("");
  }
  lines.extend([heading, "", "  # v13", v13, "", "  # v14", v14, "", url, "", ""]);
  lines.join("\n")
}

#[test]
fn fix_mismatches_is_replaced_by_fix() {
  assert_eq!(
    without_colours(&render(&FIX_MISMATCHES)),
    text(
      "fix-mismatches → fix",
      &[FIX_COMMANDS_WERE_MERGED],
      "Migration Example:",
      "  syncpack fix-mismatches",
      "  syncpack fix",
      "https://syncpack.dev/guide/migrate-v14/#fix-mismatches--fix",
    )
  );
}

#[test]
fn lint_semver_ranges_is_replaced_by_lint() {
  assert_eq!(
    without_colours(&render(&LINT_SEMVER_RANGES)),
    text(
      "lint-semver-ranges → lint",
      &[LINT_COMMANDS_WERE_MERGED, RANGES_AND_VERSIONS_ARE_CHECKED_TOGETHER],
      "Migration Example:",
      "  syncpack lint-semver-ranges",
      "  syncpack lint",
      "https://syncpack.dev/guide/migrate-v14/#lint-semver-ranges--lint",
    )
  );
}

#[test]
fn list_mismatches_is_replaced_by_lint() {
  assert_eq!(
    without_colours(&render(&LIST_MISMATCHES)),
    text(
      "list-mismatches → lint",
      &[LINT_COMMANDS_WERE_MERGED],
      "Migration Example:",
      "  syncpack list-mismatches --types prod,dev",
      "  syncpack lint --dependency-types prod,dev",
      "https://syncpack.dev/guide/migrate-v14/#list-mismatches--lint",
    )
  );
}

#[test]
fn prompt_is_not_yet_available() {
  assert_eq!(
    without_colours(&render(&PROMPT)),
    text(
      "prompt → Removed",
      &[PROMPT_IS_NOT_YET_AVAILABLE, WHAT_PROMPT_WAS_FOR],
      "Status:",
      "  syncpack prompt",
      "  # Not yet implemented",
      "https://syncpack.dev/guide/migrate-v14/#prompt--removed",
    )
  );
}

#[test]
fn set_semver_ranges_is_replaced_by_fix() {
  assert_eq!(
    without_colours(&render(&SET_SEMVER_RANGES)),
    text(
      "set-semver-ranges → fix",
      &[FIX_COMMANDS_WERE_MERGED, RANGES_AND_VERSIONS_ARE_CHECKED_TOGETHER],
      "Migration Example:",
      "  syncpack set-semver-ranges",
      "  syncpack fix",
      "https://syncpack.dev/guide/migrate-v14/#set-semver-ranges--fix",
    )
  );
}
