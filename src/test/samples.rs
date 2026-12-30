//! Instances of one dependency, `foo`, described briefly, and what the rules
//! make of them in a project built for the purpose.
//!
//! For tests which check a property over many sets of instances: every small
//! set of a few, or sets made at random.

use {
  crate::{
    catalog_name::CatalogName,
    cli::UpdateTarget,
    context::Context,
    instance::{Instance, InstanceState, InvalidInstance},
    rcfile::update_group::UpdatePolicy,
    specifier::semver_range::SemverRange,
    test::{builder::TestBuilder, mock_disk::MockDiskIo, random::Random},
  },
  serde_json::{Value, json},
};

/// One instance of `foo`.
#[derive(Clone, Debug)]
pub struct Sample {
  /// Its specifier. For the local package, its version, which is missing
  /// when this is empty.
  pub raw: String,
  /// Is this the `version` of the package `foo` itself, developed here?
  pub is_local: bool,
  /// The semver range its semver group prefers, when it is in one.
  pub preferred_range: Option<SemverRange>,
  /// Where it is among the packages a `snapTo` group names, when it is in one.
  pub snap_place: Option<SnapPlace>,
  /// What its update group says of updates, when it is in one.
  pub update_policy: Option<UpdatePolicy>,
  /// How it overrides `foo`, when it is not a plain dependency of its package.
  pub overriding: Option<Override>,
  /// Where in a config dependency it is, when it is not in a package.
  pub held: Option<Held>,
}

/// A place a config dependency can hold `foo`. Each holds it once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
  Override,
  Catalog,
  React18Catalog,
}

const POLICY: &str = "@acme/policy";
const POLICY_DIR: &str = "node_modules/.pnpm-config/@acme/policy";

impl Held {
  /// What `include` delegates so that a config dependency can hold it.
  fn setting(self) -> &'static str {
    match self {
      Self::Override => "overrides",
      Self::Catalog => "catalog",
      Self::React18Catalog => "catalogs.react18",
    }
  }

  fn dependency_type(self) -> &'static str {
    match self {
      Self::Override => "pnpmOverrides",
      Self::Catalog => "pnpmCatalog",
      Self::React18Catalog => "pnpmCatalog:react18",
    }
  }

  /// The yaml which defines `name` there as `raw`.
  fn yaml(self, name: &str, raw: &str) -> String {
    match self {
      Self::Override => format!("overrides:\n  {name}: \"{raw}\"\n"),
      Self::Catalog => format!("catalog:\n  {name}: \"{raw}\"\n"),
      Self::React18Catalog => format!("catalogs:\n  react18:\n    {name}: \"{raw}\"\n"),
    }
  }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Override {
  /// An npm override of `foo` wherever it is, which version groups judge.
  Everywhere,
  /// A yarn resolution of `foo` under one parent, which is exempt from them.
  UnderAParent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapPlace {
  /// The place of its package among those to snap to. The package is
  /// named `target-{9 - package}`, so that the earliest is read last.
  pub package: usize,
  /// In its `devDependencies`, which syncpack reads first, or else in its
  /// `dependencies`.
  pub in_dev: bool,
}

pub fn consumer(raw: &str, preferred_range: Option<SemverRange>) -> Sample {
  Sample {
    raw: raw.to_string(),
    is_local: false,
    preferred_range,
    snap_place: None,
    update_policy: None,
    overriding: None,
    held: None,
  }
}

pub fn local(raw: &str) -> Sample {
  Sample {
    is_local: true,
    ..consumer(raw, None)
  }
}

pub fn target(raw: &str, package: usize, in_dev: bool) -> Sample {
  Sample {
    snap_place: Some(SnapPlace { package, in_dev }),
    ..consumer(raw, None)
  }
}

impl Sample {
  /// The package it is in, when its package is read at `place`. Packages
  /// are read in the order of their names.
  fn package_name(&self, place: usize) -> String {
    match (self.is_local, self.snap_place) {
      (true, _) => "foo".to_string(),
      (false, Some(place)) => format!("target-{}", 9 - place.package),
      (false, None) => format!("pkg-{place}"),
    }
  }

  fn property(&self) -> &'static str {
    match (self.overriding, self.snap_place) {
      (Some(Override::Everywhere), _) => "overrides",
      (Some(Override::UnderAParent), _) => "resolutions",
      (None, Some(SnapPlace { in_dev: true, .. })) => "devDependencies",
      _ => "dependencies",
    }
  }

  /// The key its specifier is written under.
  fn key(&self) -> &'static str {
    match self.overriding {
      Some(Override::UnderAParent) => "bar/foo",
      _ => "foo",
    }
  }

  fn dependency_type(&self) -> &'static str {
    if let Some(held) = self.held {
      return held.dependency_type();
    }
    match (self.is_local, self.property()) {
      (true, _) => "local",
      (false, "devDependencies") => "dev",
      (false, "dependencies") => "prod",
      (false, property) => property,
    }
  }

  fn package(&self, place: usize) -> Value {
    match (self.is_local, self.raw.as_str()) {
      (true, "") => json!({"name": "foo"}),
      (true, raw) => json!({"name": "foo", "version": raw}),
      (false, raw) => json!({"name": self.package_name(place), "version": "0.0.0", self.property(): {self.key(): raw}}),
    }
  }

  fn refers_to_a_catalog(&self) -> bool {
    self.raw.starts_with("catalog:")
  }
}

