mod common;

use {
  common::{Colour, TempProject, syncpack},
  serde_json::{Value, json},
  std::{fs, path::Path},
};

/// A project on the real disk with one fixable mismatch in each of two dependencies, and three formatting
/// mismatches.
fn project(name: &str) -> TempProject {
  TempProject::new(
    name,
    &[
      ("package.json", r#"{"name":"root","private":true,"workspaces":["packages/*"]}"#),
      (
        "packages/pkg-a/package.json",
        r#"{"version":"1.0.0","name":"pkg-a","dependencies":{"bar":"1.0.0","foo":"1.0.0"}}"#,
      ),
      (
        "packages/pkg-b/package.json",
        r#"{"version":"1.0.0","name":"pkg-b","scripts":{"test":"echo test","build":"echo build"},"dependencies":{"bar":"2.0.0","foo":"2.0.0"}}"#,
      ),
    ],
  )
}

/// Runs syncpack with `--reporter json`, returning its stdout lines, each of which must be JSON, and its exit code.
fn run_json(project: &TempProject, args: &[&str]) -> (Vec<Value>, i32) {
  let (stdout, stderr, code) = common::run(syncpack(project.path(), Colour::Piped).args(args).args(["--reporter", "json"]));
  let lines = stdout
    .lines()
    .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("non-JSON line in stdout: {line:?}\nstderr: {stderr}")))
    .collect();
  (lines, code)
}

/// Removes the path which `line` has at `key`, checking that it is the package.json of `packages/<package>`. It is
/// absolute, so differs between machines and cannot be part of an expected line.
fn take_manifest_path(line: &mut Value, key: &str, project: &TempProject, package: &str) {
  let path = line.as_object_mut().and_then(|line| line.remove(key));
  let path = path.as_ref().and_then(Value::as_str);
  let path = path.unwrap_or_else(|| panic!("no {key} in line: {line}"));
  let manifest = project.path().join("packages").join(package).join("package.json");
  assert_eq!(
    fs::canonicalize(Path::new(path)).unwrap_or_else(|_| panic!("{key} is not a file: {path:?}")),
    fs::canonicalize(manifest).unwrap()
  );
}

#[test]
fn fix_json_outputs_one_ndjson_line_per_fixable_instance() {
  let project = project("fix-json");
  let (mut lines, code) = run_json(&project, &["fix", "--dry-run"]);
  assert_eq!(lines.len(), 2, "{lines:?}");
  assert_eq!(code, 0);
  for line in &mut lines {
    take_manifest_path(line, "package", &project, "pkg-a");
  }
  let fix_of = |dependency: &str| {
    json!({
      "dependency": dependency,
      "key": dependency,
      "dependencyGroup": dependency,
      "dependencyType": "prod",
      "property": ["dependencies"],
      "strategy": "VersionsByName",
      "versionGroup": "HighestSemver",
      "preferredSemverRange": null,
      "statusCode": "DiffersToHighestOrLowestSemver",
      "statusType": "Fixable",
      "severity": "fix",
      "actual": { "raw": "1.0.0", "type": "exact" },
      "expected": { "raw": "2.0.0", "type": "exact" },
    })
  };
  assert_eq!(lines, [fix_of("bar"), fix_of("foo")]);
}

#[test]
fn format_check_json_outputs_one_ndjson_line_per_mismatch() {
  let project = project("format-check-json");
  let (mut lines, code) = run_json(&project, &["format", "--check"]);
  assert_eq!(lines.len(), 3, "{lines:?}");
  assert_eq!(code, 1);
  for line in &mut lines {
    let package = line["package"].as_str().expect("package is a string").to_string();
    take_manifest_path(line, "filePath", &project, &package);
  }
  assert_eq!(
    lines,
    [
      json!({ "package": "pkg-a", "property": [], "statusCode": "PackagePropertiesAreNotSorted" }),
      json!({ "package": "pkg-b", "property": [], "statusCode": "PackagePropertiesAreNotSorted" }),
      json!({ "package": "pkg-b", "property": ["scripts"], "statusCode": "PropertyIsNotSortedAz" }),
    ]
  );
}

#[test]
fn format_fix_json_same_shape_as_check() {
  let project = project("format-fix-json");
  let (check_lines, check_code) = run_json(&project, &["format", "--check"]);
  let (fix_lines, fix_code) = run_json(&project, &["format", "--dry-run"]);
  assert_eq!(check_lines.len(), 3, "{check_lines:?}");
  assert_eq!((check_code, fix_code), (1, 0));
  assert_eq!(fix_lines, check_lines);
}
