use {
  crate::{
    catalog_strategy::CatalogStrategy,
    cli::{Cli, Inspection, Subcommand},
    commands::{deprecated, fix, format, json, lint, list, reporter, update},
    config_warning::ConfigWarning,
    context::{Config, Context},
    dependency::DependencyType,
    disk::{Disk, DiskIo, PackageManager, PnpmWorkspace},
    env::Env,
    errors::SyncpackError,
    json_pointer, logger,
    rcfile::{Rcfile, from_disk::name_of},
    registry::{client::RegistryClient, config::RegistryConfig, release_age::ReleaseAgePolicy, updates::RegistryUpdates},
    source::SourceKind,
    source_patterns::get_source_patterns,
    sources::Sources,
    tui::Tui,
    unmatched_sources::report_unmatched_sources,
    visit_formatting::visit_formatting,
    visit_packages::visit_packages,
  },
  log::log,
  std::{mem, sync::Arc},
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
  let (registry_config, registry_warnings) = load_registry_config(&cli, io, env, &disk)?;
  let rcfile_name = name_of(&disk.cwd, &rcfile.filepath);
  let config_warnings = left_out_config_dependency_warnings(&disk)
    .chain(left_out_custom_type_warnings(
      &disk,
      &rcfile_name,
      &rcfile.contents.all_dependency_types,
    ))
    .chain(registry_warnings)
    .collect();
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

/// Each config dependency which owns catalogs or overrides, which syncpack
/// neither checks nor writes
fn left_out_config_dependency_warnings(disk: &Disk) -> impl Iterator<Item = ConfigWarning> + '_ {
  disk.pnpm_workspace.iter().flat_map(|workspace| {
    workspace
      .config_dependency_delegations()
      .into_iter()
      .filter_map(|(name, left_out)| {
        let (settings, catalog_users) = match (left_out.catalogs, left_out.overrides) {
          (true, true) => (
            "catalogs and overrides",
            ", and leaves out every dependency which uses one of its catalogs with catalog:",
          ),
          (true, false) => ("catalogs", ", and leaves out every dependency which uses one with catalog:"),
          (false, true) => ("overrides", ""),
          (false, false) => return None,
        };
        Some(format!(
          "delegates {settings} to the config dependency {name}; syncpack does not check or write them{catalog_users}"
        ))
      })
      .map(|message| include_warning(workspace, message))
  })
}

/// Each custom type read from pnpm-workspace.yaml whose path is under a plain
/// setting a config dependency owns, which syncpack neither checks nor writes
fn left_out_custom_type_warnings<'a>(
  disk: &'a Disk,
  rcfile_name: &'a str,
  dep_types: &'a [DependencyType],
) -> impl Iterator<Item = ConfigWarning> + 'a {
  disk.pnpm_workspace.iter().flat_map(move |workspace| {
    dep_types
      .iter()
      .filter(|dep_type| matches!(dep_type.source, SourceKind::PnpmWorkspace))
      .filter_map(move |dep_type| {
        workspace
          .config_dependency_owning_plain_setting(&dep_type.path)
          .map(|config_dependency| ConfigWarning {
            source: rcfile_name.to_string(),
            key: format!("customTypes.{}", dep_type.name),
            message: format!(
              "reads {setting}, which the config dependency {config_dependency} owns; syncpack does not check or write it",
              setting = first_segment(&dep_type.path)
            ),
          })
      })
  })
}

/// The top-level setting a JSON pointer starts at, unescaped as the reader sees it
fn first_segment(pointer: &str) -> String {
  json_pointer::keys(pointer).next().unwrap_or_default()
}

fn include_warning(workspace: &PnpmWorkspace, message: String) -> ConfigWarning {
  ConfigWarning {
    source: workspace.root().filepath.display().to_string(),
    key: "include".to_string(),
    message,
  }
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
  RegistryConfig::load(io, env, package_manager, disk.yarn_flavour, &cli.cwd, disk.pnpm_workspace.as_ref())
    .map_err(SyncpackError::RegistryConfigError)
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
pub fn run<D: DiskIo>(
  mut ctx: Context,
  registry_updates: Option<RegistryUpdates>,
  io: &D,
  tui: &dyn Tui,
) -> Result<Context, SyncpackError> {
  print_config_warnings(&mut ctx);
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

/// Printed once, before any command's output, so they are taken from `ctx`
fn print_config_warnings(ctx: &mut Context) {
  update::render_warnings(&mem::take(&mut ctx.config_warnings))
    .into_iter()
    .for_each(|(level, line)| log!(level, "{line}"));
}