/// A few versions, each written with a few ranges, in and out of semver
/// groups, with `others` which are not semver and both kinds of local package.
pub fn universe(others: &[&str]) -> Vec<Sample> {
  let semver = ["1.0.0", "^1.0.0", "~1.0.0", "2.0.0", "^2.0.0"];
  let groups = [None, Some(SemverRange::Minor), Some(SemverRange::Exact)];
  let mut universe: Vec<Sample> = semver
    .iter()
    .flat_map(|raw| groups.iter().map(|group| consumer(raw, group.clone())))
    .collect();
  universe.extend(others.iter().map(|raw| consumer(raw, None)));
  universe.extend([local("2.0.0"), local("")]);
  universe
}

/// Every set of 1, 2 or 3 samples from `universe` which a project can
/// hold: one local package, and one instance in each place to snap to.
pub fn small_sets(universe: &[Sample]) -> Vec<Vec<Sample>> {
  let mut sets = vec![];
  for a in 0..universe.len() {
    sets.push(vec![a]);
    for b in a..universe.len() {
      sets.push(vec![a, b]);
      sets.extend((b..universe.len()).map(|c| vec![a, b, c]));
    }
  }
  let samples_of = |set: Vec<usize>| set.into_iter().map(|idx| universe[idx].clone()).collect::<Vec<_>>();
  sets.into_iter().map(samples_of).filter(|set| can_be_a_project(set)).collect()
}

fn can_be_a_project(samples: &[Sample]) -> bool {
  let places: Vec<SnapPlace> = samples.iter().filter_map(|sample| sample.snap_place).collect();
  let each_place_is_used_once = places.iter().enumerate().all(|(idx, place)| !places[..idx].contains(place));
  samples.iter().filter(|sample| sample.is_local).count() <= 1 && each_place_is_used_once
}

/// A version from a few, so that samples often agree.
fn version(random: &mut Random) -> String {
  format!("{}.{}.{}", 1 + random.below(2), random.below(3), random.below(2))
}

/// A specifier of any kind syncpack reads, most often a semver version.
fn specifier(random: &mut Random) -> String {
  let version = version(random);
  let (major, minor) = (1 + random.below(2), random.below(3));
  let range = random.pick(&["^", "~", ">=", ">", "<=", "<", "="]);
  match random.below(31) {
    28 => format!("github:a/foo#v{version}"),
    29 => format!("github:a/foo#semver:^{version}"),
    30 => "github:a/foo#semver:*".to_string(),
    24 => "link:../foo".to_string(),
    25 => "link:../bar".to_string(),
    26 => format!("npm:bar@{version}"),
    27 => format!("npm:bar@^{version}"),
    0 => "alpha".to_string(),
    1 => "beta".to_string(),
    2 => "*".to_string(),
    3 => "latest".to_string(),
    4 => format!("{major}"),
    5 => format!("{major}.{minor}"),
    6 => format!("^{major}"),
    7 => format!("~{major}.{minor}"),
    8 => format!("npm:foo@{version}"),
    9 => format!("npm:foo@^{version}"),
    10 => format!("workspace:{version}"),
    11 => format!("workspace:^{version}"),
    12 => format!("{version}-rc.1"),
    13 => format!(">={version} <3.0.0"),
    14..=18 => format!("{range}{version}"),
    _ => version,
  }
}

