use {
  crate::{
    catalog_name::CatalogName,
    instance::{FixableInstance::*, InstanceState, SuspectInstance::*, UnfixableInstance::*, ValidInstance::*},
    specifier::Specifier,
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
  std::rc::Rc,
};

mod definition_and_consumer {
  use super::*;

  #[tokio::test]
  async fn catalog_group_definition_valid() {
    // pnpm catalog has react. Sibling uses `catalog:`. Both claimed by the
    // user-defined `policy: "catalog"` group. Def → `IsCatalogDefinition`,
    // sibling → `IsCatalog`.
    let yaml = "catalog:\n  react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
  async fn catalog_default_consumer_resolves_to_default_catalog_pnpm() {
    // An explicit `catalog:default` reference points at the unnamed default catalog.
    let yaml = "catalog:\n  react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:default"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        actual: "catalog:default",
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
  async fn catalog_default_consumer_with_only_named_catalogs_depends_on_missing_definition_pnpm() {
    // No default catalog exists, so `catalog:default` has nothing to resolve to.
    let yaml = "catalogs:\n  react18:\n    react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:default"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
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
        id: "react in /catalogs/react18 of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_aliased_dep_via_dependency_groups_uses_internal_name_lookup() {
    // dependency_groups aliases the catalog def + its consumer to the same
    // alias label. CatalogGroup looks up `dep.internal_name` in `catalog_defs_by_name`
    // — not `descriptor.name` — so the def lookup matches even though both
    // instances now carry the alias label as their internal_name.
    let yaml = "catalog:\n  react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "^18.0.0"},
      })])
      .with_config(json!({
        "dependencyGroups": [{
          "aliasName": "react-alias",
          "dependencies": ["react"],
        }],
        "versionGroups": [{
          "label": "enforce catalog",
          "dependencies": ["react-alias"],
          "policy": "catalog",
        }],
      }))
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react-alias",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react-alias",
        id: "react in /catalog of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_is_catalog_via_bun_in_user_policy_catalog_group() {
    // Bun catalog def + `catalog:` consumer, both claimed by user `policy:"catalog"`.
    // Mirrors `catalog_group_definition_valid` under PM=Bun. The existing
    // `bun_catalog_definition_with_consumer_valid_via_catalogdefs` flows through
    // CatalogDefs/PreferredSemver, NOT the user-policy CatalogGroup — this test
    // exercises the Bun branch 1 + branch 3 path inside CatalogGroup itself.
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
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of bun-root",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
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
    ]);
  }
}

mod refuse_to_catalog_local {
  use super::*;

