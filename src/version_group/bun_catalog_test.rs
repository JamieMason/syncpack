use {
  crate::{
    catalog_strategy::CatalogStrategy,
    disk::{Disk, PackageManager},
    errors::SyncpackError,
    instance::{InstanceState, SuspectInstance::InvalidLocalVersion, ValidInstance::*},
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
      mock_disk::MockDiskIo,
    },
  },
  serde_json::json,
};

#[tokio::test]
async fn bun_top_level_catalog_definition_emits_instance() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"react": "^18.0.0"}
    }))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
async fn bun_top_level_named_catalog_definition_emits_instance() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalogs": {"react18": {"react": "^18.0.0"}}
    }))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      id: "react in /catalogs/react18 of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn bun_workspaces_catalog_definition_emits_instance() {
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalog": {"react": "^18.0.0"}
    }))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      id: "react in /workspaces/catalog of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn bun_workspaces_named_catalog_definition_emits_instance() {
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalogs": {"react18": {"react": "^18.0.0"}}
    }))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      id: "react in /workspaces/catalogs/react18 of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn bun_dual_path_aborts() {
  // Use the real discovery path via `make_catalog_dep_types(&disk)`. Inject a
  // synthetic bun-root with catalog blocks at BOTH locations + bun.lock.
  let mut io = MockDiskIo::new();
  io.add_json(
    "package.json",
    &json!({
      "name": "bun-root",
      "catalog": {"react": "^18.0.0"},
      "workspaces": {"catalog": {"react": "^18.0.0"}}
    }),
  );
  io.add_file("bun.lock", "{}".to_string());
  let disk = Disk::from_workspace(&io, std::env::current_dir().unwrap().as_path()).unwrap();
  assert_eq!(disk.package_manager, Some(PackageManager::Bun));
  let err = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_err();
  assert!(matches!(err, SyncpackError::BunDualCatalogPath));
}

#[tokio::test]
async fn bun_catalog_definition_with_consumer_valid_via_catalogdefs() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"react": "^18.0.0"}
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "catalog:"}
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      id: "react in /catalog of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn bun_catalog_default_consumer_resolves_to_default_catalog() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalog": {"react": "^18.0.0"}
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "catalog:default"}
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      state: InstanceState::valid(IsCatalog),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "catalog:default",
      expected: Some("catalog:default"),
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
async fn npm_with_pnpm_workspace_yaml_does_not_discover_catalogs() {
  // PM=Npm + no yaml on disk → no catalog instances; only the local package
  // surfaces.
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
async fn bun_named_catalog_consumer_is_catalog_for_top_level_catalogs() {
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "bun-root",
      "catalogs": {"react18": {"react": "^18.0.0"}}
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "catalog:react18"}
    })])
    .run()
    .await;
  assert_named_catalog_consumer(&ctx, "react in /catalogs/react18 of bun-root");
}

#[tokio::test]
async fn bun_named_catalog_consumer_is_catalog_for_workspaces_catalogs() {
  let ctx = TestBuilder::new()
    .with_bun_workspaces_catalogs(json!({
      "catalogs": {"react18": {"react": "^18.0.0"}}
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"react": "catalog:react18"}
    })])
    .run()
    .await;
  assert_named_catalog_consumer(&ctx, "react in /workspaces/catalogs/react18 of bun-root");
}

fn assert_named_catalog_consumer(ctx: &crate::context::Context, definition_id: &'static str) {
  expect(ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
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
      state: InstanceState::valid(IsCatalog),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "catalog:react18",
      expected: Some("catalog:react18"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: definition_id,
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Bun reads `catalogs.default` as the default catalog, the same one
/// `catalog:` and `catalog:default` point at.
mod catalogs_default {
  use {
    super::*,
    crate::{catalog_name::CatalogName, instance::FixableInstance::NotUsingCatalog},
  };

  fn root() -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "bun-root",
      id: "bun-root in /version of bun-root",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    }
  }

  fn local(name: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: name,
      id: Box::leak(format!("{name} in /version of {name}").into_boxed_str()),
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn definition(id: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id,
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn consumer(name: &str, specifier: &str) -> serde_json::Value {
    json!({"name": name, "version": "0.0.0", "dependencies": {"react": specifier}})
  }

  fn catalog_group() -> serde_json::Value {
    json!({"label": "enforce catalog", "dependencies": ["react"], "policy": "catalog"})
  }

  fn using_catalog(package: &'static str, actual: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalog),
      dependency_name: "react",
      id: Box::leak(format!("react in /dependencies of {package}").into_boxed_str()),
      actual,
      expected: Some("catalog:"),
      overridden: None,
      severity: None,
    }
  }

  #[tokio::test]
  async fn top_level_entries_are_definitions_of_the_default_catalog_for_both_consumer_forms() {
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "catalogs": {"default": {"react": "^18.0.0"}}}))
      .with_packages(vec![consumer("pkg-a", "catalog:"), consumer("pkg-b", "catalog:default")])
      .with_version_group(catalog_group())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      root(),
      local("pkg-a"),
      local("pkg-b"),
      using_catalog("pkg-a", "catalog:"),
      using_catalog("pkg-b", "catalog:default"),
      definition("react in /catalogs/default of bun-root"),
    ]);
  }

  #[tokio::test]
  async fn workspaces_entries_are_definitions_of_the_default_catalog_for_both_consumer_forms() {
    let ctx = TestBuilder::new()
      .with_bun_workspaces_catalogs(json!({"catalogs": {"default": {"react": "^18.0.0"}}}))
      .with_packages(vec![consumer("pkg-a", "catalog:"), consumer("pkg-b", "catalog:default")])
      .with_version_group(catalog_group())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      root(),
      local("pkg-a"),
      local("pkg-b"),
      using_catalog("pkg-a", "catalog:"),
      using_catalog("pkg-b", "catalog:default"),
      definition("react in /workspaces/catalogs/default of bun-root"),
    ]);
  }

  #[tokio::test]
  async fn real_specifier_consumer_is_not_using_the_default_catalog() {
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "catalogs": {"default": {"react": "^18.0.0"}}}))
      .with_packages(vec![consumer("pkg-a", "^18.0.0")])
      .with_version_group(catalog_group())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      root(),
      local("pkg-a"),
      ExpectedInstance {
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      definition("react in /catalogs/default of bun-root"),
    ]);
  }
}