/// A sample in a package which is not developed here, in a semver group
/// more often than not.
fn any_consumer(random: &mut Random) -> Sample {
  use SemverRange::*;
  let exact_or_none = [None, None, None, Some(Exact)];
  let ranges = [Minor, Patch, Lt, Lte, Gt, Gte, Any].map(Some);
  let groups: Vec<Option<SemverRange>> = exact_or_none.into_iter().chain(ranges).collect();
  consumer(&specifier(random), random.pick(&groups))
}

/// Up to six samples: consumers, with the local package among them one
/// time in four. Its version is now and then missing.
pub fn samples(random: &mut Random) -> Vec<Sample> {
  let mut samples: Vec<Sample> = (0..1 + random.below(6)).map(|_| any_consumer(random)).collect();
  if random.one_in(4) {
    let place = random.below(samples.len() + 1);
    let version = if random.one_in(5) { String::new() } else { version(random) };
    samples.insert(place, local(&version));
  }
  samples
}

/// `samples`, where some refer to a catalog.
pub fn samples_with_catalogs(random: &mut Random) -> Vec<Sample> {
  let mut made = samples(random);
  for sample in made.iter_mut().filter(|sample| !sample.is_local) {
    match random.below(8) {
      0 | 1 => *sample = consumer("catalog:", None),
      2 => *sample = consumer("catalog:react18", None),
      _ => {}
    }
  }
  made
}

/// `samples_with_snap_targets`, where some targets use a catalog.
pub fn samples_with_catalog_targets(random: &mut Random) -> Vec<Sample> {
  let mut made = samples_with_snap_targets(random);
  for sample in made.iter_mut().filter(|sample| !sample.is_local) {
    if sample.snap_place.is_some() && random.one_in(2) {
      sample.raw = random.pick(&["catalog:", "catalog:react18"]).to_string();
      sample.preferred_range = None;
    } else if random.one_in(6) {
      sample.raw = "catalog:".to_string();
      sample.preferred_range = None;
    }
  }
  made
}

/// `samples`, where some are in an update group which skips them or limits
/// the change they take.
pub fn samples_with_update_groups(random: &mut Random) -> Vec<Sample> {
  use {UpdatePolicy::*, UpdateTarget::*};
  let policies = [None, None, Some(Skip), Some(UpTo(Latest)), Some(UpTo(Minor)), Some(UpTo(Patch))];
  let mut made = samples(random);
  for sample in made.iter_mut().filter(|sample| !sample.is_local) {
    sample.update_policy = random.pick(&policies);
  }
  made
}

/// `samples`, where some are in the first or second package to snap to.
pub fn samples_with_snap_targets(random: &mut Random) -> Vec<Sample> {
  let mut made = samples(random);
  let mut places = vec![];
  for sample in made.iter_mut().filter(|sample| !sample.is_local) {
    let place = SnapPlace {
      package: random.below(2),
      in_dev: random.one_in(2),
    };
    if random.one_in(3) && !places.contains(&place) {
      places.push(place);
      sample.snap_place = Some(place);
      // A target can leave the version out, which no range can be written on.
      if sample.raw.starts_with("workspace:") && random.one_in(2) {
        sample.raw = random.pick(&["workspace:*", "workspace:^", "workspace:~"]).to_string();
      }
    }
  }
  made
}

