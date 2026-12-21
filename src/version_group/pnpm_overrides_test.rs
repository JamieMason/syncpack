use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance::*, InstanceState, SuspectInstance::*, UnfixableInstance::*, ValidInstance::*},
    specifier::Specifier,
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

const PROD: &str = "zoo in /dependencies of pkg-a";
const UNSCOPED: &str = "zoo in /overrides of pnpm-workspace.yaml";
const PARENT: &str = "qar@1>zoo in /overrides of pnpm-workspace.yaml";
const RANGE: &str = "zoo@<2 in /overrides of pnpm-workspace.yaml";
const CONVERGENCE: &str = "zoo@ in /overrides of pnpm-workspace.yaml";
const SCOPED: [&str; 3] = [PARENT, RANGE, CONVERGENCE];
/// Selects `zoo` by name and each of its scoped overrides by key
const BY_KEY: [&str; 3] = ["zoo", "**>zoo", "zoo@*"];

const YAML: &str = "overrides:\n  zoo: ^1.0.0\n  \"qar@1>zoo\": ^2.0.0\n  \"zoo@<2\": 1.9.0\n  \"zoo@\": 1.0.0\n";

fn builder(yaml: &str) -> TestBuilder {
  builder_with(yaml, "^1.0.0")
}

fn builder_with(yaml: &str, prod: &str) -> TestBuilder {
  TestBuilder::new().with_pnpm_catalogs(yaml).with_packages(vec![json!({
    "name": "pkg-a",
    "version": "0.0.0",
    "dependencies": {"zoo": prod}
  })])
}

fn expected_of(ctx: &Context, id: &str) -> Option<String> {
  ctx.instances.iter().find(|instance| instance.id == id).and_then(|instance| {
    instance
      .expected_specifier
      .borrow()
      .as_ref()
      .map(|specifier| specifier.get_raw().to_string())
  })
}

fn states_of(ctx: &Context, ids: &[&str]) -> Vec<InstanceState> {
  ids.iter().map(|id| state_of(ctx, id)).collect()
}

fn state_of(ctx: &Context, id: &str) -> InstanceState {
  ctx
    .instances
    .iter()
    .find(|instance| instance.id == id)
    .unwrap_or_else(|| panic!("instance not found: {id}"))
    .state
    .borrow()
    .clone()
}

fn row(id: &'static str, actual: &'static str, state: InstanceState) -> ExpectedInstance {
  ExpectedInstance {
    state,
    dependency_name: "zoo",
    id,
    actual,
    expected: Some(actual),
    overridden: None,
    severity: None,
  }
}

#[tokio::test]
async fn scoped_overrides_do_not_take_part_in_highest_semver() {
  let ctx = builder(YAML).run().await;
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
    row(PROD, "^1.0.0", InstanceState::valid(IsHighestOrLowestSemver)),
    row(UNSCOPED, "^1.0.0", InstanceState::valid(IsHighestOrLowestSemver)),
    row(PARENT, "^2.0.0", InstanceState::valid(IsScopedOverride)),
    row(RANGE, "1.9.0", InstanceState::valid(IsScopedOverride)),
    row(CONVERGENCE, "1.0.0", InstanceState::valid(IsScopedOverride)),
  ]);
  assert!(
    ctx
      .instances
      .iter()
      .all(|instance| instance.state.borrow().get_status_type() == "Valid"),
    "no instance is reported as an issue"
  );
}

#[tokio::test]
async fn an_override_with_a_type_suffix_is_scoped() {
  for (yaml, id) in [
    (
      "overrides:\n  \"zoo:prod\": 1.0.0\n",
      "zoo:prod in /overrides of pnpm-workspace.yaml",
    ),
    (
      "overrides:\n  \"zoo:optional\": 1.0.0\n",
      "zoo:optional in /overrides of pnpm-workspace.yaml",
    ),
    (
      "overrides:\n  \"zoo:peer\": 1.0.0\n",
      "zoo:peer in /overrides of pnpm-workspace.yaml",
    ),
  ] {
    let ctx = builder_with(yaml, "^2.0.0").run().await;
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
      row(PROD, "^2.0.0", InstanceState::valid(IsHighestOrLowestSemver)),
      row(id, "1.0.0", InstanceState::valid(IsScopedOverride)),
    ]);
  }
}

