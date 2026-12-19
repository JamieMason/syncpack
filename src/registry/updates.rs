use {
  crate::{
    dependency::{UpdateName, UpdateUrl},
    group_selector::GroupSelector,
    instance::Instance,
    logger,
    registry::{
      client::{AllPackageVersions, RegistryClient, RegistryError, TransportKind},
      config::{RegistryConfig, RequestError, host_port},
      release_age::ReleaseAgePolicy,
    },
    specifier::Specifier,
    version_group::VersionGroup,
  },
  indicatif::{MultiProgress, ProgressBar, ProgressStyle},
  itertools::Itertools,
  log::debug,
  reqwest::StatusCode,
  std::{
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
  },
  tokio::{
    sync::Semaphore,
    task::{JoinHandle, spawn},
  },
};

#[cfg(test)]
#[path = "updates_test.rs"]
mod updates_test;

type FetchHandle = JoinHandle<Result<Arc<AllPackageVersions>, RegistryError>>;

/// The result of fetching package versions from the npm registry.
pub struct RegistryUpdates {
  /// All updates from the npm registry keyed by internal dependency name
  pub updates_by_internal_name: HashMap<String, Vec<Rc<Specifier>>>,
  /// Per-version publish timestamps (ISO 8601) keyed by internal
  /// dependency name. Used by the `update` UI to render a `~Nd` /
  /// `~Nmo` / `~N.Ny` "how stale" hint next to each version.
  pub times_by_internal_name: HashMap<String, HashMap<String, String>>,
  /// Every dependency which could not be looked up, once per name it is requested as
  pub failed: Vec<Failure>,
  /// `host[:port]` of each registry which sent versions without a publish time for any of them, while a release age is set
  pub untimed_hosts: BTreeSet<String>,
}

#[derive(Debug)]
pub struct Failure {
  pub internal_name: String,
  /// The name requested from the registry, which differs from `internal_name` for an alias
  pub package_name: String,
  pub reason: FailureReason,
}

#[derive(Debug)]
pub enum FailureReason {
  /// No request was made
  NotSent(RequestError),
  Sent {
    /// `host[:port]` of the url requested, before any redirect
    host: String,
    outcome: Outcome,
    /// Where the credentials sent came from, if any were
    auth_source: Option<String>,
  },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
  Status(StatusCode),
  Transport(TransportKind),
}

/// What a failed request is reported with, kept before its `UpdateUrl` moves into the task sending it
struct Pending {
  internal_name: String,
  package_name: String,
  host: String,
  auth_source: Option<String>,
}

impl RegistryUpdates {
  /// Fetch every version specifier ever published for all updateable
  /// dependencies in the project, from the registry `registry_config` routes
  /// each one to.
  pub async fn fetch(
    client: &Arc<dyn RegistryClient>,
    registry_config: &RegistryConfig,
    version_groups: &[VersionGroup],
    arena: &[Instance],
    filters: Option<&GroupSelector>,
    max_concurrent_requests: usize,
    release_age: &ReleaseAgePolicy,
  ) -> Self {
    let (update_urls, not_sent) = get_unique_update_urls(version_groups, arena, filters, registry_config);
    let cutoff_unix_seconds = age_cutoff_unix_seconds(release_age.minutes);
    let handles = start_fetches(client, update_urls, max_concurrent_requests).await;
    let mut updates = Self::with_failures(not_sent);
    for (pending, handle) in handles {
      match handle.await {
        Ok(Ok(package_meta)) => updates.record_versions(&pending, &package_meta, release_age, cutoff_unix_seconds),
        Ok(Err(err)) => {
          debug!("{err}");
          updates.record_failure(pending, outcome_of(err));
        }
        Err(err) => {
          debug!("{err}");
          updates.record_failure(pending, Outcome::Transport(TransportKind::Other));
        }
      }
    }
    logger::print_worker_lines();
    updates
  }

  fn with_failures(failed: Vec<Failure>) -> Self {
    Self {
      updates_by_internal_name: HashMap::new(),
      times_by_internal_name: HashMap::new(),
      failed,
      untimed_hosts: BTreeSet::new(),
    }
  }

