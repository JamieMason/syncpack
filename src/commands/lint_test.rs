use {
  crate::{
    errors::SyncpackError,
    test::{
      builder::TestBuilder,
      log_capture::{printed, project_with_issues, run_and_capture, run_and_capture_with_links},
      mock_disk::native_path,
    },
  },
  serde_json::json,
};

#[tokio::test]
async fn lint_shows_a_line_for_each_instance_with_an_issue() {
  let lint = TestBuilder::new()
    .with_version_group(json!({
      "label": "Banned",
      "dependencies": ["dep-banned"],
      "isBanned": true,
      "severity": { "IsBanned": "warn" }
    }))
    .with_packages(vec![
      json!({ "name": "package-c", "version": "1.0.0", "dependencies": { "dep-banned": "1.0.0", "dep-differs": "1.0.0" } }),
      json!({ "name": "package-d", "version": "1.0.0", "dependencies": { "dep-differs": "2.0.0" } }),
    ])
    .with_flag("--show")
    .with_flag("instances");
  let (result, lines) = run_and_capture(lint).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  let manifest = native_path("packages/package-c/package.json").display().to_string();
  assert_eq!(
    printed(lines),
    [
      "= Banned =======================================================================",
      "   1x dep-banned",
      &format!("      ! 1.0.0 in {manifest} at .dependencies"),
      "= Default Version Group ========================================================",
      "   2x dep-differs",
      &format!("      ✘ 1.0.0 → 2.0.0 in {manifest} at .dependencies"),
    ]
  );
}

#[tokio::test]
async fn lint_reports_each_group_dependency_and_instance_with_an_issue() {
  let manifest = native_path("packages/pkg-a/package.json").display().to_string();
  let (result, lines) = run_and_capture(project_with_issues()).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  assert_eq!(
    printed(lines),
    [
      "= Warned =======================================================================",
      "   2x warned",
      &format!("      ! 1.0.0 in {manifest} at .dependencies (DiffersToHighestOrLowestSemver)"),
      "= Pinned =======================================================================",
      "   1x pkg-a (local)",
      &format!("      ✘ 1.0.0 in {manifest} at .version (RefuseToPinLocal) (local)"),
      "= Default Version Group ========================================================",
      "   2x foo",
      &format!("      ✘ 1.0.0 → 2.0.0 in {manifest} at .dependencies (DiffersToHighestOrLowestSemver)"),
    ]
  );
  let statuses = project_with_issues().with_flag("--show").with_flag("statuses");
  let (result, lines) = run_and_capture(statuses).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  assert_eq!(
    printed(lines),
    [
      "= Warned =======================================================================",
      "   2x warned 2.0.0 (DiffersToHighestOrLowestSemver)",
      "= Pinned =======================================================================",
      "   1x pkg-a 2.0.0 (RefuseToPinLocal)",
      "= Default Version Group ========================================================",
      "   2x foo 2.0.0 (DiffersToHighestOrLowestSemver)",
    ]
  );
}

#[tokio::test]
async fn lint_links_each_instance_to_its_file_and_its_status() {
  let link = |url: String, text: &str| format!("\u{1b}]8;;{url}\u{1b}\\{text}\u{1b}]8;;\u{1b}\\");
  let manifest = native_path("packages/pkg-a/package.json").display().to_string();
  let file = link(format!("file:{}", TestBuilder::root().join(&manifest).display()), &manifest);
  let status = |name: &str, kebab: &str| link(format!("https://syncpack.dev/status/{kebab}/"), name);
  let differs = status("DiffersToHighestOrLowestSemver", "differs-to-highest-or-lowest-semver");
  let pinned_local = status("RefuseToPinLocal", "refuse-to-pin-local");
  let (result, lines) = run_and_capture_with_links(project_with_issues()).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  let instance_lines: Vec<String> = printed(lines).into_iter().filter(|line| line.starts_with("      ")).collect();
  assert_eq!(
    instance_lines,
    [
      format!("      ! 1.0.0 in {file} at .dependencies ({differs})"),
      format!("      ✘ 1.0.0 in {file} at .version ({pinned_local}) (local)"),
      format!("      ✘ 1.0.0 → 2.0.0 in {file} at .dependencies ({differs})"),
    ]
  );
}

#[tokio::test]
async fn a_project_without_issues_says_so() {
  let lint = TestBuilder::new().with_manifest_at("package.json", json!({ "name": "clean", "version": "1.0.0" }));
  let (result, lines) = run_and_capture(lint).await;
  assert!(result.is_ok());
  assert_eq!(printed(lines), ["✓ No issues found"]);
}
