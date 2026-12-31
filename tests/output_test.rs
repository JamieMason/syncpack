//! The report commands hold back the lines they print and write them
//! together. These tests run the real binary with its output piped, as a
//! script or CI job would, and check that what arrives is unchanged.

use std::{env, fs, path::PathBuf, process::Command};

/// `expected` with each `/` written as this platform's path separator, the
/// way syncpack prints file paths
fn native_paths(expected: &str) -> String {
  expected.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn run(fixture: &str, args: &[&str]) -> (String, String, i32) {
  run_in(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(fixture), args)
}

fn run_in(dir: &PathBuf, args: &[&str]) -> (String, String, i32) {
  let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
    .args(args)
    .current_dir(dir)
    .env_remove("CLICOLOR_FORCE")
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

/// A project on the real disk, removed when dropped.
struct Project(PathBuf);

impl Project {
  fn new(name: &str, files: &[(&str, &str)]) -> Self {
    let root = std::env::temp_dir().join(format!("syncpack-output-{}-{name}", std::process::id()));
    for (path, contents) in files {
      let path = root.join(path);
      std::fs::create_dir_all(path.parent().unwrap()).expect("create project dir");
      std::fs::write(path, contents).expect("write project file");
    }
    Self(root)
  }

  /// Packages whose dependencies have issues of each severity, and whose
  /// package.json files break a value group and are not sorted.
  fn with_issues(name: &str) -> Self {
    Self::new(
      name,
      &[
        (
          "package.json",
          r#"{"name":"root","version":"0.0.0","private":true,"workspaces":["packages/*"]}"#,
        ),
        (
          ".syncpackrc",
          r#"{
            "dependencyGroups": [{ "aliasName": "aliased", "dependencies": ["alias-*"] }],
            "versionGroups": [
              { "label": "Warned", "dependencies": ["warned"], "severity": { "DiffersToHighestOrLowestSemver": "warn" } },
              { "label": "Pinned", "dependencies": ["pkg-a"], "pinVersion": "2.0.0", "severity": { "RefuseToPinLocal": "error" } }
            ],
            "valueGroups": [{ "values": { "license": "MIT", "scripts": { "prepublish": null } } }]
          }"#,
        ),
        (
          "packages/pkg-a/package.json",
          r#"{"name":"pkg-a","version":"1.0.0","license":"ISC","scripts":{"prepublish":"x"},"dependencies":{"foo":"1.0.0","same":"1.0.0","warned":"1.0.0","alias-one":"1.0.0"}}"#,
        ),
        (
          "packages/pkg-b/package.json",
          r#"{"name":"pkg-b","version":"1.0.0","dependencies":{"foo":"2.0.0","same":"1.0.0","warned":"2.0.0","alias-two":"1.0.0"}}"#,
        ),
      ],
    )
  }

  fn run(&self, args: &[&str]) -> (String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
      .args(args)
      .current_dir(&self.0)
      .env_remove("CLICOLOR_FORCE")
      .output()
      .expect("failed to run syncpack");
    (String::from_utf8(output.stderr).unwrap(), output.status.code().unwrap_or(1))
  }

  /// The lines of stderr when colours are forced on
  fn run_in_colour(&self, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
      .args(args)
      .current_dir(&self.0)
      .env("CLICOLOR_FORCE", "1")
      .env_remove("NO_COLOR")
      .output()
      .expect("failed to run syncpack");
    String::from_utf8(output.stderr).unwrap().lines().map(String::from).collect()
  }
}

impl Drop for Project {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

#[test]
fn lint_reports_each_group_dependency_and_instance_with_an_issue() {
  let project = Project::with_issues("lint");
  assert_eq!(
    project.run(&["lint"]),
    (
      native_paths(
        &[
          "= Warned =======================================================================",
          "   2x warned",
          "      ! 1.0.0 in packages/pkg-a/package.json at .dependencies (DiffersToHighestOrLowestSemver)",
          "= Pinned =======================================================================",
          "   1x pkg-a (local)",
          "      ✘ 1.0.0 in packages/pkg-a/package.json at .version (RefuseToPinLocal) (local)",
          "= Default Version Group ========================================================",
          "   2x foo",
          "      ✘ 1.0.0 → 2.0.0 in packages/pkg-a/package.json at .dependencies (DiffersToHighestOrLowestSemver)",
          "✗ Issues found\n",
        ]
        .join("\n")
      ),
      1
    )
  );
  assert_eq!(
    project.run(&["lint", "--show", "statuses"]),
    (
      native_paths(
        &[
          "= Warned =======================================================================",
          "   2x warned 2.0.0 (DiffersToHighestOrLowestSemver)",
          "= Pinned =======================================================================",
          "   1x pkg-a 2.0.0 (RefuseToPinLocal)",
          "= Default Version Group ========================================================",
          "   2x foo 2.0.0 (DiffersToHighestOrLowestSemver)",
          "✗ Issues found\n",
        ]
        .join("\n")
      ),
      1
    )
  );
}

#[test]
fn list_without_details_shows_each_dependency_and_its_expected_specifier() {
  let project = Project::with_issues("list");
  assert_eq!(
    project.run(&["list", "--show", "none"]).0,
    [
      "= Warned =======================================================================",
      "   2x warned 2.0.0",
      "= Pinned =======================================================================",
      "   1x pkg-a 2.0.0",
      "= Default Version Group ========================================================",
      "   2x aliased 1.0.0 (aliased)",
      "   2x foo 2.0.0",
      "   1x pkg-b 1.0.0",
      "   1x root 0.0.0",
      "   2x same 1.0.0",
      "✗ Issues found\n",
    ]
    .join("\n")
  );
}

#[test]
fn fix_reports_what_it_fixed_and_what_it_could_not() {
  let project = Project::with_issues("fix");
  let unfixable = "! Some issues remain which cannot be fixed automatically, run syncpack lint to view them";
  assert_eq!(
    project.run(&["fix", "--dry-run"]),
    (
      native_paths(
        &[
          "= Default Version Group ========================================================",
          "   2x foo",
          "      ✓ 2.0.0 ← 1.0.0 in packages/pkg-a/package.json at .dependencies (DiffersToHighestOrLowestSemver)",
          "",
          unfixable,
          "✗ Issues found\n",
        ]
        .join("\n")
      ),
      1
    )
  );
  assert_eq!(
    project.run(&["fix", "--dry-run", "--show", "none"]),
    (
      native_paths(
        &[
          "= Default Version Group ========================================================",
          "   2x ✓ foo 2.0.0",
          "",
          unfixable,
          "✗ Issues found\n",
        ]
        .join("\n")
      ),
      1
    )
  );
}

#[test]
fn format_reports_each_property_it_checked_or_fixed() {
  let project = Project::with_issues("format");
  assert_eq!(
    project.run(&["format", "--check"]),
    (
      native_paths(
        &[
          "   2x root at package.json",
          "      ✘ PropertyDiffersFromValueGroup at .license (missing) → \"MIT\"",
          "      ✘ PackagePropertiesAreNotSorted at root",
          "   4x pkg-a at packages/pkg-a/package.json",
          "      ✘ PropertyIsBannedByValueGroup at .scripts.prepublish \"x\" → (removed)",
          "      ✘ PropertyDiffersFromValueGroup at .license \"ISC\" → \"MIT\"",
          "      ✘ PackagePropertiesAreNotSorted at root",
          "      ✘ PropertyIsNotSortedAz at .dependencies",
          "   2x pkg-b at packages/pkg-b/package.json",
          "      ✘ PropertyDiffersFromValueGroup at .license (missing) → \"MIT\"",
          "      ✘ PropertyIsNotSortedAz at .dependencies",
          "✗ Issues found\n",
        ]
        .join("\n")
      ),
      1
    )
  );
  assert_eq!(
    project.run(&["format", "--dry-run"]),
    (
      native_paths(
        &[
          "   2x root at package.json",
          "      ✓ PropertyDiffersFromValueGroup at .license",
          "      ✓ PackagePropertiesAreNotSorted at root",
          "   4x pkg-a at packages/pkg-a/package.json",
          "      ✓ PropertyIsBannedByValueGroup at .scripts.prepublish",
          "      ✓ PropertyDiffersFromValueGroup at .license",
          "      ✓ PackagePropertiesAreNotSorted at root",
          "      ✓ PropertyIsNotSortedAz at .dependencies",
          "   2x pkg-b at packages/pkg-b/package.json",
          "      ✓ PropertyDiffersFromValueGroup at .license",
          "      ✓ PropertyIsNotSortedAz at .dependencies\n",
        ]
        .join("\n")
      ),
      0
    )
  );
}

#[test]
fn a_project_without_issues_says_so() {
  let project = Project::new("clean", &[("package.json", r#"{"name":"clean","version":"1.0.0"}"#)]);
  for args in [
    &["lint"][..],
    &["fix", "--dry-run"],
    &["format", "--check"],
    &["format", "--dry-run"],
  ] {
    assert_eq!(project.run(args), ("✓ No issues found\n".to_string(), 0), "{args:?}");
  }
}

#[test]
fn colours_show_the_severity_of_each_dependency() {
  let project = Project::with_issues("colours");
  let lint = project.run_in_colour(&["lint", "--show", "statuses"]);
  let status =
    |name: &str, kebab: &str| format!("\u{1b}[2m(\u{1b}]8;;https://syncpack.dev/status/{kebab}/\u{1b}\\{name}\u{1b}]8;;\u{1b}\\)\u{1b}[0m");
  let differs = status("DiffersToHighestOrLowestSemver", "differs-to-highest-or-lowest-semver");
  for line in [
    format!("\u{1b}[2m   2x\u{1b}[0m warned \u{1b}[33m2.0.0\u{1b}[0m {differs}"),
    format!(
      "\u{1b}[2m   1x\u{1b}[0m pkg-a \u{1b}[31m2.0.0\u{1b}[0m {}",
      status("RefuseToPinLocal", "refuse-to-pin-local")
    ),
    format!("\u{1b}[2m   2x\u{1b}[0m foo \u{1b}[31m2.0.0\u{1b}[0m {differs}"),
  ] {
    assert!(lint.contains(&line), "{line:?} in {lint:#?}");
  }
  let list = project.run_in_colour(&["list", "--show", "none"]);
  let valid = "\u{1b}[2m   2x\u{1b}[0m same \u{1b}[2m1.0.0\u{1b}[0m".to_string();
  assert!(list.contains(&valid), "{valid:?} in {list:#?}");
  let fix = project.run_in_colour(&["fix", "--dry-run", "--show", "none"]);
  let fixed = "\u{1b}[2m   2x\u{1b}[0m \u{1b}[32m✓\u{1b}[0m foo \u{1b}[2m2.0.0\u{1b}[0m".to_string();
  assert!(fix.contains(&fixed), "{fixed:?} in {fix:#?}");
}

#[test]
fn a_command_which_v14_does_not_have_says_what_replaced_it() {
  let explain_fix = [
    "fix-mismatches and set-semver-ranges have been merged into a single fix command which autofixes",
    "issues found by syncpack lint. The fix command no longer fixes formatting, which is now handled",
    "by syncpack format.",
  ];
  let explain_lint = [
    "list-mismatches and lint-semver-ranges have been merged into a single lint command which checks",
    "whether every specifier matches the semver group and version group they belong to.",
    "The lint command no longer checks formatting, which is now handled by syncpack format --check.",
  ];
  let explain_ranges = [
    "It's no longer possible to manage semver ranges without also checking version mismatches,",
    "because the two things are so closely linked. Changes to semver ranges affect which",
    "versions are considered valid and can indirectly cause version mismatches, so they are",
    "now always checked and changed together via the lint and fix commands.",
  ];
  let explain_prompt = [
    "The prompt command is an interactive prompt which lists all current issues which syncpack",
    "can't fix automatically. It is not yet available in v14 and will be added at a later date.",
    "",
    "Syncpack can't automatically fix mismatches between specifiers it does not support,",
    "which are usually specifiers which are not semver, such as pnpm overrides, or complex",
    "semver specifiers like ^1.2.3 || ^2.0.0.",
  ];
  let notice = |title: &str, explanation: &[&[&str]], heading: &str, v13: &str, v14: &str, url: &str| {
    let mut lines = vec!["Deprecated in syncpack v14", "", title, ""];
    for paragraph in explanation {
      lines.extend_from_slice(paragraph);
      lines.push("");
    }
    lines.extend([
      heading,
      "",
      "  # v13",
      v13,
      "",
      "  # v14",
      v14,
      "",
      url,
      "",
      "✗ Deprecated command\n",
    ]);
    lines.join("\n")
  };
  let cases = [
    (
      "set-semver-ranges",
      notice(
        "set-semver-ranges → fix",
        &[&explain_fix, &explain_ranges],
        "Migration Example:",
        "  syncpack set-semver-ranges",
        "  syncpack fix",
        "https://syncpack.dev/guide/migrate-v14/#set-semver-ranges--fix",
      ),
    ),
    (
      "lint-semver-ranges",
      notice(
        "lint-semver-ranges → lint",
        &[&explain_lint, &explain_ranges],
        "Migration Example:",
        "  syncpack lint-semver-ranges",
        "  syncpack lint",
        "https://syncpack.dev/guide/migrate-v14/#lint-semver-ranges--lint",
      ),
    ),
    (
      "prompt",
      notice(
        "prompt → Removed",
        &[&explain_prompt],
        "Status:",
        "  syncpack prompt",
        "  # Not yet implemented",
        "https://syncpack.dev/guide/migrate-v14/#prompt--removed",
      ),
    ),
  ];
  for (command, expected) in cases {
    let (_, stderr, code) = run("json-reporter", &[command]);
    assert_eq!((stderr, code), (expected, 1), "{command}");
  }
}

/// `run` in a new project holding nothing but a package.json of `contents`
fn run_in_project(name: &str, contents: &str, args: &[&str]) -> (String, String, i32) {
  let dir = env::temp_dir().join(format!("syncpack-output-{}-{name}", std::process::id()));
  fs::create_dir_all(&dir).expect("create project dir");
  fs::write(dir.join("package.json"), contents).expect("write package.json");
  let result = run_in(&dir, args);
  let _ = fs::remove_dir_all(&dir);
  result
}

#[test]
fn a_command_line_error_is_printed() {
  let (_, stderr, code) = run("defaults", &["lint", "--not-a-flag"]);
  assert!(stderr.contains("unexpected argument '--not-a-flag'"), "{stderr}");
  assert_eq!(code, 1);
}

#[test]
fn lines_held_back_are_printed_before_a_warning() {
  let (_, stderr, _) = run_in_project(
    "held-back-before-warning",
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "foo": "1.0.0", "bar": "github:a/b" }, "devDependencies": { "foo": "2.0.0", "bar": "github:c/d" } }"#,
    &["fix", "--dry-run"],
  );
  let lines: Vec<&str> = stderr.lines().collect();
  assert!(lines[0].starts_with("= Default Version Group"), "{stderr}");
  assert_eq!(
    lines[1..],
    [
      "   2x foo",
      "      ✓ 2.0.0 ← 1.0.0 in package.json at .dependencies (DiffersToHighestOrLowestSemver)",
      "",
      "! Some issues remain which cannot be fixed automatically, run syncpack lint to view them",
      "✗ Issues found",
    ]
  );
}

#[test]
fn only_the_chosen_log_levels_are_printed() {
  let warning = "! Some issues remain which cannot be fixed automatically, run syncpack lint to view them\n";
  let error = "✗ Issues found\n";
  for (levels, expected) in [
    (None, format!("\n{warning}{error}")),
    (Some("error,warn"), format!("{warning}{error}")),
    (Some("warn"), warning.to_string()),
    (Some("error"), error.to_string()),
    (Some("info"), "\n".to_string()),
  ] {
    let mut args = vec!["fix", "--dry-run"];
    args.extend(levels.iter().flat_map(|levels| ["--log-levels", *levels]));
    assert_eq!(run("severity-warn-all", &args).1, expected, "{levels:?}");
  }
  assert_eq!(run("the-repo", &["lint", "--log-levels", "error"]).1, error);
}

#[test]
fn an_escape_code_in_a_name_is_not_printed() {
  let (_, stderr, _) = run_in_project(
    "escape-in-a-name",
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "evil\u001b[31m": "1.0.0" }, "devDependencies": { "evil\u001b[31m": "2.0.0" } }"#,
    &["lint"],
  );
  assert!(stderr.contains("2x evil"), "{stderr}");
  assert!(!stderr.contains('\u{1b}'), "{stderr:?}");
}

#[test]
fn forced_colours_keep_their_links() {
  let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
    .arg("lint")
    .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("the-repo"))
    .env("CLICOLOR_FORCE", "1")
    .env_remove("NO_COLOR")
    .output()
    .expect("failed to run syncpack");
  let stderr = String::from_utf8(output.stderr).unwrap();
  assert!(stderr.contains("\u{1b}]8;;"), "{stderr:?}");
}

#[test]
fn debug_lines_from_other_threads_arrive_in_order() {
  let (_, stderr, _) = run("fluid-framework", &["lint", "--log-levels", "debug"]);
  let found: Vec<&str> = stderr.lines().filter(|line| line.starts_with("? Source patterns match ")).collect();
  assert!(found.len() > 100, "found {} lines", found.len());
  assert!(found.is_sorted(), "{found:#?}");
}
