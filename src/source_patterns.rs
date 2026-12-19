use {
  crate::{
    context::Config,
    disk::{Disk, PackageManager},
    rcfile::SourceMode,
  },
  log::debug,
};

#[cfg(test)]
#[path = "source_patterns_test.rs"]
mod source_patterns_test;

trait DebugNone {
  fn debug_none(self, msg: &str) -> Self;
}

impl<T> DebugNone for Option<T> {
  fn debug_none(self, msg: &str) -> Self {
    if self.is_none() {
      debug!("{msg}");
    }
    self
  }
}

/// Based on the user's config file and command line `--source` options, return
/// the source glob patterns which should be used to resolve package.json files
pub fn get_source_patterns(config: &Config, disk: &Disk) -> Vec<String> {
  let source_mode = config.cli.source_mode.unwrap_or(config.rcfile.source_mode);
  let user_patterns = get_user_patterns(config).map(normalise_patterns);
  let discovered = get_discovered_patterns(disk).map(append_root_package_json).map(normalise_patterns);

  match source_mode {
    SourceMode::Replace => user_patterns
      .or(discovered)
      .debug_none("Using default source patterns")
      .unwrap_or_else(get_default_patterns),
    SourceMode::Extend => match (discovered, user_patterns) {
      (Some(mut d), Some(u)) => {
        d.extend(u);
        d
      }
      (Some(d), None) => d,
      (None, Some(u)) => u,
      (None, None) => {
        debug!("Using default source patterns");
        get_default_patterns()
      }
    },
  }
}

/// The patterns written by the user or found in the project, as they were
/// written. Unlike `get_source_patterns`, adds neither the root package.json
/// nor the defaults, so is empty when nothing was declared.
pub fn get_declared_patterns(config: &Config, disk: &Disk) -> Vec<String> {
  let user_patterns = get_user_patterns(config);
  match config.cli.source_mode.unwrap_or(config.rcfile.source_mode) {
    SourceMode::Replace => user_patterns.or_else(|| get_discovered_patterns(disk)).unwrap_or_default(),
    SourceMode::Extend => [get_discovered_patterns(disk), user_patterns]
      .into_iter()
      .flatten()
      .flatten()
      .collect(),
  }
}

fn get_user_patterns(config: &Config) -> Option<Vec<String>> {
  get_cli_patterns(config)
    .debug_none("No --source patterns provided")
    .or_else(|| get_rcfile_patterns(config))
    .debug_none("No .source patterns in rcfile")
}

fn get_discovered_patterns(disk: &Disk) -> Option<Vec<String>> {
  get_package_manager_patterns(disk)
    .or_else(|| get_lerna_patterns(disk))
    .debug_none("No packages in lerna.json")
}

/// Get source patterns provided via the `--source` CLI option
fn get_cli_patterns(config: &Config) -> Option<Vec<String>> {
  (!config.cli.source_patterns.is_empty()).then(|| config.cli.source_patterns.clone())
}

/// Get source patterns from the syncpack config file
fn get_rcfile_patterns(config: &Config) -> Option<Vec<String>> {
  (!config.rcfile.source.is_empty()).then(|| config.rcfile.source.clone())
}

/// Look for source patterns where the project's package manager reads them:
/// `pnpm-workspace.yaml` for pnpm, `workspaces` in package.json for the rest
fn get_package_manager_patterns(disk: &Disk) -> Option<Vec<String>> {
  match disk.package_manager {
    Some(PackageManager::Pnpm) => get_pnpm_patterns(disk).debug_none("No packages in pnpm-workspace.yaml"),
    _ => get_npm_and_yarn_patterns(disk).debug_none("No workspaces patterns in package.json"),
  }
}

/// Look for source patterns in the `package.json` file in the locations
/// searched by `npm`, `yarn` and `bun`
fn get_npm_and_yarn_patterns(disk: &Disk) -> Option<Vec<String>> {
  let contents = &disk.package_json_root()?.contents;
  contents
    .pointer("/workspaces/packages")
    .or_else(|| contents.get("workspaces"))
    .and_then(|v| v.as_array())
    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

/// Look for source patterns in the `pnpm-workspace.yaml` file
fn get_pnpm_patterns(disk: &Disk) -> Option<Vec<String>> {
  disk
    .pnpm_workspace
    .as_ref()?
    .root()
    .contents
    .get("packages")
    .and_then(|v| v.as_sequence())
    .map(|seq| seq.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

/// Look for source patterns in the `lerna.json` file
fn get_lerna_patterns(disk: &Disk) -> Option<Vec<String>> {
  disk
    .lerna_json
    .as_ref()?
    .contents
    .get("packages")
    .and_then(|v| v.as_array())
    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

/// Default source patterns to use if no other source patterns are found
fn get_default_patterns() -> Vec<String> {
  vec![String::from("/package.json"), String::from("packages/*/package.json")]
}

fn append_root_package_json(mut patterns: Vec<String>) -> Vec<String> {
  patterns.push("package.json".to_string());
  patterns
}

fn normalise_patterns(patterns: Vec<String>) -> Vec<String> {
  patterns.into_iter().map(normalise_pattern).collect()
}

/// Normalize a source pattern by:
/// 1. Preserving negation prefix (`!`) through normalization
/// 2. Ensuring pattern ends with /package.json when no explicit `.json` filename was given
/// 3. Removing a leading `./` and trailing `/`
/// 4. Anchoring slashless patterns to the workspace root with a leading `/`
///
/// A backslash is left alone: as in node-glob, it escapes the character
/// after it.
///
/// Examples:
/// - "projects/libs/*" -> "projects/libs/*/package.json"
/// - "package.json" -> "/package.json"
/// - "packages/x\\[1\\]" -> "packages/x\\[1\\]/package.json"
/// - "!apps/test2" -> "!apps/test2/package.json"
/// - "packages/*/package.public.json" -> "packages/*/package.public.json"
pub fn normalise_pattern(mut pattern: String) -> String {
  let negated = pattern.starts_with('!');
  if negated {
    pattern.remove(0);
  }
  let mut normalized = without_dot_slashes(&pattern).to_string();
  if normalized.is_empty() || normalized == "." {
    normalized = "package.json".to_string();
  } else if !basename_ends_with_json(&normalized) {
    normalized = format!("{normalized}/package.json");
  }
  if !normalized.contains('/') {
    normalized = format!("/{normalized}");
  }
  if negated { format!("!{normalized}") } else { normalized }
}

/// `pattern` without any leading `./` or trailing `/`
fn without_dot_slashes(mut pattern: &str) -> &str {
  while let Some(rest) = pattern.strip_prefix("./") {
    pattern = rest;
  }
  pattern.trim_end_matches('/')
}

fn basename_ends_with_json(pattern: &str) -> bool {
  let basename = pattern.rsplit('/').next().unwrap_or(pattern);
  basename.ends_with(".json")
}
