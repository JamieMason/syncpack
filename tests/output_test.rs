//! The report commands hold back the lines they print and write them
//! together. These tests run the real binary with its output piped, as a
//! script or CI job would, and check that what arrives is unchanged.

mod common;

use {
  common::{Colour, TempProject, fixture, syncpack},
  std::path::Path,
};

fn run(name: &str, args: &[&str]) -> (String, String, i32) {
  run_in(&fixture(name), args)
}

fn run_in(dir: &Path, args: &[&str]) -> (String, String, i32) {
  common::run(syncpack(dir, Colour::Piped).args(args))
}

#[test]
fn every_line_of_a_long_report_arrives_in_order() {
  common::assert_node_is_installed();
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
  common::assert_node_is_installed();
  let fluid = fixture("fluid-framework");
  // `fix` can write, so it gets a project of its own
  let project = project_with_issues("piped");
  // A name holding an escape code is printed as it is found, so the logger has to remove it
  let escape = TempProject::new(
    "escape-in-a-name",
    &[(
      "package.json",
      r#"{ "name": "a", "version": "1.0.0", "dependencies": { "evil\u001b[31m": "1.0.0" }, "devDependencies": { "evil\u001b[31m": "2.0.0" } }"#,
    )],
  );
  for (dir, args) in [
    (fluid.as_path(), &["list", "--show", "all"][..]),
    (&fluid, &["format", "--check"]),
    (&fluid, &["lint"]),
    (project.path(), &["fix", "--dry-run"]),
    (escape.path(), &["lint"]),
  ] {
    let (stdout, stderr, code) = run_in(dir, args);
    assert_eq!(code, 1, "{args:?}: {stderr}");
    assert!(!stderr.is_empty(), "{args:?} printed nothing");
    assert!(!stderr.contains('\u{1b}'), "{args:?} printed an escape code");
    let mut with_flag = args.to_vec();
    with_flag.push("--no-ansi");
    assert_eq!(run_in(dir, &with_flag), (stdout, stderr, code), "{args:?} differs with --no-ansi");
  }
  let (_, stderr, code) = run_in(escape.path(), &["lint"]);
  assert_eq!(code, 1, "{stderr}");
  assert!(stderr.contains("2x evil"), "the name was not printed: {stderr}");
}

#[test]
fn a_report_is_the_same_every_time() {
  let first = run("severity-warn-all", &["lint", "--show", "all"]);
  assert!(!first.1.is_empty());
  for _ in 0..5 {
    assert_eq!(run("severity-warn-all", &["lint", "--show", "all"]), first);
  }
  // With a config Node.js loads, and debug lines
  let project = project_with_a_javascript_config("same-every-time");
  let run_without_durations = || {
    let (stdout, stderr, code) = run_in(project.path(), &["list", "--log-levels", "error,warn,info,debug"]);
    // A line which reports a duration differs from run to run
    let lines: Vec<String> = stderr
      .lines()
      .filter(|line| !line.contains(" completed in "))
      .map(String::from)
      .collect();
    (stdout, lines, code)
  };
  let first = run_without_durations();
  assert!(
    first.1.iter().any(|line| line.starts_with("? Source patterns match ")),
    "the walk's own debug lines are present: {first:#?}"
  );
  assert_eq!(first.2, 1, "{first:#?}");
  for _ in 0..5 {
    assert_eq!(run_without_durations(), first);
  }
}

