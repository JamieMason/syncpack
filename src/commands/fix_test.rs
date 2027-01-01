use {
  crate::{
    commands::{fix, reporter::FixReporter},
    context::Context,
    errors::SyncpackError,
    instance::{Instance, InstanceState},
    test::{
      builder::{FixCycle, TestBuilder},
      log_capture::{printed, project_with_issues, run_and_capture},
      mock_disk::{MockDiskIo, native_path},
    },
    version_group::{DependencyCore, VersionGroup},
  },
  log::Level,
  serde_json::json,
  std::collections::BTreeSet,
};

/// Silent reporter — fix tests assert state, not console output.
struct SilentReporter;
impl FixReporter for SilentReporter {
  fn on_group_header(&self, _: &Context, _: &VersionGroup) {}

  fn on_dependency(&self, _: &Context, _: &DependencyCore, _: &str) {}

  fn on_instance(&self, _: &Context, _: &Instance, _: &str) {}

  fn on_no_issues(&self) {}

  fn on_unfixable_warning(&self) {}
}

/// Runs `fix::run`. On `Ok`, returns the post-fix `Context`. On
/// `Err(IssuesFound)`, the ctx was consumed; tests that need to inspect it
/// after an unfixable issue should structure their setup so all issues are
/// fixable.
fn run_fix_ok(ctx: Context) -> Context {
  let disk = MockDiskIo::new();
  fix::run(ctx, &SilentReporter, &disk).expect("fix should succeed")
}

/// Find a consumer instance by id. Convenience used across the tests.
fn find_instance<'a>(ctx: &'a Context, id: &str) -> &'a Instance {
  ctx
    .instances
    .iter()
    .find(|i| i.id == id)
    .unwrap_or_else(|| panic!("instance not found: {id}"))
}

/// Find the package.json by name from disk.
fn find_package<'a>(ctx: &'a Context, name: &str) -> &'a crate::disk::File<serde_json::Value> {
  ctx
    .disk
    .package_json_files
    .iter()
    .find(|f| crate::disk::package_name(f) == name)
    .unwrap_or_else(|| panic!("package not found: {name}"))
}

/// Locate the loaded yaml from disk. Tests that asserted on the v2
/// `ctx.catalogs` field now reach in here.
fn pnpm_yaml(ctx: &Context) -> Option<&crate::disk::YamlFile> {
  ctx.disk.pnpm_workspace.as_ref().map(|workspace| workspace.root())
}

#[test]
fn pnpm_fix_not_using_catalog() {
  // Catalog has react. Sibling has real specifier. Fix → consumer specifier
  // becomes "catalog:". Yaml is unchanged because the catalog already has
  // the dep.
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
    "consumer should now use catalog:"
  );
  assert!(pkg.is_dirty(), "consumer pkg should be marked dirty");
  assert!(
    !pnpm_yaml(&ctx).unwrap().is_dirty(),
    "yaml should NOT be dirty when only NotUsingCatalog fixes ran"
  );
}

#[test]
fn pnpm_fix_updates_overrides_in_yaml() {
  // pnpm-workspace.yaml `overrides` pins react below the version group's
  // pinVersion. Fix must rewrite the override in the yaml — not just the
  // package.json consumers. Regression test for `copy_expected_specifier_yaml`
  // silently no-opping on non-catalog (versionsByName) PnpmWorkspace instances.
  let yaml = "overrides:\n  react: 19.2.6\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "19.2.6"},
    })])
    .with_version_group(json!({
      "label": "pin react",
      "dependencies": ["react"],
      "pinVersion": "19.2.7",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  let got = yaml
    .contents
    .get("overrides")
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(got, Some("19.2.7".to_string()), "override should be bumped to the pinned version");
  assert!(yaml.is_dirty(), "yaml should be dirty after override rewrite");

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("19.2.7"),
    "consumer react should be pinned too"
  );
}

#[test]
fn pnpm_fix_missing_from_catalog_inserts_definition() {
  // Catalog exists but lacks `react`. Consumer has real specifier. Fix
  // inserts `react → ^18.0.0` into yaml AND writes `catalog:` into consumer.
  let yaml = "catalog:\n  lodash: ^4.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  assert!(yaml.is_dirty(), "yaml should be dirty after insert");
  let inserted = yaml
    .contents
    .get("catalog")
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(inserted, Some("^18.0.0".to_string()), "yaml should now contain react");

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
    "consumer should now use catalog:"
  );
}

#[test]
fn pnpm_fix_missing_from_catalog_with_a_catalog_instance_in_the_group() {
  // No catalog defines `react`; `pkg-a` already says `catalog:`. The
  // definition is written from the other instances and they switch to it.
  let ctx = TestBuilder::new()
    .with_pnpm_package_manager()
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^1.0.0"}}),
      json!({"name": "pkg-c", "version": "0.0.0", "dependencies": {"react": "^1.2.0"}}),
    ])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).expect("workspace yaml should exist");
  let inserted = yaml
    .contents
    .get("catalog")
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(inserted, Some("^1.2.0".to_string()), "yaml should define react");

  for name in ["pkg-a", "pkg-b", "pkg-c"] {
    assert_eq!(
      find_package(&ctx, name)
        .contents
        .pointer("/dependencies/react")
        .and_then(|v| v.as_str()),
      Some("catalog:"),
      "{name} should use catalog:"
    );
  }
}

#[test]
fn pnpm_fix_missing_from_named_catalog() {
  let yaml = "catalogs:\n  react18:\n    lodash: ^4.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  let inserted = yaml
    .contents
    .get("catalogs")
    .and_then(|m| m.get("react18"))
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(inserted, Some("^18.0.0".to_string()));

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:react18"),
    "consumer should reference the named catalog"
  );
}

#[test]
fn pnpm_fix_missing_from_dotted_named_catalog() {
  let yaml = "catalogs:\n  react.18:\n    lodash: ^4.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  let inserted = yaml
    .contents
    .get("catalogs")
    .and_then(|m| m.get("react.18"))
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(inserted, Some("^18.0.0".to_string()));

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:react.18"),
    "consumer should reference the dotted catalog name"
  );
}

#[test]
fn pnpm_fix_not_using_catalog_leaves_catalog_default_consumer_unchanged() {
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "catalog:default"}}),
    ])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  assert_eq!(
    find_package(&ctx, "pkg-a")
      .contents
      .pointer("/dependencies/react")
      .and_then(|v| v.as_str()),
    Some("catalog:"),
  );
  assert_eq!(
    find_package(&ctx, "pkg-b")
      .contents
      .pointer("/dependencies/react")
      .and_then(|v| v.as_str()),
    Some("catalog:default"),
  );
  assert!(
    !find_package(&ctx, "pkg-b").is_dirty(),
    "catalog:default consumer should not be rewritten"
  );
  assert!(!pnpm_yaml(&ctx).unwrap().is_dirty());
}

#[test]
fn pnpm_fix_missing_from_catalog_idempotent_inserts() {
  // Two consumers of the same dep. Yaml insert should run once, not twice.
  let yaml = "catalog:\n  lodash: ^4.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
    ])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  let map = yaml.contents.get("catalog").and_then(|v| v.as_mapping()).unwrap();
  assert_eq!(map.len(), 2, "yaml catalog should have lodash + react only");
  assert_eq!(map.get("react").and_then(|v| v.as_str()), Some("^18.0.0"));
  assert!(yaml.is_dirty(), "yaml should be dirty");

  for name in ["pkg-a", "pkg-b"] {
    let pkg = find_package(&ctx, name);
    assert_eq!(
      pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
      Some("catalog:"),
      "{name} should now use catalog:"
    );
  }
}

#[test]
fn pnpm_fix_writes_yaml_to_disk() {
  // dry_run = false → write loop runs. Use a recording MockDiskIo to confirm
  // the yaml file gets written.
  let yaml = "catalog:\n  lodash: ^4.0.0\n";
  let mut ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  ctx.config.cli.dry_run = false;

  let disk = recording_disk();
  let _ = fix::run(ctx, &SilentReporter, &disk).expect("fix should succeed");

  let writes = disk.recorded_writes();
  assert!(
    writes.iter().any(|p| p.ends_with("pnpm-workspace.yaml")),
    "expected a write to pnpm-workspace.yaml; got {writes:?}"
  );
}

#[test]
fn pnpm_fix_edits_a_workspace_file_which_only_reads_with_flow_style_placeholders() {
  let yaml = "packages:\n  - p1\ncatalog:\n  react: ^19.0.0\nk: [a${A}]\n";
  let mut ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^19.0.0"},
    })])
    .with_version_group(json!({
      "label": "pin react",
      "dependencies": ["react"],
      "pinVersion": "19.2.7",
    }))
    .build_and_visit_packages();
  ctx.config.cli.dry_run = false;

  let disk = recording_disk();
  fix::run(ctx, &SilentReporter, &disk).expect("fix should succeed");

  let writes = disk.recorded_writes();
  assert!(
    writes.iter().any(|p| p.ends_with("pnpm-workspace.yaml")),
    "expected a write to pnpm-workspace.yaml; got {writes:?}"
  );
}

#[test]
fn pnpm_fix_does_not_touch_yaml_when_only_package_json_changes() {
  // Only `NotUsingCatalog` fixes — no inserts into yaml.
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  assert!(
    !pnpm_yaml(&ctx).unwrap().is_dirty(),
    "yaml should be untouched when only NotUsingCatalog fixes ran"
  );
}

#[test]
fn pnpm_fix_in_memory_state_visible_with_dry_run() {
  // Documents the test infra contract: `dry_run = true` preserves
  // `is_dirty()` and contents for inspection.
  let yaml = "catalog:\n  lodash: ^4.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  assert!(ctx.config.cli.dry_run, "test mock CLI should default to dry_run = true");
  let ctx = run_fix_ok(ctx);

  // Both mutations visible because write_to_disk was skipped.
  assert!(pnpm_yaml(&ctx).unwrap().is_dirty(), "yaml dirty preserved");
  assert!(find_package(&ctx, "pkg-a").is_dirty(), "package dirty preserved");
}

#[test]
fn bun_fix_not_using_catalog() {
  // Bun catalog already has react. Consumer has real specifier. Fix →
  // consumer becomes catalog:. Bun catalog file (root pkg) unchanged.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"react": "^18.0.0"},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
    "consumer should now use catalog:"
  );

  // Bun root unchanged (def already had `^18.0.0`).
  let root = find_package(&ctx, "bun-root");
  assert_eq!(root.contents.pointer("/catalog/react").and_then(|v| v.as_str()), Some("^18.0.0"),);
}

#[test]
fn bun_fix_missing_from_catalog_top_level() {
  // Bun catalog (top-level) lacks `react`. Fix should insert into
  // `/catalog` AND write `catalog:` to consumer.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"lodash": "^4.0.0"},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "react should have been inserted into bun /catalog",
  );

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
  );
}

#[test]
fn bun_fix_missing_from_catalog_workspaces() {
  // Bun catalog at `/workspaces/catalog`.
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalog": {"lodash": "^4.0.0"},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/workspaces/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "react should have been inserted into /workspaces/catalog",
  );
}

#[test]
fn bun_fix_missing_from_named_catalog() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalogs": {"react18": {"lodash": "^4.0.0"}},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/catalogs/react18/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
  );

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:react18"),
  );
}

#[test]
fn bun_fix_missing_from_dotted_named_catalog() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalogs": {"react.18": {"lodash": "^4.0.0"}},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  let inserted = root
    .contents
    .get("catalogs")
    .and_then(|m| m.get("react.18"))
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str());
  assert_eq!(inserted, Some("^18.0.0"));

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:react.18"),
  );
}

#[test]
fn bun_fix_insert_idempotent() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"lodash": "^4.0.0"},
    }))
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
    ])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  let catalog_obj = root.contents.pointer("/catalog").and_then(|v| v.as_object()).unwrap();
  assert_eq!(catalog_obj.len(), 2, "catalog should hold lodash + react only");
  assert_eq!(catalog_obj.get("react").and_then(|v| v.as_str()), Some("^18.0.0"));
}

#[test]
fn bun_fix_picks_root_via_fallback_chain() {
  // No existing BunCatalog instance (catalog is empty so no instances), no
  // cwd match — fallback resolves via the `workspaces` field.
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalog": {"lodash": "^4.0.0"},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  // Insert landed under /workspaces/catalog (not at top-level).
  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/workspaces/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
  );
  assert!(
    root.contents.pointer("/catalog/react").is_none(),
    "should NOT have created /catalog when /workspaces/catalog already existed"
  );
}

#[test]
fn fix_creates_default_catalog_when_zero_catalogs_pnpm() {
  // No pnpm-workspace.yaml present, PM=Pnpm. Fix should auto-create the
  // wrapper at `<cwd>/pnpm-workspace.yaml` and insert the dep.
  let ctx = TestBuilder::new()
    .with_pnpm_package_manager()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  assert!(pnpm_yaml(&ctx).is_none(), "precondition: no catalog wrapper before fix");
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).expect("yaml wrapper auto-created by fix");
  assert!(yaml.filepath.ends_with("pnpm-workspace.yaml"));
  let inserted = yaml
    .contents
    .get("catalog")
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(inserted, Some("^18.0.0".to_string()));

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
  );
}

#[test]
fn fix_creates_default_catalog_when_zero_catalogs_bun_no_workspaces() {
  // No catalogs in root pkg, no `workspaces` key, PM=Bun → write top-level
  // `/catalog` on the resolved root pkg.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({"name": "bun-root"}))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "react should have been inserted into top-level /catalog",
  );
  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
  );
}

#[test]
fn fix_creates_default_catalog_when_zero_catalogs_bun_with_workspaces() {
  // Bun root pkg has empty `workspaces` (no catalog content anywhere) →
  // discovery returns None and the auto-create path falls back to top-level
  // `/catalog`. The single `detect_catalogs` helper in `catalog_strategy/bun.rs` is used by both
  // discovery and `define`, so the locations agree.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({"name": "bun-root", "workspaces": {}}))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "react should have been inserted into top-level /catalog (no catalogs anywhere → top-level fallback)",
  );
  assert!(
    root.contents.pointer("/workspaces/catalog").is_none(),
    "should NOT have created /workspaces/catalog when no Bun catalogs existed"
  );
}

#[test]
fn cannot_infer_catalog_file_when_zero_catalogs_npm_yarn_or_unknown() {
  // PM=npm/yarn/unknown → state is `Unfixable::CannotInferCatalogFile`.
  // `fix::run` skips Unfixable issues; nothing should be written.
  let ctx = TestBuilder::new()
    .with_npm_package_manager()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  // Verify the unfixable state survives a fix run (no auto-create).
  let consumer = find_instance(&ctx, "react in /dependencies of pkg-a");
  assert_eq!(
    consumer.state.borrow().get_status_type(),
    "Unfixable",
    "consumer should already be Unfixable::CannotInferCatalogFile",
  );

  // fix::run returns Err(IssuesFound) for unfixable states. Verify no catalog
  // file was created on disk (we can't inspect ctx after Err — it's consumed).
  let disk = MockDiskIo::new();
  let result = fix::run(ctx, &SilentReporter, &disk);
  assert!(
    matches!(result, Err(SyncpackError::IssuesFound)),
    "expected IssuesFound, got {result:?}"
  );
}

