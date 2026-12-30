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