  /// Keep every version old enough for the release age policy, with the
  /// times they were published.
  fn record_versions(
    &mut self,
    pending: &Pending,
    package_meta: &AllPackageVersions,
    release_age: &ReleaseAgePolicy,
    cutoff_unix_seconds: Option<i64>,
  ) {
    let all_updates = self.updates_by_internal_name.entry(pending.internal_name.clone()).or_default();
    for version in package_meta.versions.iter() {
      if release_age.exclude.is_exempt(&pending.package_name, version) || !is_too_recent(version, &package_meta.times, cutoff_unix_seconds)
      {
        all_updates.push(Specifier::new(version));
      }
    }
    if release_age.minutes > 0 && has_no_publish_times(package_meta) && !release_age.exclude.exempts_every_version(&pending.package_name) {
      self.untimed_hosts.insert(pending.host.clone());
    }
    self
      .times_by_internal_name
      .insert(pending.internal_name.clone(), package_meta.times.clone());
  }

  fn record_failure(&mut self, pending: Pending, outcome: Outcome) {
    self.failed.push(Failure {
      internal_name: pending.internal_name,
      package_name: pending.package_name,
      reason: FailureReason::Sent {
        host: pending.host,
        outcome,
        auth_source: pending.auth_source,
      },
    });
  }
}

/// Send a request for each url, no more than `max_concurrent_requests` at a
/// time, each shown with a spinner while it runs.
async fn start_fetches(
  client: &Arc<dyn RegistryClient>,
  update_urls: Vec<(Pending, UpdateUrl)>,
  max_concurrent_requests: usize,
) -> Vec<(Pending, FetchHandle)> {
  let semaphore = Arc::new(Semaphore::new(max_concurrent_requests));
  let progress_bars = Arc::new(MultiProgress::new());
  let mut handles: Vec<(Pending, FetchHandle)> = vec![];
  for (pending, update_url) in update_urls {
    let permit = Arc::clone(&semaphore).acquire_owned().await;
    let client = Arc::clone(client);
    let progress_bars = Arc::clone(&progress_bars);
    handles.push((
      pending,
      spawn(async move {
        let _permit = permit;
        fetch_with_spinner(&client, &update_url, &progress_bars).await
      }),
    ));
  }
  handles
}

async fn fetch_with_spinner(
  client: &Arc<dyn RegistryClient>,
  update_url: &UpdateUrl,
  progress_bars: &MultiProgress,
) -> Result<Arc<AllPackageVersions>, RegistryError> {
  let progress_bar = progress_bars.add(ProgressBar::new_spinner());
  progress_bar.enable_steady_tick(Duration::from_millis(100));
  progress_bar.set_style(ProgressStyle::default_spinner());
  progress_bar.set_message(update_url.internal_name.clone());
  let package_meta = client.fetch(update_url).await;
  progress_bar.finish_and_clear();
  progress_bars.remove(&progress_bar);
  package_meta
}

/// Whether the registry sent versions without a publish time for any of them.
fn has_no_publish_times(package_meta: &AllPackageVersions) -> bool {
  !package_meta.versions.is_empty() && !package_meta.versions.iter().any(|version| package_meta.times.contains_key(version))
}

fn outcome_of(err: RegistryError) -> Outcome {
  match err {
    RegistryError::HttpError { status, .. } => Outcome::Status(status),
    RegistryError::FetchError { kind, .. } => Outcome::Transport(kind),
  }
}

/// Compute the UNIX-second cutoff for the age filter. Returns `None` when
/// filtering is disabled (`minimum_release_age_minutes == 0`) or when the
/// system clock is before the UNIX epoch.
pub(crate) fn age_cutoff_unix_seconds(minimum_release_age_minutes: u64) -> Option<i64> {
  if minimum_release_age_minutes == 0 {
    return None;
  }
  let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
  let minimum_release_age_seconds = i64::try_from(minimum_release_age_minutes).unwrap_or(i64::MAX).saturating_mul(60);
  Some(now.saturating_sub(minimum_release_age_seconds))
}