  #[tokio::test]
  async fn catalog_group_refuse_to_catalog_local() {
    // Local instance is the package's own /version property. Catalogs cannot
    // contain local-package references, so a CatalogGroup that claims the local
    // → Suspect::RefuseToCatalogLocal. Mirrors RefuseToBanLocal / RefuseToPinLocal.
    // The /dependencies/package-a consumer in package-b also lands in CatalogGroup
    // (matches dep filter): catalog_defs for package-a empty + 1 catalog (lodash)
    // → MissingFromCatalog{default, "1.0.0"}.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let winning = Specifier::new("1.0.0");
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "1.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["package-a"],
        "policy": "catalog",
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
        state: InstanceState::suspect(RefuseToCatalogLocal),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_refuse_to_catalog_local_bun() {
    // Local instance under PM=Bun. Mirror of `catalog_group_refuse_to_catalog_local`.
    let winning = Specifier::new("1.0.0");
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalog": {"lodash": "^4.0.0"}
      }))
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "1.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["package-a"],
        "policy": "catalog",
      }))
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
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of bun-root",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(RefuseToCatalogLocal),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod missing_catalog_definition_reference {
  use super::*;

  #[tokio::test]
  async fn catalog_group_depends_on_missing_catalog_definition_no_catalog_named() {
    // Consumer uses `catalog:foo` but no catalog named `foo` exists →
    // Suspect::DependsOnMissingCatalogDefinition.
    let yaml = "catalog:\n  react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:foo"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:foo",
        expected: Some("catalog:foo"),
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
  async fn catalog_group_depends_on_missing_catalog_definition_dep_not_in_catalog() {
    // Default catalog exists but does NOT define `react`. Consumer uses bare
    // `catalog:` (= default) → Suspect::DependsOnMissingCatalogDefinition.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_depends_on_missing_catalog_definition_dep_in_other_catalog() {
    // Consumer uses `catalog:foo`, catalog `foo` exists but does NOT define
    // `react`; `react` lives in catalog `bar` instead → still
    // DependsOnMissingCatalogDefinition (the consumer points at the wrong place).
    let yaml = "catalogs:\n  foo:\n    lodash: ^4.0.0\n  bar:\n    react: ^18.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:foo"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:foo",
        expected: Some("catalog:foo"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalogs/foo of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalogs/bar of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_depends_on_missing_catalog_definition_bun() {
    // Bun + consumer points at `catalog:foo`, no such catalog → DependsOnMissingCatalogDefinition.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalog": {"react": "^18.0.0"}
      }))
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:foo"}
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of bun-root",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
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
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:foo",
        expected: Some("catalog:foo"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod not_using_catalog {
  use super::*;

  #[tokio::test]
  async fn catalog_group_not_using_catalog_fixable() {
    // pnpm default catalog has react: ^18.0.0. Sibling has react: ^18.0.0
    // (real specifier, not `catalog:`). CatalogGroup → sibling is
    // `Fixable::NotUsingCatalog(Default)`.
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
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
  async fn catalog_group_named_not_using_catalog_fixable() {
    // pnpm named catalog `react18` has react: ^18.0.0. Sibling has
    // ^18.0.0 (real specifier). CatalogGroup → `NotUsingCatalog("react18")`.
    let yaml = "catalogs:\n  react18:\n    react: ^18.0.0\n";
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Named("react18".to_string()))),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:react18"),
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
  async fn catalog_group_two_catalogs_dep_in_exactly_one_fixable() {
    // 2+ catalogs project-wide, dep `react` defined in exactly one (`react17`)
    // → branch 4 fires via `catalog_defs.len() == 1` → NotUsingCatalog("react17").
    // Without this test the multi-catalog/single-def Fixable path is structurally
    // untested even though the same code line serves the 1-catalog case.
    let yaml = "catalogs:\n  react17:\n    react: ^17.0.0\n  legacy:\n    underscore: ^1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "^17.0.0"},
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Named("react17".to_string()))),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:react17"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalogs/react17 of pnpm-workspace.yaml",
        actual: "^17.0.0",
        expected: Some("^17.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "underscore",
        id: "underscore in /catalogs/legacy of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_not_using_catalog_bun_fixable() {
    // Bun + 1 catalog (default) containing react + consumer using real specifier
    // → NotUsingCatalog(Default). Mirror of `catalog_group_not_using_catalog_fixable`.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalog": {"react": "^18.0.0"}
      }))
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "^18.0.0"}
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of bun-root",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod missing_from_catalog {
  use super::*;

  #[tokio::test]
  async fn catalog_group_missing_single_catalog_fixable() {
    // 1 catalog (default) exists but does NOT define `react`. A consumer with
    // a real specifier in the CatalogGroup → MissingFromCatalog(Default) with
    // the consumer's specifier as `winning_specifier`.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let winning = Specifier::new("^18.0.0");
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
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_zero_catalogs_pnpm() {
    // No catalogs configured, PM=pnpm → MissingFromCatalog(Default).
    let winning = Specifier::new("^18.0.0");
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
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_catalog_instance_does_not_block_missing_definition_zero_catalogs_pnpm() {
    // The dependency is in no catalog, one instance already says `catalog:`.
    // It is left out of the choice of version to add, so the others are
    // fixable with the highest of their own specifiers.
    let winning = Specifier::new("^1.2.0");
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-c",
        id: "pkg-c in /version of pkg-c",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^1.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-c",
        actual: "^1.2.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_named_catalog_instance_does_not_block_missing_definition() {
    // `utils` exists without the dependency and one instance already says
    // `catalog:utils`. The others are fixable into that catalog.
    let yaml = "catalogs:\n  utils:\n    lodash: ^4.0.0\n";
    let winning = Specifier::new("^1.2.0");
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:utils"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^1.0.0"}}),
        json!({"name": "pkg-c", "version": "0.0.0", "dependencies": {"react": "^1.2.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
      .run()
      .await;

    let utils = || CatalogName::Named("utils".to_string());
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-c",
        id: "pkg-c in /version of pkg-c",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(DependsOnMissingCatalogDefinition),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:utils",
        expected: Some("catalog:utils"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: utils(),
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^1.0.0",
        expected: Some("catalog:utils"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: utils(),
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-c",
        actual: "^1.2.0",
        expected: Some("catalog:utils"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalogs/utils of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_zero_catalogs_bun() {
    // No catalogs configured, PM=bun, root package.json exists → MissingFromCatalog(Default).
    let winning = Specifier::new("^18.0.0");
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "version": "1.0.0"}))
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
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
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
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_bun_without_root_package_json_cannot_infer_catalog_file() {
    // There is no root package.json to write the catalog to.
    let ctx = TestBuilder::new()
      .with_bun_package_manager()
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
        state: InstanceState::unfixable(CannotInferCatalogFile),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_specifier_all_semver_highest_wins() {
    // 1 catalog exists but no `react` def. Multiple semver consumers → fixable
    // with highest specifier as `winning_specifier`.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let winning = Specifier::new("^18.0.0");
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_specifier_all_identical_non_semver_fixable() {
    // 1 catalog exists but no `react` def. Multiple consumers all using the
    // same byte-identical non-semver specifier → fixable; that specifier is
    // the winning one.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let url = "git+https://github.com/facebook/react.git#abc";
    let winning = Specifier::new(url);
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": url}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": url}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_specifier_conflict_mixed() {
    // 1 catalog exists but no `react` def. Two consumers: one semver, one
    // non-semver (git URL) → unfixable (cannot pick a winner).
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git",
        expected: Some("git+https://github.com/facebook/react.git"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_missing_specifier_conflict_all_non_semver_different() {
    // 1 catalog exists but no `react` def. Two consumers, both non-semver but
    // different (two distinct git URLs) → unfixable.
    let yaml = "catalog:\n  lodash: ^4.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git#a"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git#b"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "git+https://github.com/facebook/react.git#a",
        expected: Some("git+https://github.com/facebook/react.git#a"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git#b",
        expected: Some("git+https://github.com/facebook/react.git#b"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_pnpm_all_semver_highest_wins_fixable() {
    // 0 catalogs project-wide + PM=pnpm + multi semver consumers → highest wins.
    let winning = Specifier::new("^18.0.0");
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_pnpm_all_identical_non_semver_fixable() {
    // 0 catalogs + PM=pnpm + multi consumers all using byte-identical non-semver
    // url → that url wins.
    let url = "git+https://github.com/facebook/react.git#abc";
    let winning = Specifier::new(url);
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": url}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": url}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_pnpm_conflict_mixed() {
    // 0 catalogs + PM=pnpm + mixed semver / non-semver → unfixable.
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git",
        expected: Some("git+https://github.com/facebook/react.git"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_bun_all_semver_highest_wins_fixable() {
    // 0 catalogs + PM=bun + multi semver → highest wins.
    let winning = Specifier::new("^18.0.0");
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "version": "1.0.0"}))
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_bun_all_identical_non_semver_fixable() {
    // 0 catalogs + PM=bun + multi consumers all using byte-identical non-semver
    // url → that url wins.
    let url = "git+https://github.com/facebook/react.git#abc";
    let winning = Specifier::new(url);
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "version": "1.0.0"}))
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": url}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": url}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git#abc",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_bun_conflict_mixed() {
    // 0 catalogs + PM=bun + mixed → unfixable.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({"name": "bun-root", "version": "1.0.0"}))
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git",
        expected: Some("git+https://github.com/facebook/react.git"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_named_catalog_missing_specifier_all_semver_highest_wins_fixable() {
    // 1 named catalog (`react18`) exists, dep `react` absent. Multi-consumer
    // all-semver → MissingFromCatalog{"react18", highest}, expected = catalog:react18.
    // Verifies catalog_name carry-through (every existing dep-absent merge test
    // hard-coded the default catalog).
    let yaml = "catalogs:\n  react18:\n    lodash: ^4.0.0\n";
    let winning = Specifier::new("^18.0.0");
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Named("react18".to_string()),
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:react18"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Named("react18".to_string()),
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:react18"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalogs/react18 of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_named_catalog_missing_specifier_conflict() {
    // 1 named catalog (`react18`) exists, dep `react` absent. Multi-consumer
    // conflict → MissingFromCatalogAndNonSemverMismatch("react18").
    let yaml = "catalogs:\n  react18:\n    lodash: ^4.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "git+https://github.com/facebook/react.git"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Named("react18".to_string()))),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(CatalogName::Named("react18".to_string()))),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "git+https://github.com/facebook/react.git",
        expected: Some("git+https://github.com/facebook/react.git"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalogs/react18 of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod ambiguous_catalog {
  use super::*;

  #[tokio::test]
  async fn the_highest_catalog_version_is_expected_of_an_instance_which_must_choose_a_catalog() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: 18.2.0\ncatalogs:\n  next:\n    react: 18.3.0\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "18.4.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    let package = ctx
      .instances
      .iter()
      .find(|instance| instance.id == "react in /dependencies of pkg-a")
      .unwrap();
    assert_eq!(package.state.borrow().get_name(), "NotUsingCatalogAndCatalogUnknown");
    let expected = package.expected_specifier.borrow().as_ref().map(|s| s.get_raw().to_string());
    assert_eq!(expected.as_deref(), Some("18.3.0"));
  }

  #[tokio::test]
  async fn catalog_group_dep_not_in_any_of_multiple_catalogs() {
    // 2+ catalogs exist, dep `react` defined in 0 of them → cannot infer which
    // catalog the user intended → Unfixable::NotUsingCatalogAndCatalogUnknown.
    let yaml = "catalog:\n  lodash: ^4.0.0\ncatalogs:\n  legacy:\n    underscore: ^1.0.0\n";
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
        state: InstanceState::unfixable(NotUsingCatalogAndCatalogUnknown),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "lodash",
        id: "lodash in /catalog of pnpm-workspace.yaml",
        actual: "^4.0.0",
        expected: Some("^4.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "underscore",
        id: "underscore in /catalogs/legacy of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_dep_in_multiple_catalogs() {
    // 2+ catalogs exist, dep `react` defined in 2+ of them → ambiguous which
    // catalog to point the consumer at → Unfixable::NotUsingCatalogAndCatalogUnknown.
    let yaml = "catalogs:\n  react17:\n    react: ^17.0.0\n  react18:\n    react: ^18.0.0\n";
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
        state: InstanceState::unfixable(NotUsingCatalogAndCatalogUnknown),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalogs/react17 of pnpm-workspace.yaml",
        actual: "^17.0.0",
        expected: Some("^17.0.0"),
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
  async fn catalog_group_dep_in_multiple_catalogs_bun() {
    // Bun + 2 named catalogs both defining react → NotUsingCatalogAndCatalogUnknown.
    // Mirror of `catalog_group_dep_in_multiple_catalogs`.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalogs": {
          "react17": {"react": "^17.0.0"},
          "react18": {"react": "^18.0.0"}
        }
      }))
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "^18.0.0"}
      })])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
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
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalogs/react17 of bun-root",
        actual: "^17.0.0",
        expected: Some("^17.0.0"),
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
        state: InstanceState::unfixable(NotUsingCatalogAndCatalogUnknown),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod cannot_infer_catalog_file {
  use super::*;

  #[tokio::test]
  async fn catalog_group_zero_catalogs_npm() {
    // 0 catalogs configured + PM=npm → Syncpack cannot pick which catalog file
    // to create on fix → Unfixable::CannotInferCatalogFile.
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
        state: InstanceState::unfixable(CannotInferCatalogFile),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_yarn() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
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
        state: InstanceState::unfixable(CannotInferCatalogFile),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_group_zero_catalogs_unknown_pm() {
    let ctx = TestBuilder::new()
      .with_unknown_package_manager()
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
        state: InstanceState::unfixable(CannotInferCatalogFile),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// Catalog permits `NotUsingCatalog`, `MissingFromCatalog`.
mod severity {
  use {super::*, crate::instance::Severity};

  /// Scenario: pnpm yaml has catalog react ^18.0.0; pkg-a uses `^18.0.0`
  /// (real specifier, not `catalog:`) → `NotUsingCatalog(Default)` Fixable.
  /// severity downgrades to `Warn`.
  #[tokio::test]
  async fn not_using_catalog_warn() {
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
        "severity": {"NotUsingCatalog": "warn"}
      }))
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// `severity: { NotUsingCatalog: "error" }` → `Error`.
  #[tokio::test]
  async fn not_using_catalog_error() {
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
        "severity": {"NotUsingCatalog": "error"}
      }))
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Error),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// Scenario: zero catalogs configured, PM=pnpm; pkg-a uses real specifier
  /// → MissingFromCatalog{default, ^18.0.0}. severity downgrades to `Warn`.
  #[tokio::test]
  async fn missing_from_catalog_warn() {
    let winning = Specifier::new("^18.0.0");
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
        "severity": {"MissingFromCatalog": "warn"}
      }))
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { MissingFromCatalog: "error" }` → `Error`.
  #[tokio::test]
  async fn missing_from_catalog_error() {
    let winning = Specifier::new("^18.0.0");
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
        "severity": {"MissingFromCatalog": "error"}
      }))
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(MissingFromCatalog {
          catalog_name: CatalogName::Default,
          winning_specifier: Rc::clone(&winning),
        }),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Catalog permits `NotUsingCatalog` and `MissingFromCatalog`. `DiffersToPin`
  /// is a Pinned-only key → `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let yaml = "catalog:\n  react: ^18.0.0\n";
    let _ctx = TestBuilder::new()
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
        "severity": {"DiffersToPin": "warn"}
      }))
      .run()
      .await;
  }
}

