#![allow(dead_code)]

// Synthetic Bun root contract:
// When `with_bun_catalogs` (or `with_bun_workspaces_catalogs`) is called, a
// synthetic root package is injected at `sources.all[0]`:
// - `name = "bun-root"`
// - `file_path = "/bun-root/package.json"`
// - `contents = { "name": "bun-root", ...catalog_blocks }` (or wrapped in `workspaces` for the workspaces variant)
// Real workspace packages are appended at `sources.all[1..]`. Every Bun
// catalog instance carries `source_idx = SourceIdx(0)` directly — no
// fallback chain runs in tests.
//
// dry_run defaults to true (set by `mock::config_from_mock`), so fix tests
// can assert `is_dirty()` and post-fix contents without action. Flip
// `ctx.config.cli.dry_run = false` only when asserting writes through a
// recording `MockDiskIo` — `write_to_disk` resets `dirty = false` after
// persisting, hiding the mutation otherwise.

use {
  super::mock,
  crate::{
    catalog_strategy::CatalogStrategy,
    cli::UpdateTarget,
    context::Context,
    disk::{Disk, File, PackageManager, YarnFlavour, detect_formatting, parse_yaml_file},
    env::Env,
    errors::SyncpackError,
    registry::updates::RegistryUpdates,
    sources::Sources,
    test::{
      mock_disk::MockDiskIo,
      mock_tui::MockTui,
      registry_client::{MockFailure, RequestLog},
    },
    visit_formatting::visit_formatting,
    visit_packages::visit_packages,
  },
  serde_json::{Value, json},
  std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
  },
};

#[cfg(test)]
#[path = "builder_test.rs"]
mod builder_test;

/// Builder pattern for creating test contexts with reduced boilerplate
pub struct TestBuilder {
  config: Value,
  dependency_groups: Vec<Value>,
  package_manager: Option<PackageManager>,
  yarn_berry: bool,
  packages: Vec<Value>,
  manifests_at: Vec<(String, Value)>,
  pnpm_yaml: Option<String>,
  yarnrc_yaml: Option<String>,
  package_manager_field: Option<String>,
  bun_root: Option<Value>,
  registry_updates: Option<Value>,
  registry_times: BTreeMap<String, HashMap<String, String>>,
  registry_failures: Vec<(String, MockFailure)>,
  subcommand: Option<String>,
  semver_groups: Vec<Value>,
  strict: Option<bool>,
  update_groups: Vec<Value>,
  update_target: Option<UpdateTarget>,
  version_groups: Vec<Value>,
  interactive: bool,
  tui: Option<MockTui>,
  env: Option<Env>,
  request_log: RequestLog,
  without_registry_client: bool,
  text_files: Vec<(PathBuf, String)>,
  unreadable_files: Vec<PathBuf>,
  unwritable_files: Vec<PathBuf>,
  cli_flags: Vec<String>,
  config_dependencies: Vec<ConfigDependency>,
}

/// A config dependency which owns one catalog of the project
struct ConfigDependency {
  package: String,
  catalog: String,
  /// `None` when the package is not installed
  entries: Option<Vec<(String, String)>>,
}

/// What `TestBuilder::run_command` leaves behind: the outcome of the
/// command, and the disk it wrote to.
pub struct CommandRun {
  /// The `Context` after the command ran, or the error `syncpack` exits with
  pub result: Result<Context, SyncpackError>,
  /// Every file the command wrote is captured here
  pub disk: MockDiskIo,
}

/// What lint, fix, lint and fix again leave behind, all on one disk
pub struct FixCycle {
  /// The `Context` of the first lint
  pub before: Context,
  /// The `Context` of the lint which follows the first fix
  pub after: Context,
  /// Whether the second fix wrote anything
  pub second_fix_wrote: bool,
}

