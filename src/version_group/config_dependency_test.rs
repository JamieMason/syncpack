//! What a config dependency holds is judged as it would be in a local included
//! file, but `fix` never writes it.

use {
  crate::{context::Context, test::builder::TestBuilder},
  serde_json::{Value, json},
};

const POLICY_FILE: &str = "node_modules/.pnpm-config/@acme/policy";

/// A project whose `entries` come from a config dependency, or from a local
/// included file holding the same yaml.
struct Project {
  entries: &'static str,
  packages: Vec<Value>,
  version_group: Value,
  semver_groups: Vec<Value>,
  /// The setting a custom type named `trusted` reads
  custom_setting: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum Holder {
  LocalFile,
  ConfigDependency,
}

impl Project {
  fn new(entries: &'static str, packages: Vec<Value>, version_group: Value) -> Self {
    Self {
      entries,
      packages,
      version_group,
      semver_groups: vec![],
      custom_setting: None,
    }
  }

  fn with_semver_group(mut self, group: Value) -> Self {
    self.semver_groups.push(group);
    self
  }

  fn with_custom_type_on(mut self, setting: &'static str) -> Self {
    self.custom_setting = Some(setting);
    self
  }

  fn builder(&self, holder: Holder) -> TestBuilder {
    let delegated = match self.custom_setting {
      Some(setting) => format!("[{setting}]"),
      None => "[catalogs, overrides]".to_string(),
    };
    let builder = match holder {
      Holder::LocalFile => TestBuilder::new()
        .with_pnpm_catalogs(&format!("include:\n  ./policy.yaml: {delegated}\n"))
        .with_text_file("policy.yaml", self.entries),
      Holder::ConfigDependency => TestBuilder::new()
        .with_pnpm_catalogs(&format!(
          "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': {delegated}\n"
        ))
        .with_config_dependency("@acme/policy", self.entries),
    };
    let builder = builder
      .with_packages(self.packages.clone())
      .with_version_group(self.version_group.clone());
    let builder = self
      .semver_groups
      .iter()
      .fold(builder, |builder, group| builder.with_semver_group(group.clone()));
    match self.custom_setting {
      Some(setting) => builder.with_config(json!({
        "customTypes": {"trusted": {"strategy": "versionsByName", "path": setting, "source": "PnpmWorkspace"}}
      })),
      None => builder,
    }
  }

  /// Each instance of `react`, as `package: status expected`, with the file
  /// an entry came from named `policy`.
  async fn lint_and_fix(&self, holder: Holder) -> (Vec<String>, Vec<String>) {
    let cycle = TestBuilder::run_fix_cycle(|| self.builder(holder)).await;
    assert!(!cycle.second_fix_wrote, "a second fix wrote something");
    (describe(&cycle.before), describe(&cycle.after))
  }