#[tokio::test]
async fn scoped_overrides_are_left_out_of_every_version_group_policy() {
  let groups = [
    json!({"dependencies": BY_KEY, "preferVersion": "lowestSemver"}),
    json!({"dependencies": BY_KEY, "policy": "sameRange"}),
    json!({"dependencies": BY_KEY, "policy": "sameMinor"}),
    json!({"dependencies": BY_KEY, "snapTo": ["pkg-a"]}),
    json!({"dependencies": BY_KEY, "policy": "catalog"}),
  ];
  for group in groups {
    let yaml = format!("catalog:\n  zoo: ^1.0.0\n{YAML}");
    let ctx = builder(&yaml).with_version_group(group.clone()).run().await;
    for id in SCOPED {
      assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn a_dependency_with_only_scoped_overrides_marks_them_scoped() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"qar@1>zoo\": ^2.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::valid(IsScopedOverride));
}

#[tokio::test]
async fn a_banned_group_bans_unscoped_and_scoped_overrides() {
  let ctx = builder(YAML)
    .with_version_group(json!({"dependencies": BY_KEY, "isBanned": true}))
    .run()
    .await;
  for id in [PROD, UNSCOPED, PARENT, RANGE, CONVERGENCE] {
    assert_eq!(state_of(&ctx, id), InstanceState::fixable(IsBanned), "{id}");
  }
}

#[tokio::test]
async fn an_ignored_group_ignores_scoped_overrides() {
  let ctx = builder(YAML)
    .with_version_group(json!({"dependencies": BY_KEY, "isIgnored": true}))
    .run()
    .await;
  for id in [UNSCOPED, PARENT, RANGE, CONVERGENCE] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsIgnored), "{id}");
  }
}

#[tokio::test]
async fn a_pinned_group_pins_each_scoped_override() {
  let ctx = builder(YAML)
    .with_version_group(json!({"dependencies": BY_KEY, "pinVersion": "3.0.0"}))
    .run()
    .await;
  for id in [UNSCOPED, PARENT, RANGE, CONVERGENCE] {
    assert_eq!(state_of(&ctx, id), InstanceState::fixable(DiffersToPin), "{id}");
  }
}