/// Yarn reads catalogs from `<root>/.yarnrc.yml`: `catalog:` is the top-level
/// `catalog` mapping and `catalog:<x>` is `catalogs.<x>`, `default` included.
mod yarn {
  use super::*;

  fn catalog_group() -> serde_json::Value {
    json!({"label": "enforce catalog", "dependencies": ["react", "lodash", "@scope/pkg"], "policy": "catalog"})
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

  fn instance(state: InstanceState, name: &'static str, id: &'static str, actual: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: name,
      id,
      actual,
      expected: Some(actual),
      overridden: None,
      severity: None,
    }
  }

  async fn run_yarn(yarnrc: &str, consumers: Vec<serde_json::Value>) -> crate::context::Context {
    TestBuilder::new()
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", yarnrc)
      .with_packages(consumers)
      .with_version_group(catalog_group())
      .run()
      .await
  }

  fn consumer(name: &str, dep: &str, specifier: &str) -> serde_json::Value {
    json!({"name": name, "version": "0.0.0", "dependencies": {dep: specifier}})
  }

  #[tokio::test]
  async fn default_and_named_catalogs_are_read_from_yarnrc() {
    let yarnrc = "catalog:\n  react: ^18.3.1\ncatalogs:\n  react17:\n    react: ^17.0.2\n";
    let ctx = run_yarn(
      yarnrc,
      vec![
        consumer("pkg-a", "react", "catalog:"),
        consumer("pkg-b", "react", "catalog:react17"),
      ],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:",
      ),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-b",
        "catalog:react17",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of .yarnrc.yml",
        "^18.3.1",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalogs/react17 of .yarnrc.yml",
        "^17.0.2",
      ),
    ]);
  }

  #[tokio::test]
  async fn scoped_package_in_catalog_resolves() {
    let ctx = run_yarn(
      "catalog:\n  '@scope/pkg': ^1.0.0\n",
      vec![consumer("pkg-a", "@scope/pkg", "catalog:")],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      instance(
        InstanceState::valid(IsCatalog),
        "@scope/pkg",
        "@scope/pkg in /dependencies of pkg-a",
        "catalog:",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "@scope/pkg",
        "@scope/pkg in /catalog of .yarnrc.yml",
        "^1.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn catalog_default_does_not_resolve_to_the_top_level_catalog() {
    let ctx = run_yarn("catalog:\n  react: ^18.3.1\n", vec![consumer("pkg-a", "react", "catalog:default")]).await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      instance(
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:default",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of .yarnrc.yml",
        "^18.3.1",
      ),
    ]);
  }

  #[tokio::test]
  async fn catalog_default_resolves_to_the_catalogs_default_entry() {
    let yarnrc = "catalog:\n  react: ^18.3.1\ncatalogs:\n  default:\n    react: ^17.0.2\n";
    let ctx = run_yarn(
      yarnrc,
      vec![
        consumer("pkg-a", "react", "catalog:default"),
        consumer("pkg-b", "react", "catalog:"),
      ],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:default",
      ),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-b",
        "catalog:",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of .yarnrc.yml",
        "^18.3.1",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalogs/default of .yarnrc.yml",
        "^17.0.2",
      ),
    ]);
  }

  #[tokio::test]
  async fn catalog_default_resolves_to_the_default_catalog_under_pnpm() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^18.3.1\n")
      .with_packages(vec![consumer("pkg-a", "react", "catalog:default")])
      .with_version_group(catalog_group())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      ExpectedInstance {
        expected: Some("catalog:"),
        ..instance(
          InstanceState::valid(IsCatalog),
          "react",
          "react in /dependencies of pkg-a",
          "catalog:default",
        )
      },
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of pnpm-workspace.yaml",
        "^18.3.1",
      ),
    ]);
  }

  #[tokio::test]
  async fn unquoted_numeric_values_are_read_as_their_text() {
    let yarnrc = "catalog:\n  react: 18\n  lodash: 1.10\n";
    let ctx = run_yarn(
      yarnrc,
      vec![consumer("pkg-a", "react", "catalog:"), consumer("pkg-b", "lodash", "1.10")],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:",
      ),
      ExpectedInstance {
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "lodash",
        id: "lodash in /dependencies of pkg-b",
        actual: "1.10",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of .yarnrc.yml",
        "18",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "lodash",
        "lodash in /catalog of .yarnrc.yml",
        "1.10",
      ),
    ]);
  }

  #[tokio::test]
  async fn yarnrc_with_a_byte_order_mark_is_read() {
    let ctx = run_yarn("\u{feff}catalog:\n  react: ^18.3.1\n", vec![consumer("pkg-a", "react", "catalog:")]).await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      instance(
        InstanceState::valid(IsCatalog),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:",
      ),
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "react in /catalog of .yarnrc.yml",
        "^18.3.1",
      ),
    ]);
  }

  #[tokio::test]
  async fn yarnrc_is_ignored_when_the_package_manager_is_not_yarn() {
    for builder in [
      TestBuilder::new().with_pnpm_package_manager(),
      TestBuilder::new().with_npm_package_manager(),
    ] {
      let ctx = builder
        .with_text_file(".yarnrc.yml", "catalog:\n  react: ^18.3.1\n")
        .with_packages(vec![consumer("pkg-a", "react", "catalog:")])
        .with_version_group(catalog_group())
        .run()
        .await;
      assert!(
        !ctx.instances.iter().any(|instance| instance.id.contains(".yarnrc.yml")),
        "a .yarnrc.yml must only be read under Yarn"
      );
    }
  }

  #[tokio::test]
  async fn yarnrc_without_catalogs_behaves_as_no_yarnrc() {
    let ctx = run_yarn("nodeLinker: node-modules\n", vec![consumer("pkg-a", "react", "catalog:")]).await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      instance(
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:",
      ),
    ]);
  }

  #[tokio::test]
  async fn yarn_without_yarnrc_behaves_as_before() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(vec![consumer("pkg-a", "react", "catalog:")])
      .with_version_group(catalog_group())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      instance(
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "react",
        "react in /dependencies of pkg-a",
        "catalog:",
      ),
    ]);
  }

  fn react_consumers() -> Vec<serde_json::Value> {
    vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "^17.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^18.0.0"}}),
    ]
  }

  fn react_consumers_in(
    state_a: InstanceState,
    expected_a: &'static str,
    state_b: InstanceState,
    expected_b: &'static str,
  ) -> Vec<ExpectedInstance> {
    vec![
      local("pkg-a"),
      local("pkg-b"),
      ExpectedInstance {
        state: state_a,
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some(expected_a),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: state_b,
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some(expected_b),
        overridden: None,
        severity: None,
      },
    ]
  }

  fn missing(catalog_name: CatalogName) -> InstanceState {
    InstanceState::fixable(MissingFromCatalog {
      catalog_name,
      winning_specifier: Specifier::new("^18.0.0"),
    })
  }

  fn root_local() -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "root",
      id: "root in /version of root",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }
  }

  async fn run_react(package_manager_field: Option<&str>, yarnrc: Option<&str>) -> crate::context::Context {
    let mut builder = TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(react_consumers())
      .with_version_group(catalog_group());
    if let Some(field) = package_manager_field {
      builder = builder.with_package_manager_field(field);
    }
    if let Some(yarnrc) = yarnrc {
      builder = builder.with_text_file(".yarnrc.yml", yarnrc);
    }
    builder.run().await
  }

  #[tokio::test]
  async fn a_default_catalog_can_be_created_when_the_package_manager_is_yarn_4_10_or_later() {
    for field in ["yarn@4.10.0", "yarn@4.10.0+sha512.0123abcd", "yarn@5.0.0"] {
      for yarnrc in [
        None,
        Some("nodeLinker: node-modules\n"),
        Some("nodeLinker: node-modules\ncatalog:\n"),
        Some("nodeLinker: node-modules\ncatalog: ~\n"),
      ] {
        let ctx = run_react(Some(field), yarnrc).await;
        let mut expected = vec![root_local()];
        expected.extend(react_consumers_in(
          missing(CatalogName::Default),
          "catalog:",
          missing(CatalogName::Default),
          "catalog:",
        ));
        expect(&ctx).to_have_instances(expected);
      }
    }
  }

  #[tokio::test]
  async fn a_default_catalog_can_be_created_when_the_yarnrc_has_a_catalog_key_and_no_package_manager_field() {
    for yarnrc in ["catalog: {}\n", "catalogs: {}\n", "catalog:\n", "catalog: ~\n"] {
      let ctx = run_react(None, Some(yarnrc)).await;
      expect(&ctx).to_have_instances(react_consumers_in(
        missing(CatalogName::Default),
        "catalog:",
        missing(CatalogName::Default),
        "catalog:",
      ));
    }
  }

  #[tokio::test]
  async fn no_default_catalog_can_be_created_when_yarn_is_older_than_4_10_or_cannot_be_told() {
    let unsupported = [
      Some("yarn@4.10.0-rc.1"),
      Some("yarn@4.11.0-rc.1"),
      Some("yarn@4.10.1-git.20240101.hash-abc"),
      Some("yarn@4.9.4"),
      Some("yarn@1.22.22"),
      Some("yarn@5"),
      Some("yarn@4.10"),
      Some("yarn@not-a-version"),
      Some("junk"),
      Some(""),
      None,
    ];
    for field in unsupported {
      for yarnrc in [None, Some("nodeLinker: node-modules\n")] {
        let ctx = run_react(field, yarnrc).await;
        let mut expected = if field.is_some() { vec![root_local()] } else { vec![] };
        expected.extend(react_consumers_in(
          InstanceState::unfixable(CannotInferCatalogFile),
          "^17.0.0",
          InstanceState::unfixable(CannotInferCatalogFile),
          "^18.0.0",
        ));
        expect(&ctx).to_have_instances(expected);
      }
    }
  }

  #[tokio::test]
  async fn an_existing_catalog_proves_support_without_a_package_manager_field() {
    let ctx = run_react(None, Some("catalog:\n  lodash: ^4.0.0\n")).await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      ExpectedInstance {
        state: missing(CatalogName::Default),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: missing(CatalogName::Default),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "lodash",
        "lodash in /catalog of .yarnrc.yml",
        "^4.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_dependency_missing_from_the_only_named_catalog_is_missing_from_that_catalog() {
    let ctx = run_react(None, Some("catalogs:\n  react17:\n    lodash: ^4.0.0\n")).await;
    let named = || missing(CatalogName::Named("react17".to_string()));
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      ExpectedInstance {
        state: named(),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "^17.0.0",
        expected: Some("catalog:react17"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: named(),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^18.0.0",
        expected: Some("catalog:react17"),
        overridden: None,
        severity: None,
      },
      instance(
        InstanceState::valid(IsCatalogDefinition),
        "lodash",
        "lodash in /catalogs/react17 of .yarnrc.yml",
        "^4.0.0",
      ),
    ]);
  }
}

