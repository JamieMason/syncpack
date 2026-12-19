use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::{CatalogStrategy, CatalogValues, pnpm_or_bun_catalog_name},
    disk::{Disk, PackageManager, parse_json_file, parse_yaml_file},
    errors::SyncpackError,
    instance::{InstanceState, ValidInstance::*},
    source::SourceKind,
    specifier::Specifier,
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
      mock_disk::MockDiskIo,
    },
  },
  serde_json::json,
  std::path::PathBuf,
};

const PNPM: CatalogStrategy = CatalogStrategy::Pnpm {
  values: CatalogValues::NoLocalProtocols,
};

/// Build an empty Disk with a synthetic cwd (`/test`) for catalog strategy unit tests.
fn empty_disk() -> Disk {
  Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files: Vec::new(),
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: None,
    yarn_flavour: None,
    yarnrc: None,
  }
}

#[test]
fn dep_types_returns_pnpm_dep_types_for_yaml() {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Pnpm);
  let yaml = "catalog:\n  react: ^18.0.0\ncatalogs:\n  legacy:\n    react: ^17.0.0\n";
  disk.pnpm_workspace =
    parse_yaml_file(yaml.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).map(crate::disk::PnpmWorkspace::from_root);

  let dep_types = CatalogStrategy::of(&disk)
    .dep_types(&disk)
    .expect("pnpm catalog discovery must not error");
  let names: Vec<&str> = dep_types.iter().map(|dt| dt.name.as_str()).collect();
  assert!(names.contains(&"pnpmCatalog"), "default pnpm catalog dep type missing");
  assert!(names.contains(&"pnpmCatalog:legacy"), "named pnpm catalog dep type missing");
  for dt in &dep_types {
    assert_eq!(dt.source, SourceKind::PnpmWorkspace);
    assert!(dt.catalog.is_some());
  }
}

#[test]
fn dep_types_returns_bun_dep_types_for_root() {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Bun);
  let raw = serde_json::to_string(&json!({
    "name": "bun-root",
    "catalog": {"react": "^18.0.0"},
    "catalogs": {"legacy": {"react": "^17.0.0"}}
  }))
  .unwrap();
  let root = parse_json_file(raw, PathBuf::from("/bun-root/package.json")).unwrap();
  disk.package_json_files.push(root);
  disk.package_json_root_idx = Some(0);

  let dep_types = CatalogStrategy::of(&disk)
    .dep_types(&disk)
    .expect("bun catalog discovery must not error");
  let names: Vec<&str> = dep_types.iter().map(|dt| dt.name.as_str()).collect();
  assert!(names.contains(&"bunCatalog"), "default bun catalog dep type missing");
  assert!(names.contains(&"bunCatalog:legacy"), "named bun catalog dep type missing");
  for dt in &dep_types {
    assert_eq!(dt.source, SourceKind::PackageJson);
    assert!(dt.catalog.is_some());
    assert!(dt.path.starts_with("/catalog"), "top-level prefix expected: {}", dt.path);
  }
}

#[test]
fn dep_types_returns_empty_for_no_catalogs() {
  let disk = empty_disk();
  let dep_types = CatalogStrategy::of(&disk).dep_types(&disk).expect("no catalogs must not error");
  assert!(dep_types.is_empty(), "no PM + no files → empty dep types");
}

#[test]
fn dep_types_errors_on_bun_dual_path() {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Bun);
  let raw = serde_json::to_string(&json!({
    "name": "bun-root",
    "catalog": {"react": "^18.0.0"},
    "workspaces": {"catalog": {"react": "^18.0.0"}}
  }))
  .unwrap();
  let root = parse_json_file(raw, PathBuf::from("/bun-root/package.json")).unwrap();
  disk.package_json_files.push(root);
  disk.package_json_root_idx = Some(0);

  let err = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_err();
  assert!(matches!(err, SyncpackError::BunDualCatalogPath));
}

#[test]
fn dep_types_errors_on_bun_dual_path_before_the_default_catalog_defined_twice() {
  let disk = bun_disk(json!({
    "name": "bun-root",
    "catalog": {"react": "^18.0.0"},
    "catalogs": {"default": {"react": "^18.0.0"}},
    "workspaces": {"catalog": {"react": "^18.0.0"}}
  }));

  let err = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_err();
  assert!(matches!(err, SyncpackError::BunDualCatalogPath));
}