#[tokio::test]
async fn banned_pinned_and_ignored_groups_selecting_by_name_leave_scoped_overrides_alone() {
  let cases = [
    (json!({"isBanned": true}), InstanceState::fixable(IsBanned)),
    (json!({"pinVersion": "3.0.0"}), InstanceState::fixable(DiffersToPin)),
    (json!({"isIgnored": true}), InstanceState::valid(IsIgnored)),
  ];
  for (policy, state) in cases {
    let mut group = json!({"dependencies": ["zoo"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let ctx = builder(YAML).with_version_group(group.clone()).run().await;
    assert_eq!(state_of(&ctx, UNSCOPED), state, "{UNSCOPED} under {group}");
    for (id, actual) in [(PARENT, "^2.0.0"), (RANGE, "1.9.0"), (CONVERGENCE, "1.0.0")] {
      assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id} under {group}");
      assert_eq!(expected_of(&ctx, id).as_deref(), Some(actual), "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn groups_without_a_positive_dependencies_pattern_leave_scoped_overrides_alone() {
  let groups = [
    json!({"isBanned": true}),
    json!({"dependencyTypes": ["pnpmOverrides"], "isBanned": true}),
    json!({"packages": ["pnpm-workspace.yaml"], "isBanned": true}),
    json!({"specifierTypes": ["exact", "range"], "isBanned": true}),
    json!({"dependencies": ["**"], "isBanned": true}),
    json!({"dependencies": ["!foo"], "isBanned": true}),
    json!({"dependencies": ["$LOCAL"], "isBanned": true}),
    json!({"dependencies": ["!$LOCAL"], "isBanned": true}),
  ];
  for group in groups {
    let ctx = builder(YAML).with_version_group(group.clone()).run().await;
    for id in SCOPED {
      assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn a_group_selecting_by_key_wins_over_an_earlier_group_selecting_by_name() {
  let ctx = builder(YAML)
    .with_version_groups(vec![
      json!({"dependencies": ["zoo"], "pinVersion": "3.0.0"}),
      json!({"dependencies": ["qar@1>zoo"], "pinVersion": "4.0.0"}),
    ])
    .run()
    .await;
  assert_eq!(state_of(&ctx, UNSCOPED), InstanceState::fixable(DiffersToPin));
  assert_eq!(expected_of(&ctx, UNSCOPED).as_deref(), Some("3.0.0"));
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(DiffersToPin));
  assert_eq!(expected_of(&ctx, PARENT).as_deref(), Some("4.0.0"));
  assert_eq!(state_of(&ctx, RANGE), InstanceState::valid(IsScopedOverride));
}

#[tokio::test]
async fn a_dependency_group_selecting_by_key_lets_later_groups_select_its_label() {
  let ctx = builder(YAML)
    .with_config(json!({"dependencyGroups": [{"aliasName": "zed", "dependencies": ["**>zoo"]}]}))
    .with_version_group(json!({"dependencies": ["zed"], "pinVersion": "3.0.0"}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(DiffersToPin));
  assert_eq!(expected_of(&ctx, PARENT).as_deref(), Some("3.0.0"));
  for id in [RANGE, CONVERGENCE] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id}");
  }
}

#[tokio::test]
async fn a_dependency_group_selecting_by_name_leaves_scoped_overrides_out() {
  let ctx = builder(YAML)
    .with_config(json!({"dependencyGroups": [{"aliasName": "zed", "dependencies": ["zoo"]}]}))
    .with_version_group(json!({"dependencies": ["zed"], "pinVersion": "3.0.0"}))
    .run()
    .await;
  for id in [PROD, UNSCOPED] {
    assert_eq!(state_of(&ctx, id), InstanceState::fixable(DiffersToPin), "{id}");
  }
  for id in SCOPED {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id}");
  }
}

#[tokio::test]
async fn a_group_with_no_dependencies_does_not_take_a_scoped_override_under_its_label() {
  let ctx = builder(YAML)
    .with_config(json!({"dependencyGroups": [{"aliasName": "zed", "dependencies": ["**>zoo"]}]}))
    .with_version_group(json!({"dependencyTypes": ["pnpmOverrides"], "isBanned": true}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, UNSCOPED), InstanceState::fixable(IsBanned));
  assert_eq!(state_of(&ctx, PARENT), InstanceState::valid(IsScopedOverride));
}

#[tokio::test]
async fn a_semver_group_range_applies_to_a_scoped_override() {
  let ctx = builder("overrides:\n  \"qar@1>zoo\": 2.0.0\n  \"zoo@<2\": ^1.9.0\n")
    .with_semver_group(json!({"dependencies": ["qar@1>zoo"], "range": "^"}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(SemverRangeMismatch));
  assert_eq!(state_of(&ctx, RANGE), InstanceState::valid(IsScopedOverride));
}

#[tokio::test]
async fn a_semver_group_selecting_by_name_or_everything_leaves_a_scoped_override_alone() {
  let groups = [
    json!({"dependencies": ["zoo"], "range": "~"}),
    json!({"range": "~"}),
    json!({"dependencies": ["**"], "range": "~"}),
    json!({"dependencyTypes": ["pnpmOverrides"], "range": "~"}),
  ];
  for group in groups {
    let ctx = builder("overrides:\n  \"qar@1>zoo\": 2.0.0\n")
      .with_semver_group(group.clone())
      .run()
      .await;
    assert_eq!(state_of(&ctx, PARENT), InstanceState::valid(IsScopedOverride), "{group}");
    assert_eq!(expected_of(&ctx, PARENT).as_deref(), Some("2.0.0"), "{group}");
  }
}

#[tokio::test]
async fn a_group_can_select_one_override_by_its_raw_key() {
  let ctx = builder(YAML)
    .with_version_group(json!({"dependencies": ["qar@1>zoo"], "isBanned": true}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(IsBanned));
  for id in [RANGE, CONVERGENCE] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsScopedOverride), "{id}");
  }
  for id in [PROD, UNSCOPED] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn pnpm_override_keys_outside_the_pnpm_locations_are_not_parsed() {
  let ctx = TestBuilder::new()
    .with_config(json!({"customTypes": {"other": {"strategy": "versionsByName", "path": "config.overrides"}}}))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": {"zoo": "^1.0.0"},
      "config": {"overrides": {"qar@1>zoo": "^2.0.0"}}
    })])
    .run()
    .await;
  assert_eq!(
    state_of(&ctx, "qar@1>zoo in /config/overrides of pkg-a"),
    InstanceState::valid(IsHighestOrLowestSemver)
  );
}

#[tokio::test]
async fn same_range_is_not_broken_by_a_scoped_override_out_of_range() {
  let ctx = builder("catalog:\n  zoo: ^1.0.0\noverrides:\n  \"qar@1>zoo\": ^2.0.0\n")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "sameRange"}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, PARENT]),
    [
      InstanceState::valid(SatisfiesSameRangeGroup),
      InstanceState::valid(IsScopedOverride)
    ]
  );
}

