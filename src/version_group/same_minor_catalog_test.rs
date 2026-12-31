//! A `sameMinor` group where a catalog is in use, which then decides the minor.

use {
  crate::{
    context::Context,
    instance::{InstanceState, InvalidInstance},
    test::builder::TestBuilder,
  },
  serde_json::{Value, json},
};

const ONE: &str = "catalog:\n  react: 18.2.0\n";
const AGREEING: &str = "catalog:\n  react: 18.2.0\ncatalogs:\n  next:\n    react: 18.2.0\n";
const SPLIT: &str = "catalog:\n  react: 18.2.0\ncatalogs:\n  next:\n    react: 18.3.0\n";

fn same_minor() -> Value {
  json!({"dependencies": ["react"], "policy": "sameMinor"})
}

fn preferring_highest() -> Value {
  json!({"dependencies": ["react"], "policy": "sameMinor", "preferVersion": "highestSemver"})
}

fn package(name: &str, dependency: &str, specifier: &str) -> Value {
  json!({"name": name, "version": "1.0.0", "dependencies": {dependency: specifier}})
}

/// Packages `a`, `b` and so on, each depending on `react`.
fn packages(specifiers: &[&str]) -> Vec<Value> {
  ["a", "b", "c", "d"]
    .iter()
    .zip(specifiers)
    .map(|(name, specifier)| package(name, "react", specifier))
    .collect()
}

fn project(yaml: &str, groups: &[Value], packages: &[Value]) -> TestBuilder {
  TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(packages.to_vec())
    .with_version_groups(groups.to_vec())
}

/// What the first `lint` finds, such as `b 18.3.0 DiffersToCatalogMinor
/// catalog:`, an entry being named by its catalog. After `fix` there must be
/// nothing wrong which was not already there, and a second `fix` must write
/// nothing.
async fn found(new: impl Fn() -> TestBuilder) -> Vec<String> {
  let cycle = TestBuilder::run_fix_cycle(new).await;
  assert!(!cycle.second_fix_wrote, "a second fix wrote something");
  let before = judged(&cycle.before);
  for (place, status, is_left_by_fix) in judged(&cycle.after) {
    let was_shown = before.iter().any(|(at, was, _)| *at == place && *was == status);
    assert!(!is_left_by_fix || was_shown, "new after fix: {place} {status}");
  }
  before.into_iter().map(|(place, status, _)| format!("{place} {status}")).collect()
}

/// Each instance of a `react` package: where it is, what it is, and whether
/// that is something `fix` leaves as it is.
fn judged(ctx: &Context) -> Vec<(String, String, bool)> {
  let mut found: Vec<(String, String, bool)> = ctx
    .instances
    .iter()
    .filter(|instance| instance.descriptor.name.starts_with("react") && !instance.is_local_instance)
    .map(|instance| {
      let holder = if instance.id.contains("policy") {
        "policy"
      } else if instance.is_catalog_instance() {
        instance
          .id
          .split(" in ")
          .nth(1)
          .and_then(|at| at.split(' ').next())
          .unwrap_or_default()
      } else {
        instance.id.rsplit(' ').next().unwrap_or_default()
      };
      let state = instance.state.borrow();
      let is_left = !state.is_valid() && !matches!(*state, InstanceState::Invalid(InvalidInstance::Fixable(_)));
      let expected = instance.expected_specifier.borrow().as_ref().map(|s| s.get_raw().to_string());
      (
        format!("{holder} {}", instance.descriptor.specifier.get_raw()),
        format!("{} {}", state.get_name(), expected.unwrap_or_default()),
        is_left,
      )
    })
    .collect();
  found.sort();
  found
}

async fn assert_found(yaml: &str, groups: &[Value], packages: &[Value], expected: &[&str]) {
  let mut expected: Vec<&str> = expected.to_vec();
  expected.sort_unstable();
  assert_eq!(found(|| project(yaml, groups, packages)).await, expected);
}

#[tokio::test]
async fn an_instance_outside_the_catalogs_minor_is_pointed_at_the_catalog() {
  assert_found(
    ONE,
    &[same_minor()],
    &packages(&["catalog:", "18.3.0", "18.2.5"]),
    &[
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b 18.3.0 DiffersToCatalogMinor catalog:",
      "c 18.2.5 SatisfiesSameMinorGroup 18.2.5",
    ],
  )
  .await;
}