#[test]
fn fix_bun_catalog_routes_to_root_idx_no_fallback() {
  // Bun fix-time uses ctx.disk.package_json_root_idx directly. The synthetic
  // root is at disk.package_json_root_idx, so insert lands there.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({"name": "bun-root"}))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  // Precondition: root_idx is set on disk.
  let root_idx = ctx
    .disk
    .package_json_root_idx
    .expect("synthetic Bun root must populate disk.package_json_root_idx");
  let ctx = run_fix_ok(ctx);
  // The insert lands on the file at the disk's root_idx slot.
  let root_file = &ctx.disk.package_json_files[root_idx];
  assert_eq!(
    root_file.contents.pointer("/catalog/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "Bun fix path must write through disk.package_json_root_idx"
  );
}

#[test]
fn fix_pnpm_catalog_creates_yaml_when_absent() {
  // 0-catalogs auto-create writes to disk.pnpm_workspace — NOT to a sources
  // arena entry.
  let ctx = TestBuilder::new()
    .with_pnpm_package_manager()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  // Precondition: no yaml on disk.
  assert!(ctx.disk.pnpm_workspace.is_none(), "no yaml on disk pre-fix");
  let ctx = run_fix_ok(ctx);
  // The auto-created yaml lives on disk; sources arena does NOT gain an entry.
  let yaml = ctx
    .disk
    .pnpm_workspace
    .as_ref()
    .expect("auto-created yaml must live on disk.pnpm_workspace")
    .root();
  assert!(yaml.is_dirty(), "auto-created yaml should be dirty after insert");
  let inserted = yaml.contents.get("catalog").and_then(|m| m.get("react")).and_then(|v| v.as_str());
  assert_eq!(inserted, Some("^18.0.0"), "react inserted into auto-created yaml");
}

use std::{
  path::{Path, PathBuf},
  sync::Mutex,
};

/// MockDiskIo wrapper that records `write_*_file` paths. Used by the
/// `pnpm_fix_writes_yaml_to_disk` test to verify the disk write loop fires.
struct RecordingDiskIo {
  inner: MockDiskIo,
  writes: Mutex<Vec<PathBuf>>,
}

impl RecordingDiskIo {
  fn recorded_writes(&self) -> Vec<PathBuf> {
    self.writes.lock().unwrap().clone()
  }
}

fn recording_disk() -> RecordingDiskIo {
  RecordingDiskIo {
    inner: MockDiskIo::new(),
    writes: Mutex::new(vec![]),
  }
}

impl crate::disk::DiskIo for RecordingDiskIo {
  fn exec_node_command(&self, cwd: &Path, args: &[&str]) -> Result<String, crate::disk::NodeJsError> {
    self.inner.exec_node_command(cwd, args)
  }

  fn path_exists(&self, p: &Path) -> bool {
    self.inner.path_exists(p)
  }

  fn is_file(&self, p: &Path) -> bool {
    self.inner.is_file(p)
  }

  fn canonicalize(&self, p: &Path) -> std::io::Result<PathBuf> {
    self.inner.canonicalize(p)
  }

  fn read_json_file<V: serde::de::DeserializeOwned>(&self, p: &Path) -> Option<Result<crate::disk::File<V>, crate::disk::DiskIoError>> {
    self.inner.read_json_file(p)
  }

  fn read_bytes(&self, p: &Path) -> Option<Result<Vec<u8>, crate::disk::DiskIoError>> {
    self.inner.read_bytes(p)
  }

  fn read_textfile(&self, p: &Path) -> Option<Result<crate::disk::File<String>, crate::disk::DiskIoError>> {
    self.inner.read_textfile(p)
  }

  fn read_yaml_file(&self, p: &Path) -> Option<Result<crate::disk::YamlFile, crate::disk::DiskIoError>> {
    self.inner.read_yaml_file(p)
  }

  fn read_yaml_typed<V: serde::de::DeserializeOwned>(&self, p: &Path) -> Option<Result<crate::disk::File<V>, crate::disk::DiskIoError>> {
    self.inner.read_yaml_typed(p)
  }

  fn write_bytes(&self, filepath: &Path, _bytes: &[u8]) -> Result<(), crate::disk::DiskIoError> {
    self.writes.lock().unwrap().push(filepath.to_path_buf());
    Ok(())
  }

  fn write_json_file<V: serde::ser::Serialize>(&self, file: &crate::disk::File<V>) -> Result<(), crate::disk::DiskIoError> {
    self.writes.lock().unwrap().push(file.filepath.clone());
    Ok(())
  }

  fn find_package_jsons(&self, root: &Path, patterns: &[String]) -> Vec<PathBuf> {
    self.inner.find_package_jsons(root, patterns)
  }
}

/// Fix removes banned catalog entries from pnpm-workspace.yaml, keeping the rest.
#[test]
fn pnpm_fix_banned_removes_from_yaml() {
  let yaml = "catalog:\n  foo: ^1.0.0\n  bar: ^2.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_version_group(json!({
      "label": "ban foo",
      "dependencies": ["foo"],
      "dependencyTypes": ["pnpmCatalog"],
      "isBanned": true,
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let yaml = pnpm_yaml(&ctx).unwrap();
  let catalog_block = yaml.contents.get("catalog").and_then(|v| v.as_mapping()).unwrap();
  assert!(
    catalog_block.get("foo").is_none(),
    "banned `foo` should have been removed from yaml /catalog; got {catalog_block:?}"
  );
  assert_eq!(
    catalog_block.get("bar").and_then(|v| v.as_str()),
    Some("^2.0.0"),
    "non-banned `bar` should still be present"
  );
  assert!(yaml.is_dirty(), "yaml should be marked dirty after banned removal");
}

/// Bun parity for the banned-catalog removal. Bun catalog instances are sourced
/// from `Source::Package` (the synthetic root package.json), so the existing
/// `remove_instance_from_disk` path with `Strategy::VersionsByName` should
/// already remove them. This test pins that behaviour.
#[test]
fn bun_fix_banned_removes_from_pkg_json() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"foo": "^1.0.0", "bar": "^2.0.0"}
    }))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_version_group(json!({
      "label": "ban foo",
      "dependencies": ["foo"],
      "dependencyTypes": ["bunCatalog"],
      "isBanned": true,
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert!(
    root.contents.pointer("/catalog/foo").is_none(),
    "banned `foo` should have been removed from bun root /catalog"
  );
  assert_eq!(
    root.contents.pointer("/catalog/bar").and_then(|v| v.as_str()),
    Some("^2.0.0"),
    "non-banned `bar` should still be present"
  );
  assert!(root.is_dirty(), "bun root should be marked dirty after banned removal");
}

/// Runs `fix` over a pnpm-workspace.yaml with `group` (a version group) and the
/// extra `config` (e.g. custom types) applied. No package.json declares the deps.
fn fix_yaml_with_group(yaml: &str, config: serde_json::Value, group: serde_json::Value) -> Context {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_config(config)
    .with_version_group(group)
    .build_and_visit_packages();
  run_fix_ok(ctx)
}

/// Bans `deps` in the pnpm `overrides` block and runs `fix`.
fn fix_banned_overrides(yaml: &str, deps: &[&str]) -> Context {
  fix_yaml_with_group(
    yaml,
    json!({}),
    json!({"dependencies": deps, "dependencyTypes": ["pnpmOverrides"], "isBanned": true}),
  )
}

/// The yaml text `fix` would write, via the production renderer.
fn rendered_yaml(ctx: &Context) -> String {
  let bytes = crate::disk::render_yaml_bytes(pnpm_yaml(ctx).expect("yaml loaded")).expect("render must succeed");
  String::from_utf8(bytes).expect("output must be UTF-8")
}

#[test]
fn pnpm_fix_banned_override_is_removed_from_yaml_keeping_siblings_and_comments() {
  let ctx = fix_banned_overrides(
    "packages:\n  - \"packages/*\"\n\n# overrides comment\noverrides:\n  # first\n  lodash: ^4.17.0 # trailing\n  react: ^18.0.0 # keep\n\nother: 1\n",
    &["lodash"],
  );

  assert_eq!(
    rendered_yaml(&ctx),
    "packages:\n  - \"packages/*\"\n\n# overrides comment\noverrides:\n  # first\n  react: ^18.0.0 # keep\n\nother: 1\n"
  );
}

#[test]
fn pnpm_fix_banned_sole_flow_style_override_removes_the_overrides_key() {
  let ctx = fix_banned_overrides(
    "packages:\n  - \"packages/*\"\noverrides: {lodash: ^4.17.0}\nother: 1\n",
    &["lodash"],
  );

  assert_eq!(rendered_yaml(&ctx), "packages:\n  - \"packages/*\"\nother: 1\n");
}

fn fix_pinned_scoped_react_override(group: serde_json::Value) -> Context {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"foo@1>react\": 19.2.6\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_version_group(group)
    .build_and_visit_packages();
  run_fix_ok(ctx)
}

#[test]
fn pnpm_fix_updates_override_keyed_by_a_selector_in_place() {
  let ctx = fix_pinned_scoped_react_override(json!({
    "label": "pin overrides",
    "dependencies": ["**>react"],
    "dependencyTypes": ["pnpmOverrides"],
    "pinVersion": "19.2.7",
  }));

  let yaml = pnpm_yaml(&ctx).unwrap();
  let overrides = yaml.contents.get("overrides").and_then(|v| v.as_mapping()).unwrap();
  assert_eq!(overrides.get("foo@1>react").and_then(|v| v.as_str()), Some("19.2.7"));
  assert_eq!(overrides.len(), 1);
}

#[test]
fn pnpm_fix_leaves_a_scoped_override_alone_for_a_group_with_no_dependencies() {
  let ctx = fix_pinned_scoped_react_override(json!({
    "label": "pin overrides",
    "dependencyTypes": ["pnpmOverrides"],
    "pinVersion": "19.2.7",
  }));

  let yaml = pnpm_yaml(&ctx).expect("pnpm-workspace.yaml is loaded");
  assert!(yaml.patches.is_empty() && !yaml.dirty, "pnpm-workspace.yaml is left as written");
}

#[test]
fn fix_banned_package_json_override_key_with_special_characters_is_removed() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "overrides": { "foo@1>bar": "^1.0.0", "keep": "^3.0.0" },
    })])
    .with_version_group(json!({
      "label": "ban",
      "dependencyTypes": ["overrides"],
      "dependencies": ["foo@1>bar"],
      "isBanned": true,
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let pkg = find_package(&ctx, "pkg-a");
  let keys: Vec<&String> = pkg.contents.get("overrides").and_then(|v| v.as_object()).unwrap().keys().collect();
  assert_eq!(keys, ["keep"], "only the sibling should remain in overrides");
  assert!(pkg.is_dirty());
}

#[test]
fn pnpm_fix_banned_override_keys_with_special_characters_are_removed_and_the_emptied_block_pruned() {
  let ctx = fix_banned_overrides(
    "overrides:\n  \"foo>bar\": ^1.0.0\n  \"foo@1>bar\": ^2.0.0\n  \"@scope/pkg\": ^3.0.0\nother: 1\n",
    &["foo>bar", "foo@1>bar", "@scope/pkg"],
  );

  assert_eq!(rendered_yaml(&ctx), "other: 1\n");
}

#[test]
fn pnpm_fix_banned_sole_override_in_crlf_yaml_keeps_crlf_line_endings() {
  let ctx = fix_banned_overrides(
    "packages:\r\n  - \"packages/*\"\r\noverrides:\r\n  lodash: ^4.17.0\r\n",
    &["lodash"],
  );
  assert_eq!(rendered_yaml(&ctx), "packages:\r\n  - \"packages/*\"\r\n");
}

#[test]
fn pnpm_fix_banned_entry_in_nested_custom_block_keeps_ancestor_with_other_keys() {
  let ctx = fix_yaml_with_group(
    "config:\n  keep: true\n  tools:\n    lodash: ^4.17.0\n",
    json!({"customTypes": {"tools": {"strategy": "versionsByName", "path": "config.tools", "source": "PnpmWorkspace"}}}),
    json!({"dependencies": ["lodash"], "dependencyTypes": ["tools"], "isBanned": true}),
  );

  assert_eq!(rendered_yaml(&ctx), "config:\n  keep: true\n");
}

#[test]
fn pnpm_fix_writes_into_the_nested_mapping_of_a_custom_block() {
  let ctx = fix_yaml_with_group(
    "config:\n  tools:\n    lodash: ^4.17.0\n",
    json!({"customTypes": {"tools": {"strategy": "versionsByName", "path": "config.tools", "source": "PnpmWorkspace"}}}),
    json!({"dependencies": ["lodash"], "dependencyTypes": ["tools"], "pinVersion": "4.17.21"}),
  );

  assert_eq!(rendered_yaml(&ctx), "config:\n  tools:\n    lodash: 4.17.21\n");
}

#[test]
fn pnpm_fix_banned_dep_is_removed_from_package_json_and_override_and_only_those_are_written() {
  // Real write (dry_run = false): the banned dep goes from a package.json
  // `dependencies` AND the pnpm `overrides`; files without it are not written.
  let mut ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  lodash: ^4.17.0\noverrides:\n  lodash: ^4.17.0\n  react: ^18.0.0\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"lodash": "^4.17.0", "react": "^18.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["lodash"], "isBanned": true}))
    .build_and_visit_packages();
  ctx.config.cli.dry_run = false;

  let disk = recording_disk();
  let ctx = fix::run(ctx, &SilentReporter, &disk).expect("fix should succeed");

  let writes = disk.recorded_writes();
  assert!(
    writes.iter().any(|p| p.ends_with("pnpm-workspace.yaml")),
    "expected a write to pnpm-workspace.yaml; got {writes:?}"
  );
  assert!(
    writes.iter().any(|p| p.ends_with("pkg-a/package.json")),
    "expected a write to pkg-a/package.json; got {writes:?}"
  );
  assert!(
    !writes.iter().any(|p| p.ends_with("pkg-b/package.json")),
    "pkg-b has no banned dep and must not be rewritten; got {writes:?}"
  );
  assert!(find_package(&ctx, "pkg-a").contents.pointer("/dependencies/lodash").is_none());
  assert_eq!(
    find_package(&ctx, "pkg-a")
      .contents
      .pointer("/dependencies/react")
      .and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "unrelated dependency in the same package.json is untouched"
  );
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  react: ^18.0.0\n");
}

const SCOPED_OVERRIDES_YAML: &str =
  "overrides:\n  zoo: ^0.9.0\n  qar@1>zoo: ^2.0.0\n  \"qar@2>zoo\": ^2.0.0\n  zoo@<2: 1.9.0\n  zoo@: 1.0.0\n  keep: ^3.0.0\n";

fn fix_scoped_overrides(group: serde_json::Value) -> Context {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(SCOPED_OVERRIDES_YAML)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}}),
    ])
    .with_version_group(group)
    .build_and_visit_packages();
  run_fix_ok(ctx)
}

#[test]
fn pnpm_fix_leaves_scoped_overrides_alone_when_syncing_a_dependency() {
  let ctx = fix_scoped_overrides(json!({"dependencies": ["zoo", "**>zoo", "zoo@*"], "preferVersion": "highestSemver"}));
  assert_eq!(rendered_yaml(&ctx), SCOPED_OVERRIDES_YAML.replace("zoo: ^0.9.0", "zoo: ^1.0.0"));
}

#[test]
fn pnpm_fix_banned_dependency_keeps_its_scoped_override_keys() {
  let ctx = fix_scoped_overrides(json!({"dependencies": ["zoo"], "isBanned": true}));
  assert_eq!(
    rendered_yaml(&ctx),
    "overrides:\n  qar@1>zoo: ^2.0.0\n  \"qar@2>zoo\": ^2.0.0\n  zoo@<2: 1.9.0\n  zoo@: 1.0.0\n  keep: ^3.0.0\n"
  );
}

#[test]
fn pnpm_fix_banned_scoped_override_keys_are_removed_and_the_rest_kept() {
  let ctx = fix_scoped_overrides(json!({"dependencies": ["zoo", "**>zoo", "zoo@*"], "isBanned": true}));
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  keep: ^3.0.0\n");
}

#[test]
fn pnpm_fix_pinned_dependency_writes_to_the_raw_key_of_a_scoped_override() {
  let ctx =
    fix_scoped_overrides(json!({"dependencies": ["zoo", "**>zoo", "zoo@*"], "dependencyTypes": ["pnpmOverrides"], "pinVersion": "3.0.0"}));
  assert_eq!(
    rendered_yaml(&ctx),
    "overrides:\n  zoo: 3.0.0\n  qar@1>zoo: 3.0.0\n  \"qar@2>zoo\": 3.0.0\n  zoo@<2: 3.0.0\n  zoo@: 3.0.0\n  keep: ^3.0.0\n"
  );
}

#[test]
fn pnpm_fix_applies_a_semver_group_range_to_the_raw_key_of_a_scoped_override() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  qar@1>zoo: 2.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_semver_group(json!({"dependencies": ["qar@1>zoo"], "range": "^"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  qar@1>zoo: ^2.0.0\n");
}

#[test]
fn fix_pinned_scoped_override_in_package_json_writes_to_the_raw_key() {
  let ctx = TestBuilder::new()
    .with_config(json!({"customTypes": {"pnpmOverridesLegacy": {"strategy": "versionsByName", "path": "pnpm.overrides"}}}))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "pnpm": {"overrides": {"qar@1>zoo": "^2.0.0", "keep": "^3.0.0"}}
    })])
    .with_version_group(json!({"dependencies": ["qar@1>zoo"], "dependencyTypes": ["pnpmOverridesLegacy"], "pinVersion": "3.0.0"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  let overrides = find_package(&ctx, "pkg-a").contents.pointer("/pnpm/overrides").cloned().unwrap();
  assert_eq!(overrides, json!({"qar@1>zoo": "3.0.0", "keep": "^3.0.0"}));
}

#[test]
fn pnpm_fix_rewrites_an_override_whose_key_holds_a_colon() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"zoo:prod\": 0.8.0 # pinned\n  keep: ^3.0.0\n")
    .with_packages(vec![json!({"name": "root", "version": "1.0.0", "dependencies": {"zoo": "1.0.0"}})])
    .with_version_group(json!({"dependencies": ["zoo:prod"], "pinVersion": "1.0.0"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  \"zoo:prod\": 1.0.0 # pinned\n  keep: ^3.0.0\n");
}

#[test]
fn pnpm_fix_leaves_an_override_with_a_type_suffix_untouched() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"zoo:prod\": 1.0.0\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^2.0.0"}}),
    ])
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  let yaml = pnpm_yaml(&ctx).expect("pnpm-workspace.yaml is loaded");
  assert!(yaml.patches.is_empty() && !yaml.dirty, "pnpm-workspace.yaml is left as written");
  let zoo = find_package(&ctx, "pkg-a").contents.pointer("/dependencies/zoo").cloned().unwrap();
  assert_eq!(zoo, json!("^2.0.0"));
}

#[test]
fn pnpm_fix_banned_dependency_removes_an_override_whose_key_holds_a_colon() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"zoo:prod\": 0.8.0\n  keep: ^3.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_version_group(json!({"dependencies": ["zoo:prod"], "isBanned": true}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  keep: ^3.0.0\n");
}

#[test]
fn pnpm_fix_applies_a_semver_group_range_to_an_unparseable_override_key() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"qar>zoo:dev\": 2.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_semver_group(json!({"dependencies": ["qar>zoo:dev"], "range": "^"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  \"qar>zoo:dev\": ^2.0.0\n");
}

#[test]
fn pnpm_fix_pinned_catalog_entry_replaces_its_alias_and_leaves_the_anchor_alone() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  react: &v 1.0.0\n  zoo: *v\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "catalog:", "react": "catalog:"}}),
    ])
    .with_version_group(json!({"dependencies": ["zoo"], "pinVersion": "3.0.0"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "catalog:\n  react: &v 1.0.0\n  zoo: 3.0.0\n");
}

#[test]
fn pnpm_fix_override_aliasing_a_catalog_entry_replaces_only_the_override() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  zoo: &v 1.0.0\noverrides:\n  zoo: *v\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "2.0.0"}})])
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "catalog:\n  zoo: &v 1.0.0\noverrides:\n  zoo: 2.0.0\n");
}

#[test]
fn pnpm_fix_overrides_sharing_an_anchor_each_get_their_own_value() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  zoo: &v 0.8.0\n  bar: *v\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "1.0.0", "bar": "2.0.0"}}),
    ])
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "overrides:\n  zoo: &v 1.0.0\n  bar: 2.0.0\n");
}

#[test]
fn pnpm_fix_pinned_anchored_catalog_entry_and_its_alias_keep_the_anchor() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  zoo: &v 1.0.0\n  other: *v\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "catalog:", "other": "catalog:"}}),
    ])
    .with_version_group(json!({"dependencies": ["zoo", "other"], "pinVersion": "3.0.0"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "catalog:\n  zoo: &v 3.0.0\n  other: *v\n");
}

/// Keeping the alias would also change `other`, which syncpack did not mean to change.
#[test]
fn pnpm_fix_gives_an_alias_its_own_value_when_only_its_anchored_entry_changes() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  zoo: &v 1.0.0\n  other: *v\n")
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "catalog:"}}),
    ])
    .with_version_group(json!({"dependencies": ["zoo"], "pinVersion": "3.0.0"}))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  assert_eq!(rendered_yaml(&ctx), "catalog:\n  zoo: &v 3.0.0\n  other: 1.0.0\n");
}

