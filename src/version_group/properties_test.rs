//! What every version group should do with any instances at all, checked
//! on every small set of a few instances and on sets made at random.
//!
//! - The packages can be read in any order.
//! - Every instance is judged.
//! - What `fix` would change is a change.
//! - Once `fix` has run, `lint` finds nothing at fault which it did not first
//!   show as something `fix` cannot mend.

use {
  crate::{
    catalog_name::CatalogName,
    cli::UpdateTarget,
    instance::InstanceState,
    specifier::semver_range::SemverRange,
    test::{
      random::{Random, first_to_break},
      samples::{
        Judged, Project, Sample, consumer, faults_after_fix, faults_after_update, judged, local, samples, samples_held, samples_in_step,
        samples_in_step_held, samples_with_catalog_targets, samples_with_catalogs, samples_with_overrides, samples_with_snap_targets,
        samples_with_snap_targets_held, samples_with_update_groups, small_sets, target, universe,
      },
    },
  },
  serde_json::{Value, json},
};

const RUNS: u64 = 1000;

/// Which of the properties are checked.
#[derive(Clone, Copy)]
enum Checks {
  All,
  /// A run which looks for updates leaves an instance with none to take
  /// unjudged, and is not followed by `fix`.
  OrderOnly,
}

/// The first property `samples` break in `project`, with how.
async fn broken(samples: &[Sample], project: &Project, checks: Checks) -> Option<String> {
  let in_order: Vec<usize> = (0..samples.len()).collect();
  let found = judged(samples, &in_order, project).await;
  if let Some(by_order) = differs_by_order(samples, project, &found).await {
    return Some(by_order);
  }
  match checks {
    Checks::OrderOnly => None,
    Checks::All => one_unjudged(&found).or(broken_by_fix(samples, project, &found).await),
  }
}

/// Are the instances found to be something else when their packages are
/// read backwards or from the middle?
async fn differs_by_order(samples: &[Sample], project: &Project, found: &[Judged]) -> Option<String> {
  let backwards: Vec<usize> = (0..samples.len()).rev().collect();
  let mut from_the_middle: Vec<usize> = (0..samples.len()).collect();
  from_the_middle.rotate_left(samples.len() / 2);
  for order in [backwards, from_the_middle] {
    let found_otherwise = judged(samples, &order, project).await;
    if found != found_otherwise {
      return Some(format!("  in order   {found:?}\n  as {order:?} {found_otherwise:?}"));
    }
  }
  None
}

fn one_unjudged(found: &[Judged]) -> Option<String> {
  let unjudged = found.iter().find(|judged| judged.state == InstanceState::Unknown)?;
  Some(format!("  is not judged: {unjudged:?}"))
}

/// Would `fix` change an instance to what it already is, or does `lint`
/// find a new fault after one run of it?
async fn broken_by_fix(samples: &[Sample], project: &Project, found: &[Judged]) -> Option<String> {
  let is_padded = |judged: &&Judged| judged.expected.as_ref().is_some_and(|expected| expected.contains("999999"));
  if let Some(padded) = found.iter().find(is_padded) {
    return Some(format!("  would be written with syncpack's own padding: {padded:?}"));
  }
  let is_fixed_to_itself = |judged: &&Judged| judged.is_fixable() && judged.expected.as_ref() == Some(&judged.actual);
  if let Some(unchanged) = found.iter().find(is_fixed_to_itself) {
    return Some(format!("  would be fixed to what it is: {unchanged:?}"));
  }
  let faults = faults_after_fix(samples, project).await;
  (!faults.is_empty()).then(|| format!("  was    {found:?}\n  after fix: {faults:?}"))
}

async fn assert_holds_at_random(project: &Project, checks: Checks, make: impl Fn(&mut Random) -> Vec<Sample>) {
  let first = first_to_break(RUNS, make, async |made| broken(made, project, checks).await).await;
  assert!(first.is_none(), "{}", first.unwrap_or_default());
}