#[test]
fn dep_types_picks_top_when_workspaces_present_but_empty() {
  // Root with `{"workspaces": {"packages": [...]}, "catalog": {...}}`
  // (workspaces is Object but holds no catalog block) discovers the top-level
  // `/catalog` dep types, NOT empty.
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Bun);
  let raw = serde_json::to_string(&json!({
    "name": "bun-root",
    "workspaces": {"packages": ["packages/*"]},
    "catalog": {"react": "^18.0.0"}
  }))
  .unwrap();
  let root = parse_json_file(raw, PathBuf::from("/bun-root/package.json")).unwrap();
  disk.package_json_files.push(root);
  disk.package_json_root_idx = Some(0);

  let dep_types = CatalogStrategy::of(&disk)
    .dep_types(&disk)
    .expect("must discover top-level catalog");
  assert_eq!(dep_types.len(), 1, "exactly one top-level bun catalog dep type expected");
  let dt = &dep_types[0];
  assert_eq!(dt.name, "bunCatalog");
  assert_eq!(dt.path, "/catalog", "must use top-level path, not /workspaces/catalog");
}

fn bun_disk(root: serde_json::Value) -> Disk {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Bun);
  let raw = serde_json::to_string(&root).unwrap();
  let file = parse_json_file(raw, PathBuf::from("/bun-root/package.json")).unwrap();
  disk.package_json_files.push(file);
  disk.package_json_root_idx = Some(0);
  disk
}

fn pnpm_disk(yaml: &str) -> Disk {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Pnpm);
  disk.pnpm_workspace =
    parse_yaml_file(yaml.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).map(crate::disk::PnpmWorkspace::from_root);
  disk
}

fn names_and_paths(disk: &Disk) -> Vec<(String, String)> {
  CatalogStrategy::of(disk)
    .dep_types(disk)
    .expect("catalog discovery must not error")
    .into_iter()
    .map(|dt| (dt.name, dt.path))
    .collect()
}

fn pair(name: &str, path: &str) -> (String, String) {
  (name.to_string(), path.to_string())
}

#[test]
fn pnpm_catalogs_default_dep_type_points_at_the_block_that_holds_the_entries() {
  let disk = pnpm_disk("catalogs:\n  default:\n    react: ^18.0.0\n");
  assert_eq!(names_and_paths(&disk), vec![pair("pnpmCatalog", "/catalogs/default")]);
}

#[test]
fn bun_catalogs_default_dep_type_points_at_the_block_that_holds_the_entries() {
  let disk = bun_disk(json!({"name": "bun-root", "catalogs": {"default": {"react": "^18.0.0"}}}));
  assert_eq!(names_and_paths(&disk), vec![pair("bunCatalog", "/catalogs/default")]);
}

#[test]
fn pnpm_catalog_and_catalogs_default_is_an_error_naming_the_file() {
  let mut io = MockDiskIo::new();
  io.add_file(
    "pnpm-workspace.yaml",
    "catalog:\n  react: ^18.0.0\ncatalogs:\n  default:\n    react: ^17.0.0\n".to_string(),
  );
  let err = Disk::from_workspace(&io, io.root()).unwrap_err().to_string();
  assert!(err.contains("pnpm-workspace.yaml"), "error must name the file: {err}");
  assert!(err.contains("catalogs.default"), "error must name the clash: {err}");
}

#[test]
fn bun_catalog_and_catalogs_default_is_an_error_naming_the_file() {
  let disk = bun_disk(json!({
    "name": "bun-root",
    "catalog": {"react": "^18.0.0"},
    "catalogs": {"default": {"react": "^17.0.0"}}
  }));
  let err = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_err().to_string();
  assert!(err.contains("package.json"), "error must name the file: {err}");
  assert!(err.contains("catalogs.default"), "error must name the clash: {err}");
}

#[test]
fn bun_empty_catalog_and_catalogs_default_is_an_error() {
  // Bun counts an empty `catalog` as present, so it clashes with `catalogs.default`.
  let disk = bun_disk(json!({
    "name": "bun-root",
    "catalog": {},
    "catalogs": {"default": {"react": "^17.0.0"}}
  }));
  let err = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_err().to_string();
  assert!(err.contains("catalogs.default"), "error must name the clash: {err}");
}

