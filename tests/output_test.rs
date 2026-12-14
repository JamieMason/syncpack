//! The report commands hold back the lines they print and write them
//! together. These tests run the real binary with its output piped, as a
//! script or CI job would, and check that what arrives is unchanged.

use std::{path::PathBuf, process::Command};

/// `expected` with each `/` written as this platform's path separator, the
/// way syncpack prints file paths
fn native_paths(expected: &str) -> String {
  expected.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn run(fixture: &str, args: &[&str]) -> (String, String, i32) {
  let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
    .args(args)
    .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(fixture))
    .output()
    .expect("failed to run syncpack");
  (
    String::from_utf8(output.stdout).unwrap(),
    String::from_utf8(output.stderr).unwrap(),
    output.status.code().unwrap_or(1),
  )
}

#[test]
fn every_line_of_a_long_report_arrives_in_order() {
  let (stdout, stderr, _) = run("fluid-framework", &["list", "--show", "all"]);
  assert_eq!(stdout, "");
  let lines: Vec<&str> = stderr.lines().collect();
  // More than is held back before being written, so several writes are made
  assert!(stderr.len() > 256 * 1024, "report is {} bytes", stderr.len());
  assert!(lines.len() > 6000, "report is {} lines", lines.len());
  assert!(lines[0].starts_with("= "), "starts with a group header: {}", lines[0]);
  assert_eq!(
    lines.last(),
    Some(&"✗ Issues found"),
    "the error comes after every line of the report"
  );
  // Each dependency is followed by exactly as many instances as it counts
  let mut expected_instances = 0usize;
  let mut dependencies = 0usize;
  for line in &lines[..lines.len() - 1] {
    let trimmed = line.trim_start();
    if line.starts_with("= ") {
      assert_eq!(
        expected_instances, 0,
        "group header before the previous dependency's instances: {line}"
      );
    } else if let Some((count, _)) = trimmed.split_once("x ").filter(|(count, _)| count.parse::<usize>().is_ok()) {
      assert_eq!(expected_instances, 0, "dependency before the previous one's instances: {line}");
      expected_instances = count.parse().unwrap();
      dependencies += 1;
    } else {
      assert!(expected_instances > 0, "instance without a dependency above it: {line}");
      expected_instances -= 1;
    }
  }
  assert_eq!(expected_instances, 0, "the last dependency has all of its instances");
  assert!(dependencies > 200, "found {dependencies} dependencies");
}

#[test]
fn piped_output_has_no_colours_or_links_and_matches_no_ansi() {
  for args in [
    &["list", "--show", "all"][..],
    &["format", "--check"],
    &["lint"],
    &["fix", "--dry-run"],
  ] {
    let (stdout, stderr, code) = run("fluid-framework", args);
    assert!(!stderr.contains('\u{1b}'), "{args:?} printed an escape code");
    let mut with_flag = args.to_vec();
    with_flag.push("--no-ansi");
    assert_eq!(
      run("fluid-framework", &with_flag),
      (stdout, stderr, code),
      "{args:?} differs with --no-ansi"
    );
  }
}

#[test]
fn a_report_is_the_same_every_time() {
  let first = run("severity-warn-all", &["lint", "--show", "all"]);
  assert!(!first.1.is_empty());
  for _ in 0..5 {
    assert_eq!(run("severity-warn-all", &["lint", "--show", "all"]), first);
  }
}

#[test]
fn lint_shows_a_line_for_each_instance_with_an_issue() {
  let (_, stderr, _) = run("severity-warn-all", &["lint", "--show", "instances"]);
  let lines: Vec<&str> = stderr.lines().collect();
  let banned = lines
    .iter()
    .position(|line| line.trim() == "1x dep-banned")
    .expect("the banned dependency is listed");
  assert_eq!(
    lines.get(banned + 1).map(|line| line.trim()),
    Some(native_paths("! 1.0.0 in packages/package-c/package.json at .dependencies").as_str())
  );
}