async fn assert_holds_on_small_sets(project: &Project, universe: &[Sample]) {
  for set in small_sets(universe) {
    let broken = broken(&set, project, Checks::All).await;
    assert!(broken.is_none(), "{set:?}\n{}", broken.unwrap_or_default());
  }
}

fn group(rule: Value) -> Project {
  let mut version_group = json!({"dependencies": ["foo"]});
  version_group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  Project {
    version_group: Some(version_group),
    ..foo_developed_elsewhere()
  }
}

fn preferred_semver_projects() -> Vec<Project> {
  let strict = Project {
    strict: true,
    ..group(json!({"preferVersion": "highestSemver"}))
  };
  vec![
    // Here `workspace:` names a package which is missing.
    Project::default(),
    foo_developed_elsewhere(),
    group(json!({"preferVersion": "highestSemver"})),
    group(json!({"preferVersion": "lowestSemver"})),
    strict,
  ]
}

fn same_minor_projects() -> Vec<Project> {
  vec![
    group(json!({"policy": "sameMinor"})),
    group(json!({"policy": "sameMinor", "preferVersion": "highestSemver"})),
    group(json!({"policy": "sameMinor", "preferVersion": "lowestSemver"})),
  ]
}

fn pinned_projects() -> Vec<Project> {
  let pins = ["1.1.0", "^2.0.0", "alpha", "workspace:*"];
  pins.iter().map(|pin| group(json!({"pinVersion": pin}))).collect()
}

fn snapped_to() -> Project {
  group(json!({"snapTo": ["target-9", "target-8"]}))
}

#[tokio::test]
async fn preferred_semver_holds_at_random() {
  for project in preferred_semver_projects() {
    assert_holds_at_random(&project, Checks::All, samples).await;
  }
}

#[tokio::test]
async fn preferred_semver_holds_on_small_sets() {
  for project in preferred_semver_projects() {
    assert_holds_on_small_sets(&project, &universe(&["alpha", "beta", "workspace:*"])).await;
  }
}

#[tokio::test]
async fn same_range_holds_at_random() {
  assert_holds_at_random(&group(json!({"policy": "sameRange"})), Checks::All, samples).await;
}

#[tokio::test]
async fn same_range_holds_on_small_sets() {
  assert_holds_on_small_sets(&group(json!({"policy": "sameRange"})), &universe(&["alpha", ">=1.0.0", "<2.0.0"])).await;
}

#[tokio::test]
async fn same_minor_holds_at_random() {
  for project in same_minor_projects() {
    assert_holds_at_random(&project, Checks::All, samples).await;
  }
}

#[tokio::test]
async fn same_minor_holds_on_small_sets() {
  for project in same_minor_projects() {
    assert_holds_on_small_sets(&project, &universe(&["alpha", "1.1.0", "~1.1.0"])).await;
  }
}

#[tokio::test]
async fn banned_holds_at_random() {
  assert_holds_at_random(&group(json!({"isBanned": true})), Checks::All, samples).await;
}

#[tokio::test]
async fn pinned_holds_at_random() {
  for project in pinned_projects() {
    assert_holds_at_random(&project, Checks::All, samples).await;
  }
}

#[tokio::test]
async fn pinned_holds_on_small_sets() {
  for project in pinned_projects() {
    assert_holds_on_small_sets(&project, &universe(&["alpha"])).await;
  }
}

#[tokio::test]
async fn semver_range_only_holds_at_random() {
  assert_holds_at_random(&group(json!({"policy": "semverRangeOnly"})), Checks::All, samples).await;
}

#[tokio::test]
async fn snapped_to_holds_at_random() {
  assert_holds_at_random(&snapped_to(), Checks::All, samples_with_snap_targets).await;
}

/// The targets are left to the default group, so `fix` can move them.
#[tokio::test]
async fn a_snap_target_judged_by_another_group_holds_at_random() {
  let followers = group(json!({"packages": ["pkg-*"], "snapTo": ["target-9", "target-8"]}));
  assert_holds_at_random(&followers, Checks::All, samples_with_snap_targets).await;
}