/// pnpm reads `catalogs.default` as the default catalog, the same one
/// `catalog:` and `catalog:default` point at.
mod pnpm_catalogs_default {
  use super::*;

  const DEFINITION_ID: &str = "react in /catalogs/default of pnpm-workspace.yaml";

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

  fn definition() -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: DEFINITION_ID,
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    }
  }

  async fn run(yaml: &str, consumers: Vec<serde_json::Value>) -> crate::context::Context {
    TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(consumers)
      .with_version_group(json!({"label": "enforce catalog", "dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await
  }

  fn consumer(name: &str, specifier: &str) -> serde_json::Value {
    json!({"name": name, "version": "0.0.0", "dependencies": {"react": specifier}})
  }

  #[tokio::test]
  async fn entries_are_definitions_of_the_default_catalog_for_both_consumer_forms() {
    let ctx = run(
      "catalogs:\n  default:\n    react: ^18.0.0\n",
      vec![consumer("pkg-a", "catalog:"), consumer("pkg-b", "catalog:default")],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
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
        state: InstanceState::valid(IsCatalog),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "catalog:default",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      definition(),
    ]);
  }

  #[tokio::test]
  async fn real_specifier_consumer_is_not_using_the_default_catalog() {
    let ctx = run("catalogs:\n  default:\n    react: ^18.0.0\n", vec![consumer("pkg-a", "^18.0.0")]).await;
    expect(&ctx).to_have_instances(vec![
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
      definition(),
    ]);
  }

  #[tokio::test]
  async fn empty_catalog_does_not_hide_catalogs_default() {
    let ctx = run(
      "catalog: {}\ncatalogs:\n  default:\n    react: ^18.0.0\n",
      vec![consumer("pkg-a", "catalog:")],
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      definition(),
    ]);
  }
}

