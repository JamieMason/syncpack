use {
  crate::{
    instance::{FixableInstance::*, InstanceState, SuspectInstance::*, ValidInstance::*},
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

#[tokio::test]
async fn refuses_to_ban_local_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "version": "1.0.0"
      }),
      json!({
        "name": "package-b",
        "dependencies": {"package-a": "1.1.0"}
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["package-a"],
      "isBanned": true
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "package-b",
      id: "package-b in /version of package-b",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(RefuseToBanLocal),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "package-a",
      id: "package-a in /dependencies of package-b",
      actual: "1.1.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn removes_instance_with_name_and_version_props_strategy() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "customTypes": {
        "customPackage": {
          "strategy": "name~version",
          "namePath": "customName",
          "path": "customVersion"
        }
      }
    }))
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "customName": "my-custom-package",
      "customVersion": "2.1.0"
    })])
    .with_version_group(json!({
      "dependencies": ["my-custom-package"],
      "dependencyTypes": ["customPackage"],
      "isBanned": true
    }))
    .run()
    .await;

  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "my-custom-package",
      id: "my-custom-package in /customVersion of package-a",
      actual: "2.1.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn removes_instance_with_named_version_string_strategy() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "customTypes": {
        "packageManager": {
          "strategy": "name@version",
          "path": "packageManager"
        }
      }
    }))
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "packageManager": "pnpm@7.27.0"
    })])
    .with_version_group(json!({
      "dependencies": ["pnpm"],
      "dependencyTypes": ["packageManager"],
      "isBanned": true
    }))
    .run()
    .await;

  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "pnpm",
      id: "pnpm in /packageManager of package-a",
      actual: "7.27.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn removes_instance_with_unnamed_version_string_strategy() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "customTypes": {
        "nodeVersion": {
          "strategy": "version",
          "path": "engines.node"
        }
      }
    }))
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "engines": {
        "node": ">=16.0.0"
      }
    })])
    .with_version_group(json!({
      "dependencies": ["nodeVersion"],
      "dependencyTypes": ["nodeVersion"],
      "isBanned": true
    }))
    .run()
    .await;

  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "nodeVersion",
      id: "nodeVersion in /engines/node of package-a",
      actual: ">=16.0.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn removes_instance_with_versions_by_name_strategy() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {
        "react": "18.0.0",
        "lodash": "4.17.21"
      }
    })])
    .with_version_group(json!({
      "dependencies": ["react"],
      "isBanned": true
    }))
    .run()
    .await;

  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "react",
      id: "react in /dependencies of package-a",
      actual: "18.0.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "lodash",
      id: "lodash in /dependencies of package-a",
      actual: "4.17.21",
      expected: Some("4.17.21"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn removes_nested_property_with_unnamed_version_string_strategy() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "customTypes": {
        "customConfig": {
          "strategy": "version",
          "path": "custom.config.version"
        }
      }
    }))
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "custom": {
        "config": {
          "version": "2.5.0",
          "other": "keep-this"
        }
      }
    })])
    .with_version_group(json!({
      "dependencies": ["customConfig"],
      "dependencyTypes": ["customConfig"],
      "isBanned": true
    }))
    .run()
    .await;

  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(IsBanned),
      dependency_name: "customConfig",
      id: "customConfig in /custom/config/version of package-a",
      actual: "2.5.0",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// IsBanned is the only configurable key on a Banned group.
mod severity {
  use {super::*, crate::instance::Severity};