#[tokio::test]
async fn same_minor_is_not_broken_by_a_scoped_override_on_another_major() {
  let ctx = builder("overrides:\n  zoo: ^1.0.0\n  \"qar@1>zoo\": ^2.0.0\n")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "sameMinor"}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, UNSCOPED, PARENT]),
    [
      InstanceState::fixable(SameMinorOverridesSemverRange),
      InstanceState::fixable(SameMinorOverridesSemverRange),
      InstanceState::valid(IsScopedOverride),
    ]
  );
}

#[tokio::test]
async fn same_minor_identical_non_semver_siblings_ignore_a_scoped_semver_override() {
  let ctx = builder_with("overrides:\n  \"qar@1>zoo\": ^2.0.0\n  zoo: github:org/zoo\n", "github:org/zoo")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "sameMinor"}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, UNSCOPED, PARENT]),
    [
      InstanceState::valid(IsNonSemverButIdentical),
      InstanceState::valid(IsNonSemverButIdentical),
      InstanceState::valid(IsScopedOverride),
    ]
  );
}

#[tokio::test]
async fn same_minor_mismatches_leave_a_scoped_override_out() {
  let yaml = "overrides:\n  zoo: ^1.2.0\n  \"qar@1>zoo\": ^1.9.0\n";
  let unfixable = builder_with(yaml, "^1.1.0")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "sameMinor"}))
    .run()
    .await;
  assert_eq!(
    states_of(&unfixable, &[PROD, UNSCOPED, PARENT]),
    [
      InstanceState::unfixable(SameMinorMismatch),
      InstanceState::unfixable(SameMinorMismatch),
      InstanceState::valid(IsScopedOverride),
    ]
  );
  let fixable = builder_with(yaml, "^1.1.0")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "sameMinor", "preferVersion": "highestSemver"}))
    .run()
    .await;
  assert_eq!(
    states_of(&fixable, &[PROD, UNSCOPED, PARENT]),
    [
      InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      InstanceState::fixable(SameMinorOverridesSemverRange),
      InstanceState::valid(IsScopedOverride),
    ]
  );
  assert_eq!(expected_of(&fixable, PROD).as_deref(), Some("~1.2.0"));
}

#[tokio::test]
async fn a_missing_catalog_entry_takes_its_version_from_unscoped_siblings() {
  let ctx = builder("overrides:\n  \"qar@1>zoo\": ^2.0.0\n")
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "catalog"}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, PARENT]),
    [
      InstanceState::fixable(MissingFromCatalog {
        catalog_name: CatalogName::Default,
        winning_specifier: Specifier::new("^1.0.0"),
      }),
      InstanceState::valid(IsScopedOverride),
    ]
  );
}

#[tokio::test]
async fn a_scoped_catalog_override_does_not_send_siblings_to_the_catalog() {
  let ctx = builder("catalog:\n  zoo: ^1.0.0\noverrides:\n  \"zoo@<1\": \"catalog:\"\n")
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, "zoo@<1 in /overrides of pnpm-workspace.yaml"]),
    [
      InstanceState::valid(IsHighestOrLowestSemver),
      InstanceState::valid(IsScopedOverride)
    ]
  );
}

#[tokio::test]
async fn a_scoped_override_in_the_snap_target_is_not_the_target_version() {
  let ctx = TestBuilder::new()
    .with_config(json!({"customTypes": {"pnpmOverridesLegacy": {"strategy": "versionsByName", "path": "pnpm.overrides"}}}))
    .with_packages(vec![
      json!({"name": "root", "version": "0.0.0", "pnpm": {"overrides": {"qar>zoo": "^2.0.0"}}}),
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "snapTo": ["root"]}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, "qar>zoo in /pnpm/overrides of root"]),
    [
      InstanceState::suspect(DependsOnMissingSnapTarget),
      InstanceState::valid(IsScopedOverride)
    ]
  );
}

