//! What `fix` adds to a catalog is what the rules for that catalog entry ask
//! for, so that one `fix` settles it.

use {
  crate::test::builder::{FixCycle, TestBuilder},
  serde_json::{Value, json},
};

const WORKSPACE: &str = "packages:\n  - packages/*\ncatalog:\n  vue: 3.0.0\n";

/// Every package uses the catalog; entries are left to the groups before this.
fn catalog_group() -> Value {
  json!({"dependencies": ["**"], "policy": "catalog"})
}

/// Judge the `react` entry of a catalog by `rule`.
fn on_entries(rule: Value) -> Value {
  let mut group = json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"]});
  group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  group
}

/// `lint`, `fix`, `lint` and `fix` again on `a`, which uses `react`.
async fn cycle(react: &str, version_groups: Vec<Value>, semver_groups: Vec<Value>) -> FixCycle {
  TestBuilder::run_fix_cycle(|| {
    let builder = TestBuilder::new()
      .with_pnpm_catalogs(WORKSPACE)
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"react": react}}),
        json!({"name": "b", "version": "0.0.0", "devDependencies": {"react": "19.0.0"}}),
      ])
      .with_version_groups(version_groups.clone());
    semver_groups
      .iter()
      .fold(builder, |builder, group| builder.with_semver_group(group.clone()))
  })
  .await
}

/// `b` keeps its own version, so only `a` asks for react to be added.
fn ignore_b() -> Value {
  json!({"dependencies": ["react"], "packages": ["b"], "isIgnored": true})
}

/// The catalog's `react` after one `fix`, which a second `fix` must leave alone.
async fn added(react: &str, mut version_groups: Vec<Value>, semver_groups: Vec<Value>) -> Option<String> {
  version_groups.insert(0, ignore_b());
  let cycle = cycle(react, version_groups, semver_groups).await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
  cycle
    .after
    .instances
    .iter()
    .find(|instance| instance.is_catalog_instance() && &*instance.descriptor.name == "react")
    .map(|instance| instance.descriptor.specifier.get_raw().to_string())
}

/// The state the first `lint` gives the `react` which `a` uses.
async fn state_of_a(react: &str, version_groups: Vec<Value>) -> String {
  let before = cycle(react, version_groups, vec![]).await.before;
  let instance = before
    .instances
    .iter()
    .find(|instance| instance.id == "react in /dependencies of a");
  instance.expect("a uses react").state.borrow().get_name()
}

#[tokio::test]
async fn a_pinned_entry_is_added_at_its_pin() {
  let groups = vec![on_entries(json!({"pinVersion": "18.2.0"})), catalog_group()];
  assert_eq!(added("17.0.0", groups, vec![]).await.as_deref(), Some("18.2.0"));
}

#[tokio::test]
async fn a_pin_on_catalog_entries_to_catalog_leaves_the_version() {
  let groups = vec![on_entries(json!({"pinVersion": "catalog:"})), catalog_group()];
  assert_eq!(added("17.0.0", groups, vec![]).await.as_deref(), Some("17.0.0"));
}

#[tokio::test]
async fn an_entry_banned_from_the_catalog_is_not_added() {
  let groups = vec![on_entries(json!({"isBanned": true})), catalog_group()];
  assert_eq!(added("17.0.0", groups.clone(), vec![]).await, None);
  assert_eq!(state_of_a("17.0.0", groups).await, "MissingFromCatalogAndBannedFromCatalog");
}

#[tokio::test]
async fn an_entry_takes_the_range_of_its_semver_group() {
  let packages_only = json!({"dependencies": ["**"], "dependencyTypes": ["prod"], "policy": "catalog"});
  let caret = json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"], "range": "^"});
  assert_eq!(added("17.0.0", vec![packages_only], vec![caret]).await.as_deref(), Some("^17.0.0"));
}

#[tokio::test]
async fn a_same_minor_entry_is_added_with_a_range_which_keeps_the_minor() {
  let groups = vec![on_entries(json!({"policy": "sameMinor"})), catalog_group()];
  assert_eq!(added("^17.0.0", groups, vec![]).await.as_deref(), Some("~17.0.0"));
}

#[tokio::test]
async fn a_snapped_entry_is_added_at_its_target() {
  let groups = vec![
    on_entries(json!({"snapTo": ["c"]})),
    json!({"dependencies": ["**"], "packages": ["a"], "policy": "catalog"}),
  ];
  let cycle = TestBuilder::run_fix_cycle(|| {
    TestBuilder::new()
      .with_pnpm_catalogs(WORKSPACE)
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "20.0.0"}}),
        json!({"name": "c", "version": "0.0.0", "devDependencies": {"react": "19.0.0"}}),
      ])
      .with_version_groups(groups.clone())
  })
  .await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
}