mod override_directives {
  use super::*;

  const YAML: &str = "overrides:\n  zoo: $zoo\n  bar: \"-\"\n";

  fn packages() -> Vec<serde_json::Value> {
    vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0", "bar": "1.0.0", "sib": "^1.0.0"},
        "overrides": {"zoo": "$zoo"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"sib": "^2.0.0"}}),
    ]
  }

  #[test]
  fn fix_leaves_references_and_removals_as_written_while_fixing_siblings() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages())
      .build_and_visit_packages();
    let ctx = run_fix_ok(ctx);

    let yaml = pnpm_yaml(&ctx).expect("pnpm-workspace.yaml is loaded");
    assert!(yaml.patches.is_empty() && !yaml.dirty, "pnpm-workspace.yaml is left as written");
    assert_eq!(
      find_package(&ctx, "pkg-a")
        .contents
        .pointer("/overrides/zoo")
        .and_then(|v| v.as_str()),
      Some("$zoo")
    );
    assert_eq!(
      find_package(&ctx, "pkg-a")
        .contents
        .pointer("/dependencies/sib")
        .and_then(|v| v.as_str()),
      Some("^2.0.0"),
      "a sibling mismatch elsewhere is still fixed"
    );
  }

  #[test]
  fn fix_pins_a_removal_at_its_raw_key() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages())
      .with_version_group(json!({"dependencies": ["bar"], "pinVersion": "3.0.0"}))
      .build_and_visit_packages();
    let ctx = run_fix_ok(ctx);

    let yaml = rendered_yaml(&ctx);
    assert!(yaml.contains("  bar: 3.0.0\n"), "{yaml}");
    assert!(!yaml.contains("\"-\""), "{yaml}");
    assert_eq!(
      find_package(&ctx, "pkg-a")
        .contents
        .pointer("/dependencies/bar")
        .and_then(|v| v.as_str()),
      Some("3.0.0")
    );
  }
}

mod npm_nested_overrides {
  use super::*;

  /// Runs `fix` on pkg-a with the given `overrides` block and group, and returns the resulting `overrides`.
  fn fixed_overrides(overrides: serde_json::Value, group: serde_json::Value) -> serde_json::Value {
    let mut group = group;
    group["dependencyTypes"] = json!(["overrides"]);
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "overrides": overrides})])
      .with_version_group(group)
      .build_and_visit_packages();
    let ctx = run_fix_ok(ctx);
    find_package(&ctx, "pkg-a")
      .contents
      .get("overrides")
      .cloned()
      .expect("overrides stay")
  }

  fn json_text(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap()
  }

  #[test]
  fn a_pinned_nested_leaf_is_written_in_place() {
    let result = fixed_overrides(
      json!({"keep": "1.0.0", "qar@1": {"other": "1.0.0", "zoo": "1.0.0"}}),
      json!({"dependencies": ["**>zoo"], "pinVersion": "3.0.0"}),
    );
    assert_eq!(json_text(&result), r#"{"keep":"1.0.0","qar@1":{"other":"1.0.0","zoo":"3.0.0"}}"#);
  }

  #[test]
  fn a_pinned_top_level_dot_leaf_is_written_in_place() {
    let result = fixed_overrides(
      json!({"foo": {".": "1.0.0", "bar": "1.0.0"}}),
      json!({"dependencies": ["foo"], "pinVersion": "3.0.0"}),
    );
    assert_eq!(json_text(&result), r#"{"foo":{".":"3.0.0","bar":"1.0.0"}}"#);
  }

  #[test]
  fn pruning_climbs_through_every_emptied_parent_but_keeps_siblings() {
    let result = fixed_overrides(
      json!({"keep": "1.0.0", "a": {"b": {"zoo": "1.0.0"}}, "c": {"d": {"zoo": "1.0.0"}, "e": "2.0.0"}}),
      json!({"dependencies": ["**>zoo"], "isBanned": true}),
    );
    assert_eq!(json_text(&result), r#"{"keep":"1.0.0","c":{"e":"2.0.0"}}"#);
  }

  #[test]
  fn banning_the_dot_leaf_keeps_its_siblings() {
    let result = fixed_overrides(
      json!({"foo": {".": "1.0.0", "bar": "2.0.0"}}),
      json!({"dependencies": ["foo"], "isBanned": true}),
    );
    assert_eq!(json_text(&result), r#"{"foo":{"bar":"2.0.0"}}"#);
  }

  #[test]
  fn banning_a_nested_leaf_with_scoped_package_names_removes_only_that_leaf() {
    let result = fixed_overrides(
      json!({"@s/qar": {"@s/zoo": "1.0.0", "@s/other": "1.0.0"}}),
      json!({"dependencies": ["@s/qar>@s/zoo"], "isBanned": true}),
    );
    assert_eq!(json_text(&result), r#"{"@s/qar":{"@s/other":"1.0.0"}}"#);
  }

  #[test]
  fn banning_by_joined_key_removes_only_that_leaf() {
    let result = fixed_overrides(
      json!({"zoo": "1.0.0", "qar@1": {"zoo": "1.0.0"}}),
      json!({"dependencies": ["qar@1>zoo"], "isBanned": true}),
    );
    assert_eq!(json_text(&result), r#"{"zoo":"1.0.0"}"#);
  }

  #[test]
  fn flat_overrides_are_pinned_and_removed_as_before() {
    let pinned = fixed_overrides(
      json!({"zoo": "1.0.0", "bar": "1.0.0"}),
      json!({"dependencies": ["zoo"], "pinVersion": "3.0.0"}),
    );
    assert_eq!(json_text(&pinned), r#"{"zoo":"3.0.0","bar":"1.0.0"}"#);
    let banned = fixed_overrides(
      json!({"zoo": "1.0.0", "bar": "1.0.0"}),
      json!({"dependencies": ["zoo"], "isBanned": true}),
    );
    assert_eq!(json_text(&banned), r#"{"bar":"1.0.0"}"#);
  }
}

fn fix_resolutions(group: serde_json::Value) -> Context {
  let ctx = TestBuilder::new()
    .with_yarn_package_manager()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"zoo": "^2.0.0"},
      "resolutions": {"**/zoo": "^1.0.0", "qar/zoo": "^1.0.0", "keep": "^3.0.0"},
    })])
    .with_version_group(group)
    .build_and_visit_packages();
  run_fix_ok(ctx)
}

#[test]
fn fix_rewrites_a_resolution_at_its_raw_key_and_leaves_a_scoped_one_untouched() {
  let ctx = fix_resolutions(json!({"dependencies": ["zoo"]}));

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/resolutions/**~1zoo").and_then(|v| v.as_str()),
    Some("^2.0.0")
  );
  assert_eq!(
    pkg.contents.pointer("/resolutions/qar~1zoo").and_then(|v| v.as_str()),
    Some("^1.0.0")
  );
  assert_eq!(pkg.contents.pointer("/resolutions").and_then(|v| v.as_object()).unwrap().len(), 3);
}

#[test]
fn fix_banned_resolution_is_removed_by_its_raw_key() {
  let ctx = fix_resolutions(json!({"dependencies": ["qar/zoo"], "dependencyTypes": ["resolutions"], "isBanned": true}));

  let pkg = find_package(&ctx, "pkg-a");
  let keys: Vec<&String> = pkg
    .contents
    .get("resolutions")
    .and_then(|v| v.as_object())
    .unwrap()
    .keys()
    .collect();
  assert_eq!(keys, ["**/zoo", "keep"]);
  assert!(pkg.is_dirty());
}

#[test]
fn fix_leaves_a_resolution_with_a_pnpm_type_suffix_and_the_dependency_it_resembles_untouched() {
  for value in ["-", "2.0.0"] {
    let ctx = run_fix_ok(
      TestBuilder::new()
        .with_yarn_package_manager()
        .with_packages(vec![json!({
          "name": "pkg-a",
          "version": "0.0.0",
          "dependencies": {"zoo": "1.0.0"},
          "resolutions": {"zoo:peer": value},
        })])
        .build_and_visit_packages(),
    );

    let pkg = find_package(&ctx, "pkg-a");
    assert_eq!(
      pkg.contents.pointer("/resolutions/zoo:peer").and_then(|v| v.as_str()),
      Some(value),
      "{value}"
    );
    assert_eq!(
      pkg.contents.pointer("/dependencies/zoo").and_then(|v| v.as_str()),
      Some("1.0.0"),
      "{value}"
    );
  }
}

#[test]
fn fix_reads_resolutions_as_written_outside_yarn_projects() {
  let ctx = run_fix_ok(
    TestBuilder::new()
      .with_pnpm_package_manager()
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"zoo": "1.0.0", "bar": "1.0.0", "baz": "1.0.0"},
        "resolutions": {
          "zoo:peer": "2.0.0",
          "**/zoo": "3.0.0",
          "bar": "-",
          "baz": "$baz",
        },
      })])
      .build_and_visit_packages(),
  );

  let pkg = find_package(&ctx, "pkg-a");
  let value_at = |pointer: &str| pkg.contents.pointer(pointer).and_then(|v| v.as_str());
  assert_eq!(
    value_at("/dependencies/zoo"),
    Some("1.0.0"),
    "each resolution key is its own dependency"
  );
  assert_eq!(value_at("/resolutions/zoo:peer"), Some("2.0.0"));
  assert_eq!(value_at("/resolutions/**~1zoo"), Some("3.0.0"));
  assert_eq!(value_at("/resolutions/bar"), Some("1.0.0"), "`-` is an ordinary value here");
  assert_eq!(value_at("/resolutions/baz"), Some("1.0.0"), "`$baz` is an ordinary value here");
}

#[test]
fn fix_leaves_yarn_2_globs_and_paths_of_more_than_one_parent_untouched() {
  let ctx = run_fix_ok(
    TestBuilder::new()
      .with_yarn_berry_package_manager()
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"zoo": "^2.0.0"},
        "resolutions": {"**/zoo": "1.0.0", "*/zoo": "1.0.0", "a/b/zoo": "1.0.0"},
      })])
      .build_and_visit_packages(),
  );

  let pkg = find_package(&ctx, "pkg-a");
  let value_at = |pointer: &str| pkg.contents.pointer(pointer).and_then(|v| v.as_str());
  assert_eq!(value_at("/dependencies/zoo"), Some("^2.0.0"));
  for pointer in ["/resolutions/**~1zoo", "/resolutions/*~1zoo", "/resolutions/a~1b~1zoo"] {
    assert_eq!(value_at(pointer), Some("1.0.0"), "{pointer}");
  }
}

fn cannot_infer_catalog_file_fixture(ctx: TestBuilder) -> Context {
  ctx
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages()
}

fn assert_unfixable_and_nothing_written(ctx: Context) {
  let consumer = find_instance(&ctx, "react in /dependencies of pkg-a");
  assert_eq!(consumer.state.borrow().get_status_type(), "Unfixable");
  assert!(ctx.disk.pnpm_workspace.is_none(), "no pnpm-workspace.yaml should exist");

  let disk = recording_disk();
  let result = fix::run(ctx, &SilentReporter, &disk);
  assert!(
    matches!(result, Err(SyncpackError::IssuesFound)),
    "expected IssuesFound, got {result:?}"
  );
  assert!(
    disk.recorded_writes().is_empty(),
    "nothing should be written; got {:?}",
    disk.recorded_writes()
  );
}

#[tokio::test]
async fn bun_fix_without_root_package_json_leaves_consumers_and_returns_issues_found() {
  let run = TestBuilder::new()
    .with_subcommand("fix")
    .with_bun_package_manager()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"zod": "^3.0.0", "react": "18.0.0"},
      }),
      json!({
        "name": "pkg-b",
        "version": "0.0.0",
        "dependencies": {"zod": "^3.0.0", "react": "18.2.0"},
      }),
    ])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["zod"],
      "policy": "catalog",
    }))
    .run_command()
    .await;

  assert!(
    matches!(run.result, Err(SyncpackError::IssuesFound)),
    "expected IssuesFound, got {:?}",
    run.result
  );

  let written = |relative: &str| run.disk.written_text(&run.disk.root().join(relative));
  let pkg_a: serde_json::Value =
    serde_json::from_str(&written("packages/pkg-a/package.json").expect("the react fix is written to pkg-a")).expect("pkg-a is valid json");
  assert_eq!(
    pkg_a.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("18.2.0"),
    "an unrelated fix is still written"
  );
  assert_eq!(
    pkg_a.pointer("/dependencies/zod").and_then(|v| v.as_str()),
    Some("^3.0.0"),
    "the consumer must not point at a catalog that was never written"
  );
  assert!(written("package.json").is_none(), "the root package.json must not be created");
}

#[test]
fn fix_cannot_infer_catalog_file_when_zero_catalogs_yarn() {
  assert_unfixable_and_nothing_written(cannot_infer_catalog_file_fixture(TestBuilder::new().with_yarn_package_manager()));
}

#[test]
fn fix_cannot_infer_catalog_file_when_zero_catalogs_unknown_package_manager() {
  assert_unfixable_and_nothing_written(cannot_infer_catalog_file_fixture(TestBuilder::new().with_unknown_package_manager()));
}

#[test]
fn bun_fix_missing_from_named_catalog_in_workspaces() {
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalogs": {"react18": {"lodash": "^4.0.0"}},
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let root = find_package(&ctx, "bun-root");
  assert_eq!(
    root.contents.pointer("/workspaces/catalogs/react18/react").and_then(|v| v.as_str()),
    Some("^18.0.0"),
    "react should be inserted into /workspaces/catalogs/react18",
  );
  assert!(
    root.contents.pointer("/catalogs").is_none(),
    "no top-level /catalogs should be created"
  );
  assert!(root.is_dirty(), "root package.json should be dirty");

  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:react18"),
  );
}

#[test]
fn pnpm_fix_adds_default_catalog_to_existing_workspace_yaml_without_catalogs() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("packages:\n  - \"packages/*\"\n")
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  assert!(pnpm_yaml(&ctx).unwrap().is_dirty(), "yaml should be dirty");
  assert_eq!(rendered_yaml(&ctx), "packages:\n  - \"packages/*\"\ncatalog:\n  react: ^18.0.0\n");
  let pkg = find_package(&ctx, "pkg-a");
  assert_eq!(
    pkg.contents.pointer("/dependencies/react").and_then(|v| v.as_str()),
    Some("catalog:"),
  );
}

/// Banning the only catalog entry leaves a comment-only file; a later fix
/// must still be able to add a catalog entry to it.
#[test]
fn pnpm_fix_adds_catalog_entry_to_file_left_comment_only_by_a_ban() {
  let banned = TestBuilder::new()
    .with_pnpm_catalogs("# my workspace\ncatalog:\n  foo: ^1.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_version_group(json!({
      "label": "ban foo",
      "dependencies": ["foo"],
      "dependencyTypes": ["pnpmCatalog"],
      "isBanned": true,
    }))
    .build_and_visit_packages();
  let banned = run_fix_ok(banned);
  let left_behind = String::from_utf8(crate::disk::render_yaml_bytes(pnpm_yaml(&banned).unwrap()).expect("ban render")).unwrap();
  assert_eq!(left_behind, "# my workspace\n");

  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(&left_behind)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^18.0.0"},
    })])
    .with_version_group(json!({
      "label": "enforce catalog",
      "dependencies": ["react"],
      "policy": "catalog",
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);
  let rendered = crate::disk::render_yaml_bytes(pnpm_yaml(&ctx).unwrap()).expect("add after ban must render");
  assert_eq!(String::from_utf8(rendered).unwrap(), "# my workspace\ncatalog:\n  react: ^18.0.0\n");
}

fn pnpm_catalog_policy_run(yaml: &str, version_groups: Vec<serde_json::Value>) -> TestBuilder {
  let mut builder = TestBuilder::new()
    .with_subcommand("fix")
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^17.0.0"},
    })]);
  for group in version_groups {
    builder = builder.with_version_group(group);
  }
  builder
}

#[tokio::test]
async fn pnpm_fix_does_not_write_yaml_it_cannot_parse_back_when_the_workspace_file_is_a_null_scalar() {
  let run = pnpm_catalog_policy_run(
    "null\n",
    vec![json!({"label": "enforce catalog", "dependencies": ["react"], "policy": "catalog"})],
  )
  .run_command()
  .await;

  let root = run.disk.root().to_path_buf();
  let yaml_written = run.disk.written_text(&root.join("pnpm-workspace.yaml"));
  let consumer_written = run.disk.written_text(&root.join("packages/pkg-a/package.json"));
  assert!(run.result.is_err(), "fix must not report success");
  assert_eq!(yaml_written, None, "the yaml must be left untouched");
  assert_eq!(
    consumer_written, None,
    "package.json must not be written when the yaml cannot be rendered"
  );
}

#[tokio::test]
async fn pnpm_fix_bans_the_last_catalog_entry_and_adds_another_in_one_run() {
  let run = pnpm_catalog_policy_run(
    "# ws\ncatalog:\n  foo: ^1.0.0\n",
    vec![
      json!({"label": "ban foo", "dependencies": ["foo"], "dependencyTypes": ["pnpmCatalog"], "isBanned": true}),
      json!({"label": "enforce catalog", "dependencies": ["react"], "policy": "catalog"}),
    ],
  )
  .run_command()
  .await;

  assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result);
  let written = run
    .disk
    .written_text(&run.disk.root().join("pnpm-workspace.yaml"))
    .expect("the yaml is written");
  assert_eq!(written, "# ws\ncatalog:\n  react: ^17.0.0\n");
  let reparsed: serde_json::Value = yaml_serde::from_str(&written).expect("written yaml must parse");
  assert_eq!(reparsed, json!({"catalog": {"react": "^17.0.0"}}));
}

fn written_react(run: &crate::test::builder::CommandRun, package: &str) -> Option<String> {
  let text = run
    .disk
    .written_text(&run.disk.root().join(format!("packages/{package}/package.json")))?;
  let json: serde_json::Value = serde_json::from_str(&text).expect("a package.json is written");
  json.pointer("/dependencies/react").and_then(|v| v.as_str()).map(str::to_string)
}

mod yarn_catalog_file {
  use super::*;

  const YARNRC_PATH: &str = ".yarnrc.yml";