mod filtered_runs {
  use super::*;

  /// The catalog definitions are filtered out by `--dependency-types prod`
  /// but still decide whether the catalog defines the dependency.
  #[tokio::test]
  async fn filtered_out_definitions_still_count_as_defined() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"react": "^16.0.0"}}),
      ])
      .with_version_group(json!({
        "label": "enforce catalog",
        "dependencies": ["react"],
        "policy": "catalog",
      }))
      .with_flag("--dependency-types")
      .with_flag("prod")
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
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
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "^16.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }
  /// The distinct catalogs are counted from every definition, so two
  /// catalogs stay ambiguous when the filters leave neither definition.
  #[tokio::test]
  async fn filtered_out_definitions_still_count_towards_ambiguity() {
    for filter in [["--dependencies", "zod"], ["--dependency-types", "prod"]] {
      let ctx = TestBuilder::new()
        .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\ncatalogs:\n  utils:\n    lodash: ^4.0.0\n")
        .with_packages(vec![
          json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zod": "^3.0.0"}}),
          json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"zod": "^3.1.0"}}),
        ])
        .with_version_group(json!({
          "label": "enforce catalog",
          "dependencies": ["zod"],
          "policy": "catalog",
        }))
        .with_flag(filter[0])
        .with_flag(filter[1])
        .run()
        .await;

      let zod = |package: &str, actual: &'static str| ExpectedInstance {
        state: InstanceState::unfixable(NotUsingCatalogAndCatalogUnknown),
        dependency_name: "zod",
        id: Box::leak(format!("zod in /dependencies of {package}").into_boxed_str()),
        actual,
        expected: Some(actual),
        overridden: None,
        severity: None,
      };
      let expected = vec![zod("pkg-a", "^3.0.0"), zod("pkg-b", "^3.1.0")];
      expect(&ctx).to_have_instances(expected);
    }
  }
}

/// A dependency group's alias replaces the name on both the catalog
/// definition and its consumers only when they share the group. The catalog
/// still defines the dependency when the definition falls outside the group.
mod aliased_dependencies {
  use super::*;

  #[tokio::test]
  async fn definition_outside_the_group_still_counts_as_defined() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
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
        "versionGroups": [{
          "label": "enforce catalog",
          "dependencies": ["react-stack"],
          "policy": "catalog",
        }],
      }))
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
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "react-stack",
        id: "react in /dependencies of pkg-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(NotUsingCatalog(CatalogName::Default)),
        dependency_name: "react-stack",
        id: "react in /dependencies of pkg-b",
        actual: "^17.0.0",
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
}

/// An alias over several real packages decides the catalog, but each real
/// package gets its own winning specifier.
mod alias_over_several_packages {
  use super::*;

  const YAML: &str = "catalogs:\n  other:\n    lodash: ^4.0.0\n";

  fn other() -> CatalogName {
    CatalogName::Named("other".to_string())
  }