#[test]
fn pnpm_empty_catalog_and_catalogs_default_is_not_an_error_and_reads_catalogs_default() {
  // pnpm treats an empty `catalog` as absent, so there is no clash.
  let disk = pnpm_disk("catalog: {}\ncatalogs:\n  default:\n    react: ^17.0.0\n");
  assert_eq!(names_and_paths(&disk), vec![pair("pnpmCatalog", "/catalogs/default")]);
}

#[test]
fn bun_empty_default_catalog_counts_as_a_catalog() {
  let disk = bun_disk(json!({"name": "bun-root", "catalog": {}}));
  assert_eq!(names_and_paths(&disk), vec![pair("bunCatalog", "/catalog")]);
}

#[test]
fn pnpm_empty_default_catalog_is_not_a_catalog() {
  let disk = pnpm_disk("catalog: {}\n");
  assert!(names_and_paths(&disk).is_empty());
}

#[tokio::test]
async fn pnpm_catalog_definition_emits_instance() {
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn pnpm_named_catalog_definition_emits_instance() {
  let yaml = "catalogs:\n  react18:\n    react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalogs/react18 of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn multiple_pnpm_catalog_definitions_emit_multiple_instances() {
  let yaml = "catalog:\n  react: ^18.0.0\n  react-dom: ^18.0.0\ncatalogs:\n  testing:\n    jest: 30.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react-dom",
      id: "react-dom in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "jest",
      id: "jest in /catalogs/testing of pnpm-workspace.yaml",
      actual: "30.0.0",
      expected: Some("30.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn pnpm_catalog_yaml_loaded_when_present() {
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn pnpm_workspace_yaml_without_catalog_blocks_still_loads() {
  let yaml = "packages:\n  - 'packages/*'\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: "pkg-a",
    id: "pkg-a in /version of pkg-a",
    actual: "0.0.0",
    expected: Some("0.0.0"),
    overridden: None,
    severity: None,
  }]);
}

#[tokio::test]
async fn catalog_dep_types_appended_to_all_dependency_types() {
  let yaml = "catalog:\n  react: ^18.0.0\ncatalogs:\n  react18:\n    react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalogs/react18 of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn catalog_dep_type_with_dot_in_name_preserves_dot() {
  let yaml = "catalogs:\n  react.18:\n    react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalogs/react.18 of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn non_pnpm_non_bun_pm_skips_catalog_discovery() {
  // PM=Npm with no yaml on disk → no catalog discovery, only the local
  // package instance appears.
  let ctx = TestBuilder::new()
    .with_npm_package_manager()
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: "pkg-a",
    id: "pkg-a in /version of pkg-a",
    actual: "0.0.0",
    expected: Some("0.0.0"),
    overridden: None,
    severity: None,
  }]);
}