#[tokio::test]
async fn snapped_to_holds_on_small_sets() {
  let mut universe = universe(&["alpha"]);
  universe.extend([target("2.0.0", 0, false), target("^1.0.0", 0, false), target("1.0.0", 1, false)]);
  universe.extend([target("1.0.0", 0, true), target("^2.0.0", 1, true)]);
  assert_holds_on_small_sets(&snapped_to(), &universe).await;
}

fn react18() -> CatalogName {
  CatalogName::Named("react18".to_string())
}

/// A pnpm project whose catalogs define `foo` in each of `defining` and
/// another dependency in each of `others`.
fn with_catalogs(project: Project, defining: &[CatalogName], others: &[CatalogName]) -> Project {
  let of_foo = defining.iter().map(|name| (name.clone(), "foo", "1.0.0"));
  let of_another = others.iter().map(|name| (name.clone(), "bar", "1.0.0"));
  Project {
    catalogs: of_foo.chain(of_another).collect(),
    is_pnpm: true,
    ..project
  }
}

/// A catalog can't refer to a catalog, so a rule whose target does must leave
/// its entries as they are.
#[tokio::test]
async fn rules_aimed_at_a_catalog_hold_at_random() {
  let default = CatalogName::Default;
  for pin in ["catalog:", "catalog:react18"] {
    let project = with_catalogs(group(json!({"pinVersion": pin})), std::slice::from_ref(&default), &[]);
    assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
  }
  let snapped = with_catalogs(snapped_to(), &[default], &[]);
  assert_holds_at_random(&snapped, Checks::All, samples_with_catalog_targets).await;
}

/// `foo` can be in neither catalog, in either, or in both.
#[tokio::test]
async fn preferred_semver_holds_at_random_with_catalogs() {
  let default = CatalogName::Default;
  for defining in [vec![], vec![default.clone()], vec![react18()], vec![default, react18()]] {
    let project = with_catalogs(Project::default(), &defining, &[]);
    assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
  }
}

#[tokio::test]
async fn same_range_holds_at_random_with_catalogs() {
  let default = CatalogName::Default;
  for defining in [vec![], vec![default.clone()], vec![react18()], vec![default, react18()]] {
    let project = with_catalogs(group(json!({"policy": "sameRange"})), &defining, &[]);
    assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
  }
}

/// Whether or not the group holds the entries, and whether or not anything
/// reads them.
#[tokio::test]
async fn groups_which_leave_the_entries_to_another_hold_at_random() {
  let default = CatalogName::Default;
  let rules = [
    json!({"preferVersion": "highestSemver", "packages": ["pkg-*"]}),
    json!({"preferVersion": "lowestSemver", "packages": ["pkg-*"]}),
    json!({"policy": "sameRange", "packages": ["pkg-*"]}),
  ];
  for defining in [vec![default.clone()], vec![default, react18()]] {
    for rule in &rules {
      let project = with_catalogs(group(rule.clone()), &defining, &[]);
      assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
    }
  }
}

/// A catalog in use decides the minor, whether the group judges its entry or
/// leaves it to another.
#[tokio::test]
async fn same_minor_holds_at_random_with_catalogs() {
  let (default, react18) = (CatalogName::Default, react18());
  let entries = [
    vec![],
    vec![(default.clone(), "foo", "1.1.0")],
    vec![(default.clone(), "foo", "^1.1.0"), (react18.clone(), "foo", "1.1.0")],
    vec![(default, "foo", "1.1.0"), (react18, "foo", "2.0.0")],
  ];
  let groups = [
    json!({"policy": "sameMinor"}),
    json!({"policy": "sameMinor", "preferVersion": "highestSemver"}),
    json!({"policy": "sameMinor", "packages": ["pkg-*"]}),
  ];
  for catalogs in &entries {
    for rule in &groups {
      let project = Project {
        catalogs: catalogs.clone(),
        is_pnpm: true,
        ..group(rule.clone())
      };
      assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
    }
  }
}

/// The catalog definitions are judged with the rest, in one group.
#[tokio::test]
async fn catalog_definitions_in_a_semver_group_hold_at_random() {
  let default = CatalogName::Default;
  for prefer in ["highestSemver", "lowestSemver"] {
    for defining in [vec![default.clone()], vec![default.clone(), react18()]] {
      let project = with_catalogs(group(json!({"preferVersion": prefer})), &defining, &[]);
      assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
    }
  }
}