  fn missing(winning: &str) -> InstanceState {
    InstanceState::fixable(MissingFromCatalog {
      catalog_name: other(),
      winning_specifier: Specifier::new(winning),
    })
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

  fn lodash_definition() -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "lodash",
      id: "lodash in /catalogs/other of pnpm-workspace.yaml",
      actual: "^4.0.0",
      expected: Some("^4.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn alias_instance(
    state: InstanceState,
    package: &'static str,
    real_name: &'static str,
    actual: &'static str,
    expected: &'static str,
  ) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: "r",
      id: Box::leak(format!("{real_name} in /dependencies of {package}").into_boxed_str()),
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  fn config() -> serde_json::Value {
    json!({
      "dependencyGroups": [{"aliasName": "r", "dependencies": ["react", "react-dom"]}],
      "versionGroups": [{"label": "enforce catalog", "dependencies": ["r"], "policy": "catalog"}],
    })
  }

  fn packages(react_dom_a: &str, react_dom_b: &str) -> Vec<serde_json::Value> {
    vec![
      json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": react_dom_a}}),
      json!({"name": "b", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": react_dom_b}}),
    ]
  }

  #[tokio::test]
  async fn each_real_package_gets_its_own_winning_specifier() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages("18.2.0", "18.2.0"))
      .with_config(config())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("a"),
      local("b"),
      lodash_definition(),
      alias_instance(missing("18.0.0"), "a", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "a", "react-dom", "18.2.0", "catalog:other"),
      alias_instance(missing("18.0.0"), "b", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "b", "react-dom", "18.2.0", "catalog:other"),
    ]);
  }

  #[tokio::test]
  async fn only_the_package_whose_specifiers_cannot_be_merged_is_unfixable() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages("18.2.0", "github:facebook/react"))
      .with_config(config())
      .run()
      .await;
    let unfixable = InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(other()));
    expect(&ctx).to_have_instances(vec![
      local("a"),
      local("b"),
      lodash_definition(),
      alias_instance(missing("18.0.0"), "a", "react", "18.0.0", "catalog:other"),
      alias_instance(unfixable.clone(), "a", "react-dom", "18.2.0", "18.2.0"),
      alias_instance(missing("18.0.0"), "b", "react", "18.0.0", "catalog:other"),
      alias_instance(unfixable, "b", "react-dom", "github:facebook/react", "github:facebook/react"),
    ]);
  }
}

mod what_a_catalog_cannot_hold {
  use super::*;

  /// The state of `react` in `pkg-a`, missing from a catalog, in a project
  /// whose `packageManager` is `package_manager`.
  async fn missing(package_manager: Option<&str>, specifier: &str) -> String {
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  other: ^1.0.0\n")
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": specifier}}),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}));
    if let Some(field) = package_manager {
      builder = builder.with_package_manager_field(field);
    }
    let ctx = builder.run().await;
    let id = "react in /dependencies of pkg-a";
    ctx.instances.iter().find(|i| i.id == id).unwrap().state.borrow().get_name()
  }

  #[tokio::test]
  async fn each_protocol_is_written_from_the_pnpm_release_which_reads_it() {
    let (cannot, can) = ("CatalogCannotHoldSpecifier", "MissingFromCatalog");
    for (release, workspace, file_and_link) in [
      ("10.34.0", cannot, cannot),
      ("11.25.0", cannot, cannot),
      ("11.26.0+sha512.abc", can, cannot),
      ("11.29.1", can, cannot),
      ("12.1.0", cannot, cannot),
      ("12.2.0", can, cannot),
      ("12.5.1", can, cannot),
      ("12.6.0", can, can),
      ("13.0.0", can, can),
    ] {
      let pnpm = format!("pnpm@{release}");
      assert_eq!(missing(Some(&pnpm), "workspace:*").await, workspace, "{pnpm} workspace:");
      assert_eq!(missing(Some(&pnpm), "file:../x").await, file_and_link, "{pnpm} file:");
      assert_eq!(missing(Some(&pnpm), "link:../x").await, file_and_link, "{pnpm} link:");
    }
  }

  #[tokio::test]
  async fn no_protocol_is_written_when_no_pnpm_release_is_named() {
    for specifier in ["workspace:*", "file:../x", "link:../x"] {
      assert_eq!(missing(None, specifier).await, "CatalogCannotHoldSpecifier", "{specifier}");
    }
    for specifier in ["1.0.0", "npm:react@1.0.0", "github:a/react#v1.0.0"] {
      assert_eq!(missing(None, specifier).await, "MissingFromCatalog", "{specifier}");
    }
  }

  #[tokio::test]
  async fn a_pin_or_snap_target_is_not_written_over_a_definition_either() {
    for rule in [json!({"pinVersion": "workspace:*"}), json!({"pinVersion": "file:../x"})] {
      let new = || {
        let mut group = json!({"dependencies": ["react"]});
        group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
        TestBuilder::new()
          .with_pnpm_catalogs("catalog:\n  react: 1.0.0\n")
          .with_package_manager_field("pnpm@10.0.0")
          .with_packages(vec![
            json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "1.0.0"}}),
          ])
          .with_version_group(group)
      };
      let ctx = new().run().await;
      let id = "react in /catalog of pnpm-workspace.yaml";
      let definition = ctx.instances.iter().find(|i| i.id == id).unwrap();
      assert_eq!(definition.state.borrow().get_name(), "CatalogCannotHoldSpecifier", "{rule}");
    }
  }
}

/// What a custom type reads from a catalog is a definition, like any other.
mod custom_types_which_read_a_catalog {
  use super::*;
  use crate::test::after_fix::before_and_after_fix;

  fn members(builder: TestBuilder, custom_type: serde_json::Value) -> TestBuilder {
    builder
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "catalog:"}}),
        json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      ])
      .with_config(json!({"customTypes": {"mine": custom_type}}))
  }

  async fn leaves_the_catalog_alone(new: impl Fn() -> TestBuilder, holder: &str) {
    let [before, after] = before_and_after_fix(new).await;
    let definition = format!("{holder} 1.0.0 IsCatalogDefinition 1.0.0");
    assert_eq!(
      before,
      ["a catalog: IsCatalog catalog:", "b 1.0.0 DiffersToCatalog catalog:", &definition]
    );
    assert_eq!(
      after,
      ["a catalog: IsCatalog catalog:", "b catalog: IsCatalog catalog:", &definition]
    );
  }

  #[tokio::test]
  async fn in_the_pnpm_default_catalog() {
    let new = || {
      members(
        TestBuilder::new().with_pnpm_catalogs("catalog:\n  foo: 1.0.0\n"),
        json!({"strategy": "versionsByName", "path": "catalog", "source": "PnpmWorkspace"}),
      )
    };
    leaves_the_catalog_alone(new, "pnpm-workspace.yaml").await;
  }

  /// pnpm 12 also keeps a catalog's packages under `catalog.entries`.
  #[tokio::test]
  async fn in_the_nested_form_of_the_pnpm_default_catalog() {
    let new = || {
      members(
        TestBuilder::new().with_pnpm_catalogs("catalog:\n  entries:\n    foo: 1.0.0\n"),
        json!({"strategy": "versionsByName", "path": "catalog.entries", "source": "PnpmWorkspace"}),
      )
    };
    leaves_the_catalog_alone(new, "pnpm-workspace.yaml").await;
  }

  /// It is one catalog, however many types read it.
  #[tokio::test]
  async fn counts_once_among_the_catalogs_which_define_a_dependency() {
    let new = || {
      members(
        TestBuilder::new().with_pnpm_catalogs("catalog:\n  foo: 1.0.0\n"),
        json!({"strategy": "versionsByName", "path": "catalog", "source": "PnpmWorkspace"}),
      )
      .with_version_group(json!({"dependencies": ["foo"], "policy": "catalog"}))
    };
    let [before, after] = before_and_after_fix(new).await;
    assert!(before.contains(&"b 1.0.0 NotUsingCatalog catalog:".to_string()), "{before:?}");
    assert!(after.contains(&"b catalog: IsCatalog catalog:".to_string()), "{after:?}");
  }

  #[tokio::test]
  async fn in_a_bun_catalog() {
    let new = || {
      members(
        TestBuilder::new().with_bun_workspaces_catalogs(json!({"catalog": {"foo": "1.0.0"}})),
        json!({"strategy": "versionsByName", "path": "workspaces.catalog"}),
      )
    };
    leaves_the_catalog_alone(new, "bun-root").await;
  }
}

