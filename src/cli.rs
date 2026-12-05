use {
  crate::{errors::SyncpackError, group_selector::GroupSelector, rcfile::SourceMode},
  clap::ArgMatches,
  itertools::Itertools,
  log::LevelFilter,
  std::{env, path::PathBuf, str::FromStr},
};

#[cfg(test)]
#[path = "cli_test.rs"]
mod cli_test;
mod definition;
mod subcommand;

pub use subcommand::{Inspection, Subcommand};

#[derive(Debug)]
pub enum SortBy {
  Count,
  Name,
}

pub use syncpack_specifier::update_target::UpdateTarget;

#[derive(Clone, Copy, Debug)]
pub enum ReporterKind {
  Pretty,
  Json,
}

#[derive(Debug)]
pub struct Cli {
  /// Whether to check formatting instead of fixing it
  pub check: bool,
  /// Absolute path to a specific config file to use
  pub config_path: Option<PathBuf>,
  /// The path to the root of the project
  pub cwd: PathBuf,
  /// Whether to disable ANSI color codes in terminal output
  pub disable_ansi: bool,
  /// Whether to simulate changes without writing them to disk
  pub dry_run: bool,
  /// CLI filter combining --dependencies, --dependency-types, --packages,
  /// and --specifier-types options into a single GroupSelector
  pub filters: Option<GroupSelector>,
  /// Which severity levels of logging to display
  #[allow(dead_code)]
  pub log_levels: Vec<LevelFilter>,
  /// Whether to indicate that a dependency is a package developed locally
  pub show_hints: bool,
  /// Whether to output ignored dependencies regardless
  pub show_ignored: bool,
  /// Whether to list every affected instance of a dependency when listing
  /// version or semver range mismatches
  pub show_instances: bool,
  /// Whether to show the name of the status code for each dependency and
  /// instance, such as `HighestSemverMismatch`
  pub show_status_codes: bool,
  /// Whether to sort dependencies and instances by name A-Z or by descending
  /// count
  pub sort: SortBy,
  /// Glob patterns for package.json files to inspect
  pub source_patterns: Vec<String>,
  /// Whether `--source` / `source` patterns replace or extend workspace
  /// discovery. `None` means "fall back to the rcfile's `sourceMode`".
  pub source_mode: Option<SourceMode>,
  /// The subcommand that the user is running
  pub subcommand: Subcommand,
  /// How greedy npm updates should be
  pub target: UpdateTarget,
  /// Output format for fix and format commands
  pub reporter: ReporterKind,
  /// Whether `update` should drive an interactive picker. Mutually
  /// exclusive with `check` at the clap level.
  pub interactive: bool,
  /// Whether to bypass the on-disk npm registry cache. Only meaningful
  /// for `update`.
  pub no_cache: bool,
}

impl Default for Cli {
  fn default() -> Self {
    Self {
      check: false,
      config_path: None,
      cwd: env::current_dir().unwrap_or_default(),
      disable_ansi: false,
      dry_run: false,
      filters: None,
      log_levels: vec![LevelFilter::Info, LevelFilter::Warn, LevelFilter::Error],
      reporter: ReporterKind::Pretty,
      show_hints: false,
      show_ignored: false,
      show_instances: false,
      show_status_codes: false,
      sort: SortBy::Name,
      source_patterns: vec!["package.json".to_string(), "**/package.json".to_string()],
      source_mode: None,
      subcommand: Subcommand::Lint,
      target: UpdateTarget::Latest,
      interactive: false,
      no_cache: false,
    }
  }
}

