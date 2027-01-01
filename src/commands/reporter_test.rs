use {
  super::{FixReporter, FormatReporter, fix_line, json_property, mismatch_line},
  crate::{
    commands::{fix, format},
    context::Context,
    errors::SyncpackError,
    instance::Instance,
    source::FormatMismatch,
    test::{
      builder::TestBuilder,
      log_capture::{printed, project_with_issues, run_and_capture},
      mock_disk::{MockDiskIo, native_path},
    },
    version_group::{DependencyCore, VersionGroup},
  },
  serde_json::{Value, json},
  std::{cell::RefCell, path::Path},
};

/// Keeps each line the JSON reporters would print, in the order they would print them
#[derive(Default)]
struct RecordedLines(RefCell<Vec<String>>);

impl FixReporter for RecordedLines {
  fn on_group_header(&self, _ctx: &Context, _group: &VersionGroup) {}

  fn on_dependency(&self, _ctx: &Context, _dependency: &DependencyCore, _variant: &str) {}

  fn on_instance(&self, ctx: &Context, instance: &Instance, variant: &str) {
    self.0.borrow_mut().push(fix_line(ctx, instance, variant));
  }

  fn on_no_issues(&self) {}

  fn on_unfixable_warning(&self) {}
}

impl FormatReporter for RecordedLines {
  fn on_package_header(&self, _ctx: &Context, _name: &str, _filepath: &Path, _mismatch_count: usize) {}

  fn on_mismatch_fixed(&self, _ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch) {
    self.0.borrow_mut().push(mismatch_line(name, filepath, mismatch));
  }

  fn on_mismatch_unfixed(&self, _ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch, _actual: Option<&Value>) {
    self.0.borrow_mut().push(mismatch_line(name, filepath, mismatch));
  }

  fn on_no_issues(&self) {}
}

/// The path of the package.json of `packages/<package>`, as a JSON string
fn manifest_of(package: &str) -> String {
  let path = TestBuilder::root().join(native_path(&format!("packages/{package}/package.json")));
  serde_json::to_string(&path.to_string_lossy()).unwrap()
}

#[test]
fn the_json_property_of_a_mismatch_is_its_unescaped_keys() {
  assert_eq!(json_property("/"), Vec::<String>::new());
  assert_eq!(json_property("/dependencies"), vec!["dependencies"]);
  assert_eq!(json_property("/exports/.~1utils.js"), vec!["exports", "./utils.js"]);
}

#[tokio::test]
async fn format_reports_each_property_it_checked_or_fixed() {
  let pkg_a = format!("   4x pkg-a at {}", native_path("packages/pkg-a/package.json").display());
  let pkg_b = format!("   2x pkg-b at {}", native_path("packages/pkg-b/package.json").display());
  let check = project_with_issues().with_subcommand("format").with_flag("--check");
  let (result, lines) = run_and_capture(check).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  assert_eq!(
    printed(lines),
    [
      "   2x root at package.json",
      "      ✘ PropertyDiffersFromValueGroup at .license (missing) → \"MIT\"",
      "      ✘ PackagePropertiesAreNotSorted at root",
      &pkg_a,
      "      ✘ PropertyIsBannedByValueGroup at .scripts.prepublish \"x\" → (removed)",
      "      ✘ PropertyDiffersFromValueGroup at .license \"ISC\" → \"MIT\"",
      "      ✘ PackagePropertiesAreNotSorted at root",
      "      ✘ PropertyIsNotSortedAz at .dependencies",
      &pkg_b,
      "      ✘ PropertyDiffersFromValueGroup at .license (missing) → \"MIT\"",
      "      ✘ PropertyIsNotSortedAz at .dependencies",
    ]
  );
  let dry_run = project_with_issues().with_subcommand("format").with_flag("--dry-run");
  let (result, lines) = run_and_capture(dry_run).await;
  assert!(result.is_ok());
  assert_eq!(
    printed(lines),
    [
      "   2x root at package.json",
      "      ✓ PropertyDiffersFromValueGroup at .license",
      "      ✓ PackagePropertiesAreNotSorted at root",
      &pkg_a,
      "      ✓ PropertyIsBannedByValueGroup at .scripts.prepublish",
      "      ✓ PropertyDiffersFromValueGroup at .license",
      "      ✓ PackagePropertiesAreNotSorted at root",
      "      ✓ PropertyIsNotSortedAz at .dependencies",
      &pkg_b,
      "      ✓ PropertyDiffersFromValueGroup at .license",
      "      ✓ PropertyIsNotSortedAz at .dependencies",
    ]
  );
}