/// Two to four consumers on one version, each written as its semver group
/// asks, so that `lint` passes more often than not, and some of them in update
/// groups or overrides. With `snapping`, one of them is the package to snap to.
pub fn samples_in_step(random: &mut Random, snapping: bool) -> Vec<Sample> {
  use {
    SemverRange::{Exact, Gte, Lte, Minor, Patch},
    UpdatePolicy::{Skip, UpTo},
  };
  let version = version(random);
  let up_to = |target| Some(UpTo(target));
  let policies = [None, None, None, Some(Skip), up_to(UpdateTarget::Minor), up_to(UpdateTarget::Patch)];
  let groups = [None, None, None, Some(Exact), Some(Minor), Some(Patch), Some(Gte), Some(Lte)];
  let overrides = [None, None, None, None, Some(Override::Everywhere), Some(Override::UnderAParent)];
  let mut made: Vec<Sample> = (0..2 + random.below(3))
    .map(|_| {
      let group: Option<SemverRange> = random.pick(&groups);
      let range = group.as_ref().map(SemverRange::unwrap).unwrap_or_default();
      Sample {
        update_policy: random.pick(&policies),
        overriding: random.pick(&overrides),
        ..consumer(&format!("{range}{version}"), group)
      }
    })
    .collect();
  if snapping {
    made[0] = Sample {
      update_policy: made[0].update_policy.clone(),
      ..target(&version, 0, false)
    };
    // The target can list it twice, when one of the two can be updated alone.
    if random.one_in(2) {
      made[1] = Sample {
        update_policy: made[1].update_policy.clone(),
        ..target(&version, 0, true)
      };
    }
  }
  made
}

/// `samples`, where some are overrides of each kind.
pub fn samples_with_overrides(random: &mut Random) -> Vec<Sample> {
  let kinds = [None, None, Some(Override::Everywhere), Some(Override::UnderAParent)];
  let mut made = samples(random);
  for sample in made.iter_mut().filter(|sample| !sample.is_local) {
    sample.overriding = random.pick(&kinds);
  }
  made
}

/// `made`, where a config dependency now holds some of the samples.
fn held_by_a_config_dependency(random: &mut Random, mut made: Vec<Sample>) -> Vec<Sample> {
  // A yarn project has no config dependencies
  if made.iter().any(|sample| sample.overriding == Some(Override::UnderAParent)) {
    return made;
  }
  for held in [Held::Override, Held::Catalog, Held::React18Catalog] {
    let can_move: Vec<usize> = (0..made.len())
      .filter(|&idx| {
        let sample = &made[idx];
        let can_be_defined_there = held == Held::Override || !sample.refers_to_a_catalog();
        !sample.is_local && sample.snap_place.is_none() && sample.held.is_none() && can_be_defined_there
      })
      .collect();
    if random.one_in(2) && !can_move.is_empty() {
      let sample = &mut made[random.pick(&can_move)];
      sample.held = Some(held);
      sample.overriding = None;
    }
  }
  made
}

/// `samples_with_catalogs`, where a config dependency holds some of them.
pub fn samples_held(random: &mut Random) -> Vec<Sample> {
  let made = samples_with_catalogs(random);
  held_by_a_config_dependency(random, made)
}

/// `samples_with_snap_targets`, where a config dependency holds some of those
/// which are not targets.
pub fn samples_with_snap_targets_held(random: &mut Random) -> Vec<Sample> {
  let made = samples_with_snap_targets(random);
  held_by_a_config_dependency(random, made)
}

/// `samples_in_step`, where a config dependency holds some of them.
pub fn samples_in_step_held(random: &mut Random) -> Vec<Sample> {
  let made = samples_in_step(random, false);
  held_by_a_config_dependency(random, made)
}