#[tokio::test]
async fn overrides_hold_at_random() {
  let mut projects = preferred_semver_projects();
  projects.extend(same_minor_projects());
  projects.push(group(json!({"policy": "sameRange"})));
  projects.push(group(json!({"pinVersion": "1.1.0"})));
  for project in projects {
    assert_holds_at_random(&project, Checks::All, samples_with_overrides).await;
  }
}

/// The policy which says every instance should use a catalog.
#[tokio::test]
async fn catalog_holds_at_random() {
  let (default, policy) = (CatalogName::Default, || group(json!({"policy": "catalog"})));
  let pnpm_projects = [
    (vec![], vec![]),
    (vec![default.clone()], vec![]),
    (vec![default.clone()], vec![react18()]),
    (vec![], vec![default.clone()]),
    (vec![], vec![react18()]),
    (vec![], vec![default.clone(), react18()]),
    (vec![default, react18()], vec![]),
  ];
  for (defining, others) in pnpm_projects {
    let project = with_catalogs(policy(), &defining, &others);
    assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
  }
  let old_pnpm = Project {
    has_old_pnpm: true,
    ..policy()
  };
  assert_holds_at_random(&old_pnpm, Checks::All, samples_with_catalogs).await;
  let npm = Project { is_npm: true, ..policy() };
  assert_holds_at_random(&npm, Checks::All, samples_with_catalogs).await;
}

/// Some instances are in a config dependency, which `fix` never writes.
#[tokio::test]
async fn config_dependency_entries_hold_at_random_with_semver_preferences() {
  let mut projects = preferred_semver_projects();
  projects.extend(same_minor_projects());
  for project in projects {
    assert_holds_at_random(&project, Checks::All, samples_held).await;
  }
}

#[tokio::test]
async fn config_dependency_entries_hold_at_random_with_other_rules() {
  let mut projects = pinned_projects();
  projects.push(group(json!({"policy": "sameRange"})));
  projects.push(group(json!({"isBanned": true})));
  projects.push(group(json!({"policy": "semverRangeOnly"})));
  for project in projects {
    assert_holds_at_random(&project, Checks::All, samples_held).await;
  }
}

#[tokio::test]
async fn config_dependency_entries_hold_at_random_when_snapping() {
  assert_holds_at_random(&snapped_to(), Checks::All, samples_with_snap_targets_held).await;
  let followers = group(json!({"packages": ["pkg-*", "node_modules/**"], "snapTo": ["target-9", "target-8"]}));
  assert_holds_at_random(&followers, Checks::All, samples_with_snap_targets_held).await;
}

/// With and without another catalog of the project's own to add to.
#[tokio::test]
async fn config_dependency_entries_hold_at_random_in_a_catalog_group() {
  let policy = || group(json!({"policy": "catalog"}));
  let beside_another = Project {
    catalogs: vec![(CatalogName::Named("local".to_string()), "bar", "1.0.0")],
    ..policy()
  };
  for project in [policy(), beside_another] {
    assert_holds_at_random(&project, Checks::All, samples_held).await;
  }
}

/// What is missing from a config dependency's catalog cannot be added to it.
#[tokio::test]
async fn a_catalog_a_config_dependency_owns_and_may_lack_the_dependency_holds_at_random() {
  for project in [
    group(json!({"policy": "catalog"})),
    group(json!({"preferVersion": "highestSemver"})),
  ] {
    let project = Project {
      default_catalog_is_held: true,
      ..project
    };
    assert_holds_at_random(&project, Checks::All, samples_held).await;
  }
}

const REGISTRY: [&str; 6] = ["1.0.0", "1.0.5", "1.1.0", "2.0.0", "2.2.2", "3.0.0"];