#[tokio::test]
async fn the_catalog_decides_rather_than_prefer_version() {
  assert_found(
    ONE,
    &[preferring_highest()],
    &packages(&["catalog:", "18.3.0"]),
    &[
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b 18.3.0 DiffersToCatalogMinor catalog:",
    ],
  )
  .await;
}

#[tokio::test]
async fn a_loose_entry_is_narrowed_and_the_others_keep_their_rules() {
  assert_found(
    "catalog:\n  react: ^18.2.0\n",
    &[same_minor()],
    &packages(&["catalog:", "^18", "alpha"]),
    &[
      "/catalog ^18.2.0 SameMinorOverridesSemverRange ~18.2.0",
      "a catalog: IsCatalog catalog:",
      "b ^18 SameMinorMissingMinorNumber ~18.2.0",
      "c alpha SameMinorNonSemverMismatch alpha",
    ],
  )
  .await;
}

#[tokio::test]
async fn another_major_is_left_for_the_user() {
  assert_found(
    ONE,
    &[same_minor()],
    &packages(&["catalog:", "19.0.0"]),
    &[
      "/catalog 18.2.0 SameMinorHasMajorMismatch 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b 19.0.0 SameMinorHasMajorMismatch 19.0.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn catalog_references_alone_are_valid() {
  assert_found(
    AGREEING,
    &[same_minor()],
    &packages(&["catalog:", "catalog:next"]),
    &[
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "/catalogs/next 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b catalog:next IsCatalog catalog:next",
    ],
  )
  .await;
}

#[tokio::test]
async fn two_catalogs_leave_the_choice_of_one_to_the_user() {
  assert_found(
    AGREEING,
    &[same_minor()],
    &packages(&["catalog:", "catalog:next", "18.4.0"]),
    &[
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "/catalogs/next 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b catalog:next IsCatalog catalog:next",
      "c 18.4.0 DiffersToCatalogMinorAndCatalogsDisagree 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn catalogs_naming_different_minors_are_reported() {
  assert_found(
    SPLIT,
    &[same_minor()],
    &packages(&["catalog:", "catalog:next", "18.2.0"]),
    &[
      "/catalog 18.2.0 SameMinorMismatch 18.2.0",
      "/catalogs/next 18.3.0 SameMinorMismatch 18.3.0",
      "a catalog: IsCatalog catalog:",
      "b catalog:next IsCatalog catalog:next",
      "c 18.2.0 SameMinorMismatch 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn prefer_version_picks_between_catalogs_naming_different_minors() {
  assert_found(
    SPLIT,
    &[preferring_highest()],
    &packages(&["catalog:", "catalog:next", "18.4.0"]),
    &[
      "/catalog 18.2.0 DiffersToHighestOrLowestSemverMinor 18.3.0",
      "/catalogs/next 18.3.0 SatisfiesSameMinorGroup 18.3.0",
      "a catalog: IsCatalog catalog:",
      "b catalog:next IsCatalog catalog:next",
      "c 18.4.0 DiffersToCatalogMinorAndCatalogsDisagree 18.3.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn an_entry_of_a_catalog_nothing_uses_has_no_say() {
  assert_found(
    SPLIT,
    &[same_minor()],
    &packages(&["catalog:", "18.2.0"]),
    &[
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "/catalogs/next 18.3.0 IsCatalogDefinition 18.3.0",
      "a catalog: IsCatalog catalog:",
      "b 18.2.0 SatisfiesSameMinorGroup 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn a_local_package_outranks_the_catalog() {
  let mut all = packages(&["catalog:"]);
  all.push(json!({"name": "react", "version": "18.1.0"}));
  assert_found(
    ONE,
    &[same_minor()],
    &all,
    &["/catalog 18.2.0 DiffersToLocalMinor 18.1.0", "a catalog: IsCatalog catalog:"],
  )
  .await;
}

#[tokio::test]
async fn without_the_entry_the_instances_agree_among_themselves() {
  assert_found(
    "catalog:\n  vue: 3.0.0\n",
    &[same_minor()],
    &packages(&["catalog:", "18.3.0"]),
    &[
      "a catalog: DependsOnMissingCatalogDefinition catalog:",
      "b 18.3.0 SatisfiesSameMinorGroup 18.3.0",
    ],
  )
  .await;
}

/// The entry is judged by another group, which the rule waits for whichever
/// of them is listed first.
#[tokio::test]
async fn an_entry_outside_the_group_is_taken_as_fix_will_leave_it() {
  let prod_only = json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "policy": "sameMinor"});
  let pin = json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"], "pinVersion": "18.5.0"});
  for groups in [[prod_only.clone(), pin.clone()], [pin, prod_only]] {
    assert_found(
      ONE,
      &groups,
      &packages(&["catalog:", "18.2.0", "18.5.1"]),
      &[
        "/catalog 18.2.0 DiffersToPin 18.5.0",
        "a catalog: IsCatalog catalog:",
        "b 18.2.0 DiffersToCatalogMinor catalog:",
        "c 18.5.1 SatisfiesSameMinorGroup 18.5.1",
      ],
    )
    .await;
  }
}

#[tokio::test]
async fn a_dependency_group_member_the_catalog_lacks_is_written_on_its_minor() {
  let new = || {
    project(
      ONE,
      &[json!({"dependencies": ["family"], "policy": "sameMinor"})],
      &[package("a", "react", "catalog:"), package("b", "react-dom", "18.3.0")],
    )
    .with_config(json!({"dependencyGroups": [{"aliasName": "family", "dependencies": ["react", "react-dom"]}]}))
  };
  assert_eq!(
    found(new).await,
    [
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "b 18.3.0 DiffersToCatalogMinorAndMissingFromCatalog 18.2.0",
    ]
  );
}

#[tokio::test]
async fn a_config_dependency_entry_outside_the_catalogs_minor_is_left() {
  let new = || {
    project(
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\ncatalog:\n  react: 18.2.0\n",
      &[same_minor()],
      &packages(&["catalog:"]),
    )
    .with_config_dependency("@acme/policy", "overrides:\n  react: 18.3.0\n")
  };
  assert_eq!(
    found(new).await,
    [
      "/catalog 18.2.0 SatisfiesSameMinorGroup 18.2.0",
      "a catalog: IsCatalog catalog:",
      "policy 18.3.0 DiffersToCatalogMinorInConfigDependency catalog:",
    ]
  );
}

/// `catalog:` installs `react`, so another package under that name is reported
/// whether or not the group holds the entry which says so.
#[tokio::test]
async fn an_alias_of_another_package_is_never_pointed_at_the_catalog() {
  let prod_only = json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "policy": "sameMinor"});
  for group in [same_minor(), prod_only] {
    for specifiers in [vec!["npm:bar@18.0.0", "catalog:", "18.3.0"], vec!["npm:bar@18.0.0", "catalog:"]] {
      let found = found(|| project(ONE, std::slice::from_ref(&group), &packages(&specifiers))).await;
      assert!(
        found.contains(&"a npm:bar@18.0.0 AliasPackageMismatch npm:bar@18.0.0".to_string()),
        "{found:?}"
      );
    }
  }
}

/// `update` raises a catalog entry past its minor only when everything in the
/// group reads the version from it.
#[tokio::test]
async fn update_holds_an_entry_to_its_minor_when_something_would_be_left_behind() {
  let prod_only = json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "policy": "sameMinor"});
  for (yaml, specifiers, expected) in [
    (ONE, vec!["catalog:", "18.2.0"], vec!["18.2.5"]),
    (ONE, vec!["catalog:"], vec!["19.1.0"]),
    (AGREEING, vec!["catalog:", "catalog:next"], vec!["18.2.5", "18.2.5"]),
  ] {
    let ctx = project(yaml, std::slice::from_ref(&prod_only), &packages(&specifiers))
      .with_subcommand("update")
      .with_registry_updates(json!({"react": ["18.2.0", "18.2.5", "18.4.0", "19.1.0"]}))
      .run()
      .await;
    let mut entries: Vec<String> = judged(&ctx)
      .into_iter()
      .filter(|(place, _, _)| place.starts_with("/catalog"))
      .map(|(_, status, _)| status.rsplit(' ').next().unwrap().to_string())
      .collect();
    entries.sort();
    assert_eq!(entries, expected, "{specifiers:?}");
  }
}

fn same_minor_of_prod() -> Value {
  json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "policy": "sameMinor"})
}

/// The group cannot change entries it does not hold, so what reads them is
/// what has to be told.
#[tokio::test]
async fn catalogs_outside_the_group_naming_different_minors_are_reported() {
  assert_found(
    SPLIT,
    &[same_minor_of_prod()],
    &packages(&["catalog:", "catalog:next"]),
    &[
      "/catalog 18.2.0 IsCatalogDefinition 18.2.0",
      "/catalogs/next 18.3.0 IsCatalogDefinition 18.3.0",
      "a catalog: SameMinorCatalogsDisagree catalog:",
      "b catalog:next SameMinorCatalogsDisagree catalog:next",
    ],
  )
  .await;
}

#[tokio::test]
async fn prefer_version_reports_only_what_reads_another_minor_than_the_one_picked() {
  let prod = json!({"dependencies": ["react"], "dependencyTypes": ["prod"], "policy": "sameMinor", "preferVersion": "highestSemver"});
  assert_found(
    SPLIT,
    &[prod],
    &packages(&["catalog:", "catalog:next"]),
    &[
      "/catalog 18.2.0 IsCatalogDefinition 18.2.0",
      "/catalogs/next 18.3.0 IsCatalogDefinition 18.3.0",
      "a catalog: SameMinorCatalogsDisagree 18.3.0",
      "b catalog:next IsCatalog catalog:next",
    ],
  )
  .await;
}

#[tokio::test]
async fn a_local_package_outranks_an_entry_outside_the_group() {
  let mut all = packages(&["catalog:"]);
  all.push(json!({"name": "react", "version": "18.1.0"}));
  let prod_and_local = json!({"dependencies": ["react"], "dependencyTypes": ["prod", "local"], "policy": "sameMinor"});
  assert_found(
    ONE,
    &[prod_and_local],
    &all,
    &[
      "/catalog 18.2.0 IsCatalogDefinition 18.2.0",
      "a catalog: DiffersToLocalMinor ~18.1.0",
    ],
  )
  .await;
}

/// The group which holds the entry may be one whose own `update` raises it.
#[tokio::test]
async fn update_holds_an_entry_to_its_minor_whichever_group_holds_it() {
  let range_only = json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"], "policy": "semverRangeOnly"});
  let ctx = project(ONE, &[range_only, same_minor_of_prod()], &packages(&["catalog:", "18.2.0"]))
    .with_subcommand("update")
    .with_registry_updates(json!({"react": ["18.2.0", "18.2.5", "19.1.0"]}))
    .run()
    .await;
  let entry = judged(&ctx)
    .into_iter()
    .find(|(place, _, _)| place.starts_with("/catalog"))
    .unwrap();
  assert_eq!(entry.1, "DiffersToNpmRegistry 18.2.5");
}

/// `sameMinor` never moves a version across a major, so nor may it point a
/// `catalog:` of another major at the local package's.
#[tokio::test]
async fn an_entry_outside_the_group_of_another_major_than_the_local_package_is_left() {
  let prod_and_local = json!({"dependencies": ["react"], "dependencyTypes": ["prod", "local"], "policy": "sameMinor"});
  let mut all = packages(&["catalog:"]);
  all.push(json!({"name": "react", "version": "19.1.0"}));
  assert_found(
    ONE,
    &[prod_and_local],
    &all,
    &[
      "/catalog 18.2.0 IsCatalogDefinition 18.2.0",
      "a catalog: SameMinorHasMajorMismatch catalog:",
    ],
  )
  .await;
}

/// Moving the `catalog:` would leave a version beside one of another major.
#[tokio::test]
async fn nothing_reading_an_entry_outside_the_group_moves_while_majors_differ() {
  let prod_and_local = json!({"dependencies": ["react"], "dependencyTypes": ["prod", "local"], "policy": "sameMinor"});
  let mut all = packages(&["catalog:", "19.0.0"]);
  all.push(json!({"name": "react", "version": "18.1.0"}));
  assert_found(
    ONE,
    &[prod_and_local],
    &all,
    &[
      "/catalog 18.2.0 IsCatalogDefinition 18.2.0",
      "a catalog: SameMinorHasMajorMismatch catalog:",
      "b 19.0.0 SameMinorHasMajorMismatch 19.0.0",
    ],
  )
  .await;
}