#[tokio::test]
async fn pnpm_catalog_definition_with_consumer_marked_valid() {
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "catalog:"}
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalog),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "catalog:",
      expected: Some("catalog:"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn pnpm_catalog_definition_without_consumer_does_not_flag_sibling() {
  // No consumer uses `catalog:`. The def is claimed by the `CatalogDefs`
  // catch-all → IsCatalogDefinition. The sibling (^17) reaches PreferredSemver
  // alone → IsHighestOrLowestSemver. NOT DiffersToCatalog (preserves docs).
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "^17.0.0"}
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "^17.0.0",
      expected: Some("^17.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn auto_gen_pnpm_catalog_dep_type_has_pnpm_workspace_source_and_catalog_flag() {
  // Auto-generated pnpmCatalog dep type sources from pnpm-workspace.yaml — the
  // resulting instance's id encodes both the catalog path and the yaml source.
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn auto_gen_bun_catalog_dep_type_has_package_json_source_and_catalog_flag() {
  // Auto-generated bunCatalog dep type sources from the root package.json —
  // the instance's id encodes the catalog path and the bun-root source name.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({"catalog": {"react": "^18.0.0"}}))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(crate::instance::SuspectInstance::InvalidLocalVersion),
      dependency_name: "bun-root",
      id: "bun-root in /version of bun-root",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn pnpm_catalog_definition_with_no_siblings_still_valid() {
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[test]
fn pnpm_or_bun_catalog_name_treats_a_catalog_called_default_as_the_default_catalog() {
  assert_eq!(pnpm_or_bun_catalog_name("default"), CatalogName::Default);
  assert_eq!(pnpm_or_bun_catalog_name("react18"), CatalogName::Named("react18".to_string()));
  assert_eq!(pnpm_or_bun_catalog_name("react.18"), CatalogName::Named("react.18".to_string()));
}

#[test]
fn of_maps_each_package_manager_to_its_strategy() {
  let of = |package_manager: Option<PackageManager>| {
    let mut disk = bun_disk(json!({"name": "root"}));
    disk.package_manager = package_manager;
    CatalogStrategy::of(&disk)
  };
  assert_eq!(
    of(Some(PackageManager::Pnpm)),
    CatalogStrategy::Pnpm {
      values: CatalogValues::NoLocalProtocols
    }
  );
  assert_eq!(of(Some(PackageManager::Bun)), CatalogStrategy::Bun);
  assert_eq!(of(Some(PackageManager::Npm)), CatalogStrategy::None);
  assert_eq!(
    of(Some(PackageManager::Yarn)),
    CatalogStrategy::Yarn {
      can_create_catalogs: false
    }
  );
  assert_eq!(of(Some(PackageManager::Unknown)), CatalogStrategy::None);
  assert_eq!(of(None), CatalogStrategy::None);
}

#[test]
fn only_pnpm_and_bun_can_create_a_default_catalog() {
  assert!(PNPM.can_create_catalogs());
  assert!(CatalogStrategy::Bun.can_create_catalogs());
  assert!(!CatalogStrategy::None.can_create_catalogs());
}

#[test]
fn resolve_treats_a_bare_or_default_reference_as_the_default_catalog() {
  for strategy in [PNPM, CatalogStrategy::Bun] {
    assert_eq!(strategy.resolve(None), CatalogName::Default);
    assert_eq!(strategy.resolve(Some("default")), CatalogName::Default);
  }
}

#[test]
fn bun_define_falls_back_to_the_top_level_when_both_catalog_locations_have_content() {
  let mut disk = bun_disk(json!({
    "name": "bun-root",
    "catalog": {"react": "^18.0.0"},
    "workspaces": {"catalog": {"react": "^17.0.0"}}
  }));
  let wrote = CatalogStrategy::Bun.define(&mut disk, &CatalogName::Default, "vue", &Specifier::new("^3.0.0"));
  assert!(wrote);
  let root = &disk.package_json_files[0].contents;
  assert_eq!(root.pointer("/catalog/vue"), Some(&json!("^3.0.0")));
  assert_eq!(root.pointer("/workspaces/catalog/vue"), None);
}

#[test]
fn bun_define_reports_nothing_written_when_there_is_no_root_package_json() {
  let mut disk = empty_disk();
  disk.package_manager = Some(PackageManager::Bun);
  let wrote = CatalogStrategy::Bun.define(&mut disk, &CatalogName::Default, "zod", &Specifier::new("^3.0.0"));
  assert!(!wrote, "no root package.json exists to hold the catalog");
  assert!(disk.package_json_files.is_empty());
}

mod yarn {
  use super::*;

  const YARNRC: &str = "catalog:\n  react: ^18.3.1\ncatalogs:\n  react17:\n    react: ^17.0.2\n";

  async fn ids_with_dependency_types(types: &str) -> Vec<String> {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", YARNRC)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_flag("--dependency-types")
      .with_flag(types)
      .run()
      .await;
    ctx.instances.iter().map(|instance| instance.id.clone()).collect()
  }

  #[tokio::test]
  async fn catalog_definitions_are_emitted_as_yarn_catalog_dependency_types() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", YARNRC)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .run()
      .await;
    let mut types: Vec<(String, String)> = ctx
      .instances
      .iter()
      .filter(|instance| instance.id.contains(".yarnrc.yml"))
      .map(|instance| {
        let dep_type = &instance.descriptor.dependency_type;
        (dep_type.name.clone(), dep_type.path.clone())
      })
      .collect();
    types.sort();
    assert_eq!(
      types,
      vec![
        ("yarnCatalog".to_string(), "/catalog".to_string()),
        ("yarnCatalog:react17".to_string(), "/catalogs/react17".to_string()),
      ]
    );
  }

  #[tokio::test]
  async fn dependency_types_filter_selects_the_default_yarn_catalog() {
    assert_eq!(
      ids_with_dependency_types("yarnCatalog").await,
      vec!["react in /catalog of .yarnrc.yml"]
    );
  }

  #[tokio::test]
  async fn dependency_types_filter_selects_a_named_yarn_catalog() {
    assert_eq!(
      ids_with_dependency_types("yarnCatalog:react17").await,
      vec!["react in /catalogs/react17 of .yarnrc.yml"]
    );
  }
}

mod nested_pnpm_sections {
  use super::*;

  /// (dependency name, dep type name, dep type path) for every instance read from the yaml.
  async fn read_from_yaml(yaml: &str) -> Vec<(String, String, String)> {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .run()
      .await;
    let mut found: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.id.contains("pnpm-workspace.yaml"))
      .map(|instance| {
        let dt = &instance.descriptor.dependency_type;
        (instance.descriptor.name.to_string(), dt.name.clone(), dt.path.clone())
      })
      .collect();
    found.sort();
    found
  }

  fn row(name: &str, dep_type: &str, path: &str) -> (String, String, String) {
    (name.to_string(), dep_type.to_string(), path.to_string())
  }

  #[tokio::test]
  async fn nested_catalog_reads_only_its_entries() {
    assert_eq!(
      read_from_yaml("catalog:\n  entries:\n    react: ^18.0.0\n  mode: strict\n").await,
      vec![row("react", "pnpmCatalog", "/catalog/entries")]
    );
  }

  #[tokio::test]
  async fn nested_overrides_read_only_their_rules() {
    assert_eq!(
      read_from_yaml("overrides:\n  rules:\n    lodash: ^3.0.0\n    \"foo@1>bar\": ^1.0.0\n  unused: warn\n").await,
      vec![
        row("bar", "pnpmOverrides", "/overrides/rules"),
        row("lodash", "pnpmOverrides", "/overrides/rules"),
      ]
    );
  }

  #[tokio::test]
  async fn plain_catalog_with_a_package_named_entries_is_read_as_flat() {
    assert_eq!(
      read_from_yaml("catalog:\n  entries: ^1.0.0\n").await,
      vec![row("entries", "pnpmCatalog", "/catalog")]
    );
  }

  #[tokio::test]
  async fn plain_override_named_rules_is_read_as_flat() {
    assert_eq!(
      read_from_yaml("overrides:\n  rules: ^1.0.0\n").await,
      vec![row("rules", "pnpmOverrides", "/overrides")]
    );
  }

  #[tokio::test]
  async fn catalog_without_entries_reads_mode_as_a_package() {
    assert_eq!(
      read_from_yaml("catalog:\n  mode: strict\n").await,
      vec![row("mode", "pnpmCatalog", "/catalog")]
    );
  }

  #[tokio::test]
  async fn named_catalogs_are_never_nested_so_a_mapping_under_entries_is_not_read() {
    assert_eq!(
      read_from_yaml("catalogs:\n  react18:\n    entries:\n      react: ^17.0.0\n").await,
      Vec::new(),
    );
  }

  #[tokio::test]
  async fn consumer_using_catalog_is_valid_against_a_nested_definition() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  entries:\n    react: ^18.0.0\n  mode: strict\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:"}}),
      ])
      .run()
      .await;
    let consumer = ctx.instances.iter().find(|i| i.id == "react in /dependencies of pkg-a").unwrap();
    assert!(
      matches!(*consumer.state.borrow(), InstanceState::Valid(_)),
      "consumer must be valid: {:?}",
      consumer.state.borrow()
    );
  }

  #[tokio::test]
  async fn consumer_not_using_catalog_is_flagged_against_a_nested_definition() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  entries:\n    react: ^18.0.0\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    let consumer = ctx.instances.iter().find(|i| i.id == "react in /dependencies of pkg-a").unwrap();
    assert!(
      matches!(*consumer.state.borrow(), InstanceState::Invalid(_)),
      "consumer must be flagged: {:?}",
      consumer.state.borrow()
    );
  }

  #[test]
  fn nested_catalog_with_entries_and_catalogs_default_is_an_error() {
    let mut io = MockDiskIo::new();
    io.add_file(
      "pnpm-workspace.yaml",
      "catalog:\n  entries:\n    react: ^18.0.0\ncatalogs:\n  default:\n    react: ^17.0.0\n".to_string(),
    );
    let err = Disk::from_workspace(&io, io.root()).unwrap_err().to_string();
    assert!(err.contains("catalogs.default"), "{err}");
  }

  #[test]
  fn nested_catalog_with_no_entries_and_catalogs_default_is_not_an_error() {
    let mut io = MockDiskIo::new();
    io.add_file(
      "pnpm-workspace.yaml",
      "catalog:\n  entries: {}\n  mode: strict\ncatalogs:\n  default:\n    react: ^17.0.0\n".to_string(),
    );
    assert!(Disk::from_workspace(&io, io.root()).is_ok());
  }

  #[tokio::test]
  async fn yarn_catalog_with_a_package_named_entries_is_read_as_flat() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", "catalog:\n  entries: ^1.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .run()
      .await;
    let found: Vec<_> = ctx
      .instances
      .iter()
      .filter(|i| i.id.contains(".yarnrc.yml"))
      .map(|i| (i.descriptor.name.to_string(), i.descriptor.dependency_type.path.clone()))
      .collect();
    assert_eq!(found, vec![("entries".to_string(), "/catalog".to_string())]);
  }
}