#[tokio::test]
async fn a_project_without_issues_says_so() {
  for flag in ["--check", "--dry-run"] {
    let format = TestBuilder::new()
      .with_manifest_at("package.json", json!({ "name": "clean", "version": "1.0.0" }))
      .with_subcommand("format")
      .with_flag(flag);
    let (result, lines) = run_and_capture(format).await;
    assert!(result.is_ok(), "{flag}");
    assert_eq!(printed(lines), ["✓ No issues found"], "{flag}");
  }
}

#[tokio::test]
async fn fix_writes_a_json_line_for_each_instance_it_fixes() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "pkg-a",
      "version": "1.0.0",
      "dependencies": { "bar": "1.0.0", "baz": "github:a/b", "foo": "1.0.0" }
    }))
    .with_package(json!({
      "name": "pkg-b",
      "version": "1.0.0",
      "dependencies": { "bar": "2.0.0", "baz": "github:c/d", "foo": "2.0.0" }
    }))
    .with_subcommand("fix")
    .run()
    .await;
  let reporter = RecordedLines::default();
  let result = fix::run(ctx, &reporter, &MockDiskIo::new());
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  let lines = reporter.0.into_inner();
  assert_eq!(lines.len(), 2, "{lines:?}");
  let package = manifest_of("pkg-a");
  let line_of = |dependency: &str| {
    [
      format!(r#"{{"dependency":"{dependency}","key":"{dependency}","dependencyGroup":"{dependency}","dependencyType":"prod","#),
      format!(r#""package":{package},"property":["dependencies"],"strategy":"VersionsByName","versionGroup":"HighestSemver","#),
      r#""preferredSemverRange":null,"statusCode":"DiffersToHighestOrLowestSemver","statusType":"Fixable","severity":"fix","#.into(),
      r#""actual":{"raw":"1.0.0","type":"exact"},"expected":{"raw":"2.0.0","type":"exact"}}"#.into(),
    ]
    .concat()
  };
  assert_eq!(lines, [line_of("bar"), line_of("foo")]);
}

#[tokio::test]
async fn format_writes_a_json_line_for_each_mismatch() {
  async fn format_lines(flag: &str) -> (Result<Context, SyncpackError>, Vec<String>) {
    let ctx = TestBuilder::new()
      .with_package(json!({ "version": "1.0.0", "name": "pkg-a" }))
      .with_package(json!({ "version": "1.0.0", "name": "pkg-b", "scripts": { "test": "x", "build": "x" } }))
      .with_subcommand("format")
      .with_flag(flag)
      .run()
      .await;
    let reporter = RecordedLines::default();
    let result = format::run(ctx, &reporter, &MockDiskIo::new());
    (result, reporter.0.into_inner())
  }

  let line_of = |package: &str, property: &str, status_code: &str| {
    let path = manifest_of(package);
    format!(r#"{{"package":"{package}","filePath":{path},"property":{property},"statusCode":"{status_code}"}}"#)
  };
  let expected = [
    line_of("pkg-a", "[]", "PackagePropertiesAreNotSorted"),
    line_of("pkg-b", "[]", "PackagePropertiesAreNotSorted"),
    line_of("pkg-b", r#"["scripts"]"#, "PropertyIsNotSortedAz"),
  ];
  let (result, lines) = format_lines("--check").await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  assert_eq!(lines, expected);
  let (result, lines) = format_lines("--dry-run").await;
  assert!(result.is_ok());
  assert_eq!(lines, expected);
}