#[tokio::test]
async fn an_invalid_local_package_leaves_a_scoped_override_out() {
  let ctx = builder("overrides:\n  \"qar@1>zoo\": ^2.0.0\n")
    .with_package(json!({"name": "zoo", "version": "^1.0.0"}))
    .run()
    .await;
  assert_eq!(
    states_of(&ctx, &[PROD, PARENT]),
    [
      InstanceState::unfixable(DependsOnInvalidLocalPackage),
      InstanceState::valid(IsScopedOverride)
    ]
  );
}

fn visible_of(ctx: &Context) -> Vec<&str> {
  [PROD, UNSCOPED, PARENT, RANGE, CONVERGENCE]
    .into_iter()
    .filter(|id| ctx.instances.iter().any(|instance| instance.id == *id))
    .collect()
}

#[tokio::test]
async fn the_cli_dependencies_filter_shows_a_scoped_override_only_when_it_matches_its_key() {
  let cases: [(&str, &[&str]); 3] = [("zoo", &[PROD, UNSCOPED]), ("!foo", &[PROD, UNSCOPED]), ("**>zoo", &[PARENT])];
  for subcommand in ["lint", "list", "json"] {
    for (pattern, visible) in cases {
      let ctx = builder(YAML)
        .with_subcommand(subcommand)
        .with_flag("--dependencies")
        .with_flag(pattern)
        .run()
        .await;
      assert_eq!(visible_of(&ctx), visible, "{subcommand} --dependencies {pattern}");
    }
  }
}

#[tokio::test]
async fn scoped_overrides_are_shown_without_a_cli_dependencies_filter() {
  let cases: [&[&str]; 2] = [&[], &["--dependency-types", "pnpmOverrides"]];
  for subcommand in ["lint", "list", "json"] {
    for flags in cases {
      let ctx = flags
        .iter()
        .fold(builder(YAML).with_subcommand(subcommand), |builder, flag| builder.with_flag(flag))
        .run()
        .await;
      for id in SCOPED {
        assert!(visible_of(&ctx).contains(&id), "{id} in {subcommand} {flags:?}");
      }
    }
  }
}

mod override_directives {
  use super::*;

  const PKG_B: &str = "zoo in /dependencies of pkg-b";
  const ROOT_REF: &str = "zoo in /pnpm/overrides of root";
  const SCOPED_REF: &str = "qar@1>zoo in /overrides of pnpm-workspace.yaml";

  fn removal() -> InstanceState {
    InstanceState::valid(IsOverrideRemoval)
  }

  fn reference() -> InstanceState {
    InstanceState::valid(IsOverrideReference)
  }