impl Cli {
  /// Parse all command-line arguments from the user into a `Cli` struct
  pub fn parse(args: &[String]) -> Result<Self, SyncpackError> {
    fn from_arg_matches(subcommand: Subcommand, matches: &ArgMatches) -> Cli {
      let cwd = env::current_dir().unwrap();
      let dependencies = get_patterns(matches, "dependencies");
      let dependency_types = get_patterns(matches, "dependency-types");
      let packages = get_patterns(matches, "packages");
      let specifier_types = get_patterns(matches, "specifier-types");
      let filters = if dependencies.is_empty() && dependency_types.is_empty() && packages.is_empty() && specifier_types.is_empty() {
        None
      } else {
        Some(GroupSelector::new(
          dependencies,
          dependency_types,
          "CLI filters".to_string(),
          packages,
          specifier_types,
        ))
      };
      Cli {
        check: (matches!(&subcommand, Subcommand::Format | Subcommand::Update)) && matches.get_flag("check"),
        config_path: matches.get_one::<PathBuf>("config").map(|config_path| {
          if config_path.is_absolute() {
            config_path.clone()
          } else {
            cwd.join(config_path)
          }
        }),
        interactive: matches!(&subcommand, Subcommand::Update)
          && matches.try_get_one::<bool>("interactive").ok().flatten().copied().unwrap_or(false),
        no_cache: matches!(&subcommand, Subcommand::Update)
          && matches.try_get_one::<bool>("no-cache").ok().flatten().copied().unwrap_or(false),
        cwd,
        disable_ansi: matches.get_flag("no-ansi"),
        dry_run: (matches!(&subcommand, Subcommand::Fix | Subcommand::Format | Subcommand::Update)) && matches.get_flag("dry-run"),
        filters,
        log_levels: get_log_levels(matches),
        reporter: get_reporter(&subcommand, matches),
        show_hints: should_show(matches, "hints"),
        show_ignored: should_show(matches, "ignored"),
        show_instances: should_show(matches, "instances"),
        show_status_codes: should_show(matches, "statuses"),
        sort: get_order_by(matches),
        source_patterns: get_patterns(matches, "source"),
        source_mode: get_source_mode(matches),
        subcommand,
        target: get_target(matches),
      }
    }

    fn from_deprecated(subcommand: Subcommand) -> Cli {
      Cli {
        subcommand,
        ..Default::default()
      }
    }

    definition::create()
      .try_get_matches_from(args)
      .map_err(SyncpackError::CliError)
      .and_then(|matches| {
        matches
          .subcommand()
          .and_then(|subcommand| match subcommand {
            ("fix", matches) => Some(from_arg_matches(Subcommand::Fix, matches)),
            ("fix-mismatches", _) => Some(from_deprecated(Subcommand::FixMismatches)),
            ("format", matches) => Some(from_arg_matches(Subcommand::Format, matches)),
            ("json", matches) => Some(from_arg_matches(Subcommand::Json, matches)),
            ("lint", matches) => Some(from_arg_matches(Subcommand::Lint, matches)),
            ("lint-semver-ranges", _) => Some(from_deprecated(Subcommand::LintSemverRanges)),
            ("list", matches) => Some(from_arg_matches(Subcommand::List, matches)),
            ("list-mismatches", _) => Some(from_deprecated(Subcommand::ListMismatches)),
            ("prompt", _) => Some(from_deprecated(Subcommand::Prompt)),
            ("set-semver-ranges", _) => Some(from_deprecated(Subcommand::SetSemverRanges)),
            ("update", matches) => Some(from_arg_matches(Subcommand::Update, matches)),
            _ => None,
          })
          .ok_or(SyncpackError::NoSubcommand)
      })
  }
}

fn get_order_by(matches: &ArgMatches) -> SortBy {
  matches
    .try_get_one::<String>("sort")
    .ok()
    .flatten()
    .map(|sort| match sort.as_str() {
      "count" => SortBy::Count,
      "name" => SortBy::Name,
      _ => unreachable!(),
    })
    .unwrap_or(SortBy::Name)
}

fn get_patterns(matches: &ArgMatches, option_name: &str) -> Vec<String> {
  matches
    .try_get_many::<String>(option_name)
    .ok()
    .flatten()
    .map(|source| source.into_iter().map(|source| source.to_owned()).collect_vec())
    .unwrap_or_default()
}

fn get_source_mode(matches: &ArgMatches) -> Option<SourceMode> {
  matches
    .try_get_one::<String>("source-mode")
    .ok()
    .flatten()
    .and_then(|value| SourceMode::from_str(value).ok())
}

fn get_reporter(subcommand: &Subcommand, matches: &ArgMatches) -> ReporterKind {
  if matches!(subcommand, Subcommand::Fix | Subcommand::Format) {
    match matches.get_one::<String>("reporter").map(|s| s.as_str()) {
      Some("json") => ReporterKind::Json,
      _ => ReporterKind::Pretty,
    }
  } else {
    ReporterKind::Pretty
  }
}

fn get_target(matches: &ArgMatches) -> UpdateTarget {
  matches
    .try_get_one::<String>("target")
    .ok()
    .flatten()
    .map(|target| match target.as_str() {
      "latest" => UpdateTarget::Latest,
      "minor" => UpdateTarget::Minor,
      "patch" => UpdateTarget::Patch,
      _ => unreachable!(),
    })
    .unwrap_or(UpdateTarget::Latest)
}

fn should_show(matches: &ArgMatches, name: &str) -> bool {
  matches
    .try_get_many::<String>("show")
    .ok()
    .flatten()
    .map(|show| {
      let names = show.collect_vec();
      if names.contains(&&"all".to_string()) {
        true
      } else if names.contains(&&"none".to_string()) {
        false
      } else {
        names.contains(&&name.to_string())
      }
    })
    .unwrap_or(false)
}

fn get_log_levels(matches: &ArgMatches) -> Vec<LevelFilter> {
  let chosen_values = matches
    .try_get_many::<String>("log-levels")
    .ok()
    .flatten()
    .unwrap_or_default()
    .collect_vec();
  vec![
    ("off", LevelFilter::Off),
    ("error", LevelFilter::Error),
    ("warn", LevelFilter::Warn),
    ("info", LevelFilter::Info),
    ("debug", LevelFilter::Debug),
  ]
  .into_iter()
  .filter(|(name, _)| {
    chosen_values
      .iter()
      .any(|choice| choice == &&"all".to_string() || choice == &&name.to_string())
  })
  .map(|(_, level)| level)
  .collect_vec()
}