impl TestBuilder {
  /// Lint the project the `build` function describes, fix it, lint what the
  /// fix wrote, then fix again. `build` is called once per command.
  pub async fn run_fix_cycle(build: impl Fn() -> TestBuilder) -> FixCycle {
    let mut disk = build().mock_disk();
    let lint = || build().with_subcommand("lint");
    let before = lint().try_run_in(&disk).await.expect("the project loads").0;
    Self::fix_in(&build, &disk).await;
    disk.commit_writes();
    let after = lint().try_run_in(&disk).await.expect("the project loads").0;
    Self::fix_in(&build, &disk).await;
    FixCycle {
      before,
      after,
      second_fix_wrote: disk.has_writes(),
    }
  }

  /// Run `fix`, ignoring the issues it reports as unfixable
  async fn fix_in(build: &impl Fn() -> TestBuilder, disk: &MockDiskIo) {
    let (ctx, registry_updates) = build().with_subcommand("fix").try_run_in(disk).await.expect("the project loads");
    let _ = crate::syncpack::run(ctx, registry_updates, disk, &MockTui::select_all());
  }

  pub fn new() -> Self {
    Self {
      config: json!({}),
      dependency_groups: vec![],
      package_manager: None,
      yarn_berry: false,
      packages: vec![],
      manifests_at: vec![],
      pnpm_yaml: None,
      yarnrc_yaml: None,
      package_manager_field: None,
      bun_root: None,
      registry_updates: None,
      registry_times: BTreeMap::new(),
      registry_failures: vec![],
      subcommand: None,
      semver_groups: vec![],
      strict: None,
      update_groups: vec![],
      update_target: None,
      version_groups: vec![],
      interactive: false,
      tui: None,
      env: None,
      request_log: RequestLog::default(),
      without_registry_client: false,
      text_files: vec![],
      unreadable_files: vec![],
      unwritable_files: vec![],
      cli_flags: vec![],
      config_dependencies: vec![],
    }
  }

  /// The directory every relative test path is joined to, which is also the
  /// working directory `syncpack` runs in.
  pub fn root() -> PathBuf {
    MockDiskIo::new().root().to_path_buf()
  }

  /// Inject pnpm-workspace.yaml content. The yaml lands as
  /// `Source::PnpmYaml` in `ctx.sources.all` (last slot). Catalog instances
  /// carry `descriptor.source_idx` pointing at that slot and the dep type
  /// `catalog` set. Implies
  /// `with_pnpm_package_manager()` so discovery actually runs.
  pub fn with_pnpm_catalogs(mut self, yaml_content: &str) -> Self {
    self.pnpm_yaml = Some(yaml_content.to_string());
    if self.package_manager.is_none() {
      self.package_manager = Some(PackageManager::Pnpm);
    }
    self
  }

  /// Delegate `catalogs.<catalog>` to the installed config dependency
  /// `package`, which defines each of `entries` (dependency, specifier) in
  /// it. The catalog is read-only. Keeps any yaml given to
  /// `with_pnpm_catalogs` as the root of the workspace. Call it again for a
  /// second config dependency.
  pub fn with_config_dependency_catalog(mut self, package: &str, catalog: &str, entries: &[(&str, &str)]) -> Self {
    self.config_dependencies.push(ConfigDependency {
      package: package.to_string(),
      catalog: catalog.to_string(),
      entries: Some(
        entries
          .iter()
          .map(|(name, specifier)| (name.to_string(), specifier.to_string()))
          .collect(),
      ),
    });
    self.with_pnpm_package_manager()
  }

  /// Like `with_config_dependency_catalog` for a config dependency which is
  /// listed in `configDependencies` but is not installed in `node_modules`.
  pub fn with_uninstalled_config_dependency_catalog(mut self, package: &str, catalog: &str) -> Self {
    self.config_dependencies.push(ConfigDependency {
      package: package.to_string(),
      catalog: catalog.to_string(),
      entries: None,
    });
    self.with_pnpm_package_manager()
  }

  /// Inject the root `.yarnrc.yml`. Implies `with_yarn_package_manager()` so
  /// discovery actually runs, and Yarn Berry as the file does when detected.
  pub fn with_yarn_catalogs(mut self, yaml_content: &str) -> Self {
    self.yarnrc_yaml = Some(yaml_content.to_string());
    if self.package_manager.is_none() {
      self.package_manager = Some(PackageManager::Yarn);
    }
    self
  }