  fn with_siblings(yaml: &str, pkg_b: &str) -> TestBuilder {
    TestBuilder::new().with_pnpm_catalogs(yaml).with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}}),
      json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"zoo": pkg_b}}),
    ])
  }

  fn with_root_reference(yaml: &str, pkg_b: &str) -> TestBuilder {
    with_siblings(yaml, pkg_b)
      .with_config(json!({"customTypes": {"pnpmOverridesLegacy": {"strategy": "versionsByName", "path": "pnpm.overrides"}}}))
      .with_package(json!({"name": "root", "version": "0.0.0", "pnpm": {"overrides": {"zoo": "$zoo"}}}))
  }

  #[tokio::test]
  async fn a_reference_is_marked_and_siblings_converge_without_it() {
    let ctx = with_siblings("overrides:\n  zoo: $zoo\n", "^2.0.0").run().await;
    assert_eq!(
      states_of(&ctx, &[PROD, PKG_B, UNSCOPED]),
      [
        InstanceState::fixable(DiffersToHighestOrLowestSemver),
        InstanceState::valid(IsHighestOrLowestSemver),
        reference(),
      ]
    );
    assert_eq!(expected_of(&ctx, PROD).as_deref(), Some("^2.0.0"));
    assert_eq!(expected_of(&ctx, UNSCOPED).as_deref(), Some("$zoo"));
  }

  #[tokio::test]
  async fn a_removal_is_marked() {
    let ctx = with_siblings("overrides:\n  zoo: \"-\"\n", "^2.0.0").run().await;
    assert_eq!(state_of(&ctx, UNSCOPED), removal());
    assert_eq!(expected_of(&ctx, UNSCOPED).as_deref(), Some("-"));
  }

  #[tokio::test]
  async fn a_dependency_with_only_directives_has_them_marked() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("overrides:\n  zoo: $zoo\n  bar: \"-\"\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .run()
      .await;
    assert_eq!(
      states_of(&ctx, &[UNSCOPED, "bar in /overrides of pnpm-workspace.yaml"]),
      [reference(), removal()]
    );
  }

  #[tokio::test]
  async fn a_scoped_key_with_a_reference_stays_scoped() {
    let ctx = with_siblings("overrides:\n  \"qar@1>zoo\": $zoo\n  \"zoo@<2\": \"-\"\n", "^2.0.0")
      .run()
      .await;
    assert_eq!(
      states_of(&ctx, &[SCOPED_REF, RANGE]),
      [InstanceState::valid(IsScopedOverride), InstanceState::valid(IsScopedOverride)]
    );
  }

  #[tokio::test]
  async fn pinned_banned_and_ignored_groups_apply_to_directives() {
    let cases = [
      (
        json!({"dependencies": ["zoo"], "pinVersion": "3.0.0"}),
        InstanceState::fixable(DiffersToPin),
        Some("3.0.0"),
      ),
      (
        json!({"dependencies": ["zoo"], "isBanned": true}),
        InstanceState::fixable(IsBanned),
        None,
      ),
      (
        json!({"dependencies": ["zoo"], "isIgnored": true}),
        InstanceState::valid(IsIgnored),
        None,
      ),
    ];
    for (group, state, pinned) in cases {
      let ctx = with_root_reference("overrides:\n  zoo: \"-\"\n", "^2.0.0")
        .with_version_group(group.clone())
        .run()
        .await;
      for id in [UNSCOPED, ROOT_REF] {
        assert_eq!(state_of(&ctx, id), state, "{id} under {group}");
        if let Some(version) = pinned {
          assert_eq!(expected_of(&ctx, id).as_deref(), Some(version), "{id} under {group}");
        }
      }
    }
  }

  #[tokio::test]
  async fn a_semver_group_range_does_not_apply_to_directives() {
    let ctx = with_root_reference("overrides:\n  zoo: \"-\"\n", "^2.0.0")
      .with_semver_group(json!({"dependencies": ["zoo"], "range": "~"}))
      .run()
      .await;
    assert_eq!(states_of(&ctx, &[UNSCOPED, ROOT_REF]), [removal(), reference()]);
  }

  #[tokio::test]
  async fn every_policy_marks_directives_and_leaves_sibling_outcomes_unchanged() {
    let groups = [
      json!({"dependencies": ["zoo"], "preferVersion": "lowestSemver"}),
      json!({"dependencies": ["zoo"], "policy": "sameRange"}),
      json!({"dependencies": ["zoo"], "policy": "sameMinor"}),
      json!({"dependencies": ["zoo"], "policy": "sameMinor", "preferVersion": "highestSemver"}),
      json!({"dependencies": ["zoo"], "snapTo": ["pkg-a"]}),
      json!({"dependencies": ["zoo"], "policy": "catalog"}),
    ];
    for (group, pkg_b) in groups.iter().flat_map(|group| ["^2.0.0", "^1.0.0"].map(|pkg_b| (group, pkg_b))) {
      let base = "catalog:\n  zoo: ^1.0.0\n";
      let baseline = with_siblings(base, pkg_b).with_version_group(group.clone()).run().await;
      let ctx = with_root_reference(&format!("{base}overrides:\n  zoo: \"-\"\n"), pkg_b)
        .with_version_group(group.clone())
        .run()
        .await;
      assert_eq!(states_of(&ctx, &[UNSCOPED, ROOT_REF]), [removal(), reference()], "{group}");
      assert_eq!(
        states_of(&ctx, &[PROD, PKG_B]),
        states_of(&baseline, &[PROD, PKG_B]),
        "siblings at {pkg_b} under {group}"
      );
      for id in [PROD, PKG_B] {
        assert_eq!(expected_of(&ctx, id), expected_of(&baseline, id), "{id} at {pkg_b} under {group}");
      }
    }
  }

  #[tokio::test]
  async fn npm_overrides_in_package_json_can_reference_a_root_dependency() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"zoo": "^1.0.0"},
        "overrides": {"zoo": "$zoo"}
      })])
      .run()
      .await;
    assert_eq!(
      states_of(&ctx, &[PROD, "zoo in /overrides of pkg-a"]),
      [InstanceState::valid(IsHighestOrLowestSemver), reference()]
    );
  }

  #[tokio::test]
  async fn a_directive_in_the_snap_target_is_not_the_target_version() {
    let ctx = with_root_reference("", "^1.0.0")
      .with_version_group(json!({"dependencies": ["zoo"], "snapTo": ["root"]}))
      .run()
      .await;
    assert_eq!(
      states_of(&ctx, &[PROD, PKG_B, ROOT_REF]),
      [
        InstanceState::suspect(DependsOnMissingSnapTarget),
        InstanceState::suspect(DependsOnMissingSnapTarget),
        reference(),
      ]
    );
  }

  #[tokio::test]
  async fn only_an_exact_dash_or_dollar_name_is_a_directive() {
    let cases = [
      ("", None),
      ("$", None),
      ("--", None),
      (" - ", None),
      ("-1", None),
      ("$ zoo", None),
      ("$zoo ", None),
      (" $zoo", None),
      ("^1.0.0", None),
      ("catalog:", None),
      ("zoo$", None),
      ("-", Some(IsOverrideRemoval)),
      ("$zoo", Some(IsOverrideReference)),
      ("$@s/p", Some(IsOverrideReference)),
      ("$$zoo", Some(IsOverrideReference)),
    ];
    let yaml = cases
      .iter()
      .enumerate()
      .fold("overrides:\n".to_string(), |yaml, (index, (value, _))| {
        format!("{yaml}  dep-{index}: {value:?}\n")
      });
    let ctx = with_siblings(&yaml, "^2.0.0").run().await;
    for (index, (value, directive)) in cases.into_iter().enumerate() {
      let state = state_of(&ctx, &format!("dep-{index} in /overrides of pnpm-workspace.yaml"));
      match directive {
        Some(status) => assert_eq!(state, InstanceState::valid(status), "{value:?}"),
        None => assert!(
          ![removal(), reference()].contains(&state),
          "{value:?} is an ordinary value, not {state:?}"
        ),
      }
    }
  }

  /// `-` and `$name` are ordinary values in `dependencies` and `resolutions`, and `-` is one in npm's `overrides` too.
  #[tokio::test]
  async fn directives_outside_the_override_locations_are_ordinary_values() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0", "bar": "$bar", "baz": "-"}}),
        json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"zoo": "$zoo", "bar": "1.0.0", "baz": "1.0.0"},
          "resolutions": {"zoo": "-", "bar": "$bar"}, "overrides": {"zoo": "-", "baz": "1.0.0"}}),
      ])
      .run()
      .await;
    let differs = InstanceState::fixable(DiffersToHighestOrLowestSemver);
    for id in [
      "zoo in /dependencies of pkg-b",
      "zoo in /resolutions of pkg-b",
      "zoo in /overrides of pkg-b",
      "bar in /dependencies of pkg-a",
      "bar in /resolutions of pkg-b",
      "baz in /dependencies of pkg-a",
    ] {
      assert_eq!(state_of(&ctx, id), differs, "{id}");
    }
  }
}

#[tokio::test]
async fn overrides_in_an_included_file_take_part_like_root_overrides() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./sub/ov.yaml: [overrides]\n")
    .with_text_file("sub/ov.yaml", YAML)
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}}),
    ])
    .run()
    .await;
  let in_file = |key: &str| format!("{key} in /overrides of sub/ov.yaml");
  assert_eq!(
    states_of(
      &ctx,
      &[PROD, &in_file("zoo"), &in_file("qar@1>zoo"), &in_file("zoo@<2"), &in_file("zoo@")]
    ),
    [
      InstanceState::valid(IsHighestOrLowestSemver),
      InstanceState::valid(IsHighestOrLowestSemver),
      InstanceState::valid(IsScopedOverride),
      InstanceState::valid(IsScopedOverride),
      InstanceState::valid(IsScopedOverride),
    ]
  );
}