/// The project the samples are put in, beside the packages which hold them.
#[derive(Clone, Default)]
pub struct Project {
  pub version_group: Option<Value>,
  /// What the registry has and the greatest change to take, in a run which
  /// looks for updates.
  pub updating: Option<(Value, UpdateTarget)>,
  /// The catalogs of a pnpm project: each defines a dependency as a specifier.
  pub catalogs: Vec<(CatalogName, &'static str, &'static str)>,
  /// A package manager which has no catalogs and cannot be given one.
  pub is_npm: bool,
  /// A pnpm project, even when it has no catalog and nothing refers to one.
  pub is_pnpm: bool,
  /// A config dependency owns the default catalog, which may lack `foo`.
  pub default_catalog_is_held: bool,
  /// Its pnpm cannot install `workspace:`, `file:` or `link:` from a catalog.
  pub has_old_pnpm: bool,
  /// Must a `workspace:` specifier have the version of the local package?
  pub strict: bool,
  /// Is `foo` developed here, its own version outside the version group, when
  /// no sample is that version? Or else a `workspace:` specifier is reported,
  /// and no rule is put to it.
  pub foo_is_developed_elsewhere: bool,
}

/// What the rules made of one sample.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
  pub state: InstanceState,
  pub actual: String,
  /// The specifier it should have, when the rules name one.
  pub expected: Option<String>,
}

impl Judged {
  pub fn is_fixable(&self) -> bool {
    is_fixable(&self.state)
  }
}

fn is_fixable(state: &InstanceState) -> bool {
  matches!(state, InstanceState::Invalid(InvalidInstance::Fixable(_)))
}

/// What the rules make of each of `samples` in `project`, when their
/// packages are read in the order of `order`.
pub async fn judged(samples: &[Sample], order: &[usize], project: &Project) -> Vec<Judged> {
  let ctx = builder(samples, order, project).run().await;
  let judged_at = |(idx, sample): (usize, &Sample)| {
    let place = order
      .iter()
      .position(|of| *of == idx)
      .expect("every sample has a place in the order");
    let instance = instance_of(&ctx, sample, place);
    Judged {
      state: instance.state.borrow().clone(),
      actual: instance.descriptor.specifier.get_raw().to_string(),
      expected: instance
        .expected_specifier
        .borrow()
        .as_ref()
        .map(|expected| expected.get_raw().to_string()),
    }
  };
  samples.iter().enumerate().map(judged_at).collect()
}

/// The instances which `lint` finds at fault after one `fix` of `samples` in
/// `project`, other than those it first showed as ones `fix` cannot mend.
pub async fn faults_after_fix(samples: &[Sample], project: &Project) -> Vec<String> {
  let in_order: Vec<usize> = (0..samples.len()).collect();
  let new = || builder(samples, &in_order, project);
  let before = new().run().await;
  let cannot_be_mended: Vec<&String> = before
    .instances
    .iter()
    .filter(|instance| !instance.state.borrow().is_valid() && !is_fixable(&instance.state.borrow()))
    .map(|instance| &instance.id)
    .collect();
  let mut disk = new().with_subcommand("fix").run_command().await.disk;
  let written_elsewhere: Vec<String> = written_config_dependency_files(&disk).collect();
  disk.keep_writes();
  let after = new().run_on(&disk).await;
  let lost_to_a_catalog = after
    .instances
    .iter()
    .filter(|instance| instance.is_catalog_instance() && instance.descriptor.specifier.is_catalog())
    .map(|instance| {
      format!(
        "the catalog now says {} in {}",
        instance.descriptor.specifier.get_raw(),
        instance.id
      )
    });
  after
    .instances
    .iter()
    .filter(|instance| {
      let state = instance.state.borrow();
      // One which could not be mended must not have become something a second
      // `fix` would write.
      !state.is_valid() && (is_fixable(&state) || !cannot_be_mended.contains(&&instance.id))
    })
    .map(|instance| {
      let status = instance.state.borrow().get_name();
      format!("{status} {} in {}", instance.descriptor.specifier.get_raw(), instance.id)
    })
    .chain(lost_to_a_catalog)
    .chain(written_elsewhere)
    .collect()
}