/// `project`, looking for updates. `foo` is not developed here, as the
/// registry is never asked about a package which is.
fn updating(project: Project, greatest_change: UpdateTarget) -> Project {
  Project {
    updating: Some((json!({"foo": REGISTRY}), greatest_change)),
    foo_is_developed_elsewhere: false,
    ..project
  }
}

/// Fail unless `update` offers something in one of these projects, or else
/// what is checked of it is checked of nothing.
async fn assert_updates_are_offered(project: &Project, make: fn(&mut Random) -> Vec<Sample>) {
  for seed in 0..RUNS {
    let made = make(&mut Random::seeded(seed));
    let in_order: Vec<usize> = (0..made.len()).collect();
    let found = judged(&made, &in_order, project).await;
    if found.iter().any(|instance| instance.state.is_outdated()) {
      return;
    }
  }
  panic!("no update was offered in any of {RUNS} projects");
}

/// In a run which looks for updates.
#[tokio::test]
async fn updates_are_found_in_any_order() {
  let rules = [json!({"preferVersion": "highestSemver"}), json!({"policy": "semverRangeOnly"})];
  for (rule, greatest_change) in rules
    .iter()
    .flat_map(|rule| [UpdateTarget::Latest, UpdateTarget::Minor, UpdateTarget::Patch].map(|change| (rule, change)))
  {
    let project = updating(group(rule.clone()), greatest_change);
    assert_updates_are_offered(&project, samples_with_update_groups).await;
    assert_holds_at_random(&project, Checks::OrderOnly, samples_with_update_groups).await;
  }
}

/// A project which passes `lint` still passes it after `update`.
#[tokio::test]
async fn update_keeps_a_valid_project_valid() {
  let in_step = |random: &mut Random| samples_in_step(random, false);
  let following = |random: &mut Random| samples_in_step(random, true);
  let rules = [
    (json!({"preferVersion": "highestSemver"}), in_step as fn(&mut Random) -> Vec<Sample>),
    (json!({"policy": "semverRangeOnly"}), in_step),
    (json!({"preferVersion": "highestSemver"}), samples_in_step_held),
    (json!({"policy": "semverRangeOnly"}), samples_in_step_held),
    // The targets are left to the group which `update` looks in.
    (json!({"packages": ["pkg-*"], "snapTo": ["target-9"]}), following),
  ];
  for (rule, make) in rules {
    let project = updating(group(rule), UpdateTarget::Latest);
    assert_updates_are_offered(&project, make).await;
    let first = first_to_break(RUNS, make, async |made| {
      let faults = faults_after_update(made, &project).await;
      (!faults.is_empty()).then(|| format!("  {made:?}\n  after update: {faults:?}"))
    })
    .await;
    assert!(first.is_none(), "{}", first.unwrap_or_default());
  }
}

// Flaws these properties found, each as the smallest project which showed it.

async fn assert_fix_settles(samples: &[Sample], project: &Project) {
  let in_order: Vec<usize> = (0..samples.len()).collect();
  let found = judged(samples, &in_order, project).await;
  let broken = broken_by_fix(samples, project, &found).await;
  assert!(broken.is_none(), "{}", broken.unwrap_or_default());
}

#[tokio::test]
async fn any_version_is_left_as_it_is() {
  for raw in ["*", "latest"] {
    assert_fix_settles(&[consumer(raw, None)], &Project::default()).await;
  }
}

#[tokio::test]
async fn a_semver_group_can_prefer_any_version() {
  assert_fix_settles(&[consumer("2.2.0", Some(SemverRange::Any))], &Project::default()).await;
  let follower = || consumer("2.2.0", Some(SemverRange::Any));
  assert_fix_settles(&[target("npm:foo@^1.1.0", 0, false), follower()], &snapped_to()).await;
  assert_fix_settles(&[target("1.1.0", 0, false), follower()], &snapped_to()).await;
  assert_fix_settles(&[local("2.2.1"), follower()], &Project::default()).await;
  let lowest = group(json!({"preferVersion": "lowestSemver"}));
  assert_fix_settles(&[consumer("1.0.0", None), follower()], &lowest).await;
}