/// Catalogs are read from the file which owns them
mod catalogs_owned_by_included_files {
  use super::*;

  fn instance(
    state: InstanceState,
    dependency_name: &'static str,
    id: &'static str,
    actual: &'static str,
    expected: &'static str,
  ) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name,
      id,
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  fn local_package() -> ExpectedInstance {
    instance(
      InstanceState::valid(IsLocalAndValid),
      "pkg-a",
      "pkg-a in /version of pkg-a",
      "0.0.0",
      "0.0.0",
    )
  }

  fn definition(dependency_name: &'static str, id: &'static str, specifier: &'static str) -> ExpectedInstance {
    instance(InstanceState::valid(IsCatalogDefinition), dependency_name, id, specifier, specifier)
  }

  #[tokio::test]
  async fn a_catalog_with_an_empty_name_in_an_included_file_is_read_beside_the_others() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("include:\n  ./c.yaml: \"*\"\n")
      .with_text_file("c.yaml", "catalogs:\n  \"\":\n    react: ^18.0.0\n  ok:\n    react: ^17.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      local_package(),
      definition("react", "react in /catalogs/ of c.yaml", "^18.0.0"),
      definition("react", "react in /catalogs/ok of c.yaml", "^17.0.0"),
    ]);
  }

  #[tokio::test]
  async fn catalogs_split_across_files_are_each_read_from_their_own_file() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("include:\n  ./a.yaml: [catalog]\n  ./b.yaml: [catalogs.react18]\n")
      .with_text_file("a.yaml", "catalog:\n  react: ^19.0.0\n")
      .with_text_file("b.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      local_package(),
      definition("react", "react in /catalog of a.yaml", "^19.0.0"),
      definition("react", "react in /catalogs/react18 of b.yaml", "^18.0.0"),
    ]);
  }

  #[tokio::test]
  async fn the_nested_entries_form_in_an_included_file_is_read() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("include:\n  ./a.yaml: [catalog, catalogMode]\n")
      .with_text_file("a.yaml", "catalog:\n  entries:\n    react: ^19.0.0\n  mode: strict\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      local_package(),
      definition("react", "react in /catalog/entries of a.yaml", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_project_without_include_reads_its_root_catalogs_as_before() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^19.0.0\ncatalogs:\n  react18:\n    react: ^18.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      local_package(),
      definition("react", "react in /catalog of pnpm-workspace.yaml", "^19.0.0"),
      definition("react", "react in /catalogs/react18 of pnpm-workspace.yaml", "^18.0.0"),
    ]);
  }
}

/// A catalog a config dependency owns is read, and never written
mod catalogs_owned_by_config_dependencies {
  use super::*;

  const ALL_CATALOGS_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs]\n";
  const LOCAL_AND_DEFAULT_ROOT: &str =
    "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalog]\ncatalogs:\n  local:\n    lodash: ^4.0.0\n";
  const SHARED_CONFIG: &str = "catalogs:\n  shared:\n    react: ^19.0.0\n";

  fn package(name: &str, react: &str) -> serde_json::Value {
    json!({"name": name, "version": "0.0.0", "dependencies": {"react": react}})
  }

  fn status_of(ctx: &crate::context::Context, id: &str) -> (String, String) {
    let instance = ctx.instances.iter().find(|instance| instance.id == id).expect(id);
    let expected = instance.expected_specifier.borrow().as_ref().map(|s| s.get_raw().to_string());
    (instance.state.borrow().get_name(), expected.unwrap_or_default())
  }

  #[tokio::test]
  async fn a_user_and_its_definition_are_both_judged() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ALL_CATALOGS_ROOT)
      .with_config_dependency("@acme/policy", SHARED_CONFIG)
      .with_packages(vec![package("pkg-a", "catalog:shared")])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    assert_eq!(
      status_of(&ctx, "react in /dependencies of pkg-a"),
      ("IsCatalog".into(), "catalog:shared".into())
    );
    assert_eq!(
      status_of(&ctx, "react in /catalogs/shared of node_modules/.pnpm-config/@acme/policy"),
      ("IsCatalogDefinition".into(), "^19.0.0".into())
    );
  }

  #[tokio::test]
  async fn a_dependency_which_belongs_in_the_default_catalog_of_a_config_dependency_cannot_be_added() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ALL_CATALOGS_ROOT)
      .with_config_dependency("@acme/policy", "catalog:\n  lodash: ^4.0.0\n")
      .with_packages(vec![package("pkg-a", "^19.0.0")])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    let instance = ctx.instances.iter().find(|i| i.id == "react in /dependencies of pkg-a").unwrap();
    assert_eq!(
      *instance.state.borrow(),
      InstanceState::unfixable(MissingFromConfigDependencyCatalog {
        owner: "@acme/policy".to_string(),
        needs: Specifier::new("^19.0.0"),
      })
    );
    assert_eq!(
      status_of(&ctx, "react in /dependencies of pkg-a"),
      ("MissingFromConfigDependencyCatalog".into(), "catalog:".into())
    );
  }

  /// An override cannot be written to use the catalog, and no one else would
  /// put the dependency there
  #[tokio::test]
  async fn an_override_alone_has_nothing_added_for_it() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(
        "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\ncatalog:\n  lodash: ^4.0.0\n",
      )
      .with_config_dependency("@acme/policy", "overrides:\n  react: 17.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    assert_eq!(
      status_of(&ctx, "react in /overrides of node_modules/.pnpm-config/@acme/policy"),
      ("MissingFromCatalogInConfigDependency".into(), "catalog:".into())
    );
  }

  /// The add another instance gets is what the override cannot follow
  #[tokio::test]
  async fn an_override_beside_an_instance_which_gets_the_dependency_added() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(
        "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\ncatalog:\n  lodash: ^4.0.0\n",
      )
      .with_config_dependency("@acme/policy", "overrides:\n  react: 17.0.0\n")
      .with_packages(vec![package("pkg-a", "^19.0.0")])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    assert_eq!(
      status_of(&ctx, "react in /dependencies of pkg-a"),
      ("MissingFromCatalog".into(), "catalog:".into())
    );
    assert_eq!(
      status_of(&ctx, "react in /overrides of node_modules/.pnpm-config/@acme/policy"),
      ("NotUsingCatalogInConfigDependency".into(), "catalog:".into())
    );
  }

  /// Severity changes what `fix` does, not what an instance is
  #[tokio::test]
  async fn an_override_keeps_its_status_when_the_add_is_only_a_warning() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(
        "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\ncatalog:\n  lodash: ^4.0.0\n",
      )
      .with_config_dependency("@acme/policy", "overrides:\n  react: 17.0.0\n")
      .with_packages(vec![package("pkg-a", "^19.0.0")])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog", "severity": {"MissingFromCatalog": "warn"}}))
      .run()
      .await;
    assert_eq!(
      status_of(&ctx, "react in /overrides of node_modules/.pnpm-config/@acme/policy"),
      ("NotUsingCatalogInConfigDependency".into(), "catalog:".into())
    );
  }

  /// Two catalogs can take it, and syncpack does not pick between them
  #[tokio::test]
  async fn a_dependency_in_neither_a_local_catalog_nor_a_config_dependency_catalog_has_no_catalog_to_go_in() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(LOCAL_AND_DEFAULT_ROOT)
      .with_config_dependency("@acme/policy", "catalog:\n  zod: 1.0.0\n")
      .with_packages(vec![package("pkg-a", "^19.0.0")])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .run()
      .await;
    assert_eq!(
      status_of(&ctx, "react in /dependencies of pkg-a").0,
      "NotUsingCatalogAndCatalogUnknown"
    );
  }
}