  /// Give the project a root package.json whose `packageManager` field is
  /// `value`, such as `yarn@4.10.0`. Only the `run*` methods read it.
  pub fn with_package_manager_field(mut self, value: &str) -> Self {
    self.package_manager_field = Some(value.to_string());
    self
  }

  /// Inject Bun catalog blocks at top-level (`/catalog`, `/catalogs/{name}`)
  /// of a synthetic root package.json at `packages[0]`. Implies
  /// `with_bun_package_manager()`.
  pub fn with_bun_catalogs(mut self, root_pkg_json_fragment: Value) -> Self {
    let mut root = root_pkg_json_fragment;
    if root.get("name").is_none() {
      root["name"] = json!("bun-root");
    }
    self.bun_root = Some(root);
    if self.package_manager.is_none() {
      self.package_manager = Some(PackageManager::Bun);
    }
    self
  }

  /// Same as `with_bun_catalogs` but wraps the fragment inside `/workspaces/`
  /// (`/workspaces/catalog`, `/workspaces/catalogs/{name}`).
  pub fn with_bun_workspaces_catalogs(mut self, workspaces_fragment: Value) -> Self {
    self.bun_root = Some(json!({
      "name": "bun-root",
      "workspaces": workspaces_fragment,
    }));
    if self.package_manager.is_none() {
      self.package_manager = Some(PackageManager::Bun);
    }
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Pnpm).
  pub fn with_pnpm_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Pnpm);
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Bun).
  pub fn with_bun_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Bun);
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Npm).
  pub fn with_npm_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Npm);
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Yarn).
  pub fn with_yarn_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Yarn);
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Yarn), with a Yarn 2+ yarn.lock.
  pub fn with_yarn_berry_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Yarn);
    self.yarn_berry = true;
    self
  }

  /// Set Context.package_manager = Some(PackageManager::Unknown).
  pub fn with_unknown_package_manager(mut self) -> Self {
    self.package_manager = Some(PackageManager::Unknown);
    self
  }

  pub fn with_package(mut self, package: Value) -> Self {
    self.packages.push(package);
    self
  }

  pub fn with_packages(mut self, packages: Vec<Value>) -> Self {
    self.packages.extend(packages);
    self
  }

  /// Add a manifest file at an arbitrary path (e.g. `packages/foo/package.public.json`).
  /// Goes through MockDisk like `with_package` but the caller controls the filename
  /// so non-standard manifests (per issue #333) can be exercised.
  pub fn with_manifest_at(mut self, path: &str, json: Value) -> Self {
    self.manifests_at.push((path.to_string(), json));
    self
  }

  pub fn with_version_group(mut self, group: Value) -> Self {
    self.version_groups.push(group);
    self
  }

  pub fn with_version_groups(mut self, groups: Vec<Value>) -> Self {
    self.version_groups.extend(groups);
    self
  }

  pub fn with_semver_group(mut self, group: Value) -> Self {
    self.semver_groups.push(group);
    self
  }

  pub fn with_update_group(mut self, group: Value) -> Self {
    self.update_groups.push(group);
    self
  }

  pub fn with_strict(mut self, strict: bool) -> Self {
    self.strict = Some(strict);
    self
  }

  pub fn with_update_target(mut self, target: UpdateTarget) -> Self {
    self.update_target = Some(target);
    self
  }

  pub fn with_registry_updates(mut self, updates: Value) -> Self {
    self.registry_updates = Some(updates);
    self
  }

  /// Attach per-version publish timestamps for one package, surfaced
  /// through `RegistryUpdates::times_by_internal_name`.
  pub fn with_registry_times(mut self, internal_name: &str, times: HashMap<String, String>) -> Self {
    self.registry_times.insert(internal_name.to_string(), times);
    self
  }

  /// Make the mock registry fail requests for the dependency `internal_name`: with an HTTP status, or
  /// before any status arrives.
  pub fn with_registry_failure(mut self, internal_name: &str, failure: MockFailure) -> Self {
    self.registry_failures.push((internal_name.to_string(), failure));
    self
  }

  /// Inject a `MockTui` for interactive `update` runs.
  pub fn with_tui(mut self, tui: MockTui) -> Self {
    self.tui = Some(tui);
    self
  }

  /// Pass `flag`, such as `--check`, to the simulated CLI invocation.
  pub fn with_flag(mut self, flag: &str) -> Self {
    self.cli_flags.push(flag.to_string());
    self
  }

  /// Pass `--interactive` to the simulated CLI invocation.
  pub fn with_interactive(mut self) -> Self {
    self.interactive = true;
    self
  }

  /// The environment `syncpack` sees. Defaults to an empty one, so no test
  /// depends on the machine it runs on.
  pub fn with_env(mut self, env: Env) -> Self {
    self.env = Some(env);
    self
  }

  /// Add a raw text file such as `.npmrc` or `.yarnrc.yml`. A relative path
  /// is joined to `TestBuilder::root()`; an absolute one is used as given.
  pub fn with_text_file(mut self, path: impl AsRef<Path>, contents: &str) -> Self {
    self.text_files.push((path.as_ref().to_path_buf(), contents.to_string()));
    self
  }

  /// Make reading `path` fail, as if the file exists but cannot be read.
  pub fn with_unreadable_file(mut self, path: impl AsRef<Path>) -> Self {
    self.unreadable_files.push(path.as_ref().to_path_buf());
    self
  }

  /// Make writing `path` fail, as if the file exists but is read-only.
  pub fn with_unwritable_file(mut self, path: impl AsRef<Path>) -> Self {
    self.unwritable_files.push(path.as_ref().to_path_buf());
    self
  }

  /// Run `syncpack` with no registry client, as `main` does for every
  /// subcommand but `update`.
  pub fn without_registry_client(mut self) -> Self {
    self.without_registry_client = true;
    self
  }

  /// A handle to every request the mock registry client receives. Take it
  /// before `run`, read it after.
  pub fn request_log(&self) -> RequestLog {
    self.request_log.clone()
  }

  pub fn with_config(mut self, config: Value) -> Self {
    self.config = config;
    self
  }

  pub fn with_subcommand(mut self, subcommand: &str) -> Self {
    self.subcommand = Some(subcommand.to_string());
    self
  }

  /// Build the final configuration from all the builder settings
  fn build_config(&self) -> Value {
    let mut config = self.config.clone();
    if !self.version_groups.is_empty() {
      config["versionGroups"] = Value::Array(self.version_groups.clone());
    }
    if !self.semver_groups.is_empty() {
      config["semverGroups"] = Value::Array(self.semver_groups.clone());
    }
    if !self.update_groups.is_empty() {
      config["updateGroups"] = Value::Array(self.update_groups.clone());
    }
    if !self.dependency_groups.is_empty() {
      config["dependencyGroups"] = Value::Array(self.dependency_groups.clone());
    }
    if let Some(strict) = self.strict {
      config["strict"] = Value::Bool(strict);
    }
    config
  }

  pub async fn run(self) -> Context {
    self.run_with_updates().await.0
  }

  /// Like `run`, but also returns the `RegistryUpdates` that drove
  /// `visit_packages`. Use when a test needs the per-version time data
  /// (e.g. `update::build_update_rows` consumers).
  pub async fn run_with_updates(self) -> (Context, Option<RegistryUpdates>) {
    self.try_run_with_updates().await.expect("syncpack analyse/inspect failed")
  }

  /// Like `run_with_updates`, but hands back the error `syncpack` returns.
  pub async fn try_run_with_updates(self) -> Result<(Context, Option<RegistryUpdates>), SyncpackError> {
    let disk = self.mock_disk();
    self.try_run_in(&disk).await
  }

  /// Run the whole command as `syncpack` does, from reading the config file
  /// to the side-effects of the subcommand, such as writing files. Unlike
  /// `run`, which only inspects. Pass `--dry-run`, `--check` and other flags
  /// with `with_flag`.
  pub async fn run_command(mut self) -> CommandRun {
    let disk = self.mock_disk();
    let tui = self.tui.take().unwrap_or_else(MockTui::select_all);
    let result = match self.try_run_in(&disk).await {
      Ok((ctx, registry_updates)) => crate::syncpack::run(ctx, registry_updates, &disk, &tui),
      Err(error) => Err(error),
    };
    CommandRun { result, disk }
  }

  /// The root `pnpm-workspace.yaml`: what `with_pnpm_catalogs` was given,
  /// then the config dependencies which own catalogs.
  fn pnpm_workspace_yaml(&self) -> Option<String> {
    if self.config_dependencies.is_empty() {
      return self.pnpm_yaml.clone();
    }
    let mut yaml = self.pnpm_yaml.clone().unwrap_or_default();
    if !yaml.is_empty() && !yaml.ends_with('\n') {
      yaml.push('\n');
    }
    yaml.push_str("configDependencies:\n");
    for dependency in &self.config_dependencies {
      yaml.push_str(&format!("  '{}': 1.0.0\n", dependency.package));
    }
    yaml.push_str("include:\n");
    for dependency in &self.config_dependencies {
      yaml.push_str(&format!("  '{}': [catalogs.{}]\n", dependency.package, dependency.catalog));
    }
    Some(yaml)
  }

  /// The files of the project, as `syncpack` finds them on disk.
  fn mock_disk(&self) -> MockDiskIo {
    let mut disk = MockDiskIo::new();

    // Add package.json files at packages/{name}/package.json
    for pkg in &self.packages {
      let name = pkg["name"].as_str().unwrap_or("unknown");
      let path = format!("packages/{name}/package.json");
      disk.add_json(&path, pkg);
    }

    // Add manifests at caller-specified paths (e.g. package.public.json).
    for (path, json) in &self.manifests_at {
      disk.add_json(path, json);
    }

    // Synthetic root package.json, plus bun.lock for a Bun root to trigger PM=Bun + catalog discovery.
    if self.bun_root.is_some() || self.package_manager_field.is_some() {
      let mut root = self.bun_root.clone().unwrap_or_else(|| json!({"name": "root", "version": "0.0.0"}));
      if let Some(ref field) = self.package_manager_field {
        root["packageManager"] = json!(field);
      }
      disk.add_json("package.json", &root);
      if self.bun_root.is_some() {
        disk.add_file("bun.lock", "{}".to_string());
      }
    }

    if let Some(ref yaml) = self.yarnrc_yaml {
      disk.add_file(".yarnrc.yml", yaml.clone());
    }

    // Synthetic pnpm-workspace.yaml + pnpm-lock.yaml to trigger PM=Pnpm + discovery.
    if let Some(yaml) = self.pnpm_workspace_yaml() {
      disk.add_file("pnpm-workspace.yaml", yaml);
      disk.add_file("pnpm-lock.yaml", "lockfileVersion: '6.0'\n".to_string());
    }
    for dependency in &self.config_dependencies {
      let Some(entries) = &dependency.entries else { continue };
      let dir = format!("node_modules/.pnpm-config/{}", dependency.package);
      disk.add_file(&format!("{dir}/package.json"), r#"{"pnpm":{"config":"./config.yaml"}}"#.to_string());
      let definitions: String = entries
        .iter()
        .map(|(name, specifier)| format!("    {name}: '{specifier}'\n"))
        .collect();
      disk.add_file(
        &format!("{dir}/config.yaml"),
        format!("catalogs:\n  {}:\n{definitions}", dependency.catalog),
      );
    }

    // Honour `with_*_package_manager(...)` when no catalog artifact already
    // wrote a lock file. PM is detected purely from disk in `.run()`.
    if self.bun_root.is_none() && self.pnpm_yaml.is_none() {
      match self.package_manager {
        Some(PackageManager::Pnpm) => disk.add_file("pnpm-lock.yaml", "lockfileVersion: '6.0'\n".to_string()),
        Some(PackageManager::Bun) => disk.add_file("bun.lock", "{}".to_string()),
        Some(PackageManager::Npm) => disk.add_file("package-lock.json", "{}".to_string()),
        Some(PackageManager::Yarn) if self.yarn_berry => disk.add_file("yarn.lock", "__metadata:\n  version: 8\n".to_string()),
        Some(PackageManager::Yarn) => disk.add_file("yarn.lock", "".to_string()),
        Some(PackageManager::Unknown) | None => {}
      }
    }

    for (path, contents) in &self.text_files {
      disk.add_file(&path.to_string_lossy(), contents.clone());
    }
    for path in &self.unreadable_files {
      disk.fail_read_at(&path.to_string_lossy());
    }
    for path in &self.unwritable_files {
      disk.fail_write_at(&path.to_string_lossy());
    }

    // Add .syncpackrc if config has custom settings
    let config = self.build_config();
    if config != json!({}) {
      disk.add_json(".syncpackrc", &config);
    }
    disk
  }

  async fn try_run_in(self, disk: &MockDiskIo) -> Result<(Context, Option<RegistryUpdates>), SyncpackError> {
    use {
      crate::{cli::Cli, registry::client::RegistryClient, syncpack, test::registry_client::MockRegistryClient},
      std::sync::Arc,
    };

    let subcommand = self
      .subcommand
      .as_deref()
      .unwrap_or(if self.registry_updates.is_some() { "update" } else { "lint" });
    let mut args: Vec<String> = vec!["syncpack".into(), subcommand.into()];
    if let Some(ref target) = self.update_target {
      args.push("--target".into());
      args.push(
        match target {
          crate::cli::UpdateTarget::Latest => "latest",
          crate::cli::UpdateTarget::Minor => "minor",
          crate::cli::UpdateTarget::Patch => "patch",
        }
        .into(),
      );
    }
    if self.interactive {
      args.push("--interactive".into());
    }
    args.extend(self.cli_flags.iter().cloned());

    let mut mock = if let Some(ref updates) = self.registry_updates {
      MockRegistryClient::from_json(updates.clone())
    } else {
      MockRegistryClient::from_json(json!({}))
    }
    .with_request_log(self.request_log.clone());
    for (name, times) in &self.registry_times {
      mock = mock.with_times(name, times.clone());
    }
    for (name, failure) in &self.registry_failures {
      mock = mock.with_failure(name, *failure);
    }
    let registry_client: Option<Arc<dyn RegistryClient>> =
      (!self.without_registry_client).then(|| Arc::new(mock) as Arc<dyn RegistryClient>);
    let env = self.env.unwrap_or_else(|| Env::from_pairs("linux", Vec::<(String, String)>::new()));

    let cli = Cli::parse(&args).expect("Cli::parse failed");
    syncpack::syncpack(cli, disk, &env, registry_client).await
  }

  pub fn build(self) -> Context {
    self.try_build().unwrap()
  }

  pub fn try_build(self) -> Result<Context, crate::context::ContextError> {
    let mut config = mock::config_from_mock(self.build_config());
    let disk = self.build_disk();
    let sources = build_sources(&disk);
    if let Some(target) = self.update_target {
      match target {
        UpdateTarget::Latest => config.cli.target = UpdateTarget::Latest,
        UpdateTarget::Minor => config.cli.target = UpdateTarget::Minor,
        UpdateTarget::Patch => config.cli.target = UpdateTarget::Patch,
      }
    }
    let dep_types = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_or_default();
    Context::create(config, disk, sources, dep_types)
  }

  pub fn build_and_visit_packages(self) -> Context {
    let ctx = self.build();
    visit_packages(ctx, &None)
  }

  pub fn build_and_visit_formatting(self) -> Context {
    let ctx = self.build();
    visit_formatting(ctx)
  }

  pub async fn build_with_registry_and_visit(self) -> Context {
    let mut config = mock::config_from_mock(self.build_config());
    let disk = self.build_disk();
    let sources = build_sources(&disk);
    let dep_types = CatalogStrategy::of(&disk).dep_types(&disk).unwrap_or_default();

    if let Some(target) = self.update_target {
      match target {
        UpdateTarget::Latest => config.cli.target = UpdateTarget::Latest,
        UpdateTarget::Minor => config.cli.target = UpdateTarget::Minor,
        UpdateTarget::Patch => config.cli.target = UpdateTarget::Patch,
      }
    }

    if let Some(mock_updates) = self.registry_updates {
      let (ctx, updates) = mock::context_with_registry_updates(config, disk, sources, mock_updates, dep_types).await;
      visit_packages(ctx, &Some(updates))
    } else {
      let ctx = Context::create(config, disk, sources, dep_types).unwrap();
      visit_packages(ctx, &None)
    }
  }

  /// Synthetic Disk for build paths: includes the bun_root (if any) at slot 0,
  /// real workspace packages at slots 1..N, and pnpm yaml when set. Test infra
  /// uses /test/* paths because no real fs reads happen on this code path.
  fn build_disk(&self) -> Disk {
    let cwd = PathBuf::from("/test");
    let mut package_json_files: Vec<File<serde_json::Value>> = Vec::new();
    let mut package_json_root_idx: Option<usize> = None;
    if let Some(ref root) = self.bun_root {
      let raw = serde_json::to_string_pretty(root).unwrap_or_default();
      package_json_files.push(File {
        filepath: PathBuf::from("/bun-root/package.json"),
        formatting: detect_formatting(&raw),
        contents: root.clone(),
        dirty: false,
      });
      package_json_root_idx = Some(0);
    }
    for pkg in &self.packages {
      let name = pkg
        .pointer("/name")
        .and_then(|n| n.as_str())
        .unwrap_or("NAME_IS_MISSING")
        .to_string();
      let raw = serde_json::to_string_pretty(pkg).unwrap_or_default();
      package_json_files.push(File {
        filepath: PathBuf::from(format!("/packages/{name}/package.json")),
        formatting: detect_formatting(&raw),
        contents: pkg.clone(),
        dirty: false,
      });
    }
    for (path, json) in &self.manifests_at {
      let raw = serde_json::to_string_pretty(json).unwrap_or_default();
      package_json_files.push(File {
        filepath: PathBuf::from(format!("/{path}")),
        formatting: detect_formatting(&raw),
        contents: json.clone(),
        dirty: false,
      });
    }
    let pnpm_workspace = self
      .pnpm_yaml
      .as_ref()
      .and_then(|raw| parse_yaml_file(raw.clone(), PathBuf::from("/test/pnpm-workspace.yaml")))
      .map(crate::disk::PnpmWorkspace::from_root);
    let yarnrc = self
      .yarnrc_yaml
      .as_ref()
      .and_then(|raw| crate::disk::parse_yaml_file_strict(raw.clone(), PathBuf::from("/test/.yarnrc.yml")).ok());
    Disk {
      cwd,
      lerna_json: None,
      package_json_files,
      package_json_root_idx,
      package_manager: self.package_manager,
      pnpm_workspace,
      yarn_flavour: match (self.package_manager, self.yarn_berry || self.yarnrc_yaml.is_some()) {
        (Some(PackageManager::Yarn), true) => Some(YarnFlavour::Berry),
        (Some(PackageManager::Yarn), false) => Some(YarnFlavour::Classic),
        _ => None,
      },
      yarnrc,
    }
  }
}

/// Assemble `Sources` for tests by mirroring `disk.package_json_files` 1:1
/// and treating every file as user-pattern-matched (so iteration's pass 2
/// sees them all). Yaml is appended at the tail when present.
fn build_sources(disk: &Disk) -> Sources {
  let all_paths: Vec<PathBuf> = disk.package_json_files.iter().map(|f| f.filepath.clone()).collect();
  Sources::from_disk(disk, &all_paths)
}

impl Default for TestBuilder {
  fn default() -> Self {
    Self::new()
  }
}
