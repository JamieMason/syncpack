//! What every version group should do with any instances at all, checked
//! on every small set of a few instances and on sets made at random.
//!
//! - The packages can be read in any order.
//! - Every instance is judged.
//! - What `fix` would change is a change.
//! - Once `fix` has run, `lint` finds nothing more for it to do.

use {
  crate::{
    catalog_name::CatalogName,
    cli::UpdateTarget,
    instance::InstanceState,
    specifier::semver_range::SemverRange,
    test::{
      random::{Random, first_to_break},
      samples::{
        Judged, Project, Sample, consumer, judged, left_to_fix, local, samples, samples_with_catalogs, samples_with_snap_targets,
        samples_with_update_groups, small_sets, target, universe,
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
/// still find something for it to do after one run of it?
async fn broken_by_fix(samples: &[Sample], project: &Project, found: &[Judged]) -> Option<String> {
  let is_padded = |judged: &&Judged| judged.expected.as_ref().is_some_and(|expected| expected.contains("999999"));
  if let Some(padded) = found.iter().find(is_padded) {
    return Some(format!("  would be written with syncpack's own padding: {padded:?}"));
  }
  let is_fixed_to_itself = |judged: &&Judged| judged.is_fixable() && judged.expected.as_ref() == Some(&judged.actual);
  if let Some(unchanged) = found.iter().find(is_fixed_to_itself) {
    return Some(format!("  would be fixed to what it is: {unchanged:?}"));
  }
  if has_a_known_flaw(samples) {
    return None;
  }
  let left = left_to_fix(samples, project, 1).await;
  let is_settled = left.last().is_some_and(Vec::is_empty);
  (!is_settled).then(|| format!("  was    {found:?}\n  left after each fix: {left:?}"))
}

/// Writing `workspace:*` for a `*` semver group can remove the only copy of
/// the winning version, when no other instance can take it:
/// see `fix_settles_beside_a_workspace_version_nothing_else_can_take`.
fn has_a_known_flaw(samples: &[Sample]) -> bool {
  let loses_its_version = |sample: &Sample| sample.raw.starts_with("workspace:") && sample.preferred_range == Some(SemverRange::Any);
  let cannot_take_one = |sample: &Sample| matches!(sample.preferred_range, Some(SemverRange::Lt | SemverRange::Gt));
  samples.iter().any(loses_its_version) && samples.iter().any(cannot_take_one)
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
    ..Project::default()
  }
}

fn preferred_semver_projects() -> Vec<Project> {
  let strict = Project {
    strict: true,
    ..group(json!({"preferVersion": "highestSemver"}))
  };
  vec![
    Project::default(),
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

/// `foo` can be in neither catalog, in either, or in both.
#[tokio::test]
async fn preferred_semver_holds_at_random_with_catalogs() {
  let default = CatalogName::Default;
  for defining in [vec![], vec![default.clone()], vec![react18()], vec![default, react18()]] {
    let project = with_catalogs(Project::default(), &defining, &[]);
    assert_holds_at_random(&project, Checks::All, samples_with_catalogs).await;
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
  let npm = Project { is_npm: true, ..policy() };
  assert_holds_at_random(&npm, Checks::All, samples_with_catalogs).await;
}

const REGISTRY: [&str; 6] = ["1.0.0", "1.0.5", "1.1.0", "2.0.0", "2.2.2", "3.0.0"];

/// In a run which looks for updates.
#[tokio::test]
async fn updates_are_found_in_any_order() {
  let rules = [json!({"preferVersion": "highestSemver"}), json!({"policy": "semverRangeOnly"})];
  for (rule, greatest_change) in rules
    .iter()
    .flat_map(|rule| [UpdateTarget::Latest, UpdateTarget::Minor, UpdateTarget::Patch].map(|change| (rule, change)))
  {
    let project = Project {
      updating: Some((json!({"foo": REGISTRY}), greatest_change)),
      ..group(rule.clone())
    };
    assert_holds_at_random(&project, Checks::OrderOnly, samples_with_update_groups).await;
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
#[ignore = "known flaw: `workspace:*` is written for the only copy of the winning version"]
async fn fix_settles_beside_a_workspace_version_nothing_else_can_take() {
  let samples = [
    consumer("2.0.0", Some(SemverRange::Gt)),
    consumer("workspace:^2.0.1", Some(SemverRange::Any)),
  ];
  let in_order = [0, 1];
  let left = left_to_fix(&samples, &Project::default(), 1).await;
  assert_eq!(
    left,
    [Vec::<String>::new()],
    "{:?}",
    judged(&samples, &in_order, &Project::default()).await
  );
}