/// The instances which `lint` finds at fault after `update` has taken all it
/// offers, when it found no fault in the project before. Nothing when it did.
pub async fn faults_after_update(samples: &[Sample], project: &Project) -> Vec<String> {
  let in_order: Vec<usize> = (0..samples.len()).collect();
  let without_updates = Project {
    updating: None,
    ..project.clone()
  };
  let lint = || builder(samples, &in_order, &without_updates);
  if lint()
    .run()
    .await
    .instances
    .iter()
    .any(|instance| !instance.state.borrow().is_valid())
  {
    return vec![];
  }
  let mut disk = builder(samples, &in_order, project).run_command().await.disk;
  let written_elsewhere: Vec<String> = written_config_dependency_files(&disk).collect();
  disk.keep_writes();
  let after = lint().run_on(&disk).await;
  after
    .instances
    .iter()
    .filter(|instance| !instance.state.borrow().is_valid())
    .map(|instance| {
      let status = instance.state.borrow().get_name();
      format!("{status} {} in {}", instance.descriptor.specifier.get_raw(), instance.id)
    })
    .chain(written_elsewhere)
    .collect()
}

fn instance_of<'a>(ctx: &'a Context, sample: &Sample, place: usize) -> &'a Instance {
  let is_this_one = |instance: &&Instance| {
    let source = ctx.sources.all[instance.source_idx().0].name();
    let is_where_it_was_put = match sample.held {
      Some(_) => source == POLICY_DIR,
      None => instance.catalog_name().is_none() && source == sample.package_name(place),
    };
    &*instance.descriptor.internal_name == "foo"
      && is_where_it_was_put
      && instance.descriptor.dependency_type.name == sample.dependency_type()
  };
  let ids = || ctx.instances.iter().map(|instance| &instance.id).collect::<Vec<_>>();
  let found = ctx.instances.iter().find(is_this_one);
  found.unwrap_or_else(|| panic!("no instance for {sample:?} among {:?}", ids()))
}

/// `project`, with the package of each sample, read in the order of `order`.
fn builder(samples: &[Sample], order: &[usize], project: &Project) -> TestBuilder {
  let mut builder = with_package_manager(TestBuilder::new().with_strict(project.strict), samples, project);
  let mut packages: Vec<(String, Value)> = vec![];
  for (place, sample) in order.iter().map(|idx| &samples[*idx]).enumerate() {
    let (name, package) = (sample.package_name(place), sample.package(place));
    if sample.held.is_some() {
      builder = in_its_groups(builder, sample, POLICY_DIR);
      continue;
    }
    match packages.iter_mut().find(|(existing, _)| *existing == name) {
      Some((_, existing)) => existing[sample.property()] = package[sample.property()].clone(),
      None => packages.push((name.clone(), package)),
    }
    builder = in_its_groups(builder, sample, &name);
  }
  if let Some((updates, target)) = &project.updating {
    // The registry is only asked about a dependency by an instance which can
    // be updated, so one in a version group of its own always asks.
    let bystander = json!({"name": "bystander", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}});
    packages.push(("bystander".to_string(), bystander));
    builder = builder
      .with_registry_updates(updates.clone())
      .with_update_target(*target)
      .with_version_group(json!({"packages": ["bystander"], "preferVersion": "highestSemver"}));
  }
  let mut version_group = project.version_group.clone();
  if project.foo_is_developed_elsewhere && !samples.iter().any(|sample| sample.is_local) {
    packages.push(("foo".to_string(), json!({"name": "foo", "version": "1.0.0"})));
    let group = version_group.get_or_insert_with(|| json!({"dependencies": ["foo"]}));
    group["dependencyTypes"] = json!(["!local"]);
  }
  builder = builder.with_packages(packages.into_iter().map(|(_, package)| package).collect());
  match version_group {
    Some(version_group) => builder.with_version_group(version_group),
    None => builder,
  }
}

fn with_package_manager(builder: TestBuilder, samples: &[Sample], project: &Project) -> TestBuilder {
  let uses_pnpm = project.is_pnpm
    || project.default_catalog_is_held
    || !project.catalogs.is_empty()
    || samples.iter().any(|sample| sample.refers_to_a_catalog() || sample.held.is_some());
  if samples.iter().any(|sample| sample.overriding == Some(Override::UnderAParent)) {
    builder.with_yarn_package_manager()
  } else if project.is_npm {
    builder.with_npm_package_manager()
  } else if uses_pnpm {
    let release = if project.has_old_pnpm { "pnpm@10.0.0" } else { "pnpm@12.6.0" };
    let builder = builder.with_pnpm_package_manager().with_package_manager_field(release);
    with_workspace_file(builder, samples, project)
  } else {
    builder
  }
}