  fn yarn_fix_run(yarnrc: &str, version_group: serde_json::Value) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_yarn_package_manager()
      .with_text_file(YARNRC_PATH, yarnrc)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(version_group)
  }

  fn pin_catalog_entries() -> serde_json::Value {
    json!({"dependencies": ["**"], "dependencyTypes": ["!local", "!prod"], "pinVersion": "2.5.0"})
  }

  fn ban_react() -> serde_json::Value {
    json!({"dependencies": ["react"], "isBanned": true})
  }

  fn written_yarnrc(run: &crate::test::builder::CommandRun) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(YARNRC_PATH))
  }

  #[tokio::test]
  async fn fix_pins_an_entry_of_a_catalog_whose_name_is_a_number() {
    let run = yarn_fix_run("catalogs:\n  1:\n    react: ^1.0.0\n", pin_catalog_entries())
      .run_command()
      .await;
    let written = written_yarnrc(&run).expect("the .yarnrc.yml is written");
    assert_eq!(written, "catalogs:\n  1:\n    react: 2.5.0\n");
  }

  #[tokio::test]
  async fn fix_pins_an_entry_of_a_catalog_whose_name_is_a_float() {
    let run = yarn_fix_run("catalogs:\n  1.10:\n    react: ^1.0.0\n", pin_catalog_entries())
      .run_command()
      .await;
    let written = written_yarnrc(&run).expect("the .yarnrc.yml is written");
    assert_eq!(written, "catalogs:\n  1.10:\n    react: 2.5.0\n");
  }

  #[tokio::test]
  async fn fix_pins_an_entry_of_a_catalog_whose_name_is_a_boolean() {
    let run = yarn_fix_run("catalogs:\n  true:\n    react: ^1.0.0\n", pin_catalog_entries())
      .run_command()
      .await;
    let written = written_yarnrc(&run).expect("the .yarnrc.yml is written");
    assert_eq!(written, "catalogs:\n  true:\n    react: 2.5.0\n");
  }

  fn assert_refused_without_writing(run: &crate::test::builder::CommandRun) {
    match &run.result {
      Err(crate::errors::SyncpackError::WriteErrors(errors)) => assert!(
        errors
          .0
          .iter()
          .any(|e| matches!(e.error, crate::disk::DiskIoError::YamlNotReadBack)),
        "expected YamlNotReadBack, got {errors:?}"
      ),
      other => panic!("expected WriteErrors, got {:?}", other.as_ref().map(|_| "Ok")),
    }
    assert_eq!(written_yarnrc(run), None, "the .yarnrc.yml must not be written");
    let consumer = run.disk.written_text(&run.disk.root().join("packages/pkg-b/package.json"));
    assert_eq!(consumer, None, "package.json must not be written when the yaml is refused");
  }

  fn yarn_fix_run_with_consumer_mismatch(yarnrc: &str, catalog_group: serde_json::Value) -> TestBuilder {
    yarn_fix_run(yarnrc, catalog_group)
      .with_package(json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}))
      .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "pinVersion": "2.5.0"}))
  }

  #[tokio::test]
  async fn fix_refuses_to_edit_a_catalog_whose_name_is_both_quoted_and_bare() {
    let yarnrc = "catalogs:\n  '1':\n    react: ^1.0.0\n  1:\n    react: ^2.0.0\n";
    let run = yarn_fix_run_with_consumer_mismatch(yarnrc, pin_catalog_entries())
      .run_command()
      .await;
    assert_refused_without_writing(&run);
  }

  #[tokio::test]
  async fn fix_refuses_to_edit_an_entry_whose_name_is_both_quoted_and_bare() {
    let yarnrc = "catalog:\n  '1': ^1.0.0\n  1: ^2.0.0\n";
    let run = yarn_fix_run_with_consumer_mismatch(yarnrc, pin_catalog_entries())
      .run_command()
      .await;
    assert_refused_without_writing(&run);
  }

  #[tokio::test]
  async fn fix_bans_an_entry_of_a_catalog_whose_name_is_a_number() {
    let run = yarn_fix_run("catalogs:\n  1:\n    react: ^1.0.0\n    lodash: ^4.0.0\n", ban_react())
      .run_command()
      .await;
    let written = written_yarnrc(&run).expect("the banned entry is removed from the .yarnrc.yml");
    assert_eq!(written, "catalogs:\n  1:\n    lodash: ^4.0.0\n");
  }

  #[tokio::test]
  async fn fix_bans_the_last_entry_of_a_catalog_whose_name_is_a_number() {
    let run = yarn_fix_run("# ws\ncatalogs:\n  1:\n    react: ^1.0.0\nnodeLinker: node-modules\n", ban_react())
      .run_command()
      .await;
    let written = written_yarnrc(&run).expect("the banned entry is removed from the .yarnrc.yml");
    assert_eq!(written, "# ws\nnodeLinker: node-modules\n");
  }

  const REAL_YARNRC: &str = "# yarn settings\nnodeLinker: node-modules\nnpmAuthToken: \"SECRET\"\ncatalog:\n  react: ^18.0.0\n";

  fn pin_react_run(yarnrc: &str) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_yarn_package_manager()
      .with_text_file(YARNRC_PATH, yarnrc)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "^18.0.0"},
      })])
      .with_version_group(json!({"dependencies": ["react"], "pinVersion": "18.2.0"}))
  }

  #[tokio::test]
  async fn fix_writes_the_yarnrc_with_only_the_version_changed() {
    let run = pin_react_run(REAL_YARNRC).run_command().await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result);
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "# yarn settings\nnodeLinker: node-modules\nnpmAuthToken: \"SECRET\"\ncatalog:\n  react: 18.2.0\n"
    );
    let consumer = run.disk.written_text(&run.disk.root().join("packages/pkg-a/package.json"));
    assert!(consumer.is_some_and(|text| text.contains("18.2.0")), "the consumer is written too");
  }

  #[tokio::test]
  async fn fix_removes_a_banned_entry_from_the_yarnrc_and_keeps_its_other_settings() {
    let run = yarn_fix_run(
      "# yarn settings\nnodeLinker: node-modules\ncatalog:\n  react: ^18.0.0\n  lodash: ^4.0.0\n",
      ban_react(),
    )
    .run_command()
    .await;
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "# yarn settings\nnodeLinker: node-modules\ncatalog:\n  lodash: ^4.0.0\n"
    );
  }

  #[tokio::test]
  async fn a_yarnrc_definition_to_fix_is_reported_in_the_yarnrc() {
    let fix = yarn_fix_run("catalog:\n  react: ^18.3.1\n", ban_react()).with_flag("--dry-run");
    let (result, lines) = run_and_capture(fix).await;
    assert!(result.is_ok(), "{:?}", result.err());
    assert_eq!(
      printed(lines)[1..],
      ["   1x react", "      ✓  ← ^18.3.1 in .yarnrc.yml at .catalog (IsBanned)"]
    );
  }

  #[tokio::test]
  async fn fix_writes_no_package_json_when_the_yarnrc_cannot_be_rendered() {
    // Banning the last entry empties the document, which cannot be read back
    // once the document end marker is left behind.
    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_yarn_package_manager()
      .with_text_file(YARNRC_PATH, "catalog:\n  react: ^18.0.0\n...\n")
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"lodash": "^4.0.0"},
      })])
      .with_version_group(ban_react_catalog_entry())
      .with_version_group(json!({"dependencies": ["lodash"], "pinVersion": "4.17.21"}))
      .run_command()
      .await;
    let err = run.result.as_ref().err().map(|err| format!("{err:?}"));
    assert!(err.is_some(), "fix must not report success");
    assert_eq!(written_yarnrc(&run), None, "the .yarnrc.yml must be left untouched");
    assert_eq!(
      run.disk.written_text(&run.disk.root().join("packages/pkg-a/package.json")),
      None,
      "package.json must not be written when the .yarnrc.yml cannot be rendered"
    );
  }

  fn ban_react_catalog_entry() -> serde_json::Value {
    json!({"dependencies": ["react"], "dependencyTypes": ["yarnCatalog"], "isBanned": true})
  }

  fn react_consumers() -> Vec<serde_json::Value> {
    vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
    ]
  }

  fn fix_react_into_a_catalog(package_manager_field: Option<&str>, yarnrc: Option<&str>) -> TestBuilder {
    let mut builder = TestBuilder::new()
      .with_subcommand("fix")
      .with_yarn_package_manager()
      .with_packages(react_consumers())
      .with_version_group(json!({"label": "enforce catalog", "dependencies": ["react"], "policy": "catalog"}));
    if let Some(field) = package_manager_field {
      builder = builder.with_package_manager_field(field);
    }
    if let Some(yarnrc) = yarnrc {
      builder = builder.with_text_file(YARNRC_PATH, yarnrc);
    }
    builder
  }

  #[tokio::test]
  async fn fix_adds_a_catalog_to_an_existing_yarnrc_and_points_consumers_at_it() {
    let yarnrc = "# project settings\nnodeLinker: node-modules\n";
    let run = fix_react_into_a_catalog(Some("yarn@4.10.0"), Some(yarnrc)).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "# project settings\nnodeLinker: node-modules\ncatalog:\n  react: ^18.0.0\n"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn fix_creates_the_yarnrc_when_there_is_none() {
    let run = fix_react_into_a_catalog(Some("yarn@4.10.0"), None).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is created"),
      "catalog:\n  react: ^18.0.0\n"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn fix_writes_nothing_for_a_catalog_when_yarn_does_not_support_catalogs() {
    let run = fix_react_into_a_catalog(Some("yarn@4.9.4"), None).run_command().await;
    assert!(
      matches!(run.result, Err(crate::errors::SyncpackError::IssuesFound)),
      "expected IssuesFound, got {:?}",
      run.result.as_ref().map(|_| "Ok")
    );
    assert_eq!(written_yarnrc(&run), None, "no .yarnrc.yml may be written");
    assert_eq!(written_react(&run, "pkg-a"), None, "pkg-a must not change");
    assert_eq!(written_react(&run, "pkg-b"), None, "pkg-b must not change");
  }

  #[tokio::test]
  async fn fix_adds_a_missing_entry_to_the_existing_default_catalog_without_a_package_manager_field() {
    let yarnrc = "catalog:\n  lodash: ^4.0.0\n";
    let run = fix_react_into_a_catalog(None, Some(yarnrc)).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "catalog:\n  lodash: ^4.0.0\n  react: ^18.0.0\n"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn fix_adds_a_missing_entry_to_the_only_named_catalog() {
    let yarnrc = "catalogs:\n  react17:\n    lodash: ^4.0.0\n";
    let run = fix_react_into_a_catalog(None, Some(yarnrc)).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "catalogs:\n  react17:\n    lodash: ^4.0.0\n    react: ^18.0.0\n"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:react17"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:react17"));
  }

  fn react_18_2_consumers() -> Vec<serde_json::Value> {
    vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "18.2.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "18.2.0"}}),
    ]
  }

  fn fix_react_18_2_into_a_catalog(yarnrc: &str) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_yarn_package_manager()
      .with_package_manager_field("yarn@4.10.0")
      .with_text_file(YARNRC_PATH, yarnrc)
      .with_packages(react_18_2_consumers())
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
  }

  #[tokio::test]
  async fn fix_fills_in_a_null_catalog_block_and_points_consumers_at_it() {
    let run = fix_react_18_2_into_a_catalog("nodeLinker: node-modules\ncatalog:\n")
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "nodeLinker: node-modules\ncatalog:\n  react: 18.2.0\n"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn fix_fills_in_an_explicit_null_catalog_value_and_keeps_the_rest_of_the_file() {
    let run = fix_react_18_2_into_a_catalog("nodeLinker: node-modules\ncatalog: ~\n")
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    let written = written_yarnrc(&run).expect("the .yarnrc.yml is written");
    assert!(written.starts_with("nodeLinker: node-modules\n"), "got {written:?}");
    let parsed: serde_json::Value = yaml_serde::from_str(&written).expect("the .yarnrc.yml reads back");
    assert_eq!(
      parsed,
      json!({"nodeLinker": "node-modules", "catalog": {"react": "18.2.0"}}),
      "got {written:?}"
    );
    assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
    assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn fix_writes_no_package_json_when_the_yarnrc_cannot_be_written() {
    let run = fix_react_18_2_into_a_catalog("nodeLinker: node-modules\n")
      .with_unwritable_file(YARNRC_PATH)
      .run_command()
      .await;
    assert!(run.result.is_err(), "fix must report the failed write");
    assert_eq!(written_yarnrc(&run), None);
    assert_eq!(written_react(&run, "pkg-a"), None, "pkg-a must not point at a missing catalog");
    assert_eq!(written_react(&run, "pkg-b"), None, "pkg-b must not point at a missing catalog");
  }
}

fn pnpm_react_18_2_into_a_catalog(yaml: &str) -> TestBuilder {
  TestBuilder::new()
    .with_subcommand("fix")
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "18.2.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "18.2.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
}

#[tokio::test]
async fn pnpm_fix_fills_in_a_null_catalog_block_and_points_consumers_at_it() {
  let run = pnpm_react_18_2_into_a_catalog("catalog:\n").run_command().await;
  assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
  let yaml = run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml"));
  assert_eq!(yaml.as_deref(), Some("catalog:\n  react: 18.2.0\n"));
  assert_eq!(written_react(&run, "pkg-a").as_deref(), Some("catalog:"));
  assert_eq!(written_react(&run, "pkg-b").as_deref(), Some("catalog:"));
}

#[tokio::test]
async fn pnpm_fix_writes_nothing_over_a_catalog_block_which_is_not_a_mapping() {
  for catalog in [
    "catalog: [a, b]\n",
    "catalog: foo\n",
    "catalog: 0\n",
    "catalogs:\n  default: hello\n",
    "catalogs:\n  default: []\n",
  ] {
    let run = pnpm_react_18_2_into_a_catalog(&format!("packages:\n  - \"packages/*\"\n{catalog}"))
      .run_command()
      .await;
    assert!(run.result.is_err(), "{catalog:?}: fix must report the failed write");
    assert_eq!(
      run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml")),
      None,
      "{catalog:?}: pnpm-workspace.yaml must not be written"
    );
    assert_eq!(written_react(&run, "pkg-a"), None, "{catalog:?}: pkg-a must not change");
    assert_eq!(written_react(&run, "pkg-b"), None, "{catalog:?}: pkg-b must not change");
  }
}

#[tokio::test]
async fn pnpm_fix_writes_no_package_json_when_the_workspace_yaml_cannot_be_written() {
  let run = pnpm_react_18_2_into_a_catalog("packages:\n  - \"packages/*\"\n")
    .with_unwritable_file("pnpm-workspace.yaml")
    .run_command()
    .await;
  assert!(run.result.is_err(), "fix must report the failed write");
  assert_eq!(run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml")), None);
  assert_eq!(written_react(&run, "pkg-a"), None, "pkg-a must not point at a missing catalog");
  assert_eq!(written_react(&run, "pkg-b"), None, "pkg-b must not point at a missing catalog");
}

/// `catalogs.default` is the default catalog for pnpm and Bun, and a project
/// may not define it twice.
mod catalogs_default {
  use super::*;

  const PNPM_BOTH: &str = "catalog:\n  react: ^18.0.0\ncatalogs:\n  default:\n    lodash: ^4.0.0\n";

  fn catalog_policy() -> serde_json::Value {
    json!({"dependencyTypes": ["prod"], "policy": "catalog"})
  }

  fn consumer(dependencies: serde_json::Value) -> serde_json::Value {
    json!({"name": "pkg-a", "version": "0.0.0", "dependencies": dependencies})
  }

  fn pnpm(yaml: &str, subcommand: &str) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand(subcommand)
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![consumer(json!({"react": "^18.0.0"}))])
      .with_version_group(catalog_policy())
  }

  fn bun(root: serde_json::Value, subcommand: &str) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand(subcommand)
      .with_bun_catalogs(root)
      .with_packages(vec![consumer(json!({"react": "^18.0.0"}))])
      .with_version_group(catalog_policy())
  }

  fn bun_both() -> serde_json::Value {
    json!({"name": "bun-root", "catalog": {"react": "^18.0.0"}, "catalogs": {"default": {"lodash": "^4.0.0"}}})
  }

  fn assert_errored_without_writing(run: &crate::test::builder::CommandRun, file: &str, label: &str) {
    let message = match &run.result {
      Err(error) => error.to_string(),
      Ok(_) => panic!("{label}: expected an error"),
    };
    assert!(message.contains(file), "{label}: error must name {file}: {message}");
    assert!(
      message.contains("catalogs.default"),
      "{label}: error must name the clash: {message}"
    );
    for path in [file, "packages/pkg-a/package.json"] {
      assert_eq!(
        run.disk.written_text(&run.disk.root().join(path)),
        None,
        "{label}: {path} must not be written"
      );
    }
  }

  #[tokio::test]
  async fn pnpm_catalog_and_catalogs_default_stop_list_lint_and_fix() {
    for subcommand in ["list", "lint", "fix"] {
      let run = pnpm(PNPM_BOTH, subcommand).run_command().await;
      assert_errored_without_writing(&run, "pnpm-workspace.yaml", subcommand);
    }
  }

  #[tokio::test]
  async fn bun_catalog_and_catalogs_default_stop_list_lint_and_fix() {
    for subcommand in ["list", "lint", "fix"] {
      let run = bun(bun_both(), subcommand).run_command().await;
      assert_errored_without_writing(&run, "package.json", subcommand);
    }
  }

  #[tokio::test]
  async fn pnpm_empty_catalog_and_catalogs_default_are_not_an_error() {
    let run = pnpm("catalog: {}\ncatalogs:\n  default:\n    react: ^18.0.0\n", "lint")
      .run_command()
      .await;
    // The consumer can be fixed, so lint reports issues rather than a catalog error.
    let message = run.result.as_ref().err().map(ToString::to_string).unwrap_or_default();
    assert!(!message.contains("catalogs.default"), "unexpected clash error: {message}");
  }

  #[tokio::test]
  async fn list_runs_with_only_catalog_or_only_catalogs_default() {
    let using_catalog = || vec![consumer(json!({"react": "catalog:"}))];
    let runs = [
      pnpm("catalog:\n  react: ^18.0.0\n", "list")
        .with_packages(using_catalog())
        .run_command()
        .await,
      pnpm("catalogs:\n  default:\n    react: ^18.0.0\n", "list")
        .with_packages(using_catalog())
        .run_command()
        .await,
      bun(json!({"name": "bun-root", "catalog": {"react": "^18.0.0"}}), "list")
        .with_packages(using_catalog())
        .run_command()
        .await,
      bun(json!({"name": "bun-root", "catalogs": {"default": {"react": "^18.0.0"}}}), "list")
        .with_packages(using_catalog())
        .run_command()
        .await,
    ];
    for (idx, run) in runs.iter().enumerate() {
      assert!(
        run.result.is_ok(),
        "run {idx}: list must succeed, got {:?}",
        run.result.as_ref().err()
      );
    }
  }

  #[tokio::test]
  async fn pnpm_fix_adds_a_missing_entry_to_catalogs_default_when_it_is_the_only_default_block() {
    let run = pnpm("catalogs:\n  default:\n    lodash: ^4.0.0\n", "fix").run_command().await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let written = run
      .disk
      .written_text(&run.disk.root().join("pnpm-workspace.yaml"))
      .expect("the yaml is written");
    assert_eq!(written, "catalogs:\n  default:\n    lodash: ^4.0.0\n    react: ^18.0.0\n");
    assert_eq!(written_react(&run, "pkg-a"), Some("catalog:".to_string()));
  }

  #[tokio::test]
  async fn bun_fix_adds_a_missing_entry_to_catalogs_default_when_it_is_the_only_default_block() {
    let run = bun(json!({"name": "bun-root", "catalogs": {"default": {"lodash": "^4.0.0"}}}), "fix")
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let written = run
      .disk
      .written_text(&run.disk.root().join("package.json"))
      .expect("the root package.json is written");
    let root: serde_json::Value = serde_json::from_str(&written).expect("root package.json is valid json");
    assert_eq!(root.pointer("/catalogs/default/react"), Some(&json!("^18.0.0")));
    assert_eq!(root.pointer("/catalogs/default/lodash"), Some(&json!("^4.0.0")));
    assert_eq!(root.pointer("/catalog"), None, "no second default block may be created");
    assert_eq!(written_react(&run, "pkg-a"), Some("catalog:".to_string()));
  }

  const DEFAULT_ONLY_YAML: &str =
    "# keep me\ncatalogs:\n  default:\n    react: ^18.0.0\n    \"@scope/x\": 1.0.0\n    zod: 3.0.0\n  other:\n    react: 17.0.0\n";

  fn unrelated_consumer() -> Vec<serde_json::Value> {
    vec![json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"left-pad": "1.0.0"}})]
  }

  fn pnpm_default_entries() -> TestBuilder {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(DEFAULT_ONLY_YAML)
      .with_packages(unrelated_consumer())
  }

  fn bun_default_entries(root: serde_json::Value) -> TestBuilder {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_bun_catalogs(root)
      .with_packages(unrelated_consumer())
  }

  fn bun_default_root() -> serde_json::Value {
    json!({"catalogs": {
      "default": {"react": "^18.0.0", "@scope/x": "1.0.0", "zod": "3.0.0"},
      "other": {"react": "17.0.0"}
    }})
  }

  fn written_root(run: &crate::test::builder::CommandRun) -> serde_json::Value {
    let text = run
      .disk
      .written_text(&run.disk.root().join("package.json"))
      .expect("the root package.json is written");
    serde_json::from_str(&text).expect("root package.json is valid json")
  }

  #[tokio::test]
  async fn pnpm_fix_rewrites_catalogs_default_entries_in_place_for_a_semver_range() {
    let run = pnpm_default_entries()
      .with_semver_group(json!({"dependencyTypes": ["pnpmCatalog"], "range": "~"}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let written = run
      .disk
      .written_text(&run.disk.root().join("pnpm-workspace.yaml"))
      .expect("the yaml is written");
    assert_eq!(
      written,
      "# keep me\ncatalogs:\n  default:\n    react: ~18.0.0\n    \"@scope/x\": ~1.0.0\n    zod: ~3.0.0\n  other:\n    react: 17.0.0\n"
    );
  }

  #[tokio::test]
  async fn pnpm_fix_removes_banned_entries_from_catalogs_default() {
    let run = pnpm_default_entries()
      .with_version_group(json!({"dependencies": ["@scope/x", "zod"], "dependencyTypes": ["pnpmCatalog"], "isBanned": true}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let written = run
      .disk
      .written_text(&run.disk.root().join("pnpm-workspace.yaml"))
      .expect("the yaml is written");
    assert_eq!(
      written,
      "# keep me\ncatalogs:\n  default:\n    react: ^18.0.0\n  other:\n    react: 17.0.0\n"
    );
  }

  #[tokio::test]
  async fn bun_fix_rewrites_catalogs_default_entries_in_place_for_a_semver_range() {
    let run = bun_default_entries(bun_default_root())
      .with_semver_group(json!({"dependencyTypes": ["bunCatalog"], "range": "~"}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let root = written_root(&run);
    assert_eq!(
      root.pointer("/catalogs"),
      Some(&json!({
        "default": {"react": "~18.0.0", "@scope/x": "~1.0.0", "zod": "~3.0.0"},
        "other": {"react": "17.0.0"}
      }))
    );
    assert_eq!(root.pointer("/catalog"), None, "no second default block may be created");
  }

  #[tokio::test]
  async fn bun_fix_removes_banned_entries_from_catalogs_default() {
    let run = bun_default_entries(bun_default_root())
      .with_version_group(json!({"dependencies": ["@scope/x", "zod"], "dependencyTypes": ["bunCatalog"], "isBanned": true}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let root = written_root(&run);
    assert_eq!(
      root.pointer("/catalogs"),
      Some(&json!({"default": {"react": "^18.0.0"}, "other": {"react": "17.0.0"}}))
    );
  }

  #[tokio::test]
  async fn bun_workspaces_fix_rewrites_and_removes_catalogs_default_entries_in_place() {
    let fragment = || bun_default_root();
    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_bun_workspaces_catalogs(fragment())
      .with_packages(unrelated_consumer())
      .with_semver_group(json!({"dependencyTypes": ["bunCatalog"], "range": "~"}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let root = written_root(&run);
    assert_eq!(
      root.pointer("/workspaces/catalogs"),
      Some(&json!({
        "default": {"react": "~18.0.0", "@scope/x": "~1.0.0", "zod": "~3.0.0"},
        "other": {"react": "17.0.0"}
      }))
    );
    assert_eq!(root.pointer("/workspaces/catalog"), None);

    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_bun_workspaces_catalogs(fragment())
      .with_packages(unrelated_consumer())
      .with_version_group(json!({"dependencies": ["@scope/x", "zod"], "dependencyTypes": ["bunCatalog"], "isBanned": true}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    assert_eq!(
      written_root(&run).pointer("/workspaces/catalogs"),
      Some(&json!({"default": {"react": "^18.0.0"}, "other": {"react": "17.0.0"}}))
    );
  }
}

/// A catalog name containing `/` or `~` is edited in place, under the
/// literal key, never as nested keys.
#[tokio::test]
async fn pnpm_fix_edits_a_catalog_whose_name_contains_slash_or_tilde() {
  for name in ["a/b", "t~x", "~1"] {
    let yaml = format!("catalogs:\n  {name}:\n    react: ^17.0.0\n    lodash: ^4.0.0\n");
    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(&yaml)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": ["!local", "!prod"], "pinVersion": "2.5.0"}))
      .with_version_group(json!({"dependencies": ["lodash"], "dependencyTypes": ["!local", "!prod"], "isBanned": true}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    assert_eq!(
      run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml")),
      Some(format!("catalogs:\n  {name}:\n    react: 2.5.0\n"))
    );
  }
}

/// A `catalog:` instance in a highestSemver group decides only when the
/// catalog it references defines the dependency.
mod catalog_protocol_in_preferred_semver_group {
  use super::*;

  fn builder(yaml: &str, specifiers: &[&str]) -> TestBuilder {
    let packages = specifiers
      .iter()
      .enumerate()
      .map(|(index, specifier)| json!({"name": format!("pkg-{index}"), "version": "0.0.0", "dependencies": {"foo": specifier}}))
      .collect();
    TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(yaml)
      .with_packages(packages)
  }

  fn written_foo(run: &crate::test::builder::CommandRun, index: usize) -> Option<String> {
    let text = run
      .disk
      .written_text(&run.disk.root().join(format!("packages/pkg-{index}/package.json")))?;
    let json: serde_json::Value = serde_json::from_str(&text).expect("a package.json is written");
    json.pointer("/dependencies/foo").and_then(|v| v.as_str()).map(str::to_string)
  }

  fn written_yaml(run: &crate::test::builder::CommandRun) -> Option<String> {
    run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml"))
  }

  #[tokio::test]
  async fn defines_the_dependency_with_the_highest_specifier_and_rewrites_the_others() {
    let run = builder("catalog:\n  lodash: ^4.0.0\n", &["catalog:", "^1.0.0", "^2.0.0"])
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result);
    assert_eq!(written_yaml(&run).as_deref(), Some("catalog:\n  lodash: ^4.0.0\n  foo: ^2.0.0\n"));
    assert_eq!(written_foo(&run, 0), None, "the catalog: instance is left as it is");
    assert_eq!(written_foo(&run, 1).as_deref(), Some("catalog:"));
    assert_eq!(written_foo(&run, 2).as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn filtered_run_does_not_overwrite_the_catalog_definition() {
    let run = builder(
      "catalog:\n  foo: ^18.0.0\ncatalogs:\n  r17:\n    foo: ^17.0.0\n",
      &["catalog:", "^16.0.0"],
    )
    .with_flag("--dependency-types")
    .with_flag("prod")
    .run_command()
    .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result);
    assert_eq!(written_yaml(&run), None, "the catalog definitions are not written");
    assert_eq!(written_foo(&run, 0), None);
    assert_eq!(written_foo(&run, 1).as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn writes_nothing_when_the_catalogs_referenced_disagree() {
    let run = builder("catalogs:\n  x:\n    foo: ^1.0.0\n", &["catalog:x", "catalog:y", "^18.0.0"])
      .run_command()
      .await;
    assert_eq!(written_yaml(&run), None);
    for index in 0..3 {
      assert_eq!(written_foo(&run, index), None, "pkg-{index} must not be written");
    }
  }
}

#[test]
fn pnpm_fix_keeps_catalog_definition_when_a_dependency_group_excludes_it() {
  // The catalog definition is outside the dependency group (wrong dependency
  // type) but still defines react. The sibling follows the catalog and the
  // yaml is not rewritten to the sibling's version.
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
    ])
    .with_config(json!({
      "dependencyGroups": [{
        "aliasName": "react-stack",
        "dependencies": ["react"],
        "dependencyTypes": ["prod"],
      }],
    }))
    .build_and_visit_packages();
  let ctx = run_fix_ok(ctx);

  let got = pnpm_yaml(&ctx)
    .unwrap()
    .contents
    .get("catalog")
    .and_then(|m| m.get("react"))
    .and_then(|v| v.as_str())
    .map(str::to_string);
  assert_eq!(got, Some("^18.0.0".to_string()), "catalog definition should be unchanged");
  assert!(!pnpm_yaml(&ctx).unwrap().is_dirty(), "yaml should not be written");
  assert_eq!(
    find_package(&ctx, "pkg-b")
      .contents
      .pointer("/dependencies/react")
      .and_then(|v| v.as_str()),
    Some("catalog:"),
    "sibling should now use catalog:"
  );
}

/// An alias over several real packages writes one catalog entry per real
/// package, each with its own winning specifier.
mod alias_over_several_packages {
  use super::*;

  #[tokio::test]
  async fn pnpm_fix_writes_each_real_package_with_its_own_winning_specifier() {
    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs("catalogs:\n  other:\n    lodash: ^4.0.0\n")
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": "18.2.0"}}),
        json!({"name": "b", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": "18.2.0"}}),
      ])
      .with_config(json!({
        "dependencyGroups": [{"aliasName": "r", "dependencies": ["react", "react-dom"]}],
        "versionGroups": [{"label": "enforce catalog", "dependencies": ["r"], "policy": "catalog"}],
      }))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix must succeed, got {:?}", run.result.as_ref().err());
    let yaml = run
      .disk
      .written_text(&run.disk.root().join("pnpm-workspace.yaml"))
      .expect("pnpm-workspace.yaml is written");
    let mut lines: Vec<&str> = yaml.lines().collect();
    lines.sort_unstable();
    assert_eq!(
      lines,
      vec![
        "    lodash: ^4.0.0",
        "    react-dom: 18.2.0",
        "    react: 18.0.0",
        "  other:",
        "catalogs:"
      ]
    );
  }
}

mod nested_pnpm_sections {
  use super::*;

  fn pin(types: &[&str], dep: &str, version: &str) -> serde_json::Value {
    json!({"dependencies": [dep], "dependencyTypes": types, "pinVersion": version})
  }

  fn ban(deps: &[&str]) -> serde_json::Value {
    json!({"dependencies": deps, "dependencyTypes": ["pnpmOverrides"], "isBanned": true})
  }

  fn fixed(yaml: &str, group: serde_json::Value) -> String {
    rendered_yaml(&fix_yaml_with_group(yaml, json!({}), group))
  }

  #[test]
  fn catalog_entry_is_bumped_in_place_and_siblings_and_comments_are_kept() {
    let yaml = "catalog:\n  # about entries\n  entries:\n    react: ^18.0.0 # keep\n  mode: strict\nother: 1\n";
    assert_eq!(
      fixed(yaml, pin(&["pnpmCatalog"], "react", "19.0.0")),
      "catalog:\n  # about entries\n  entries:\n    react: 19.0.0 # keep\n  mode: strict\nother: 1\n"
    );
  }

  #[test]
  fn override_rule_is_bumped_in_place() {
    let yaml = "overrides:\n  rules:\n    lodash: ^3.0.0\n  unused: warn\n";
    assert_eq!(
      fixed(yaml, pin(&["pnpmOverrides"], "lodash", "4.0.0")),
      "overrides:\n  rules:\n    lodash: 4.0.0\n  unused: warn\n"
    );
  }

  #[test]
  fn flow_style_nested_catalog_entry_is_bumped() {
    let yaml = "catalog: {entries: {react: ^18.0.0}, mode: strict}\n";
    assert_eq!(
      fixed(yaml, pin(&["pnpmCatalog"], "react", "19.0.0")),
      "catalog: {entries: {react: 19.0.0}, mode: strict}\n"
    );
  }

  #[test]
  fn crlf_is_kept_when_a_nested_entry_is_bumped() {
    let yaml = "catalog:\r\n  entries:\r\n    react: ^18.0.0\r\n  mode: strict\r\n";
    assert_eq!(
      fixed(yaml, pin(&["pnpmCatalog"], "react", "19.0.0")),
      "catalog:\r\n  entries:\r\n    react: 19.0.0\r\n  mode: strict\r\n"
    );
  }

  #[test]
  fn plain_catalog_named_entries_is_still_a_package() {
    let yaml = "catalog:\n  entries: ^1.0.0\n";
    assert_eq!(
      fixed(yaml, pin(&["pnpmCatalog"], "entries", "2.0.0")),
      "catalog:\n  entries: 2.0.0\n"
    );
  }

  #[test]
  fn missing_catalog_entry_is_inserted_into_the_nested_entries() {
    let yaml = "catalog:\n  entries:\n    lodash: ^4.0.0\n  mode: strict\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .build_and_visit_packages();
    let ctx = run_fix_ok(ctx);
    assert_eq!(
      rendered_yaml(&ctx),
      "catalog:\n  entries:\n    lodash: ^4.0.0\n    react: ^18.0.0\n  mode: strict\n"
    );
  }

  #[test]
  fn missing_entry_for_a_named_catalog_is_inserted_flat_while_the_default_catalog_is_nested() {
    let yaml = "catalog:\n  entries: {}\n  mode: strict\ncatalogs:\n  react18:\n    zod: ^3.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .build_and_visit_packages();
    let rendered = rendered_yaml(&run_fix_ok(ctx));
    assert!(
      rendered.contains("catalogs:\n  react18:\n    zod: ^3.0.0\n    react: ^18.0.0\n"),
      "named catalog stays flat: {rendered}"
    );
    assert!(rendered.starts_with("catalog:\n  entries: {}\n  mode: strict\n"), "{rendered}");
  }

  #[test]
  fn a_new_default_catalog_is_created_flat() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("packages:\n  - \"packages/*\"\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .build_and_visit_packages();
    let rendered = rendered_yaml(&run_fix_ok(ctx));
    assert!(rendered.contains("catalog:\n  react: ^18.0.0\n"), "{rendered}");
    assert!(!rendered.contains("entries"), "{rendered}");
  }

  #[test]
  fn banned_rule_is_removed_and_its_sibling_rule_is_kept() {
    let yaml = "overrides:\n  rules:\n    lodash: ^3.0.0\n    react: ^18.0.0\n";
    assert_eq!(fixed(yaml, ban(&["lodash"])), "overrides:\n  rules:\n    react: ^18.0.0\n");
  }

  #[test]
  fn banning_the_last_rule_leaves_empty_rules_and_keeps_unused() {
    let yaml = "overrides:\n  rules:\n    lodash: ^3.0.0\n  unused: warn\n";
    let out = fixed(yaml, ban(&["lodash"]));
    assert!(out.contains("rules: {}"), "rules must stay as an empty map: {out}");
    assert!(out.contains("unused: warn"), "{out}");
    assert!(!out.contains("lodash"), "{out}");
  }

  #[test]
  fn removing_the_last_catalog_entry_keeps_the_section_nested() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  entries:\n    react: ^18.0.0\n  mode: strict\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"], "isBanned": true}))
      .build_and_visit_packages();
    let out = rendered_yaml(&run_fix_ok(ctx));
    assert!(out.contains("entries: {}"), "entries must stay as an empty map: {out}");
    assert!(out.contains("mode: strict"), "{out}");
    assert!(!out.contains("react"), "{out}");
  }

  fn assert_reads_back_nested(out: &str, section: &str, key: &str) {
    let reparsed: serde_json::Value = yaml_serde::from_str(out).expect("written yaml must parse");
    assert_eq!(reparsed[section][key], json!({}), "{out}");
  }

  #[test]
  fn removing_the_last_flow_style_catalog_entry_before_a_sibling_keeps_the_section_nested() {
    let yaml = "packages:\n  - packages/*\ncatalog: {entries: {react: ^18.0.0}, mode: strict}\n";
    let out = fixed(yaml, json!({"dependencies": ["react", "lodash"], "isBanned": true}));
    assert_eq!(out, "packages:\n  - packages/*\ncatalog: {entries: {}, mode: strict}\n");
    assert_reads_back_nested(&out, "catalog", "entries");
  }

  #[test]
  fn removing_the_last_flow_style_catalog_entry_after_a_sibling_keeps_the_section_nested() {
    let yaml = "packages:\n  - packages/*\ncatalog: {mode: strict, entries: {react: ^18.0.0}}\n";
    let out = fixed(yaml, json!({"dependencies": ["react", "lodash"], "isBanned": true}));
    assert_eq!(out, "packages:\n  - packages/*\ncatalog: {mode: strict, entries: {}}\n");
    assert_reads_back_nested(&out, "catalog", "entries");
  }

  #[test]
  fn removing_the_last_flow_style_override_rule_keeps_the_section_nested() {
    let yaml = "packages:\n  - packages/*\noverrides: {rules: {lodash: 1.0.0}, unused: warn}\n";
    let out = fixed(yaml, json!({"dependencies": ["react", "lodash"], "isBanned": true}));
    assert_eq!(out, "packages:\n  - packages/*\noverrides: {rules: {}, unused: warn}\n");
    assert_reads_back_nested(&out, "overrides", "rules");
  }

  #[test]
  fn removing_the_last_tagged_block_catalog_entry_keeps_the_section_nested() {
    let yaml = "packages:\n  - packages/*\ncatalog:\n  entries: !!map\n    react: ^18.0.0\n  mode: strict\n";
    let out = fixed(yaml, json!({"dependencies": ["react"], "isBanned": true}));
    assert!(!out.contains("react"), "{out}");
    assert!(out.contains("mode: strict"), "{out}");
    assert_reads_back_nested(&out, "catalog", "entries");
  }

  #[test]
  fn removing_the_last_tagged_block_override_rule_keeps_the_section_nested() {
    let yaml = "packages:\n  - packages/*\noverrides:\n  rules: !!map\n    react: ^18.0.0\n";
    let out = fixed(yaml, json!({"dependencies": ["react"], "isBanned": true}));
    assert!(!out.contains("react"), "{out}");
    assert_reads_back_nested(&out, "overrides", "rules");
  }

  #[test]
  fn removing_the_last_tagged_flow_catalog_entry_keeps_the_tag_and_the_section_nested() {
    let yaml = "packages:\n  - packages/*\ncatalog: {entries: !!map {react: ^18.0.0}, mode: strict}\n";
    let out = fixed(yaml, json!({"dependencies": ["react"], "isBanned": true}));
    assert_eq!(out, "packages:\n  - packages/*\ncatalog: {entries: !!map {}, mode: strict}\n");
    assert_reads_back_nested(&out, "catalog", "entries");
  }
}

/// `fix` writes a missing catalog entry to the file which owns the catalog
mod catalogs_by_owner {
  use {super::*, crate::test::builder::CommandRun};

  const POLICY_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs.shared]\n";
  const POLICY_CONFIG: &str = "node_modules/.pnpm-config/@acme/policy/config.yaml";
  const SHARED_CATALOG_CONFIG: &str = "catalogs:\n  shared:\n    react: ^19.0.0\n";
  const ISSUE_CATALOGS: &str = "catalog:\n  react: ^19.0.0\n";
  const ISSUE_ROOT: &str = "include:\n  ./pnpm-catalogs.yaml: [catalogs]\n";

  fn written(run: &CommandRun, relative: &str) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(relative))
  }

  fn assert_ok(run: &CommandRun) {
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
  }

  fn written_dependency(run: &CommandRun, dependency: &str) -> Option<String> {
    let text = written(run, "packages/pkg-a/package.json")?;
    let json: serde_json::Value = serde_json::from_str(&text).expect("a package.json is written");
    json
      .pointer(&format!("/dependencies/{dependency}"))
      .and_then(|v| v.as_str())
      .map(str::to_string)
  }

  /// A fix run where `pkg-a` has `dependencies` and every production
  /// dependency has to be in a catalog
  fn fix_with(root_yaml: &str, files: &[(&str, &str)], dependencies: serde_json::Value) -> TestBuilder {
    let mut builder = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(root_yaml)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "dependencies": dependencies})])
      .with_version_group(json!({"dependencyTypes": ["prod"], "policy": "catalog"}));
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    builder
  }

  fn react_and_left_pad() -> serde_json::Value {
    json!({"react": "catalog:", "left-pad": "^1.3.0"})
  }

  #[tokio::test]
  async fn a_missing_entry_is_written_to_the_included_file_of_a_project_which_delegates_catalogs() {
    let run = fix_with(
      "include:\n  ./pnpm-catalogs.yaml: [catalogs]\n",
      &[("pnpm-catalogs.yaml", ISSUE_CATALOGS)],
      react_and_left_pad(),
    )
    .run_command()
    .await;
    assert_ok(&run);
    assert_eq!(
      written(&run, "pnpm-catalogs.yaml").as_deref(),
      Some("catalog:\n  react: ^19.0.0\n  left-pad: ^1.3.0\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
    assert_eq!(written_dependency(&run, "left-pad").as_deref(), Some("catalog:"));
  }

  #[tokio::test]
  async fn a_delegated_default_catalog_which_its_owner_omits_is_created_in_the_owner() {
    for (label, contents) in [("an empty file", ""), ("a comment-only file", "# catalogs\n")] {
      let run = fix_with(
        "include:\n  ./a.yaml: [catalog]\n",
        &[("a.yaml", contents)],
        json!({"left-pad": "^1.3.0"}),
      )
      .run_command()
      .await;
      assert_ok(&run);
      let yaml = written(&run, "a.yaml").unwrap_or_else(|| panic!("{label}: the owner is written"));
      assert!(yaml.contains("catalog:"), "{label}: {yaml}");
      assert!(yaml.contains("left-pad: ^1.3.0"), "{label}: {yaml}");
      assert_eq!(
        written(&run, "pnpm-workspace.yaml"),
        None,
        "{label}: pnpm-workspace.yaml is not written"
      );
      assert!(
        crate::disk::parse_yaml_file(yaml.clone(), "a.yaml".into()).is_some(),
        "{label}: the result is valid yaml: {yaml}"
      );
    }
  }

  #[tokio::test]
  async fn a_missing_entry_is_inserted_into_the_nested_entries_of_an_included_file() {
    let run = fix_with(
      "include:\n  ./a.yaml: [catalog, catalogMode]\n",
      &[("a.yaml", "catalog:\n  entries:\n    react: ^19.0.0\n  mode: strict\n")],
      react_and_left_pad(),
    )
    .run_command()
    .await;
    assert_ok(&run);
    assert_eq!(
      written(&run, "a.yaml").as_deref(),
      Some("catalog:\n  entries:\n    react: ^19.0.0\n    left-pad: ^1.3.0\n  mode: strict\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  #[tokio::test]
  async fn an_included_file_keeps_its_byte_order_mark_and_crlf_line_endings() {
    let run = fix_with(
      "include:\n  ./a.yaml: [catalog]\n",
      &[("a.yaml", "\u{feff}catalog:\r\n  react: ^19.0.0\r\n")],
      react_and_left_pad(),
    )
    .run_command()
    .await;
    assert_ok(&run);
    assert_eq!(
      written(&run, "a.yaml").as_deref(),
      Some("\u{feff}catalog:\r\n  react: ^19.0.0\r\n  left-pad: ^1.3.0\r\n")
    );
  }

  const ALL_CATALOGS_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs]\n";

  fn nothing_written(run: &CommandRun) {
    for file in [POLICY_CONFIG, "pnpm-workspace.yaml", "packages/pkg-a/package.json"] {
      assert_eq!(written(run, file), None, "{file} is not written");
    }
  }

  /// Run `fix` again on what the first `fix` wrote and require that nothing is left to report
  async fn assert_second_run_is_clean(run: &CommandRun, root_yaml: &str, files: &[(&str, &str)]) {
    let text = written(run, "packages/pkg-a/package.json").expect("the first fix wrote the package");
    let package: serde_json::Value = serde_json::from_str(&text).expect("a package.json is written");
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs(root_yaml)
      .with_packages(vec![package])
      .with_version_group(json!({"dependencyTypes": ["prod"], "policy": "catalog"}));
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    let ctx = builder.run().await;
    let unsettled: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.state.borrow().get_status_type() != "Valid")
      .map(|instance| instance.id.clone())
      .collect();
    assert!(unsettled.is_empty(), "one fix settles everything: {unsettled:?}");
  }

  #[tokio::test]
  async fn nothing_is_written_for_a_user_of_a_catalog_a_config_dependency_owns() {
    let run = fix_with(POLICY_ROOT, &[], json!({"react": "catalog:shared"}))
      .with_config_dependency("@acme/policy", SHARED_CATALOG_CONFIG)
      .run_command()
      .await;
    assert_ok(&run);
    nothing_written(&run);
  }

  #[tokio::test]
  async fn a_dependency_which_belongs_in_a_catalog_a_config_dependency_owns_is_not_added_anywhere() {
    let run = fix_with(ALL_CATALOGS_ROOT, &[], react_and_left_pad())
      .with_config_dependency("@acme/policy", "catalog:\n  react: ^19.0.0\n")
      .run_command()
      .await;
    assert!(matches!(run.result, Err(SyncpackError::IssuesFound)), "{:?}", run.result);
    nothing_written(&run);
  }

  #[tokio::test]
  async fn a_config_dependency_catalog_counts_among_those_a_dependency_could_be_added_to() {
    let root =
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalog]\ncatalogs:\n  local:\n    lodash: ^4.0.0\n";
    let run = fix_with(root, &[], json!({"left-pad": "^1.3.0"}))
      .with_config_dependency("@acme/policy", "catalog:\n  react: ^19.0.0\n")
      .run_command()
      .await;
    for file in ["pnpm-workspace.yaml", "packages/pkg-a/package.json", POLICY_CONFIG] {
      assert_eq!(written(&run, file), None, "{file} is not written");
    }
  }

  #[tokio::test]
  async fn a_follower_of_a_target_which_uses_a_config_dependency_catalog_uses_it_too() {
    let run = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(POLICY_ROOT)
      .with_config_dependency("@acme/policy", SHARED_CATALOG_CONFIG)
      .with_packages(vec![
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"react": "catalog:shared"}}),
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "packages": ["follower"], "snapTo": ["leader"]}))
      .run_command()
      .await;
    assert_ok(&run);
    for file in ["packages/leader/package.json", "pnpm-workspace.yaml", POLICY_CONFIG] {
      assert_eq!(written(&run, file), None, "{file} is not written");
    }
    let follower = written(&run, "packages/follower/package.json").expect("follower is written");
    assert!(follower.contains("catalog:shared"), "{follower}");
  }

  #[tokio::test]
  async fn one_fix_settles_a_project_with_users_of_config_dependency_catalogs_and_other_dependencies() {
    let run = fix_with(
      ISSUE_ROOT,
      &[("pnpm-catalogs.yaml", ISSUE_CATALOGS)],
      json!({"react": "catalog:", "left-pad": "^1.3.0"}),
    )
    .run_command()
    .await;
    assert_ok(&run);
    assert_second_run_is_clean(
      &run,
      ISSUE_ROOT,
      &[("pnpm-catalogs.yaml", &written(&run, "pnpm-catalogs.yaml").unwrap())],
    )
    .await;
  }
}

mod overrides_by_owner {
  use {super::*, crate::test::builder::CommandRun};

  const DELEGATED_ROOT: &str = "packages:\n  - packages/*\ninclude:\n  ./sub/ov.yaml: [overrides]\n";
  const CONFIG_DEPENDENCY_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\n";
  const POLICY_CONFIG: &str = "node_modules/.pnpm-config/@acme/policy/config.yaml";

  fn written(run: &CommandRun, relative: &str) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(relative))
  }

  fn builder(root_yaml: &str, files: &[(&str, &str)], group: serde_json::Value) -> TestBuilder {
    let mut builder = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(root_yaml)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(group);
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    builder
  }

  fn pin_react() -> serde_json::Value {
    json!({"dependencies": ["react"], "dependencyTypes": ["pnpmOverrides"], "pinVersion": "19.0.0"})
  }

  async fn fix(root_yaml: &str, owner_yaml: &str, group: serde_json::Value) -> CommandRun {
    let run = builder(root_yaml, &[("sub/ov.yaml", owner_yaml)], group).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    run
  }

  #[tokio::test]
  async fn a_flat_override_is_rewritten_in_the_included_file_which_owns_overrides() {
    let run = fix(
      DELEGATED_ROOT,
      "overrides:\n  react: ^18.0.0 # keep\n  lodash: ^4.0.0\n",
      pin_react(),
    )
    .await;
    assert_eq!(
      written(&run, "sub/ov.yaml").as_deref(),
      Some("overrides:\n  react: 19.0.0 # keep\n  lodash: ^4.0.0\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  #[tokio::test]
  async fn a_nested_override_rule_is_rewritten_and_unused_is_kept() {
    let run = fix(
      DELEGATED_ROOT,
      "overrides:\n  rules:\n    react: ^18.0.0\n  unused: ignore\n",
      pin_react(),
    )
    .await;
    assert_eq!(
      written(&run, "sub/ov.yaml").as_deref(),
      Some("overrides:\n  rules:\n    react: 19.0.0\n  unused: ignore\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
    let cycle = one_fix_settles(|| {
      builder(
        DELEGATED_ROOT,
        &[("sub/ov.yaml", "overrides:\n  rules:\n    react: ^18.0.0\n  unused: ignore\n")],
        pin_react(),
      )
    })
    .await;
    match cycle {
      Ok(cycle) => assert!(!cycle.before.instances.is_empty(), "the included overrides are read"),
      Err(problems) => panic!("{problems}"),
    }
  }

  #[tokio::test]
  async fn a_banned_override_is_removed_from_the_included_file_which_stays_valid_yaml() {
    let run = fix(
      DELEGATED_ROOT,
      "overrides:\n  react: ^18.0.0\n  lodash: ^4.0.0\n",
      json!({"dependencies": ["react"], "dependencyTypes": ["pnpmOverrides"], "isBanned": true}),
    )
    .await;
    let yaml = written(&run, "sub/ov.yaml").expect("the owner is written");
    assert_eq!(yaml, "overrides:\n  lodash: ^4.0.0\n");
    assert!(crate::disk::parse_yaml_file(yaml, "sub/ov.yaml".into()).is_some());
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  #[tokio::test]
  async fn nothing_is_written_when_the_owner_omits_overrides() {
    let run = fix(DELEGATED_ROOT, "# nothing here\n", pin_react()).await;
    for file in ["sub/ov.yaml", "pnpm-workspace.yaml"] {
      assert_eq!(written(&run, file), None, "{file} is not written");
    }
  }

  #[tokio::test]
  async fn nothing_is_written_for_overrides_a_config_dependency_owns() {
    let run = builder(CONFIG_DEPENDENCY_ROOT, &[], pin_react())
      .with_config_dependency("@acme/policy", "overrides:\n  react: ^18.0.0\n")
      .run_command()
      .await;
    assert!(run.result.is_err(), "the override breaks the pin and cannot be fixed");
    for file in [POLICY_CONFIG, "pnpm-workspace.yaml"] {
      assert_eq!(written(&run, file), None, "{file} is not written");
    }
  }
}

/// Syncpack arrives at the final state in one run: lint, fix, lint again. Every
/// instance which was fixable is valid, every other instance has the status
/// and the expected specifier it had, and a second fix writes nothing.
/// Returns what went wrong, or the cycle when nothing did.
async fn one_fix_settles(build: impl Fn() -> TestBuilder) -> Result<FixCycle, String> {
  use {
    crate::{
      instance::{InstanceState, InvalidInstance},
      test::expect::ActualInstance,
    },
    std::collections::HashMap,
  };
  let cycle = TestBuilder::run_fix_cycle(build).await;
  let after: HashMap<String, ActualInstance> = cycle
    .after
    .instances
    .iter()
    .map(|instance| (instance.id.clone(), ActualInstance::new(instance)))
    .collect();
  let mut problems = vec![];
  if after.len() != cycle.before.instances.len() {
    problems.push(format!("{} instances before, {} after", cycle.before.instances.len(), after.len()));
  }
  for instance in &cycle.before.instances {
    let before = ActualInstance::new(instance);
    let Some(now) = after.get(&before.id) else {
      problems.push(format!("{} is gone", before.id));
      continue;
    };
    let was_fixable = matches!(before.state, InstanceState::Invalid(InvalidInstance::Fixable(_)));
    let describe = |it: &ActualInstance| format!("{:?} {} -> {:?}", it.state, it.actual, it.expected);
    if was_fixable && !matches!(now.state, InstanceState::Valid(_)) {
      problems.push(format!(
        "{} was fixable and is not valid: {} became {}",
        before.id,
        describe(&before),
        describe(now)
      ));
    } else if !was_fixable && (now.state != before.state || now.expected != before.expected) {
      problems.push(format!("{} changed: {} became {}", before.id, describe(&before), describe(now)));
    }
  }
  if cycle.second_fix_wrote {
    problems.push("a second fix wrote files".to_string());
  }
  if problems.is_empty() {
    Ok(cycle)
  } else {
    Err(problems.join("\n  "))
  }
}

mod local_package_in_a_semver_group {
  use {super::*, crate::test::local_fixtures::package};

  const ID: &str = "ui in /dependencies of app";

  /// `app` depends on `ui`, whose local version is 2.0.0. `app` is in a
  /// semver group which prefers `range`, if there is one.
  fn project(specifier: &str, range: Option<&str>, version_group: Option<serde_json::Value>) -> TestBuilder {
    let mut builder = packages_at("2.0.0", specifier);
    if let Some(range) = range {
      builder = builder.with_semver_group(json!({"packages": ["app"], "range": range}));
    }
    match version_group {
      Some(group) => builder.with_version_group(group),
      None => builder,
    }
  }

  /// `app` depends on a local `ui` at `version`
  fn packages_at(version: &str, specifier: &str) -> TestBuilder {
    TestBuilder::new().with_packages(vec![
      json!({"name": "ui", "version": version}),
      package("app", json!({"ui": specifier})),
    ])
  }

  /// The version of a local package is never written by `fix`
  fn assert_local_version_untouched(cycle: &FixCycle) {
    assert_eq!(
      find_instance(&cycle.after, "ui in /version of ui").descriptor.specifier.get_raw(),
      find_instance(&cycle.before, "ui in /version of ui").descriptor.specifier.get_raw(),
      "the version of ui"
    );
  }

  async fn settles(specifier: &'static str, range: Option<&'static str>) {
    let cycle = one_fix_settles(move || project(specifier, range, None))
      .await
      .unwrap_or_else(|problem| panic!("{problem}"));
    assert_local_version_untouched(&cycle);
  }

  async fn settles_to(build: impl Fn() -> TestBuilder, specifier: &str) {
    let cycle = one_fix_settles(build).await.unwrap_or_else(|problem| panic!("{problem}"));
    assert_eq!(
      find_instance(&cycle.after, ID).descriptor.specifier.get_raw(),
      specifier,
      "{ID} after one fix"
    );
    assert_local_version_untouched(&cycle);
  }

  #[tokio::test]
  async fn a_caret_group_settles_in_one_fix() {
    settles_to(|| project("^1.0.0", Some("^"), None), "^2.0.0").await;
  }

  #[tokio::test]
  async fn a_tilde_group_settles_in_one_fix() {
    settles_to(|| project("^1.0.0", Some("~"), None), "~2.0.0").await;
  }

  #[tokio::test]
  async fn an_at_least_group_settles_in_one_fix() {
    settles_to(|| project("^1.0.0", Some(">="), None), ">=2.0.0").await;
  }

  #[tokio::test]
  async fn an_exact_group_settles_in_one_fix() {
    settles_to(|| project("^1.0.0", Some(""), None), "2.0.0").await;
  }

  #[tokio::test]
  async fn a_wildcard_group_settles_in_one_fix_for_a_wildcard_instance() {
    settles("*", Some("*")).await;
  }

  #[tokio::test]
  async fn a_wildcard_group_settles_in_one_fix_for_a_ranged_instance() {
    settles("^1.0.0", Some("*")).await;
  }

  #[tokio::test]
  async fn a_less_than_group_conflicts_and_nothing_is_written() {
    settles("^1.0.0", Some("<")).await;
  }

  #[tokio::test]
  async fn a_greater_than_group_conflicts_and_nothing_is_written() {
    settles("^1.0.0", Some(">")).await;
  }

  /// Like `project`, for a local `ui` at `version`
  fn project_at(version: &str, specifier: &str, range: &str) -> TestBuilder {
    packages_at(version, specifier).with_semver_group(json!({"packages": ["app"], "range": range}))
  }

  /// Semver's `*` does not allow a prerelease, but npm links one for it, as
  /// pnpm does for `workspace:*`
  #[tokio::test]
  async fn a_wildcard_group_settles_in_one_fix_for_a_prerelease_local_version() {
    settles_to(
      || packages_at("2.0.0-rc.0", "^1.0.0").with_semver_group(json!({"packages": ["app"], "range": "*"})),
      "*",
    )
    .await;
  }

  #[tokio::test]
  async fn an_exact_instance_of_the_prerelease_local_version_in_a_caret_group_settles_in_one_fix() {
    settles_to(|| project_at("2.0.0-rc.0", "2.0.0-rc.0", "^"), "^2.0.0-rc.0").await;
  }

  #[tokio::test]
  async fn an_exact_instance_of_the_prerelease_local_version_in_a_less_than_or_equal_group_settles_in_one_fix() {
    settles_to(|| project_at("2.0.0-rc.0", "2.0.0-rc.0", "<="), "<=2.0.0-rc.0").await;
  }

  #[tokio::test]
  async fn a_caret_group_settles_in_one_fix_for_a_prerelease_local_version() {
    settles_to(|| project_at("2.0.0-rc.0", "^1.0.0", "^"), "^2.0.0-rc.0").await;
  }

  #[tokio::test]
  async fn a_tilde_group_settles_in_one_fix_for_a_prerelease_local_version() {
    settles_to(|| project_at("2.0.0-rc.0", "^1.0.0", "~"), "~2.0.0-rc.0").await;
  }

  #[tokio::test]
  async fn an_at_least_group_settles_in_one_fix_for_a_prerelease_local_version() {
    settles_to(|| project_at("2.0.0-rc.0", "^1.0.0", ">="), ">=2.0.0-rc.0").await;
  }

  #[tokio::test]
  async fn in_strict_mode_an_exact_instance_of_the_local_version_in_a_wildcard_group_settles_in_one_fix() {
    settles_to(|| project("2.0.0", Some("*"), None).with_strict(true), "*").await;
  }

  #[tokio::test]
  async fn a_link_to_the_wrong_directory_settles_in_one_fix() {
    settles_to(|| project("link:../../elsewhere/ui", Some("^"), None), "^2.0.0").await;
  }

  #[tokio::test]
  async fn a_semver_group_which_matches_the_local_package_leaves_its_version_exact() {
    let build = || project("^1.0.0", None, None).with_semver_group(json!({"packages": ["app", "ui"], "range": "^"}));
    let cycle = one_fix_settles(build).await.unwrap_or_else(|problem| panic!("{problem}"));
    assert_eq!(
      find_instance(&cycle.after, "ui in /version of ui").descriptor.specifier.get_raw(),
      "2.0.0"
    );
    assert_eq!(find_instance(&cycle.after, ID).descriptor.specifier.get_raw(), "^2.0.0");
  }

  #[tokio::test]
  async fn in_strict_mode_a_workspace_specifier_in_a_wildcard_group_settles_in_one_fix() {
    let cycle = one_fix_settles(|| project("workspace:~2.0.0", Some("*"), None).with_strict(true))
      .await
      .unwrap_or_else(|problem| panic!("{problem}"));
    let consumer = find_instance(&cycle.before, ID);
    assert_eq!(consumer.state.borrow().get_name(), "SemverRangeMismatch");
    assert_eq!(find_instance(&cycle.after, ID).descriptor.specifier.get_raw(), "workspace:*");
    assert_eq!(find_instance(&cycle.after, ID).state.borrow().get_name(), "SatisfiesLocal");
  }

  #[tokio::test]
  async fn in_strict_mode_a_workspace_specifier_in_a_caret_group_settles_in_one_fix() {
    let cycle = one_fix_settles(|| project("workspace:~2.0.0", Some("^"), None).with_strict(true))
      .await
      .unwrap_or_else(|problem| panic!("{problem}"));
    assert_eq!(find_instance(&cycle.after, ID).state.borrow().get_name(), "SatisfiesLocal");
  }

  #[tokio::test]
  async fn a_lowest_group_with_a_tilde_group_settles_in_one_fix() {
    let build = || {
      project(
        "^1.0.0",
        Some("~"),
        Some(json!({"dependencies": ["ui"], "preferVersion": "lowestSemver"})),
      )
    };
    let cycle = one_fix_settles(build).await.unwrap_or_else(|problem| panic!("{problem}"));
    assert_local_version_untouched(&cycle);
  }

  #[tokio::test]
  async fn no_semver_group_settles_in_one_fix() {
    settles_to(|| project("^1.0.0", None, None), "2.0.0").await;
  }
}

mod custom_types_by_owner {
  use {super::*, crate::test::builder::CommandRun};

  const POLICY_CONFIG: &str = "node_modules/.pnpm-config/pol/config.yaml";

  fn written(run: &CommandRun, relative: &str) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(relative))
  }

  /// A project whose custom type `trusted` reads `path` and pins `request` to `1.0.0`
  fn builder(root_yaml: &str, files: &[(&str, &str)], path: &str) -> TestBuilder {
    let mut builder = TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(root_yaml)
      .with_config(json!({"customTypes": {"trusted": {"strategy": "versionsByName", "path": path, "source": "PnpmWorkspace"}}}))
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["request"], "dependencyTypes": ["trusted"], "pinVersion": "1.0.0"}));
    for (file, contents) in files {
      builder = builder.with_text_file(file, contents);
    }
    builder
  }

  async fn fix(root_yaml: &str, files: &[(&str, &str)], path: &str) -> CommandRun {
    let run = builder(root_yaml, files, path).run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    run
  }

  #[tokio::test]
  async fn a_plain_setting_is_rewritten_in_the_included_file_which_owns_it() {
    let run = fix(
      "include:\n  ./sub/c.yaml: [allowedDeprecatedVersions]\n",
      &[("sub/c.yaml", "allowedDeprecatedVersions:\n  request: '*' # keep\n  other: '*'\n")],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(
      written(&run, "sub/c.yaml").as_deref(),
      Some("allowedDeprecatedVersions:\n  request: 1.0.0 # keep\n  other: '*'\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  #[tokio::test]
  async fn a_setting_in_a_file_delegated_everything_is_rewritten_there() {
    let run = fix(
      "include:\n  ./c.yaml: '*'\n",
      &[("c.yaml", "allowedDeprecatedVersions:\n  request: '*'\n")],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(
      written(&run, "c.yaml").as_deref(),
      Some("allowedDeprecatedVersions:\n  request: 1.0.0\n")
    );
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  /// The built-in catalog type has this entry, so a rule for the custom type
  /// has nothing to apply to.
  #[tokio::test]
  async fn nothing_is_written_for_an_entry_a_built_in_type_reads() {
    let run = fix(
      "include:\n  ./c.yaml: [catalog, catalogMode]\n",
      &[("c.yaml", "catalog:\n  entries:\n    request: ^2.0.0\n  mode: strict\n")],
      "catalog.entries",
    )
    .await;
    assert_eq!(written(&run, "c.yaml"), None, "c.yaml is not written");
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
  }

  #[tokio::test]
  async fn nothing_is_written_for_a_setting_a_config_dependency_owns() {
    let run = builder(
      "configDependencies:\n  pol: 1.0.0\ninclude:\n  pol: [allowedDeprecatedVersions]\n",
      &[],
      "allowedDeprecatedVersions",
    )
    .with_config_dependency("pol", "allowedDeprecatedVersions:\n  request: '*'\n")
    .run_command()
    .await;
    assert!(run.result.is_err(), "the setting differs and cannot be written");
    for file in [POLICY_CONFIG, "pnpm-workspace.yaml"] {
      assert_eq!(written(&run, file), None, "{file} is not written");
    }
  }
}

/// A path specifier is compared from the workspace root and written back
/// relative to the file it is in, as pnpm reads and writes included files.
mod path_specifiers_by_owner {
  use {
    super::*,
    crate::{
      instance::{
        FixableInstance::{self, DiffersToPin, IsBanned},
        InstanceState, InvalidInstance,
        UnfixableInstance::NonSemverMismatch,
        ValidInstance::*,
      },
      test::builder::CommandRun,
    },
  };

  const OVERRIDES_IN_SUBFOLDER: &str = "packages: []\ninclude:\n  ./config/ov.yaml: [overrides]\n";
  const OVERRIDE_ID: &str = "x in /overrides of config/ov.yaml";

  fn written(run: &CommandRun, relative: &str) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(relative))
  }

  fn project(root_yaml: &str, files: &[(&str, &str)], root_manifest: serde_json::Value, groups: Vec<serde_json::Value>) -> TestBuilder {
    // A pnpm which reads `workspace:`, `file:` and `link:` in a catalog.
    let mut root_manifest = root_manifest;
    root_manifest["packageManager"] = serde_json::json!("pnpm@12.6.0");
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs(root_yaml)
      .with_manifest_at("package.json", root_manifest)
      .with_version_groups(groups);
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    builder
  }

  fn pinned_override(pin: &str, overridden: &str) -> TestBuilder {
    project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", &format!("overrides:\n  x: \"{overridden}\"\n"))],
      json!({"name": "root", "version": "0.0.0"}),
      vec![json!({"dependencies": ["x"], "dependencyTypes": ["pnpmOverrides"], "pinVersion": pin})],
    )
  }

  async fn fix(builder: TestBuilder) -> CommandRun {
    let run = builder.with_subcommand("fix").run_command().await;
    assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
    run
  }

  fn state_of(ctx: &Context, id: &str) -> InstanceState {
    find_instance(ctx, id).state.borrow().clone()
  }

  #[tokio::test]
  async fn an_override_in_a_subfolder_is_identical_to_a_package_json_specifier_which_means_the_same_path() {
    let ctx = project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: file:../vendor/x\n")],
      json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "file:vendor/x"}}),
      vec![],
    )
    .run()
    .await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsNonSemverButIdentical));
    assert_eq!(
      state_of(&ctx, "x in /dependencies of root"),
      InstanceState::valid(IsNonSemverButIdentical)
    );
  }

  #[tokio::test]
  async fn a_catalog_entry_defined_from_a_root_dependency_is_written_relative_to_its_file() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config2/cat.yaml: [catalogs]\n",
        &[("config2/cat.yaml", "catalogs:\n  default:\n    z: 1.0.0\n")],
        json!({"name": "root", "version": "0.0.0", "dependencies": {"y": "file:vendor/y"}}),
        vec![json!({"dependencies": ["y"], "policy": "catalog"})],
      )
    };
    let run = fix(build()).await;
    let catalog = written(&run, "config2/cat.yaml").expect("the owner of the catalog is written");
    assert!(catalog.contains("y: file:../vendor/y"), "{catalog}");
    assert_eq!(written(&run, "pnpm-workspace.yaml"), None, "pnpm-workspace.yaml is not written");
    let cycle = TestBuilder::run_fix_cycle(build).await;
    assert!(!cycle.second_fix_wrote, "a second fix writes nothing");
    let unsettled: Vec<_> = cycle
      .after
      .instances
      .iter()
      .filter(|instance| instance.descriptor.internal_name == "y")
      .filter(|instance| !matches!(instance.state.borrow().clone(), InstanceState::Valid(_)))
      .map(|instance| instance.id.clone())
      .collect();
    assert!(unsettled.is_empty(), "every instance of y is valid: {unsettled:?}");
  }

  #[tokio::test]
  async fn a_snapped_override_is_written_relative_to_its_file() {
    let run = fix(project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: link:../vendor/old\n")],
      json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:vendor/x"}}),
      vec![json!({"dependencies": ["x"], "snapTo": ["root"]})],
    ))
    .await;
    assert_eq!(
      written(&run, "config/ov.yaml").as_deref(),
      Some("overrides:\n  x: link:../vendor/x\n")
    );
    assert_eq!(written(&run, "package.json"), None, "the root manifest is not written");
  }

  #[tokio::test]
  async fn a_pin_matches_an_override_in_a_subfolder_whichever_way_the_pin_is_written() {
    for pin in ["link:./vendor/x", "link:vendor/x"] {
      let build = || pinned_override(pin, "link:../vendor/x");
      let ctx = build().run().await;
      assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsIdenticalToPin), "{pin}");
      let run = fix(build()).await;
      assert_eq!(written(&run, "config/ov.yaml"), None, "{pin}: nothing is written");
    }
  }

  #[tokio::test]
  async fn a_pinned_workspace_path_spelled_another_way_matches_a_rebased_override() {
    for pin in ["workspace:./packages/a/", "workspace:./packages/./a"] {
      let build = || pinned_override(pin, "workspace:../packages/a");
      let ctx = build().run().await;
      assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsIdenticalToPin), "{pin}");
      let run = fix(build()).await;
      assert_eq!(written(&run, "config/ov.yaml"), None, "{pin}: nothing is written");
      let cycle = TestBuilder::run_fix_cycle(build).await;
      assert!(!cycle.second_fix_wrote, "{pin}: a second fix writes nothing");
    }
  }

  #[tokio::test]
  async fn a_pin_which_differs_is_written_relative_to_the_file_and_settles() {
    let build = || pinned_override("link:./vendor/y", "link:../vendor/x");
    let ctx = build().run().await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::fixable(DiffersToPin));
    assert_eq!(
      find_instance(&ctx, OVERRIDE_ID)
        .expected_specifier
        .borrow()
        .as_ref()
        .map(|s| s.get_raw().to_string()),
      Some("link:./vendor/y".to_string())
    );
    let run = fix(build()).await;
    assert_eq!(
      written(&run, "config/ov.yaml").as_deref(),
      Some("overrides:\n  x: link:../vendor/y\n")
    );
    one_fix_settles(build).await.unwrap_or_else(|problem| panic!("{problem}"));
  }

  #[tokio::test]
  async fn a_specifier_which_already_means_the_pin_is_left_as_written() {
    let run = fix(pinned_override("link:config/vendor/x", "link:./vendor/x")).await;
    assert_eq!(written(&run, "config/ov.yaml"), None);
  }

  #[tokio::test]
  async fn a_file_in_the_root_directory_is_written_as_the_pin_is_written() {
    let run = fix(project(
      "packages: []\ninclude:\n  ./ov.yaml: [overrides]\n",
      &[("ov.yaml", "overrides:\n  x: link:./vendor/old\n")],
      json!({"name": "root", "version": "0.0.0"}),
      vec![json!({"dependencies": ["x"], "dependencyTypes": ["pnpmOverrides"], "pinVersion": "link:./vendor/x"})],
    ))
    .await;
    assert_eq!(written(&run, "ov.yaml").as_deref(), Some("overrides:\n  x: link:./vendor/x\n"));
  }

  #[tokio::test]
  async fn a_catalog_workspace_path_and_an_override_naming_one_folder_still_differ() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config/ov.yaml: [catalog, overrides]\n",
        &[(
          "config/ov.yaml",
          "catalog:\n  w: workspace:./packages/a/\noverrides:\n  w: workspace:../packages/a\n",
        )],
        // What reads the entry is what makes it count
        json!({"name": "root", "version": "0.0.0", "dependencies": {"w": "catalog:"}}),
        vec![
          json!({"dependencies": ["w"], "dependencyTypes": ["prod"], "isIgnored": true}),
          json!({"dependencies": ["w"], "preferVersion": "highestSemver"}),
        ],
      )
    };
    let ctx = build().run().await;
    assert_eq!(
      state_of(&ctx, "w in /overrides of config/ov.yaml"),
      InstanceState::unfixable(NonSemverMismatch)
    );
    assert_nothing_is_written(build()).await;
  }

  #[tokio::test]
  async fn a_catalog_workspace_path_spelled_another_way_differs_from_the_pin() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config/ov.yaml: [catalog]\n",
        &[("config/ov.yaml", "catalog:\n  w: workspace:../packages/a/\n")],
        json!({"name": "root", "version": "0.0.0"}),
        vec![json!({"dependencies": ["w"], "pinVersion": "workspace:../packages/a"})],
      )
    };
    let ctx = build().run().await;
    assert_eq!(
      state_of(&ctx, "w in /catalog of config/ov.yaml"),
      InstanceState::fixable(DiffersToPin)
    );
    let run = fix(build()).await;
    assert_eq!(
      written(&run, "config/ov.yaml").as_deref(),
      Some("catalog:\n  w: workspace:../packages/a\n")
    );
    let cycle = TestBuilder::run_fix_cycle(build).await;
    assert!(!cycle.second_fix_wrote, "a second fix writes nothing");
  }

  const MANIFEST_ID: &str = "x in /dependencies of root";
  const ROOT_OVERRIDE_ID: &str = "x in /overrides of pnpm-workspace.yaml";

  /// The root manifest depends on `x` as `link:./vendor/x`, and `config/ov.yaml`
  /// overrides it as `link:../vendor/x`, which is the same folder
  fn same_folder(groups: Vec<serde_json::Value>) -> TestBuilder {
    project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
      json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x"}}),
      groups,
    )
  }

  /// The root manifest depends on `x` as `link:./vendor/x`, and the root
  /// pnpm-workspace.yaml overrides it as `link:vendor/x`
  fn same_folder_overridden_at(root_yaml: &str, files: &[(&str, &str)], groups: Vec<serde_json::Value>) -> TestBuilder {
    project(
      root_yaml,
      files,
      json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x"}}),
      groups,
    )
  }

  fn group_for_x(rule: serde_json::Value) -> serde_json::Value {
    let mut group = json!({"dependencies": ["x"]});
    group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
    group
  }

  /// Runs fix, which may leave unfixable instances behind, and checks it wrote nothing
  async fn assert_nothing_is_written(builder: TestBuilder) {
    let run = builder.with_subcommand("fix").run_command().await;
    assert!(!run.disk.has_writes(), "nothing is written");
  }

  fn is_missing_from_catalog(state: &InstanceState) -> bool {
    matches!(
      state,
      InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::MissingFromCatalog { .. }))
    )
  }

  #[tokio::test]
  async fn identical_paths_are_identical_in_every_non_semver_group() {
    let cases: Vec<(Vec<serde_json::Value>, Option<serde_json::Value>)> = vec![
      (vec![], None),
      (vec![group_for_x(json!({"preferVersion": "highestSemver"}))], None),
      (vec![group_for_x(json!({"preferVersion": "lowestSemver"}))], None),
      (vec![group_for_x(json!({"policy": "sameMinor"}))], None),
      (vec![], Some(json!({"range": "^"}))),
    ];
    for (groups, semver_group) in cases {
      let build = || {
        let builder = same_folder(groups.clone());
        match &semver_group {
          Some(group) => builder.with_semver_group(group.clone()),
          None => builder,
        }
      };
      let ctx = build().run().await;
      assert_eq!(
        state_of(&ctx, OVERRIDE_ID),
        InstanceState::valid(IsNonSemverButIdentical),
        "{groups:?} {semver_group:?}"
      );
      assert_eq!(
        state_of(&ctx, MANIFEST_ID),
        InstanceState::valid(IsNonSemverButIdentical),
        "{groups:?} {semver_group:?}"
      );
      assert_nothing_is_written(build()).await;
      one_fix_settles(build)
        .await
        .unwrap_or_else(|problem| panic!("{groups:?} {semver_group:?}: {problem}"));
    }
  }

  #[tokio::test]
  async fn a_catalog_entry_and_a_rebased_override_naming_one_file_are_identical() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config/ov.yaml: [overrides]\ncatalog:\n  y: file:./vendor/x.tgz\n",
        &[("config/ov.yaml", "overrides:\n  y: file:../vendor/x.tgz\n")],
        json!({"name": "root", "version": "0.0.0"}),
        vec![json!({"dependencies": ["y"], "preferVersion": "highestSemver"})],
      )
    };
    let ctx = build().run().await;
    assert_eq!(
      state_of(&ctx, "y in /overrides of config/ov.yaml"),
      InstanceState::valid(IsNonSemverButIdentical)
    );
    assert_eq!(
      state_of(&ctx, "y in /catalog of pnpm-workspace.yaml"),
      InstanceState::valid(IsCatalogDefinition)
    );
    assert_nothing_is_written(build()).await;
  }

  #[tokio::test]
  async fn catalog_policy_treats_identical_paths_as_one_specifier() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config/ov.yaml: [overrides]\ncatalog:\n  z: 1.0.0\n",
        &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
        json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x"}}),
        vec![json!({"dependencies": ["x"], "policy": "catalog"})],
      )
    };
    let ctx = build().run().await;
    assert!(
      is_missing_from_catalog(&state_of(&ctx, OVERRIDE_ID)),
      "{:?}",
      state_of(&ctx, OVERRIDE_ID)
    );
    assert!(
      is_missing_from_catalog(&state_of(&ctx, MANIFEST_ID)),
      "{:?}",
      state_of(&ctx, MANIFEST_ID)
    );
    let run = fix(build()).await;
    let catalog = written(&run, "pnpm-workspace.yaml").expect("the entry is added to the root catalog");
    assert!(
      catalog.contains("x: link:./vendor/x") || catalog.contains("x: link:vendor/x"),
      "{catalog}"
    );
    let cycle = TestBuilder::run_fix_cycle(build).await;
    assert!(!cycle.second_fix_wrote, "a second fix writes nothing");
    let unsettled: Vec<_> = cycle
      .after
      .instances
      .iter()
      .filter(|instance| !matches!(instance.state.borrow().clone(), InstanceState::Valid(_)))
      .map(|instance| instance.id.clone())
      .collect();
    assert!(unsettled.is_empty(), "every instance is valid: {unsettled:?}");
  }

  #[tokio::test]
  async fn a_pin_written_in_root_form_does_not_match_a_root_manifest_written_with_a_dot() {
    let ctx = project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
      json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x"}}),
      vec![json!({"dependencies": ["x"], "pinVersion": "link:vendor/x"})],
    )
    .run()
    .await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsIdenticalToPin));
    assert_eq!(state_of(&ctx, MANIFEST_ID), InstanceState::fixable(DiffersToPin));
  }

  #[tokio::test]
  async fn a_snapped_override_spelled_another_way_is_left_alone() {
    for target in ["link:vendor/x", "link:./vendor/x"] {
      let build = || {
        project(
          OVERRIDES_IN_SUBFOLDER,
          &[("config/ov.yaml", "overrides:\n  x: \"link:./../vendor/x\"\n")],
          json!({"name": "root", "version": "0.0.0", "dependencies": {"x": target}}),
          vec![json!({"dependencies": ["x"], "snapTo": ["root"]})],
        )
      };
      let ctx = build().run().await;
      assert_eq!(
        state_of(&ctx, OVERRIDE_ID),
        InstanceState::valid(IsIdenticalToSnapTarget),
        "{target}"
      );
      let run = fix(build()).await;
      assert_eq!(written(&run, "config/ov.yaml"), None, "{target}: the override is left alone");
    }
  }

  #[tokio::test]
  async fn a_custom_type_outside_the_rebased_sections_is_compared_as_written() {
    let build = |pin: &str| {
      project(
        "packages: []\ninclude:\n  ./config/c.yaml: [peerDependencyRules]\n",
        &[(
          "config/c.yaml",
          "peerDependencyRules:\n  allowedVersions:\n    x: link:./vendor/x\n",
        )],
        json!({"name": "root", "version": "0.0.0"}),
        vec![json!({"dependencies": ["x"], "dependencyTypes": ["peer"], "pinVersion": pin})],
      )
      .with_config(json!({"customTypes": {"peer": {
        "strategy": "versionsByName",
        "path": "peerDependencyRules.allowedVersions",
        "source": "PnpmWorkspace"
      }}}))
    };
    let id = "x in /peerDependencyRules/allowedVersions of config/c.yaml";
    let ctx = build("link:./vendor/x").run().await;
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsIdenticalToPin));
    assert_nothing_is_written(build("link:./vendor/x")).await;
    let ctx = build("link:./vendor/y").run().await;
    assert_eq!(state_of(&ctx, id), InstanceState::fixable(DiffersToPin));
    let run = fix(build("link:./vendor/y")).await;
    assert_eq!(
      written(&run, "config/c.yaml").as_deref(),
      Some("peerDependencyRules:\n  allowedVersions:\n    x: link:./vendor/y\n")
    );
  }

  #[tokio::test]
  async fn a_catalog_entry_with_a_workspace_path_is_compared_as_written() {
    let build = || {
      project(
        "packages: []\ninclude:\n  ./config/c.yaml: [catalog]\n",
        &[("config/c.yaml", "catalog:\n  x: workspace:./packages/a/\n")],
        json!({"name": "root", "version": "0.0.0"}),
        vec![json!({"dependencies": ["x"], "pinVersion": "workspace:./packages/a/"})],
      )
    };
    let ctx = build().run().await;
    assert_eq!(
      state_of(&ctx, "x in /catalog of config/c.yaml"),
      InstanceState::valid(IsIdenticalToPin)
    );
    assert_nothing_is_written(build()).await;
  }

  #[tokio::test]
  async fn an_override_with_a_workspace_path_is_read_from_the_root() {
    let build = || pinned_override("workspace:./packages/a", "workspace:../packages/a");
    let ctx = build().run().await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsIdenticalToPin));
    assert_nothing_is_written(build()).await;
  }

  #[tokio::test]
  async fn a_pnpm_file_and_a_package_json_may_spell_a_folder_two_ways() {
    let builders: Vec<(&str, TestBuilder)> = vec![
      (
        ROOT_OVERRIDE_ID,
        same_folder_overridden_at("packages: []\noverrides:\n  x: link:vendor/x\n", &[], vec![]),
      ),
      (
        "x in /overrides of ov.yaml",
        same_folder_overridden_at(
          "packages: []\ninclude:\n  ./ov.yaml: [overrides]\n",
          &[("ov.yaml", "overrides:\n  x: link:vendor/x\n")],
          vec![],
        ),
      ),
    ];
    for (override_id, builder) in builders {
      let ctx = builder.run().await;
      assert_eq!(
        state_of(&ctx, override_id),
        InstanceState::valid(IsNonSemverButIdentical),
        "{override_id}"
      );
      assert_eq!(
        state_of(&ctx, MANIFEST_ID),
        InstanceState::valid(IsNonSemverButIdentical),
        "{override_id}"
      );
    }
    assert_nothing_is_written(same_folder_overridden_at(
      "packages: []\noverrides:\n  x: link:vendor/x\n",
      &[],
      vec![],
    ))
    .await;
  }

  #[tokio::test]
  async fn a_rebased_override_of_one_dependency_does_not_change_how_another_is_compared() {
    let ctx = project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
      json!({
        "name": "root",
        "version": "0.0.0",
        "dependencies": {"x": "link:./vendor/x", "y": "link:./vendor/y"},
        "devDependencies": {"y": "link:vendor/y"}
      }),
      vec![],
    )
    .run()
    .await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsNonSemverButIdentical));
    assert_eq!(
      state_of(&ctx, "y in /dependencies of root"),
      InstanceState::unfixable(NonSemverMismatch)
    );
    assert_eq!(
      state_of(&ctx, "y in /devDependencies of root"),
      InstanceState::unfixable(NonSemverMismatch)
    );
  }

  #[tokio::test]
  async fn two_instances_read_as_written_stay_different_when_a_rebased_instance_matches_both() {
    let ctx = project(
      OVERRIDES_IN_SUBFOLDER,
      &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
      json!({
        "name": "root",
        "version": "0.0.0",
        "dependencies": {"x": "link:./vendor/x"},
        "devDependencies": {"x": "link:vendor/x"}
      }),
      vec![],
    )
    .run()
    .await;
    for id in [OVERRIDE_ID, MANIFEST_ID, "x in /devDependencies of root"] {
      assert_eq!(state_of(&ctx, id), InstanceState::unfixable(NonSemverMismatch), "{id}");
    }
  }

  #[tokio::test]
  async fn identical_paths_are_not_a_mismatch_under_other_policies_and_bans() {
    let ctx = same_folder(vec![group_for_x(json!({"policy": "sameRange"}))]).run().await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsNonSemverButIdentical));
    assert_nothing_is_written(same_folder(vec![group_for_x(json!({"policy": "sameRange"}))])).await;

    let build = || {
      project(
        OVERRIDES_IN_SUBFOLDER,
        &[("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")],
        json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x"}}),
        vec![json!({"dependencies": ["x"], "snapTo": ["root"]})],
      )
    };
    let ctx = build().run().await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::valid(IsIdenticalToSnapTarget));
    assert_nothing_is_written(build()).await;

    let ctx = same_folder(vec![group_for_x(json!({"isBanned": true}))]).run().await;
    assert_eq!(state_of(&ctx, OVERRIDE_ID), InstanceState::fixable(IsBanned));
  }
}