mod pnpm_define_by_owner {
  use super::*;

  const POLICY_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs.shared]\n";
  const POLICY_MANIFEST: &str = "node_modules/.pnpm-config/@acme/policy/package.json";
  const POLICY_CONFIG: &str = "node_modules/.pnpm-config/@acme/policy/config.yaml";

  fn named(name: &str) -> CatalogName {
    CatalogName::Named(name.to_string())
  }

  /// Load `files`, define each of `definitions` through the pnpm strategy,
  /// write the dirty files and return the mock disk to inspect
  fn define_in(files: &[(&str, &str)], definitions: &[(CatalogName, &str, &str)]) -> MockDiskIo {
    let mut io = MockDiskIo::new();
    for (path, contents) in files {
      io.add_file(path, contents.to_string());
    }
    let mut disk = Disk::from_workspace(&io, io.root()).expect("the workspace loads");
    for (catalog_name, dep_name, specifier) in definitions {
      PNPM.define(&mut disk, catalog_name, dep_name, &Specifier::new(specifier));
    }
    disk.write_dirty(&io, None).expect("the files are written");
    io
  }

  fn written(io: &MockDiskIo, relative: &str) -> Option<String> {
    io.written_text(&io.root().join(relative))
  }

  #[test]
  fn a_default_entry_goes_to_the_file_which_delegates_catalog() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog]\n"),
        ("a.yaml", "catalog:\n  react: ^19.0.0\n"),
      ],
      &[(CatalogName::Default, "left-pad", "^1.3.0")],
    );
    assert_eq!(
      written(&io, "a.yaml").as_deref(),
      Some("catalog:\n  react: ^19.0.0\n  left-pad: ^1.3.0\n")
    );
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }

  #[test]
  fn a_default_entry_goes_to_the_file_which_delegates_catalogs_default() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalogs.default]\n"),
        ("a.yaml", "catalogs:\n  default:\n    react: ^19.0.0\n"),
      ],
      &[(CatalogName::Default, "left-pad", "^1.3.0")],
    );
    assert_eq!(
      written(&io, "a.yaml").as_deref(),
      Some("catalogs:\n  default:\n    react: ^19.0.0\n    left-pad: ^1.3.0\n")
    );
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }

  #[test]
  fn an_entry_for_a_catalog_with_an_empty_name_goes_to_the_included_file_which_defines_it() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./c.yaml: \"*\"\n"),
        ("c.yaml", "catalogs:\n  \"\":\n    react: ^18.0.0\n"),
      ],
      &[(named(""), "left-pad", "^1.3.0")],
    );
    assert_eq!(
      written(&io, "c.yaml").as_deref(),
      Some("catalogs:\n  \"\":\n    react: ^18.0.0\n    left-pad: ^1.3.0\n")
    );
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }

  #[test]
  fn named_catalogs_split_across_files_each_receive_their_own_entries() {
    let io = define_in(
      &[
        (
          "pnpm-workspace.yaml",
          "include:\n  ./a.yaml: [catalog]\n  ./b.yaml: [catalogs.react18]\n",
        ),
        ("a.yaml", "catalog:\n  react: ^19.0.0\n"),
        ("b.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n"),
      ],
      &[(CatalogName::Default, "left-pad", "^1.3.0"), (named("react18"), "is-odd", "^3.0.0")],
    );
    assert_eq!(
      written(&io, "a.yaml").as_deref(),
      Some("catalog:\n  react: ^19.0.0\n  left-pad: ^1.3.0\n")
    );
    assert_eq!(
      written(&io, "b.yaml").as_deref(),
      Some("catalogs:\n  react18:\n    react: ^18.0.0\n    is-odd: ^3.0.0\n")
    );
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None, "the root is untouched");
  }

  #[test]
  fn a_brand_new_catalog_with_no_delegation_goes_to_the_root() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog]\n"),
        ("a.yaml", "catalog:\n  react: ^19.0.0\n"),
      ],
      &[(named("fresh"), "left-pad", "^1.3.0")],
    );
    let root = written(&io, "pnpm-workspace.yaml").expect("the root is written");
    assert!(root.contains("fresh:") && root.contains("left-pad: ^1.3.0"), "{root}");
    assert_eq!(written(&io, "a.yaml"), None);
  }

  #[test]
  fn a_new_catalog_name_goes_to_the_file_which_delegates_catalogs() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./catalogs.yaml: [catalogs]\n"),
        ("catalogs.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n"),
      ],
      &[(named("fresh"), "left-pad", "^1.3.0")],
    );
    let file = written(&io, "catalogs.yaml").expect("the file which owns `catalogs` is written");
    assert!(file.contains("fresh:") && file.contains("left-pad: ^1.3.0"), "{file}");
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }

  #[test]
  fn a_file_which_defines_everything_keeps_the_default_catalog_and_the_root_takes_new_named_catalogs() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./all.yaml: '*'\n"),
        ("all.yaml", "catalog:\n  react: ^19.0.0\n"),
      ],
      &[(CatalogName::Default, "left-pad", "^1.3.0"), (named("fresh"), "is-odd", "^3.0.0")],
    );
    assert_eq!(
      written(&io, "all.yaml").as_deref(),
      Some("catalog:\n  react: ^19.0.0\n  left-pad: ^1.3.0\n")
    );
    let root = written(&io, "pnpm-workspace.yaml").expect("the root is written");
    assert!(root.contains("fresh:") && root.contains("is-odd: ^3.0.0"), "{root}");
    assert!(!root.contains("left-pad"), "{root}");
  }

  #[test]
  fn a_delegated_catalog_which_its_owner_omits_is_created_as_valid_yaml_which_reads_back() {
    for (label, contents) in [("an empty file", ""), ("a comment-only file", "# catalogs\n")] {
      let io = define_in(
        &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog]\n"), ("a.yaml", contents)],
        &[(CatalogName::Default, "left-pad", "^1.3.0")],
      );
      let file = written(&io, "a.yaml").unwrap_or_else(|| panic!("{label}: the owner is written"));
      let parsed = parse_yaml_file(file.clone(), PathBuf::from("a.yaml")).unwrap_or_else(|| panic!("{label}: invalid yaml {file}"));
      assert_eq!(
        parsed.contents["catalog"]["left-pad"],
        yaml_serde::Value::String("^1.3.0".to_string()),
        "{label}: {file}"
      );
      assert_eq!(written(&io, "pnpm-workspace.yaml"), None, "{label}");
    }
  }

  #[test]
  fn an_entry_goes_into_the_nested_entries_of_an_included_catalog() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog, catalogMode]\n"),
        ("a.yaml", "catalog:\n  entries:\n    react: ^19.0.0\n  mode: strict\n"),
      ],
      &[(CatalogName::Default, "left-pad", "^1.3.0")],
    );
    assert_eq!(
      written(&io, "a.yaml").as_deref(),
      Some("catalog:\n  entries:\n    react: ^19.0.0\n    left-pad: ^1.3.0\n  mode: strict\n")
    );
  }

  #[test]
  fn nothing_is_written_to_a_config_dependency_which_owns_the_catalog() {
    let io = define_in(
      &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
        (POLICY_CONFIG, "catalogs:\n  shared:\n    react: ^19.0.0\n"),
      ],
      &[(named("shared"), "left-pad", "^1.3.0")],
    );
    assert_eq!(written(&io, POLICY_CONFIG), None);
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }

  #[test]
  fn nothing_is_written_to_a_config_dependency_which_is_not_installed() {
    let io = define_in(&[("pnpm-workspace.yaml", POLICY_ROOT)], &[(named("shared"), "left-pad", "^1.3.0")]);
    assert_eq!(written(&io, POLICY_CONFIG), None);
    assert_eq!(written(&io, "pnpm-workspace.yaml"), None);
  }
}
