use {
  super::json_property,
  crate::{
    errors::SyncpackError,
    test::{
      builder::TestBuilder,
      log_capture::{printed, project_with_issues, run_and_capture},
      mock_disk::native_path,
    },
  },
  serde_json::json,
};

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
