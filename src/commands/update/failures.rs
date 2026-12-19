//! What `update` says about the registry lookups which went wrong: the
//! config it could not use, the hosts which gave no publish times and the
//! packages it could not look up.

use {
  crate::{
    commands::ui::text::printable,
    config_warning::ConfigWarning,
    disk::PackageManager,
    registry::{
      client::TransportKind,
      config::{RegistryConfig, RequestError},
      updates::{Failure, FailureReason, Outcome},
    },
  },
  itertools::Itertools,
  log::Level,
  reqwest::StatusCode,
  std::collections::BTreeSet,
};

/// One line per config warning, in the order they were read
pub fn render_warnings(warnings: &[ConfigWarning]) -> Vec<(Level, String)> {
  warnings
    .iter()
    .map(|ConfigWarning { source, key, message }| (Level::Warn, printable(&format!("{source}: {key} {message}"))))
    .collect()
}

/// One line per registry host `minimumReleaseAge` could not be applied to
pub fn render_untimed_hosts(hosts: &BTreeSet<String>) -> Vec<(Level, String)> {
  hosts
    .iter()
    .map(|host| format!("minimumReleaseAge is not enforced for packages from {host}: it sends no publish times"))
    .map(|line| (Level::Warn, printable(&line)))
    .collect()
}

/// One line per package which could not be looked up, by name
pub fn render_failures(
  failures: &[Failure],
  registry_config: &RegistryConfig,
  package_manager: Option<PackageManager>,
) -> Vec<(Level, String)> {
  failures
    .iter()
    .sorted_by_key(|&failure| (&failure.internal_name, &failure.package_name))
    .map(|failure| (Level::Error, printable(&failure_line(failure, registry_config, package_manager))))
    .collect()
}

/// A sent request names only its host; one never sent names the config key behind it, never the host
fn failure_line(
  Failure {
    internal_name,
    package_name,
    reason,
  }: &Failure,
  registry_config: &RegistryConfig,
  package_manager: Option<PackageManager>,
) -> String {
  let name = match internal_name == package_name {
    true => internal_name.clone(),
    false => format!("{internal_name} ({package_name})"),
  };
  match reason {
    FailureReason::NotSent(RequestError::InvalidRoute { source, key }) => {
      format!("{name}: not requested, {key} in {source} is not a valid registry url")
    }
    FailureReason::NotSent(RequestError::UnsafeName) => {
      format!("{name}: not requested, the name cannot be made into a safe registry url")
    }
    FailureReason::NotSent(RequestError::InsecureAuth { source }) => {
      format!("{name}: not requested, auth from {source} is never sent over http")
    }
    FailureReason::NotSent(RequestError::UnusableAuth { source }) => {
      format!("{name}: not requested, auth from {source} is not a valid header value")
    }
    FailureReason::Sent {
      host,
      outcome,
      auth_source,
    } => {
      let what = match outcome {
        Outcome::Status(status) => format!("{} from", status.as_u16()),
        Outcome::Transport(TransportKind::Connect) => "could not connect to".to_string(),
        Outcome::Transport(TransportKind::Timeout) => "timed out waiting for".to_string(),
        Outcome::Transport(TransportKind::RedirectRefused) => "refused a redirect from".to_string(),
        Outcome::Transport(TransportKind::BadResponse) => "bad response from".to_string(),
        Outcome::Transport(TransportKind::Other) => "request failed for".to_string(),
      };
      let auth = auth_source
        .as_ref()
        .map_or_else(|| "(no auth sent)".to_string(), |source| format!("(auth from {source})"));
      let line = format!("{name}: {what} {host} {auth}");
      let auth_failed = is_auth_failure(reason);
      let unscoped = auth_failed.then(|| registry_config.withheld_auth(package_name)).flatten();
      let placeholder = (auth_failed && auth_source.is_none())
        .then(|| registry_config.withheld_placeholder(package_name))
        .flatten();
      match (unscoped, placeholder) {
        (Some(source), _) => {
          format!("{line} - credentials from {source} are not sent to unscoped packages while npmAlwaysAuth is not true for this registry")
        }
        (None, Some(source)) => format!("{line} - {}", placeholder_fix(package_manager, source)),
        (None, None) => line,
      }
    }
  }
}

/// Where credentials a project file names by placeholder must move to be sent
fn placeholder_fix(package_manager: Option<PackageManager>, source: &str) -> String {
  match package_manager {
    Some(PackageManager::Pnpm) => "credentials in the project .npmrc hold ${}, which syncpack does not expand in a project file: move them to ~/.npmrc or point PNPM_CONFIG_NPMRC_AUTH_FILE at that file".to_string(),
    _ if source.ends_with(".yarnrc.yml") => format!(
      "credentials in {source} hold ${{}}, which syncpack does not expand there: put them under npmRegistries in ~/.yarnrc.yml, or set YARN_NPM_REGISTRY_SERVER and YARN_NPM_AUTH_TOKEN"
    ),
    _ if source.ends_with("bunfig.toml") => format!(
      "credentials in {source} name a $variable, which syncpack does not expand in a project file: move them to the global .bunfig.toml"
    ),
    _ => format!(
      "credentials in {source} hold ${{}}, which syncpack does not expand in a project file: move them to ~/.npmrc or point NPM_CONFIG_USERCONFIG at that file"
    ),
  }
}

/// The registry refused the request, or the credentials it needs would not be sent
pub fn is_auth_failure(reason: &FailureReason) -> bool {
  match reason {
    FailureReason::NotSent(RequestError::InsecureAuth { .. } | RequestError::UnusableAuth { .. }) => true,
    FailureReason::Sent {
      outcome: Outcome::Status(status),
      ..
    } => [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(status),
    _ => false,
  }
}