/// A project whose config is a JavaScript file, which sets `source` so that
/// the package in `libs` is not read.
fn project_with_a_javascript_config(name: &str) -> TempProject {
  common::assert_node_is_installed();
  TempProject::new(
    name,
    &[
      (
        "package.json",
        r#"{"name":"root","version":"0.0.0","private":true,"workspaces":["apps/*","libs/*"]}"#,
      ),
      ("syncpack.config.cjs", r#"module.exports = { source: ["apps/*/package.json"] };"#),
      (
        "apps/a/package.json",
        r#"{"name":"a","version":"0.0.0","dependencies":{"foo":"1.0.0"}}"#,
      ),
      (
        "apps/b/package.json",
        r#"{"name":"b","version":"0.0.0","dependencies":{"foo":"2.0.0"}}"#,
      ),
      (
        "apps/c/package.json",
        r#"{"name":"c","version":"0.0.0","dependencies":{"foo":"2.0.0"}}"#,
      ),
      (
        "libs/d/package.json",
        r#"{"name":"d","version":"0.0.0","dependencies":{"foo":"3.0.0"}}"#,
      ),
    ],
  )
}

/// Packages whose dependencies have issues of each severity, and whose
/// package.json files break a value group and are not sorted.
fn project_with_issues(name: &str) -> TempProject {
  TempProject::new(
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

#[test]
fn colours_show_the_severity_of_each_dependency() {
  let project = project_with_issues("colours");
  // The lines of stderr when colours are forced on
  let run_in_colour = |args: &[&str]| -> Vec<String> {
    let (_, stderr, _) = common::run(syncpack(project.path(), Colour::Forced).args(args));
    stderr.lines().map(String::from).collect()
  };
  let lint = run_in_colour(&["lint", "--show", "statuses"]);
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
    // The logger colours a line by its level
    "\u{1b}[31m✗ Issues found\u{1b}[0m".to_string(),
  ] {
    assert!(lint.contains(&line), "{line:?} in {lint:#?}");
  }
  let list = run_in_colour(&["list", "--show", "none"]);
  let valid = "\u{1b}[2m   2x\u{1b}[0m same \u{1b}[2m1.0.0\u{1b}[0m".to_string();
  assert!(list.contains(&valid), "{valid:?} in {list:#?}");
  let fix = run_in_colour(&["fix", "--dry-run", "--show", "none"]);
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
    let (stdout, stderr, code) = run("json-reporter", &[command]);
    assert_eq!(stdout, "", "{command}");
    assert_eq!((stderr, code), (expected, 1), "{command}");
  }
  // These two have no paragraph of their own: the title shows which notice each was given
  for (command, title) in [
    ("fix-mismatches", "fix-mismatches → fix"),
    ("list-mismatches", "list-mismatches → lint"),
  ] {
    let (stdout, stderr, code) = run("json-reporter", &[command]);
    assert_eq!((stdout.as_str(), stderr.lines().nth(2), code), ("", Some(title), 1), "{command}");
    assert!(stderr.ends_with("✗ Deprecated command\n"), "{command}: {stderr}");
  }
}

/// `run` in a new project holding nothing but a package.json of `contents`
fn run_in_project(name: &str, contents: &str, args: &[&str]) -> (String, String, i32) {
  let project = TempProject::new(name, &[("package.json", contents)]);
  run_in(project.path(), args)
}

#[test]
fn a_command_line_error_is_printed() {
  let (_, stderr, code) = run("defaults", &["lint", "--not-a-flag"]);
  assert!(stderr.contains("unexpected argument '--not-a-flag'"), "{stderr}");
  assert_eq!(code, 1);
}

#[test]
fn lines_held_back_are_printed_before_a_warning() {
  let (stdout, stderr, _) = run_in_project(
    "held-back-before-warning",
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "foo": "1.0.0", "bar": "github:a/b" }, "devDependencies": { "foo": "2.0.0", "bar": "github:c/d" } }"#,
    &["fix", "--dry-run"],
  );
  assert_eq!(stdout, "");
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
  // Nothing in it can be fixed, so `fix` prints no report above the warning
  let unfixable =
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "bar": "github:a/b" }, "devDependencies": { "bar": "github:c/d" } }"#;
  for (levels, expected) in [
    (None, format!("\n{warning}{error}")),
    (Some("error,warn"), format!("{warning}{error}")),
    (Some("warn"), warning.to_string()),
    (Some("error"), error.to_string()),
    (Some("info"), "\n".to_string()),
  ] {
    let mut args = vec!["fix", "--dry-run"];
    args.extend(levels.iter().flat_map(|levels| ["--log-levels", *levels]));
    let (_, stderr, code) = run_in_project("log-levels", unfixable, &args);
    assert_eq!((stderr, code), (expected, 1), "{levels:?}");
  }
  assert_eq!(run("the-repo", &["lint", "--log-levels", "error"]).1, error);

  // `update` also logs while it loads its cache
  let outdated = r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0" } }"#;
  let cache = common::fresh_cache("https://registry.npmjs.org/react", "99.0.0");
  let project = TempProject::new("update-log-levels", &[("package.json", outdated), ("syncpack/cache.json", &cache)]);
  for (levels, update_is_printed, loading_is_printed) in [(None, true, false), (Some("debug"), false, true)] {
    let mut command = syncpack(project.path(), Colour::Piped);
    command
      .args(["update", "--dry-run"])
      .args(levels.iter().flat_map(|levels| ["--log-levels", *levels]))
      .env("XDG_CACHE_HOME", project.path());
    let (stdout, stderr, code) = common::run(&mut command);
    assert_eq!((stdout.as_str(), code), ("", 0), "{levels:?}: {stderr}");
    assert_eq!(
      stderr.lines().any(|line| line == "   1x react 1.0.0 → 99.0.0"),
      update_is_printed,
      "{levels:?}: {stderr}"
    );
    assert_eq!(
      stderr.contains("registry cache loaded from"),
      loading_is_printed,
      "{levels:?}: {stderr}"
    );
  }
}

#[test]
fn debug_lines_from_other_threads_arrive_in_order() {
  let project = project_with_a_javascript_config("debug-lines");
  let fluid = fixture("fluid-framework");
  for (dir, command, more_than) in [(project.path(), "json", 2), (fluid.as_path(), "lint", 100)] {
    let (_, stderr, code) = run_in(dir, &[command, "--log-levels", "debug"]);
    assert_eq!(code, 1, "{command}: {stderr}");
    let found: Vec<&str> = stderr.lines().filter(|line| line.starts_with("? Source patterns match ")).collect();
    assert!(found.len() > more_than, "{command} found {} lines:\n{stderr}", found.len());
    assert!(found.is_sorted(), "{command}: {found:#?}");
  }
  // Asking for debug lines changes nothing else
  let (quiet, _, quiet_code) = run_in(project.path(), &["json"]);
  let (verbose, _, verbose_code) = run_in(project.path(), &["json", "--log-levels", "error,warn,info,debug"]);
  // A version and a dependency for each package the config's `source` names
  assert_eq!(quiet.lines().count(), 6, "{quiet}");
  assert_eq!((verbose, verbose_code), (quiet, quiet_code));
}