#[tokio::test]
async fn fix_reports_what_it_fixed_and_what_it_could_not() {
  let header = "= Default Version Group ========================================================";
  let fixed = format!(
    "      ✓ 2.0.0 ← 1.0.0 in {} at .dependencies (DiffersToHighestOrLowestSemver)",
    native_path("packages/pkg-a/package.json").display()
  );
  for (flags, report) in [
    (&[][..], &[header, "   2x foo", &fixed, ""][..]),
    (&["--show", "none"], &[header, "   2x ✓ foo 2.0.0", ""]),
  ] {
    let mut fix = project_with_issues().with_subcommand("fix").with_flag("--dry-run");
    for flag in flags {
      fix = fix.with_flag(flag);
    }
    let (result, mut lines) = run_and_capture(fix).await;
    assert!(matches!(result, Err(SyncpackError::IssuesFound)), "{flags:?}");
    assert_eq!(
      lines.pop(),
      Some((
        Level::Warn,
        "Some issues remain which cannot be fixed automatically, run syncpack lint to view them".to_string()
      )),
      "{flags:?}"
    );
    assert_eq!(printed(lines), report, "{flags:?}");
  }

  let cycle = TestBuilder::run_fix_cycle(project_with_issues).await;
  let issues = |ctx: &Context| -> BTreeSet<String> {
    ctx
      .instances
      .iter()
      .filter(|instance| !matches!(*instance.state.borrow(), InstanceState::Valid(_)))
      .map(|instance| format!("{}: {}", instance.id, instance.state.borrow().get_name()))
      .collect()
  };
  let (before, after) = (issues(&cycle.before), issues(&cycle.after));
  assert_eq!(
    before.difference(&after).collect::<Vec<_>>(),
    ["foo in /dependencies of pkg-a: DiffersToHighestOrLowestSemver"]
  );
  assert!(after.is_subset(&before), "fix leaves nothing new behind: {after:#?}");
  assert!(!cycle.second_fix_wrote, "a second fix writes nothing");
}