/// A relative path names a folder from the file it is written in, and a catalog
/// entry is read from the workspace root.
mod paths_added_to_a_catalog {
  use super::*;

  const WORKSPACE: &str = "packages:\n  - packages/*\n  - packages/*/*\ncatalog:\n  other: 1.0.0\n";

  /// The state of `foo` in `a` and in `@x/deeper`, and what a catalog is to be
  /// given.
  async fn added(a: &str, deeper: &str) -> (Vec<String>, Vec<String>) {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(WORKSPACE)
      .with_package_manager_field("pnpm@12.6.0")
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": a}}),
        json!({"name": "@x/deeper", "version": "0.0.0", "dependencies": {"foo": deeper}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "policy": "catalog"}))
      .run()
      .await;
    let consumers = ctx.instances.iter().filter(|instance| &*instance.descriptor.internal_name == "foo");
    let states = consumers.clone().map(|instance| instance.state.borrow().get_name()).collect();
    let winners = consumers
      .filter_map(|instance| match &*instance.state.borrow() {
        InstanceState::Invalid(crate::instance::InvalidInstance::Fixable(MissingFromCatalog { winning_specifier, .. })) => {
          Some(winning_specifier.get_raw().to_string())
        }
        _ => None,
      })
      .collect();
    (states, winners)
  }

  #[tokio::test]
  async fn one_folder_named_from_two_is_written_as_the_root_names_it() {
    for (a, deeper, at_root) in [
      ("link:../../vendor/foo", "link:../../../vendor/foo", "link:vendor/foo"),
      ("file:../../vendor/foo", "file:../../../vendor/foo", "file:vendor/foo"),
    ] {
      let (states, winners) = added(a, deeper).await;
      assert_eq!(states, ["MissingFromCatalog", "MissingFromCatalog"], "{a}");
      assert_eq!(winners, [at_root, at_root], "{a}");
    }
  }

  #[tokio::test]
  async fn the_same_text_which_names_two_folders_is_not_one_specifier() {
    let (states, winners) = added("link:../shared", "link:../shared").await;
    let cannot = "MissingFromCatalogAndNonSemverMismatch";
    assert_eq!(states, [cannot, cannot]);
    assert!(winners.is_empty());
  }
}

/// Nothing installs a catalog entry which nothing reads with `catalog:`.
mod an_entry_nothing_reads {
  use super::*;

  /// Each instance of `react`, as `specifier: status`, when the group holds
  /// the entry as well as the package.
  async fn found(policy: serde_json::Value, entry: &str, semver_groups: Vec<serde_json::Value>) -> Vec<String> {
    let mut group = json!({"dependencies": ["react"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let builder = TestBuilder::new()
      .with_pnpm_catalogs(&format!("catalog:\n  react: {entry}\n"))
      .with_packages(vec![json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "18.4.0"}})])
      .with_version_group(group);
    let ctx = semver_groups
      .into_iter()
      .fold(builder, |builder, group| builder.with_semver_group(group))
      .run()
      .await;
    let mut found: Vec<String> = ctx
      .instances
      .iter()
      .filter(|instance| &*instance.descriptor.name == "react")
      .map(|instance| {
        format!(
          "{}: {}",
          instance.descriptor.specifier.get_raw(),
          instance.state.borrow().get_name()
        )
      })
      .collect();
    found.sort();
    found
  }

  #[tokio::test]
  async fn it_is_compared_with_nothing() {
    for (policy, entry, package) in [
      (json!({}), "19.0.0", "IsHighestOrLowestSemver"),
      (json!({"preferVersion": "lowestSemver"}), "17.0.0", "IsHighestOrLowestSemver"),
      (json!({"policy": "sameMinor"}), "19.0.0", "SatisfiesSameMinorGroup"),
      (json!({"policy": "sameRange"}), "19.0.0", "SatisfiesSameRangeGroup"),
    ] {
      let mut expected = vec![format!("{entry}: IsCatalogDefinition"), format!("18.4.0: {package}")];
      expected.sort();
      assert_eq!(found(policy.clone(), entry, vec![]).await, expected, "{policy}");
    }
  }

  #[tokio::test]
  async fn its_semver_group_still_applies_to_it() {
    let caret = json!({"dependencyTypes": ["pnpmCatalog"], "range": "^"});
    assert_eq!(
      found(json!({}), "19.0.0", vec![caret]).await,
      ["18.4.0: IsHighestOrLowestSemver", "19.0.0: SemverRangeMismatch"]
    );
  }
}

/// The entry `fix` is about to write is judged by the group which will hold it,
/// also when it opens a catalog the project lacks.
#[tokio::test]
async fn an_entry_which_opens_a_catalog_is_judged_as_it_will_be_once_written() {
  let overrides = "overrides:\n  react: 'npm:preact@18.2.0'\n";
  for yaml in [format!("catalog:\n  vue: 3.0.0\n{overrides}"), overrides.to_string()] {
    let cycle = TestBuilder::run_fix_cycle(|| {
      TestBuilder::new()
        .with_pnpm_catalogs(&yaml)
        .with_packages(vec![
          json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "catalog:next"}}),
          json!({"name": "b", "version": "0.0.0", "dependencies": {"react": "18.3.0"}}),
        ])
        .with_semver_group(json!({"dependencies": ["react"], "range": "^"}))
        .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": ["prod"]}))
    })
    .await;
    let override_of = |ctx: &crate::context::Context| {
      let found = ctx.instances.iter().find(|i| i.id.contains("overrides")).unwrap();
      found.state.borrow().get_name()
    };
    assert_eq!(override_of(&cycle.before), "SemverRangeMismatch", "{yaml}");
    assert!(cycle.after.instances.iter().all(|i| i.state.borrow().is_valid()), "{yaml}");
  }
}
