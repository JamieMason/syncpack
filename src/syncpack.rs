use {
  crate::{
    catalog_strategy::CatalogStrategy,
    cli::{Cli, Inspection, Subcommand},
    commands::{deprecated, fix, format, json, lint, list, reporter, update},
    context::{Config, Context},
    disk::{Disk, DiskIo, PackageManager},
    env::Env,
    errors::SyncpackError,
    logger,
    rcfile::Rcfile,
    registry::{
      client::RegistryClient,
      config::{ConfigWarning, RegistryConfig},
      release_age::ReleaseAgePolicy,
      updates::RegistryUpdates,
    },
    source_patterns::get_source_patterns,
    sources::Sources,
    tui::Tui,
    unmatched_sources::report_unmatched_sources,
    visit_formatting::visit_formatting,
    visit_packages::visit_packages,
  },
  std::sync::Arc,
};

/// Run the full syncpack CLI using injected dependencies
pub async fn syncpack<D: DiskIo>(
  cli: Cli,
  io: &D,
  env: &Env,
  registry_client: Option<Arc<dyn RegistryClient>>,
) -> Result<(Context, Option<RegistryUpdates>), SyncpackError> {
  let ctx = analyse(cli, io, env)?;
  let registry_updates = fetch_updates(&ctx, registry_client).await?;
  let ctx = inspect(ctx, &registry_updates);
  Ok((ctx, registry_updates))
}

/// Analyse the project, discover config and packages, and return a `Context`.
/// All disk reads happen here.
fn analyse<D: DiskIo>(cli: Cli, io: &D, env: &Env) -> Result<Context, SyncpackError> {
  let mut disk = Disk::from_workspace(io, &cli.cwd)?;
  let rcfile = Rcfile::from_disk(&disk, io, &cli).map_err(SyncpackError::RcfileError)?;
  let (registry_config, config_warnings) = load_registry_config(&cli, io, env, &disk)?;
  let config = Config {
    cli,
    rcfile: rcfile.contents,
  };
  let source_patterns = get_source_patterns(&config, &disk);
  let package_files = disk.find_package_files(io, &source_patterns);
  let file_paths = package_files.paths;
  report_unmatched_sources(io, &config, &disk, &file_paths)?;
  disk.add_package_files(package_files.reads);
  let dep_types = CatalogStrategy::of(&disk).dep_types(&disk)?;
  let sources = Sources::from_disk(&disk, &file_paths);
  Context::create(config, disk, sources, dep_types)
    .map(|ctx| Context {
      registry_config,
      config_warnings,
      ..ctx
    })
    .map_err(SyncpackError::ContextError)
}

/// How to reach the npm registry, which only `update` needs to know.
fn load_registry_config<D: DiskIo>(
  cli: &Cli,
  io: &D,
  env: &Env,
  disk: &Disk,
) -> Result<(RegistryConfig, Vec<ConfigWarning>), SyncpackError> {
  if !cli.subcommand.asks_the_registry() {
    return Ok((RegistryConfig::default(), vec![]));
  }
  let package_manager = disk.package_manager.unwrap_or(PackageManager::Unknown);
  let pnpm_workspace = disk.pnpm_workspace.as_ref().map(|file| &file.contents);
  RegistryConfig::load(io, env, package_manager, disk.yarn_flavour, &cli.cwd, pnpm_workspace).map_err(SyncpackError::RegistryConfigError)
}

/// Fetch updates from the npm registry, if applicable
async fn fetch_updates(ctx: &Context, registry_client: Option<Arc<dyn RegistryClient>>) -> Result<Option<RegistryUpdates>, SyncpackError> {
  if !ctx.config.cli.subcommand.asks_the_registry() {
    return Ok(None);
  }
  let Some(registry_client) = registry_client else {
    return Ok(None);
  };
  let release_age =
    ReleaseAgePolicy::of_project(&ctx.config.rcfile, &ctx.disk, &ctx.registry_config).map_err(SyncpackError::RegistryConfigError)?;
  let registry_updates = RegistryUpdates::fetch(
    &registry_client,
    &ctx.registry_config,
    &ctx.version_groups,
    &ctx.instances,
    ctx.config.cli.filters.as_ref(),
    ctx.config.rcfile.max_concurrent_requests,
    &release_age,
  )
  .await;
  Ok(Some(registry_updates))
}

/// Inspect every instance of every dependency within every version group and
/// semver group, and based on the rules of those groups, assign a status code
/// to every instance which represents whether it matches the group's rules.
/// For `format`, inspect how each package.json file is written instead.
fn inspect(ctx: Context, registry_updates: &Option<RegistryUpdates>) -> Context {
  match ctx.config.cli.subcommand.inspection() {
    Inspection::Formatting => visit_formatting(ctx),
    Inspection::Versions => visit_packages(ctx, registry_updates),
    Inspection::Nothing => ctx,
  }
}

/// Run the side-effects of the chosen subcommand
pub fn run<D: DiskIo>(ctx: Context, registry_updates: Option<RegistryUpdates>, io: &D, tui: &dyn Tui) -> Result<Context, SyncpackError> {
  let subcommand = ctx.config.cli.subcommand;
  let reporter = ctx.config.cli.reporter;
  let _batch = subcommand.prints_its_report_at_once().then(logger::batch);
  match subcommand {
    Subcommand::Fix => fix::run(ctx, reporter::for_fix(reporter), io),
    Subcommand::FixMismatches => deprecated::run(ctx, &deprecated::FIX_MISMATCHES),
    Subcommand::Format => format::run(ctx, reporter::for_format(reporter), io),
    Subcommand::Json => json::run(ctx),
    Subcommand::Lint => lint::run(ctx),
    Subcommand::LintSemverRanges => deprecated::run(ctx, &deprecated::LINT_SEMVER_RANGES),
    Subcommand::List => list::run(ctx),
    Subcommand::ListMismatches => deprecated::run(ctx, &deprecated::LIST_MISMATCHES),
    Subcommand::Prompt => deprecated::run(ctx, &deprecated::PROMPT),
    Subcommand::SetSemverRanges => deprecated::run(ctx, &deprecated::SET_SEMVER_RANGES),
    Subcommand::Update => update::run(ctx, registry_updates.expect("registry_updates is None"), io, tui),
  }
}