  async fn assert_fix_leaves_the_config_dependency_alone(&self) {
    let run = self.builder(Holder::ConfigDependency).with_subcommand("fix").run_command().await;
    for name in ["config.yaml", "package.json"] {
      let path = run.disk.root().join(POLICY_FILE).join(name);
      assert_eq!(run.disk.written_text(&path), None, "fix wrote {name}");
    }
  }
}

fn describe(ctx: &Context) -> Vec<String> {
  let mut lines: Vec<String> = ctx
    .instances
    .iter()
    .filter(|instance| &*instance.descriptor.name == "react" && !instance.is_local_instance)
    .map(|instance| {
      let holder = if instance.id.contains("policy") {
        "policy".to_string()
      } else {
        instance.id.rsplit(' ').next().unwrap_or_default().to_string()
      };
      let state = instance.state.borrow().get_name();
      let expected = instance.expected_specifier.borrow().as_ref().map(|s| s.get_raw().to_string());
      format!("{holder}: {state} {}", expected.unwrap_or_default())
    })
    .collect();
  lines.sort();
  lines
}

fn package(name: &str, react: &str) -> Value {
  json!({"name": name, "version": "1.0.0", "dependencies": {"react": react}})
}

/// Lint the project held both ways, and check what `fix` leaves of each.
async fn assert_parity(project: Project, local: &[&str], config: &[&str]) {
  let (local_before, _) = project.lint_and_fix(Holder::LocalFile).await;
  assert_eq!(local_before, local, "held by a local file");
  let (config_before, config_after) = project.lint_and_fix(Holder::ConfigDependency).await;
  assert_eq!(config_before, config, "held by a config dependency");
  project.assert_fix_leaves_the_config_dependency_alone().await;
  // What `fix` left is what the first lint showed it could not write
  let entry = |lines: &[String]| -> Vec<String> { lines.iter().filter(|line| line.starts_with("policy")).cloned().collect() };
  assert_eq!(entry(&config_after), entry(&config_before), "the entry after fix");
  assert!(
    config_after
      .iter()
      .filter(|line| !line.starts_with("policy"))
      .all(|line| is_settled(line)),
    "{config_after:?}"
  );
}

/// Valid, or something no `fix` will change.
fn is_settled(line: &str) -> bool {
  let status = line.split(' ').nth(1).unwrap_or_default();
  status.starts_with("Is") && status != "IsBanned"
    || status.starts_with("Satisfies")
    || status.starts_with("Matches")
    || status.starts_with("MissingFromConfigDependencyCatalog")
    || status.starts_with("DependsOn")
}

fn override_of(version: &str) -> &'static str {
  Box::leak(format!("overrides:\n  react: {version}\n").into_boxed_str())
}

fn catalog_of(version: &str) -> &'static str {
  Box::leak(format!("catalogs:\n  shared:\n    react: {version}\n").into_boxed_str())
}

#[tokio::test]
async fn pinned() {
  let project = Project::new(
    catalog_of("17.0.0"),
    vec![package("a", "17.0.0")],
    json!({"dependencies": ["react"], "pinVersion": "18.2.0"}),
  );
  assert_parity(
    project,
    &["a: DiffersToPin 18.2.0", "policy: DiffersToPin 18.2.0"],
    &["a: DiffersToPin 18.2.0", "policy: DiffersToPinInConfigDependency 18.2.0"],
  )
  .await;
}

#[tokio::test]
async fn banned() {
  let project = Project::new(
    override_of("17.0.0"),
    vec![package("a", "17.0.0")],
    json!({"dependencies": ["react"], "isBanned": true}),
  );
  assert_parity(
    project,
    &["a: IsBanned ", "policy: IsBanned "],
    &["a: IsBanned ", "policy: IsBannedInConfigDependency "],
  )
  .await;
}

