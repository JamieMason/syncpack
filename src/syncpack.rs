use {
  crate::{
    catalogs,
    cli::{Cli, ReporterKind, Subcommand},
    commands::{
      self, fix, fix_mismatches, format, json, lint, lint_semver_ranges, list, list_mismatches, prompt,
      reporter::{JsonFixReporter, JsonFormatReporter, PrettyFixReporter, PrettyFormatReporter},
      set_semver_ranges, update,
    },
    context::{Config, Context},
    disk::{Disk, DiskIo, PackageManager},
    env::Env,
    errors::SyncpackError,
    logger,
    rcfile::Rcfile,
    registry::{
      client::RegistryClient,
      config::{ConfigWarning, RegistryConfig},
      updates::RegistryUpdates,
    },
    source_patterns::get_source_patterns,
    sources::Sources,
    tui::Tui,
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
  let registry_updates = fetch_updates(&ctx, registry_client).await;
  let ctx = inspect(ctx, &registry_updates);
  Ok((ctx, registry_updates))
}

/// Analyse the project, discover config and packages, and return a `Context`.
/// All disk reads happen here.
fn analyse<D: DiskIo>(cli: Cli, io: &D, env: &Env) -> Result<Context, SyncpackError> {
  logger::configure(&cli);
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
  disk.add_package_files(package_files.reads);
  let dep_types = catalogs::make_catalog_dep_types(&disk)?;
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
  if !matches!(cli.subcommand, Subcommand::Update) {
    return Ok((RegistryConfig::default(), vec![]));
  }
  let package_manager = disk.package_manager.unwrap_or(PackageManager::Unknown);
  let pnpm_workspace = disk.pnpm_workspace.as_ref().map(|file| &file.contents);
  RegistryConfig::load(io, env, package_manager, &cli.cwd, pnpm_workspace).map_err(SyncpackError::RegistryConfigError)
}

/// Fetch updates from the npm registry, if applicable
async fn fetch_updates(ctx: &Context, registry_client: Option<Arc<dyn RegistryClient>>) -> Option<RegistryUpdates> {
  match (&ctx.config.cli.subcommand, registry_client) {
    (Subcommand::Update, Some(registry_client)) => {
      let registry_updates = RegistryUpdates::fetch(
        &registry_client,
        &ctx.registry_config,
        &ctx.version_groups,
        &ctx.instances,
        ctx.config.rcfile.max_concurrent_requests,
        ctx.config.rcfile.minimum_release_age,
      )
      .await;
      Some(registry_updates)
    }
    _ => None,
  }
}

/// Inspect every instance of every dependency within every version group and
/// semver group, and based on the rules of those groups, assign a status code
/// to every instance which represents whether it matches the group's rules.
fn inspect(ctx: Context, registry_updates: &Option<RegistryUpdates>) -> Context {
  match ctx.config.cli.subcommand {
    Subcommand::Fix => visit_packages(ctx, &None),
    Subcommand::Format => visit_formatting(ctx),
    Subcommand::Json => visit_packages(ctx, &None),
    Subcommand::Lint => visit_packages(ctx, &None),
    Subcommand::List => visit_packages(ctx, &None),
    Subcommand::Update => visit_packages(ctx, registry_updates),
    _ => ctx,
  }
}

/// Run the side-effects of the chosen subcommand
pub fn run<D: DiskIo>(ctx: Context, registry_updates: Option<RegistryUpdates>, io: &D, tui: &dyn Tui) -> Result<Context, SyncpackError> {
  // These commands print their report and return, so its lines can be
  // written together. `update` and `prompt` draw to the terminal and wait
  // for the user, and print as they go.
  let _batch = matches!(
    ctx.config.cli.subcommand,
    Subcommand::Fix | Subcommand::Format | Subcommand::Lint | Subcommand::List
  )
  .then(logger::batch);
  match ctx.config.cli.subcommand {
    Subcommand::Fix => {
      let pretty = PrettyFixReporter;
      let json_reporter = JsonFixReporter;
      let reporter: &dyn commands::reporter::FixReporter = match ctx.config.cli.reporter {
        ReporterKind::Pretty => &pretty,
        ReporterKind::Json => &json_reporter,
      };
      fix::run(ctx, reporter, io)
    }
    Subcommand::FixMismatches => fix_mismatches::run(ctx),
    Subcommand::Format => {
      let pretty = PrettyFormatReporter;
      let json_reporter = JsonFormatReporter;
      let reporter: &dyn commands::reporter::FormatReporter = match ctx.config.cli.reporter {
        ReporterKind::Pretty => &pretty,
        ReporterKind::Json => &json_reporter,
      };
      format::run(ctx, reporter, io)
    }
    Subcommand::Json => json::run(ctx),
    Subcommand::Lint => lint::run(ctx),
    Subcommand::LintSemverRanges => lint_semver_ranges::run(ctx),
    Subcommand::List => list::run(ctx),
    Subcommand::ListMismatches => list_mismatches::run(ctx),
    Subcommand::Prompt => prompt::run(ctx),
    Subcommand::SetSemverRanges => set_semver_ranges::run(ctx),
    Subcommand::Update => update::run(ctx, registry_updates.expect("registry_updates is None"), io, tui),
  }
}