#[tokio::test]
async fn a_snap_target_need_not_be_one_version() {
  for raw in [">=1.0.1 <3.0.0", "alpha"] {
    assert_fix_settles(&[target(raw, 0, false)], &snapped_to()).await;
  }
}

#[tokio::test]
async fn same_minor_settles_beside_a_semver_group() {
  let project = group(json!({"policy": "sameMinor"}));
  assert_fix_settles(&[consumer("2.0.0", Some(SemverRange::Lte))], &project).await;
}

#[tokio::test]
async fn same_minor_settles_a_short_version() {
  let project = group(json!({"policy": "sameMinor", "preferVersion": "lowestSemver"}));
  assert_fix_settles(&[consumer("^1", None), consumer("^1.1.0", None)], &project).await;
}

#[tokio::test]
async fn fix_settles_in_one_run_beside_a_semver_group() {
  let samples = [
    consumer("1.0.0", None),
    consumer("1.0.0", Some(SemverRange::Minor)),
    consumer("2.0.0", None),
  ];
  assert_fix_settles(&samples, &Project::default()).await;
  let older = consumer("~1.0", Some(SemverRange::Minor));
  assert_fix_settles(&[local("2.2.1"), older], &Project::default()).await;
  let follower = consumer("2.0", Some(SemverRange::Exact));
  assert_fix_settles(&[target("=2.2.0", 0, false), follower], &snapped_to()).await;
}

#[tokio::test]
async fn fix_settles_in_one_run_beside_a_range_without_the_version() {
  let samples = [consumer("<1.2.1", Some(SemverRange::Gt)), consumer("2.0.0", None)];
  assert_fix_settles(&samples, &Project::default()).await;
}

#[tokio::test]
async fn fix_settles_beside_a_workspace_version_in_a_star_semver_group() {
  let star = || consumer("workspace:^2.0.1", Some(SemverRange::Any));
  let project = foo_developed_elsewhere();
  assert_fix_settles(&[consumer("2.0.0", Some(SemverRange::Gt)), star()], &project).await;
  assert_fix_settles(&[consumer("2.0.1", Some(SemverRange::Lte)), star()], &project).await;
}

#[tokio::test]
async fn fix_settles_when_the_winning_workspace_version_becomes_any() {
  let samples = [
    consumer(">=2.1.1 <3.0.0", Some(SemverRange::Lte)),
    consumer("1.1.1", Some(SemverRange::Lte)),
    consumer("workspace:1.1.1", Some(SemverRange::Any)),
  ];
  assert_fix_settles(&samples, &foo_developed_elsewhere()).await;
}

#[tokio::test]
async fn fix_settles_when_another_instance_is_moved_onto_the_winning_workspace_version() {
  let samples = [
    consumer("1.2.1", Some(SemverRange::Lt)),
    consumer(">1.0.0", Some(SemverRange::Lte)),
    consumer("workspace:2.0.0", Some(SemverRange::Any)),
  ];
  assert_fix_settles(&samples, &foo_developed_elsewhere()).await;
}

/// `#semver:*` already allows any version and names none, so the `workspace:`
/// version must stay.
#[tokio::test]
async fn fix_settles_when_only_a_git_url_for_any_version_would_be_left_beside_it() {
  for policy in ["highestSemver", "lowestSemver"] {
    let samples = [
      consumer("workspace:^1.1.1", Some(SemverRange::Any)),
      consumer("github:a/foo#semver:*", Some(SemverRange::Any)),
    ];
    let project = Project {
      foo_is_developed_elsewhere: true,
      ..group(json!({"preferVersion": policy}))
    };
    assert_fix_settles(&samples, &project).await;
  }
}

#[tokio::test]
async fn fix_settles_when_only_a_workspace_version_in_a_star_semver_group_has_a_version() {
  let samples = [
    consumer("beta", Some(SemverRange::Lt)),
    consumer("workspace:1.1.0", Some(SemverRange::Any)),
  ];
  assert_fix_settles(&samples, &foo_developed_elsewhere()).await;
}

fn foo_developed_elsewhere() -> Project {
  Project {
    foo_is_developed_elsewhere: true,
    ..Project::default()
  }
}