#[tokio::test]
async fn a_dry_run_succeeds_and_writes_nothing() {
  let run = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
    ])
    .with_subcommand("fix")
    .with_flag("--dry-run")
    .run_command()
    .await;
  assert!(run.result.is_ok(), "{:?}", run.result.err());
  assert!(!run.disk.has_writes());
}

#[tokio::test]
async fn a_project_without_issues_says_so() {
  let fix = TestBuilder::new()
    .with_manifest_at("package.json", json!({ "name": "clean", "version": "1.0.0" }))
    .with_subcommand("fix")
    .with_flag("--dry-run");
  let (result, lines) = run_and_capture(fix).await;
  assert!(result.is_ok());
  assert_eq!(printed(lines), ["✓ No issues found"]);
}

#[tokio::test]
async fn fix_keeps_crlf_when_it_adds_a_catalog_entry_to_pnpm_workspace_yaml() {
  fn crlf(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\r\n")).collect()
  }
  fn package_json(react: &str) -> String {
    let contents = json!({"name": "a", "version": "1.0.0", "dependencies": {"react": react}});
    format!("{contents:#}\n").replace('\n', "\r\n")
  }
  let project = || {
    TestBuilder::new()
      .with_subcommand("fix")
      .with_pnpm_catalogs(&crlf(&["packages:", "  - 'packages/*'"]))
      .with_text_file("packages/a/package.json", &package_json("^17.0.0"))
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
  };

  let run = project().run_command().await;
  assert!(run.result.is_ok(), "fix should succeed: {:?}", run.result.as_ref().err());
  let written = |path: &str| run.disk.written_text(&run.disk.root().join(path));
  assert_eq!(
    written("pnpm-workspace.yaml"),
    Some(crlf(&["packages:", "  - 'packages/*'", "catalog:", "  react: ^17.0.0"]))
  );
  assert_eq!(written("packages/a/package.json"), Some(package_json("catalog:")));

  let cycle = TestBuilder::run_fix_cycle(project).await;
  assert!(
    cycle.after.instances.iter().all(|instance| instance.state.borrow().is_valid()),
    "a second lint finds nothing new"
  );
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
}

#[tokio::test]
async fn fix_writes_every_writable_package_json_and_names_each_one_it_could_not_write() {
  let package = |name: &str| json!({"name": name, "version": "1.0.0", "dependencies": {"react": "^17.0.0"}});
  let run = TestBuilder::new()
    .with_subcommand("fix")
    .with_packages(["a", "b", "c", "d"].map(package).into())
    .with_version_group(json!({"dependencies": ["react"], "pinVersion": "18.0.0"}))
    .with_unwritable_file("packages/b/package.json")
    .with_unwritable_file("packages/d/package.json")
    .run_command()
    .await;

  let message = match &run.result {
    Err(error @ SyncpackError::WriteErrors(_)) => error.to_string(),
    other => panic!("expected WriteErrors, got {:?}", other.as_ref().map(|_| "Ok")),
  };
  for name in ["b", "d"] {
    let path = run.disk.root().join(native_path(&format!("packages/{name}/package.json")));
    assert!(message.contains(&path.display().to_string()), "{message}");
  }
  for name in ["a", "c"] {
    assert_eq!(written_react(&run, name).as_deref(), Some("18.0.0"), "{name}");
  }
}