/// The `catalog:` reference asks for the entry too, and stays reported.
#[tokio::test]
async fn an_entry_a_reference_needs_is_not_added_when_banned() {
  let groups = vec![on_entries(json!({"isBanned": true}))];
  let cycle = cycle("catalog:", groups, vec![]).await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
  let state = |id: &str| {
    let instance = cycle.before.instances.iter().find(|instance| instance.id == id);
    instance.expect("it is read").state.borrow().get_name()
  };
  assert_eq!(state("react in /dependencies of a"), "DependsOnMissingCatalogDefinition");
  assert_eq!(state("react in /devDependencies of b"), "MissingFromCatalogAndBannedFromCatalog");
}

/// Groups match an entry under its dependency group's label, as they will once
/// it is there.
#[tokio::test]
async fn an_entry_is_judged_under_its_dependency_group() {
  let cycle = TestBuilder::run_fix_cycle(|| {
    TestBuilder::new()
      .with_pnpm_catalogs(WORKSPACE)
      .with_packages(vec![json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "17.0.0"}})])
      .with_config(json!({"dependencyGroups": [{"aliasName": "ui", "dependencies": ["react"]}]}))
      .with_version_groups(vec![
        json!({"dependencies": ["ui"], "dependencyTypes": ["pnpmCatalog"], "pinVersion": "18.2.0"}),
        catalog_group(),
      ])
  })
  .await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
}

/// Judge `react` in overrides and in catalog entries together, by `rule`, where
/// the override pins it to `forced` and `a`, which is to use the catalog, has
/// 17.0.0.
async fn beside_an_override(forced: &str, rule: Value) -> FixCycle {
  let workspace = format!("{WORKSPACE}overrides:\n  react: {forced}\n");
  let mut peers = json!({"dependencies": ["react"], "dependencyTypes": ["pnpmOverrides", "pnpmCatalog"]});
  peers.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  TestBuilder::run_fix_cycle(|| {
    TestBuilder::new()
      .with_pnpm_catalogs(&workspace)
      .with_packages(vec![json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "17.0.0"}})])
      .with_version_groups(vec![peers.clone(), catalog_group()])
  })
  .await
}

/// The state and raw specifier of the instance whose id ends with `suffix`.
fn found(instances: &[crate::instance::Instance], suffix: &str) -> Option<(String, String)> {
  instances.iter().find(|instance| instance.id.ends_with(suffix)).map(|instance| {
    let state = instance.state.borrow().get_name();
    (state, instance.descriptor.specifier.get_raw().to_string())
  })
}

#[tokio::test]
async fn the_first_lint_judges_peers_against_the_entry_fix_will_add() {
  for (forced, preference) in [("19.0.0", "lowestSemver"), ("16.0.0", "highestSemver")] {
    let cycle = beside_an_override(forced, json!({"preferVersion": preference})).await;
    let (state, _) = found(&cycle.before.instances, "/overrides of pnpm-workspace.yaml").expect("an override");
    assert_eq!(state, "DiffersToHighestOrLowestSemver", "{preference}");
    assert!(!cycle.second_fix_wrote, "{preference}: a second fix wrote");
  }
}

#[tokio::test]
async fn an_entry_is_added_as_its_peers_need_it() {
  let rule = json!({"policy": "sameMinor", "preferVersion": "highestSemver"});
  let cycle = beside_an_override("17.1.0", rule).await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote");
  let entry = found(&cycle.after.instances, "react in /catalog of pnpm-workspace.yaml").expect("an entry");
  assert_eq!(entry.1, "17.1.0");
}

#[tokio::test]
async fn an_entry_which_would_mismatch_its_peers_is_not_added() {
  for (forced, rule) in [
    ("19.0.0", json!({"policy": "sameRange"})),
    ("17.1.0", json!({"policy": "sameMinor"})),
  ] {
    let cycle = beside_an_override(forced, rule.clone()).await;
    let a = found(&cycle.before.instances, "react in /dependencies of a").expect("a uses react");
    assert_eq!(a.0, "MissingFromCatalogAndMismatchesInCatalog", "{rule}");
    assert_eq!(
      found(&cycle.after.instances, "react in /catalog of pnpm-workspace.yaml"),
      None,
      "{rule}"
    );
    let (state, _) = found(&cycle.after.instances, "/overrides of pnpm-workspace.yaml").expect("an override");
    assert!(state.starts_with("Satisfies"), "{rule}: {state}");
    assert!(!cycle.second_fix_wrote, "{rule}: a second fix wrote");
  }
}

/// One group gets `react` added to a catalog. The others must say from the
/// first `lint` what they will make of it once it is there.
mod an_entry_another_group_adds {
  use {
    crate::test::builder::{FixCycle, TestBuilder},
    serde_json::{Value, json},
  };

  async fn cycle(workspace: &str, packages: &[(&str, &str)], version_groups: Vec<Value>) -> FixCycle {
    let workspace = format!("packages:\n  - packages/*\n{workspace}");
    let packages: Vec<Value> = packages
      .iter()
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
    cycle
  }