/// The pnpm workspace file, and the config dependency which holds any sample.
fn with_workspace_file(builder: TestBuilder, samples: &[Sample], project: &Project) -> TestBuilder {
  let catalogs = catalogs_yaml(&project.catalogs);
  let mut held: Vec<(Held, String)> = samples
    .iter()
    .filter_map(|sample| sample.held.map(|held| (held, held.yaml("foo", &sample.raw))))
    .collect();
  if project.default_catalog_is_held && !held.iter().any(|(held, _)| *held == Held::Catalog) {
    held.push((Held::Catalog, Held::Catalog.yaml("bar", "1.0.0")));
  }
  if held.is_empty() {
    return builder.with_pnpm_catalogs(&catalogs);
  }
  let delegated: Vec<&str> = held.iter().map(|(held, _)| held.setting()).collect();
  let root = format!(
    "configDependencies:\n  '{POLICY}': 3.1.0\ninclude:\n  '{POLICY}': [{}]\n{catalogs}",
    delegated.join(", ")
  );
  let config: String = held.into_iter().map(|(_, yaml)| yaml).collect();
  builder.with_pnpm_catalogs(&root).with_config_dependency(POLICY, &config)
}

/// The files of the config dependency which `disk` was written to.
fn written_config_dependency_files(disk: &MockDiskIo) -> impl Iterator<Item = String> + '_ {
  ["package.json", "config.yaml"]
    .into_iter()
    .map(|name| format!("{POLICY_DIR}/{name}"))
    .filter(|path| disk.written_text(&disk.root().join(path)).is_some())
    .map(|path| format!("{path} was written"))
}

/// The semver group and update group of `sample`, which is in `package`. Each
/// is for its dependency type alone, as a package can hold a second sample.
fn in_its_groups(mut builder: TestBuilder, sample: &Sample, package: &str) -> TestBuilder {
  if let Some(policy) = &sample.update_policy {
    let policy = match policy {
      UpdatePolicy::Skip => json!({"isIgnored": true}),
      UpdatePolicy::UpTo(UpdateTarget::Latest) => json!({"target": "latest"}),
      UpdatePolicy::UpTo(UpdateTarget::Minor) => json!({"target": "minor"}),
      UpdatePolicy::UpTo(UpdateTarget::Patch) => json!({"target": "patch"}),
    };
    let mut group = json!({"packages": [package], "dependencies": ["foo"], "dependencyTypes": [sample.dependency_type()]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    builder = builder.with_update_group(group);
  }
  if let Some(range) = &sample.preferred_range {
    let group =
      json!({"packages": [package], "dependencies": ["foo"], "dependencyTypes": [sample.dependency_type()], "range": range.unwrap()});
    builder = builder.with_semver_group(group);
  }
  builder
}

/// The catalogs of a pnpm workspace file.
fn catalogs_yaml(definitions: &[(CatalogName, &str, &str)]) -> String {
  let in_default: Vec<String> = definitions
    .iter()
    .filter(|(catalog, ..)| *catalog == CatalogName::Default)
    .map(|(_, dependency, raw)| format!("  {dependency}: \"{raw}\"\n"))
    .collect();
  let in_named: Vec<String> = definitions
    .iter()
    .filter_map(|(catalog, dependency, raw)| match catalog {
      CatalogName::Default => None,
      CatalogName::Named(name) => Some(format!("  {name}:\n    {dependency}: \"{raw}\"\n")),
    })
    .collect();
  let section = |title: &str, lines: Vec<String>| match lines.is_empty() {
    true => String::new(),
    false => format!("{title}:\n{}", lines.concat()),
  };
  format!("{}{}", section("catalog", in_default), section("catalogs", in_named))
}
