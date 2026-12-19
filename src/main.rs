use {
  crate::{
    cli::Cli,
    context::Context,
    disk::LiveDiskIo,
    env::Env,
    errors::SyncpackError,
    registry::{
      cache::default_cache_filepath,
      cached_client::CachedRegistryClient,
      client::{LiveRegistryClient, RegistryClient},
    },
    tui::LiveTui,
  },
  clap::error::ErrorKind,
  log::{debug, error},
  std::{process::exit, sync::Arc},
};

mod catalog_name;
#[cfg(test)]
#[path = "catalog_name_test.rs"]
mod catalog_name_test;
mod catalog_strategy;
#[cfg(test)]
#[path = "catalog_strategy_test.rs"]
mod catalog_strategy_test;
mod cli;
mod commands;
mod config_warning;
mod context;
mod dependency;
mod disk;
mod env;
mod errors;
mod glob;
mod group_selector;
mod instance;
mod json_pointer;
mod logger;
mod npm_override_key;
mod parallel;
mod pnpm_override_key;
#[cfg(test)]
#[path = "pnpm_override_key_test.rs"]
mod pnpm_override_key_test;
mod rcfile;
mod registry;
mod source;
mod source_patterns;
mod sources;
#[cfg(test)]
#[path = "test/test.rs"]
mod test;
mod yarn_resolution_key;
#[cfg(test)]
#[path = "yarn_resolution_key_test.rs"]
mod yarn_resolution_key_test;
pub use ::syncpack::specifier::{self, semver_range};
mod syncpack;
mod tui;
mod unmatched_sources;
mod version_group;
mod visit_formatting;
mod visit_packages;

fn main() {
  logger::init();
  let args: Vec<String> = std::env::args().collect();
  let cli = Cli::parse(&args);
  let result = async_runtime(&cli).block_on(run(cli));
  if let Err(error) = result {
    exit_with(error);
  }
}

/// The runtime which async code runs on. Only `update` waits on anything:
/// it talks to the registry on a pool of threads. Every other command runs
/// straight through, and starting that pool for them is wasted work.
fn async_runtime(cli: &Result<Cli, SyncpackError>) -> tokio::runtime::Runtime {
  let waits_on_the_registry = cli.as_ref().is_ok_and(|cli| cli.subcommand.asks_the_registry());
  let mut runtime = if waits_on_the_registry {
    tokio::runtime::Builder::new_multi_thread()
  } else {
    tokio::runtime::Builder::new_current_thread()
  };
  runtime.enable_all().build().expect("Failed building the Runtime")
}

/// Run the command the user asked for: read the project, work out the state
/// of every instance, then report or fix.
async fn run(cli: Result<Cli, SyncpackError>) -> Result<(), SyncpackError> {
  let cli = cli?;
  // Before anything else, so lines logged while setting up are not lost
  logger::configure(&cli);
  let env = Env::from_process();
  let io = Arc::new(LiveDiskIo::new());
  let registry_client = registry_client(&cli, &env, &io);
  let tui = LiveTui::new();
  // A clone, so the cache is saved when `registry_client` drops after `run`
  let (ctx, registry_updates) = syncpack::syncpack(cli, &*io, &env, registry_client.clone()).await?;
  debug!("config: {:#?}", ctx.config);
  debug!("registry config: {:#?}", ctx.registry_config);
  // The process exits next, so the `Context` is not freed piece by piece
  syncpack::run(ctx, registry_updates, &*io, &tui).map(Context::release)
}

/// What `update` asks the npm registry through, which remembers answers on
/// disk unless told not to. Other commands never ask and have none.
fn registry_client(cli: &Cli, env: &Env, io: &Arc<LiveDiskIo>) -> Option<Arc<dyn RegistryClient>> {
  if !cli.subcommand.asks_the_registry() {
    return None;
  }
  let cache_filepath = (!cli.no_cache).then(|| default_cache_filepath(env)).flatten();
  Some(match cache_filepath {
    Some(filepath) => Arc::new(CachedRegistryClient::new(LiveRegistryClient::new(), Arc::clone(io), filepath)),
    None => Arc::new(LiveRegistryClient::new()),
  })
}

/// Print what went wrong and leave. Help and the version number arrive as
/// errors too: they are printed, and are not failures.
fn exit_with(error: SyncpackError) {
  if let SyncpackError::CliError(clap_err) = &error
    && matches!(clap_err.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion)
  {
    println!("{clap_err}");
    return;
  }
  let msg = error.to_string();
  if !msg.is_empty() {
    error!("{error}");
  }
  exit(1);
}