  fn state_of(instances: &[crate::instance::Instance], package: &str) -> String {
    let id = format!("react in /dependencies of {package}");
    let instance = instances.iter().find(|instance| instance.id == id);
    instance.expect("the package uses react").state.borrow().get_name()
  }

  #[tokio::test]
  async fn a_catalog_group_knows_which_of_two_catalogs_will_define_it() {
    let cycle = cycle(
      "catalog:\n  vue: 3.0.0\ncatalogs:\n  modern:\n    qux: 1.0.0\n",
      &[("a", "catalog:"), ("b", "17.0.0"), ("c", "19.0.0")],
      vec![json!({"dependencies": ["react"], "packages": ["b"], "policy": "catalog"})],
    )
    .await;
    assert_eq!(state_of(&cycle.before.instances, "c"), "MissingFromCatalog");
    assert_eq!(state_of(&cycle.before.instances, "b"), "MissingFromCatalog");
    assert_eq!(state_of(&cycle.after.instances, "b"), "IsCatalog");
  }

  #[tokio::test]
  async fn a_pin_knows_the_catalog_it_names_will_define_it() {
    let cycle = cycle(
      "catalog:\n  vue: 3.0.0\n",
      &[("b", "17.0.0"), ("c", "catalog:modern")],
      vec![
        json!({"dependencies": ["react"], "packages": ["c"], "pinVersion": "catalog:"}),
        json!({"dependencies": ["react"], "packages": ["b"], "policy": "catalog"}),
      ],
    )
    .await;
    assert_eq!(state_of(&cycle.before.instances, "b"), "MissingFromCatalog");
    assert_eq!(state_of(&cycle.before.instances, "c"), "MissingFromCatalog");
    assert_eq!(state_of(&cycle.after.instances, "c"), "IsIdenticalToPin");
  }

  /// The pin learns of the entry from its own first `lint`, and must still
  /// write what the group judging the entry asks for.
  #[tokio::test]
  async fn it_is_added_as_the_group_judging_the_entry_asks() {
    let cycle = cycle(
      "",
      &[("a", "17.1.0")],
      vec![
        json!({"dependencies": ["react"], "packages": ["a"], "pinVersion": "catalog:"}),
        json!({"dependencies": ["react"], "pinVersion": "17.0.0"}),
      ],
    )
    .await;
    assert_eq!(state_of(&cycle.after.instances, "a"), "IsIdenticalToPin");
    let entry = cycle.after.instances.iter().find(|i| i.id.starts_with("react in /catalog of"));
    assert_eq!(entry.expect("react is added").descriptor.specifier.get_raw(), "17.0.0");
  }
}

/// The group judging the entry snaps it to a target which gives it nothing to
/// compare with, so it would be reported as soon as it was added.
mod an_entry_with_no_snap_target {
  use {
    super::{WORKSPACE, catalog_group, on_entries},
    crate::test::builder::{FixCycle, TestBuilder},
    serde_json::{Value, json},
  };

  /// `b` is to use the catalog, and its entry snaps to `leader`.
  async fn cycle(leader: Value) -> FixCycle {
    let mut catalog = catalog_group();
    catalog["packages"] = json!(["b"]);
    let cycle = TestBuilder::run_fix_cycle(|| {
      TestBuilder::new()
        .with_pnpm_catalogs(WORKSPACE)
        .with_packages(vec![
          leader.clone(),
          json!({"name": "b", "version": "0.0.0", "dependencies": {"react": "17.0.0"}}),
        ])
        .with_version_groups(vec![
          on_entries(json!({"snapTo": ["leader"]})),
          catalog.clone(),
          json!({"dependencies": ["**"], "isIgnored": true}),
        ])
    })
    .await;
    let added = cycle.after.instances.iter().any(|i| i.id.starts_with("react in /catalog of"));
    assert!(!added, "fix added it");
    assert!(!cycle.second_fix_wrote, "a second fix wrote");
    cycle
  }

  fn state_of_b(instances: &[crate::instance::Instance]) -> String {
    let id = "react in /dependencies of b";
    let instance = instances.iter().find(|instance| instance.id == id);
    instance.expect("b uses react").state.borrow().get_name()
  }

  #[tokio::test]
  async fn a_target_without_the_dependency() {
    let cycle = cycle(json!({"name": "leader", "version": "0.0.0"})).await;
    assert_eq!(state_of_b(&cycle.before.instances), "MissingFromCatalogAndMissingSnapTarget");
  }

  #[tokio::test]
  async fn a_target_with_different_versions() {
    let cycle = cycle(json!({
      "name": "leader",
      "version": "0.0.0",
      "dependencies": {"react": "17.0.0"},
      "devDependencies": {"react": "18.0.0"},
    }))
    .await;
    assert_eq!(state_of_b(&cycle.before.instances), "MissingFromCatalogAndAmbiguousSnapTarget");
  }
}