/// `true` when the version was published after the cutoff and so should
/// be filtered out. Versions absent from `times` are kept.
pub(crate) fn is_too_recent(version: &str, times: &HashMap<String, String>, cutoff_unix_seconds: Option<i64>) -> bool {
  let Some(cutoff) = cutoff_unix_seconds else { return false };
  let Some(timestamp) = times.get(version) else { return false };
  match parse_rfc3339_to_unix_seconds(timestamp) {
    Some(published_at) => published_at > cutoff,
    None => false,
  }
}

/// Parse an RFC 3339 / ISO 8601 timestamp such as
/// `"2024-01-15T10:30:00.000Z"` into UNIX seconds. Returns `None` for
/// any input that does not match the npm registry's fixed format.
///
/// Implements Howard Hinnant's date algorithm
/// (<https://howardhinnant.github.io/date_algorithms.html>) for the
/// civil → days-since-epoch conversion so we avoid pulling in a date
/// crate for one call site.
pub(crate) fn parse_rfc3339_to_unix_seconds(s: &str) -> Option<i64> {
  let bytes = s.as_bytes();
  if bytes.len() < 20 || !s.ends_with('Z') {
    return None;
  }
  let year: i32 = std::str::from_utf8(&bytes[0..4]).ok()?.parse().ok()?;
  if bytes[4] != b'-' {
    return None;
  }
  let month: u32 = std::str::from_utf8(&bytes[5..7]).ok()?.parse().ok()?;
  if bytes[7] != b'-' {
    return None;
  }
  let day: u32 = std::str::from_utf8(&bytes[8..10]).ok()?.parse().ok()?;
  if bytes[10] != b'T' {
    return None;
  }
  let hour: u32 = std::str::from_utf8(&bytes[11..13]).ok()?.parse().ok()?;
  if bytes[13] != b':' {
    return None;
  }
  let minute: u32 = std::str::from_utf8(&bytes[14..16]).ok()?.parse().ok()?;
  if bytes[16] != b':' {
    return None;
  }
  let second: u32 = std::str::from_utf8(&bytes[17..19]).ok()?.parse().ok()?;
  if !(1..=12).contains(&month) || day == 0 || day > 31 || hour > 23 || minute > 59 || second > 60 {
    return None;
  }
  let y = if month <= 2 { year - 1 } else { year };
  let era = if y >= 0 { y } else { y - 399 } / 400;
  let yoe = (y - era * 400) as u32;
  let m = if month > 2 { month - 3 } else { month + 9 };
  let doy = (153 * m + 2) / 5 + day - 1;
  let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  let days_since_epoch = era as i64 * 146097 + doe as i64 - 719468;
  Some(days_since_epoch * 86400 + hour as i64 * 3600 + minute as i64 * 60 + second as i64)
}

/// Return a request for every dependency we should query the registry for
/// updates, and a failure for each no request may be sent for. We use
/// internal names in order to support dependency groups, where many
/// dependencies can be aliased as one.
fn get_unique_update_urls(
  version_groups: &[VersionGroup],
  arena: &[Instance],
  filters: Option<&GroupSelector>,
  registry_config: &RegistryConfig,
) -> (Vec<(Pending, UpdateUrl)>, Vec<Failure>) {
  version_groups
    .iter()
    .filter_map(|group| group.get_update_urls(arena, filters))
    .flatten()
    .collect::<HashSet<UpdateName>>()
    .into_iter()
    .map(
      |UpdateName {
         internal_name,
         package_name,
       }| match registry_config.request(&package_name) {
        Ok((url, auth)) => Ok((
          Pending {
            internal_name: internal_name.clone(),
            package_name,
            host: host_port(&url),
            auth_source: auth.map(|(_, source)| source.to_string()),
          },
          UpdateUrl {
            internal_name,
            url,
            auth: auth.map(|(auth, _)| auth.clone()),
          },
        )),
        Err(err) => {
          debug!("'{internal_name}' is not requested: {err:?}");
          Err(Failure {
            internal_name,
            package_name,
            reason: FailureReason::NotSent(err),
          })
        }
      },
    )
    .partition_result()
}