  /// `IsBanned` defaults to severity `Fix` — the resolver picks `Fix` when
  /// the user has not specified a severity for the produced status. Pins
  /// today's default behaviour so it doesn't regress.
  #[tokio::test]
  async fn is_banned_default_severity_is_fix() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "isBanned": true
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(IsBanned),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some(""),
        overridden: None,
        severity: Some(Severity::Fix),
      },
    ]);
  }

  /// `severity: { IsBanned: "warn" }` — the resolved severity on the
  /// banned instance is `Warn` instead of the default `Fix`.
  #[tokio::test]
  async fn is_banned_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "isBanned": true,
        "severity": {"IsBanned": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(IsBanned),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some(""),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { IsBanned: "error" }` — resolves to `Error`.
  #[tokio::test]
  async fn is_banned_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "isBanned": true,
        "severity": {"IsBanned": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(IsBanned),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some(""),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Banned permits only `IsBanned`. `DiffersToPin` is a Pinned-only key →
  /// `InvalidSeverityKey` with the offending key, the resolved group type,
  /// and the permitted set.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "isBanned": true,
        "severity": {"DiffersToPin": "error"}
      }))
      .run()
      .await;
  }
}

/// What becomes of a catalog definition which a rule bans, and of what would
/// use it.
mod catalog_definitions {
  use {
    crate::{
      instance::Instance,
      test::builder::{FixCycle, TestBuilder},
    },
    serde_json::{Value, json},
  };

  const ONE: &str = "catalog:\n  react: 17.0.0\n  vue: 3.0.0\n";
  const TWO: &str = "catalogs:\n  legacy:\n    react: 17.0.0\n    vue: 3.0.0\n  modern:\n    react: 18.2.0\n";

  fn ban(types: &[&str]) -> Value {
    json!({"dependencies": ["react"], "dependencyTypes": types, "isBanned": true})
  }

  fn catalog_group() -> Value {
    json!({"dependencies": ["**"], "policy": "catalog"})
  }

  /// `a` and `b` use `react` as given.
  async fn cycle(catalogs: &str, react: &[&str], version_groups: Vec<Value>) -> FixCycle {
    let workspace = format!("packages:\n  - packages/*\n{catalogs}");
    let packages: Vec<Value> = ["a", "b"]
      .iter()
      .zip(react)
      .map(|(name, react)| json!({"name": name, "version": "0.0.0", "dependencies": {"react": react}}))
      .collect();
    let cycle = TestBuilder::run_fix_cycle(|| {
      TestBuilder::new()
        .with_pnpm_catalogs(&workspace)
        .with_packages(packages.clone())
        .with_version_groups(version_groups.clone())
    })
    .await;
    assert!(!cycle.second_fix_wrote, "a second fix wrote");
    assert!(
      !cycle
        .after
        .instances
        .iter()
        .any(|i| state(i) == "DependsOnMissingCatalogDefinition"),
      "a catalog: reference names nothing"
    );
    cycle
  }

  fn state(instance: &Instance) -> String {
    instance.state.borrow().get_name()
  }

  /// The state the first `lint` gives the instance whose id ends with `suffix`.
  fn first(cycle: &FixCycle, suffix: &str) -> String {
    let instance = cycle.before.instances.iter().find(|i| i.id.ends_with(suffix));
    state(instance.expect("it is read"))
  }

  const A: &str = "react in /dependencies of a";
  const DEFINITION: &str = "react in /catalog of pnpm-workspace.yaml";
  const LEGACY: &str = "react in /catalogs/legacy of pnpm-workspace.yaml";

  #[tokio::test]
  async fn a_package_which_would_move_to_a_banned_definition_keeps_its_version() {
    let cycle = cycle(ONE, &["17.0.0"], vec![ban(&["pnpmCatalog"]), catalog_group()]).await;
    assert_eq!(first(&cycle, DEFINITION), "IsBanned");
    assert_eq!(first(&cycle, A), "MissingFromCatalogAndBannedFromCatalog");
  }

  #[tokio::test]
  async fn a_banned_definition_something_refers_to_is_kept() {
    let cycle = cycle(ONE, &["catalog:", "16.0.0"], vec![ban(&["pnpmCatalog"]), catalog_group()]).await;
    assert_eq!(first(&cycle, DEFINITION), "IsBannedCatalogDefinitionInUse");
    assert_eq!(first(&cycle, A), "IsCatalog");
    assert_eq!(first(&cycle, "react in /dependencies of b"), "NotUsingCatalog");
  }

  #[tokio::test]
  async fn a_banned_definition_in_use_is_kept_in_a_highest_semver_group() {
    let cycle = cycle(ONE, &["catalog:", "16.0.0"], vec![ban(&["pnpmCatalog"])]).await;
    assert_eq!(first(&cycle, DEFINITION), "IsBannedCatalogDefinitionInUse");
    assert_eq!(first(&cycle, "react in /dependencies of b"), "DiffersToCatalog");
  }

  #[tokio::test]
  async fn a_definition_whose_users_fix_takes_away_is_removed() {
    let everywhere = json!({"dependencies": ["react"], "isBanned": true});
    let banned = cycle(ONE, &["catalog:"], vec![everywhere, catalog_group()]).await;
    assert_eq!(first(&banned, DEFINITION), "IsBanned");

    let pin = json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "pinVersion": "16.0.0"});
    let pinned = cycle(ONE, &["catalog:"], vec![ban(&["pnpmCatalog"]), pin]).await;
    assert_eq!(first(&pinned, DEFINITION), "IsBanned");
    assert_eq!(first(&pinned, A), "DiffersToPin");
  }

  #[tokio::test]
  async fn a_banned_definition_does_not_make_the_catalog_unknown() {
    let cycle = cycle(TWO, &["18.2.0"], vec![ban(&["pnpmCatalog:legacy"]), catalog_group()]).await;
    assert_eq!(first(&cycle, LEGACY), "IsBanned");
    assert_eq!(first(&cycle, A), "NotUsingCatalog");
  }

  #[tokio::test]
  async fn a_catalog_a_ban_empties_is_not_counted() {
    let two = "catalogs:\n  legacy:\n    vue: 3.0.0\n  modern:\n    qux: 1.0.0\n";
    let vue = json!({"dependencies": ["vue"], "dependencyTypes": ["pnpmCatalog:legacy"], "isBanned": true});
    let cycle = cycle(two, &["18.2.0"], vec![vue, catalog_group()]).await;
    assert_eq!(first(&cycle, A), "MissingFromCatalog");
  }

  /// Severity says what `fix` writes, never which state an instance has.
  #[tokio::test]
  async fn severity_does_not_change_what_a_banned_definition_means() {
    let mut warned = ban(&["pnpmCatalog"]);
    warned["severity"] = json!({"IsBanned": "warn"});
    let cycle = cycle(ONE, &["17.0.0"], vec![warned, catalog_group()]).await;
    assert_eq!(first(&cycle, DEFINITION), "IsBanned");
    assert_eq!(first(&cycle, A), "MissingFromCatalogAndBannedFromCatalog");
  }
}