#[tokio::test]
async fn snapped_to() {
  let project = Project::new(
    override_of("17.0.0"),
    vec![package("leader", "18.2.0"), package("follower", "17.0.0")],
    json!({"dependencies": ["react"], "snapTo": ["leader"]}),
  );
  assert_parity(
    project,
    &[
      "follower: DiffersToSnapTarget 18.2.0",
      "leader: IsIdenticalToSnapTarget 18.2.0",
      "policy: DiffersToSnapTarget 18.2.0",
    ],
    &[
      "follower: DiffersToSnapTarget 18.2.0",
      "leader: IsIdenticalToSnapTarget 18.2.0",
      "policy: DiffersToSnapTargetInConfigDependency 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn a_snap_target_which_uses_the_catalog_of_a_config_dependency() {
  let project = Project::new(
    catalog_of("18.2.0"),
    vec![package("leader", "catalog:shared"), package("follower", "17.0.0")],
    json!({"dependencies": ["react"], "snapTo": ["leader"]}),
  );
  let both = [
    "follower: DiffersToSnapTarget catalog:shared",
    "leader: IsIdenticalToSnapTarget catalog:shared",
    "policy: IsCatalogDefinition 18.2.0",
  ];
  assert_parity(project, &both, &both).await;
}

/// Nothing can move the entry, so `*` would leave no instance with a version.
#[tokio::test]
async fn a_star_semver_group_keeps_the_only_version_beside_an_entry_fix_cannot_write() {
  let project = Project::new(
    override_of("link:../bar"),
    vec![package("a", "github:a/foo#v2.2.0")],
    json!({"dependencies": ["react"]}),
  )
  .with_semver_group(json!({"dependencyTypes": ["prod"], "range": "*"}));
  assert_parity(
    project,
    &[
      "a: SemverRangeMismatch github:a/foo#semver:*",
      "policy: DiffersToHighestOrLowestSemver github:a/foo#v2.2.0",
    ],
    &[
      "a: IsHighestOrLowestSemverOverSemverRange github:a/foo#v2.2.0",
      "policy: DiffersToHighestOrLowestSemverInConfigDependency github:a/foo#v2.2.0",
    ],
  )
  .await;
}

/// The other instance takes its range only if the entry can take its own.
#[tokio::test]
async fn same_range_leaves_an_instance_which_would_stop_satisfying_an_entry_fix_cannot_write() {
  let project = Project::new(
    catalog_of("\"2.2\""),
    vec![package("a", "npm:react@^2.0.0"), reader("b")],
    json!({"dependencies": ["react"], "dependencyTypes": ["!dev"], "policy": "sameRange"}),
  )
  .with_semver_group(json!({"dependencyTypes": ["pnpmCatalog:shared"], "range": "<="}))
  .with_semver_group(json!({"dependencyTypes": ["prod"], "range": ""}));
  assert_parity(
    project,
    &[
      "a: SemverRangeMismatch npm:react@2.0.0",
      "b: IsCatalog catalog:shared",
      "policy: SemverRangeMismatch <=2.2",
    ],
    &[
      "a: SatisfiesSameRangeOverSemverRange npm:react@^2.0.0",
      "b: IsCatalog catalog:shared",
      "policy: SemverRangeMismatchInConfigDependency <=2.2",
    ],
  )
  .await;
}

#[tokio::test]
async fn semver_range_only() {
  let project = Project::new(
    catalog_of("17.0.0"),
    vec![package("a", "17.0.0")],
    json!({"dependencies": ["react"], "policy": "semverRangeOnly"}),
  )
  .with_semver_group(json!({"dependencies": ["react"], "range": "^"}));
  assert_parity(
    project,
    &["a: SemverRangeMismatch ^17.0.0", "policy: SemverRangeMismatch ^17.0.0"],
    &[
      "a: SemverRangeMismatch ^17.0.0",
      "policy: SemverRangeMismatchInConfigDependency ^17.0.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn same_minor() {
  let project = Project::new(
    catalog_of("18.1.0"),
    vec![package("a", "18.2.0"), reader("b")],
    json!({"dependencies": ["react"], "dependencyTypes": ["!dev"], "policy": "sameMinor", "preferVersion": "highestSemver"}),
  );
  assert_parity(
    project,
    &[
      "a: SatisfiesSameMinorGroup 18.2.0",
      "b: IsCatalog catalog:shared",
      "policy: DiffersToHighestOrLowestSemverMinor 18.2.0",
    ],
    &[
      "a: SatisfiesSameMinorGroup 18.2.0",
      "b: IsCatalog catalog:shared",
      "policy: BreaksSameMinorInConfigDependency 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn same_minor_beside_a_local_package() {
  let project = Project::new(
    catalog_of("18.1.0"),
    vec![json!({"name": "react", "version": "18.2.0"}), package("a", "~18.2.0"), reader("b")],
    json!({"dependencies": ["react"], "dependencyTypes": ["!dev"], "policy": "sameMinor"}),
  );
  assert_parity(
    project,
    &[
      "a: SatisfiesSameMinorGroup ~18.2.0",
      "b: IsCatalog catalog:shared",
      "policy: DiffersToLocalMinor 18.2.0",
    ],
    &[
      "a: SatisfiesSameMinorGroup ~18.2.0",
      "b: IsCatalog catalog:shared",
      "policy: DiffersToLocalMinorInConfigDependency 18.2.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn highest_semver() {
  let project = Project::new(
    override_of("17.0.0"),
    vec![package("a", "18.0.0")],
    json!({"dependencies": ["react"]}),
  );
  assert_parity(
    project,
    &["a: IsHighestOrLowestSemver 18.0.0", "policy: DiffersToHighestOrLowestSemver 18.0.0"],
    &[
      "a: IsHighestOrLowestSemver 18.0.0",
      "policy: DiffersToHighestOrLowestSemverInConfigDependency 18.0.0",
    ],
  )
  .await;
}

#[tokio::test]
async fn highest_semver_where_the_entry_wins() {
  let project = Project::new(
    override_of("18.0.0"),
    vec![package("a", "17.0.0")],
    json!({"dependencies": ["react"]}),
  );
  assert_parity(
    project,
    &["a: DiffersToHighestOrLowestSemver 18.0.0", "policy: IsHighestOrLowestSemver 18.0.0"],
    &["a: DiffersToHighestOrLowestSemver 18.0.0", "policy: IsHighestOrLowestSemver 18.0.0"],
  )
  .await;
}

#[tokio::test]
async fn highest_semver_beside_a_local_package() {
  let project = Project::new(
    override_of("17.0.0"),
    vec![json!({"name": "react", "version": "18.0.0"}), package("a", "18.0.0")],
    json!({"dependencies": ["react"]}),
  );
  assert_parity(
    project,
    &["a: IsIdenticalToLocal 18.0.0", "policy: DiffersToLocal 18.0.0"],
    &["a: IsIdenticalToLocal 18.0.0", "policy: DiffersToLocalInConfigDependency 18.0.0"],
  )
  .await;
}

#[tokio::test]
async fn highest_semver_with_a_catalog_in_use() {
  let project = Project::new(
    "catalogs:\n  shared:\n    react: 18.0.0\noverrides:\n  react: 17.0.0\n",
    vec![package("a", "catalog:shared")],
    json!({"dependencies": ["react"]}),
  );
  assert_parity(
    project,
    &[
      "a: IsCatalog catalog:shared",
      "policy: DiffersToCatalog catalog:shared",
      "policy: IsCatalogDefinition 18.0.0",
    ],
    &[
      "a: IsCatalog catalog:shared",
      "policy: DiffersToCatalogInConfigDependency catalog:shared",
      "policy: IsCatalogDefinition 18.0.0",
    ],
  )
  .await;
}

fn catalog_group() -> Value {
  json!({"dependencies": ["react"], "policy": "catalog"})
}

#[tokio::test]
async fn catalog_group_where_a_catalog_defines_it() {
  let project = Project::new(
    "catalogs:\n  shared:\n    react: 18.0.0\noverrides:\n  react: 17.0.0\n",
    vec![package("a", "catalog:shared")],
    catalog_group(),
  );
  assert_parity(
    project,
    &[
      "a: IsCatalog catalog:shared",
      "policy: IsCatalogDefinition 18.0.0",
      "policy: NotUsingCatalog catalog:shared",
    ],
    &[
      "a: IsCatalog catalog:shared",
      "policy: IsCatalogDefinition 18.0.0",
      "policy: NotUsingCatalogInConfigDependency catalog:shared",
    ],
  )
  .await;
}

#[tokio::test]
async fn a_custom_type_on_a_plain_setting() {
  let project = Project::new(
    "allowedDeprecatedVersions:\n  react: 17.0.0\n",
    vec![package("a", "18.0.0")],
    json!({"dependencies": ["react"]}),
  )
  .with_custom_type_on("allowedDeprecatedVersions");
  assert_parity(
    project,
    &["a: IsHighestOrLowestSemver 18.0.0", "policy: DiffersToHighestOrLowestSemver 18.0.0"],
    &[
      "a: IsHighestOrLowestSemver 18.0.0",
      "policy: DiffersToHighestOrLowestSemverInConfigDependency 18.0.0",
    ],
  )
  .await;
}

/// A package which reads the shared entry, outside the group under test, so
/// the entry counts there.
fn reader(name: &str) -> Value {
  json!({"name": name, "version": "1.0.0", "devDependencies": {"react": "catalog:shared"}})
}
