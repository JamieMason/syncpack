#[cfg(test)]
#[path = "release_age_test.rs"]
mod release_age_test;

pub mod exclude;

use {
  crate::{
    disk::{Disk, PackageManager, PnpmWorkspace, YamlFile},
    rcfile::Rcfile,
    registry::{
      config::{LoadError, RawReleaseAge, RawSetting, RegistryConfig},
      release_age::exclude::{ReleaseAgeExclude, escape_control_chars},
    },
  },
  log::debug,
  std::fmt::Debug,
};

const RCFILE: &str = "rcfile";
const KEY: &str = "minimumReleaseAgeExclude";
const MINUTES_PER_DAY: u64 = 1440;

/// One day in minutes, used when neither the rcfile nor the package manager
/// sets `minimumReleaseAge`
pub(crate) const DEFAULT_MINIMUM_RELEASE_AGE: u64 = MINUTES_PER_DAY;

/// Which published versions `update` may offer, by how long ago they were published
#[derive(Debug, Clone)]
pub struct ReleaseAgePolicy {
  /// Skip versions published less than this many minutes ago, `0` disables the filter
  pub minutes: u64,
  /// Dependencies, or versions of them, the age filter does not apply to
  pub exclude: ReleaseAgeExclude,
}

impl ReleaseAgePolicy {
  /// The policy for the project on `disk`, configured by `rcfile`, then by the package manager's own files
  pub fn of_project(rcfile: &Rcfile, disk: &Disk, registry_config: &RegistryConfig) -> Result<Self, LoadError> {
    let package_manager = disk.package_manager.unwrap_or(PackageManager::Unknown);
    resolve(
      rcfile.minimum_release_age,
      rcfile.minimum_release_age_exclude.as_deref(),
      package_manager,
      disk.pnpm_workspace.as_ref(),
      &registry_config.raw_release_age,
    )
  }
}

/// The rcfile wins, including `0` or `[]`, then the package manager's own setting, then the defaults
fn resolve(
  rcfile_minutes: Option<u64>,
  rcfile_exclude: Option<&[String]>,
  package_manager: PackageManager,
  pnpm_workspace: Option<&PnpmWorkspace>,
  raw: &RawReleaseAge,
) -> Result<ReleaseAgePolicy, LoadError> {
  let minutes = match rcfile_minutes {
    Some(minutes) => minutes,
    None => package_manager_minutes(package_manager, pnpm_workspace, raw)?.unwrap_or(DEFAULT_MINIMUM_RELEASE_AGE),
  };
  let exclude = resolve_exclude(rcfile_exclude, package_manager, pnpm_workspace, raw)?;
  Ok(ReleaseAgePolicy { minutes, exclude })
}

fn resolve_exclude(
  rcfile_exclude: Option<&[String]>,
  package_manager: PackageManager,
  pnpm_workspace: Option<&PnpmWorkspace>,
  raw: &RawReleaseAge,
) -> Result<ReleaseAgeExclude, LoadError> {
  match rcfile_exclude {
    Some(entries) => compile_exclude(RCFILE, KEY, entries),
    None => package_manager_exclude(package_manager, pnpm_workspace, raw),
  }
}

/// The `minimumReleaseAge` set in the config files this package manager reads, converted from its units
fn package_manager_minutes(
  package_manager: PackageManager,
  pnpm_workspace: Option<&PnpmWorkspace>,
  raw: &RawReleaseAge,
) -> Result<Option<u64>, LoadError> {
  match package_manager {
    PackageManager::Pnpm => pnpm_workspace.map_or(Ok(None), pnpm_minutes),
    PackageManager::Npm => raw.age.as_ref().map(|age| converted_minutes(age, days_to_minutes)).transpose(),
    PackageManager::Yarn => raw
      .age
      .as_ref()
      .map(|age| converted_minutes(age, yarn_duration_to_minutes))
      .transpose(),
    PackageManager::Bun => raw
      .age
      .as_ref()
      .map(|age| converted_minutes(age, bun_duration_to_minutes))
      .transpose(),
    PackageManager::Unknown => Ok(None),
  }
}

/// The `minimumReleaseAgeExclude` set in the config files this package manager reads
fn package_manager_exclude(
  package_manager: PackageManager,
  pnpm_workspace: Option<&PnpmWorkspace>,
  raw: &RawReleaseAge,
) -> Result<ReleaseAgeExclude, LoadError> {
  match package_manager {
    PackageManager::Pnpm => pnpm_workspace.map_or(Ok(ReleaseAgeExclude::default()), pnpm_exclude),
    PackageManager::Bun => merged_exclude(&raw.exclude, ReleaseAgeExclude::parse_exact_only),
    PackageManager::Npm | PackageManager::Yarn | PackageManager::Unknown => merged_exclude(&raw.exclude, ReleaseAgeExclude::parse),
  }
}

/// Each file's list is checked on its own, so an invalid entry names the file which holds it
fn merged_exclude(
  lists: &[RawSetting<Vec<String>>],
  parse: fn(&[String]) -> Result<ReleaseAgeExclude, String>,
) -> Result<ReleaseAgeExclude, LoadError> {
  lists
    .iter()
    .map(|RawSetting { source, key, value }| {
      value
        .as_deref()
        .map_err(Clone::clone)
        .inspect(|entries| debug!("Using {key}={entries:?} from {source}"))
        .and_then(parse)
        .map_err(|reason| invalid_value(source, key, reason))
    })
    .try_fold(ReleaseAgeExclude::default(), |merged, exclude| {
      exclude.map(|exclude| merged.merge(exclude))
    })
}

fn pnpm_minutes(pnpm_workspace: &PnpmWorkspace) -> Result<Option<u64>, LoadError> {
  pnpm_setting(
    pnpm_workspace,
    "minimumReleaseAge",
    yaml_serde::Value::as_u64,
    "must be a whole number of minutes, 0 or more",
  )
  .map(|minutes| minutes.map(|(_, minutes)| minutes))
}

fn pnpm_exclude(pnpm_workspace: &PnpmWorkspace) -> Result<ReleaseAgeExclude, LoadError> {
  pnpm_setting(pnpm_workspace, KEY, list_of_strings, "must be a list of strings").and_then(|entries| {
    entries.map_or(Ok(ReleaseAgeExclude::default()), |(source, entries)| {
      compile_exclude(&source, KEY, &entries)
    })
  })
}

/// The value of the file which owns `key`, with that file's path; absent, `null` or not installed is `None`, a value `parse` rejects
/// is an error naming the file
fn pnpm_setting<T: Debug>(
  pnpm_workspace: &PnpmWorkspace,
  key: &str,
  parse: fn(&yaml_serde::Value) -> Option<T>,
  reason: &str,
) -> Result<Option<(String, T)>, LoadError> {
  pnpm_workspace
    .setting(key)
    .map(|(file, value)| {
      let source = source_of(file);
      parse(value)
        .inspect(|parsed| debug!("Using {key}={parsed:?} from {source}"))
        .ok_or_else(|| invalid_value(&source, key, reason.to_string()))
        .map(|parsed| (source, parsed))
    })
    .transpose()
}

fn converted_minutes(age: &RawSetting<String>, to_minutes: fn(&str) -> Result<u64, String>) -> Result<u64, LoadError> {
  let RawSetting { source, key, value } = age;
  value
    .as_deref()
    .map_err(Clone::clone)
    .and_then(|value| to_minutes(value).inspect(|minutes| debug!("Using {key}={value} ({minutes} minutes) from {source}")))
    .map_err(|reason| invalid_value(source, key, reason))
}

/// npm's days as whole minutes
pub(crate) fn days_to_minutes(days: &str) -> Result<u64, String> {
  let invalid = || format!("{days:?} is not a number of days, 0 or more");
  days
    .trim()
    .parse::<f64>()
    .ok()
    .filter(|number| number.is_finite() && *number >= 0.0)
    .ok_or_else(invalid)
    .and_then(|number| whole_minutes(number * MINUTES_PER_DAY as f64).ok_or_else(|| format!("{days:?} days is too many minutes")))
}

/// Yarn's durations, `^(\d*\.?\d+)(ms|s|m|h|d|w)?$`, as whole minutes, where no unit means minutes
pub(crate) fn yarn_duration_to_minutes(duration: &str) -> Result<u64, String> {
  let invalid = || format!("{duration:?} is not a duration, such as 90, 30m, 12h or 7d");
  let (number, unit) = split_number_unit(duration);
  let is_number = number.ends_with(|char: char| char.is_ascii_digit()) && number.matches('.').count() <= 1;
  let millis_per_unit = match unit {
    "ms" => Some(1.0),
    "s" => Some(1e3),
    "" | "m" => Some(6e4),
    "h" => Some(3.6e6),
    "d" => Some(8.64e7),
    "w" => Some(6.048e8),
    _ => None,
  };
  millis_per_unit
    .filter(|_| is_number)
    .and_then(|millis_per_unit| number.parse::<f64>().ok().map(|number| number * millis_per_unit / 6e4))
    .ok_or_else(invalid)
    .and_then(|minutes| whole_minutes(minutes).ok_or_else(|| format!("{duration:?} is too many minutes")))
}

/// Bun's durations as whole minutes: a bare number is seconds, else digits then an optional space and a unit
pub(crate) fn bun_duration_to_minutes(duration: &str) -> Result<u64, String> {
  let invalid = || format!("{duration:?} is not a number of seconds or a duration, such as 3600, 30m, 12 hours or 7d");
  bun_seconds(duration)
    .or_else(|| bun_unit_seconds(duration))
    .ok_or_else(invalid)
    .and_then(|seconds| whole_minutes(seconds / 60.0).ok_or_else(|| format!("{duration:?} is too many minutes")))
}

/// Rust also reads `inf` and `nan` as numbers, which Bun does not; `-0` passes Bun's `>= 0` check
fn bun_seconds(duration: &str) -> Option<f64> {
  duration
    .trim_start_matches(['+', '-'])
    .starts_with(|char: char| char.is_ascii_digit() || char == '.')
    .then(|| duration.parse::<f64>().ok())
    .flatten()
    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
}

fn split_number_unit(text: &str) -> (&str, &str) {
  text.split_at(text.find(|char: char| !char.is_ascii_digit() && char != '.').unwrap_or(text.len()))
}

fn bun_unit_seconds(duration: &str) -> Option<f64> {
  let (number, unit) = split_number_unit(duration);
  let seconds_per_unit = match unit.trim_start_matches(|char: char| char.is_ascii_whitespace()) {
    "s" | "sec" | "secs" | "second" | "seconds" => Some(1.0),
    "m" | "min" | "mins" | "minute" | "minutes" => Some(60.0),
    "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600.0),
    "d" | "day" | "days" => Some(86400.0),
    "w" | "week" | "weeks" => Some(604800.0),
    _ => None,
  };
  seconds_per_unit.and_then(|seconds_per_unit| {
    number
      .parse::<f64>()
      .ok()
      .map(|number| number * seconds_per_unit)
      .filter(|seconds| seconds.is_finite())
  })
}

/// Rounded up, where a value within float error of a whole minute is that minute; `None` when too many for a `u64`
fn whole_minutes(minutes: f64) -> Option<u64> {
  let nearest = minutes.round();
  let whole = match (minutes - nearest).abs() <= nearest * f64::EPSILON * 4.0 {
    true => nearest,
    false => minutes.ceil(),
  };
  (whole < u64::MAX as f64).then_some(whole as u64)
}

/// The file's path for messages; control characters are escaped as a file name may come from an untrusted config
pub(crate) fn source_of(file: &YamlFile) -> String {
  escape_control_chars(&file.filepath.display().to_string())
}

fn list_of_strings(value: &yaml_serde::Value) -> Option<Vec<String>> {
  value
    .as_sequence()
    .and_then(|items| items.iter().map(|item| item.as_str().map(str::to_string)).collect())
}

fn compile_exclude(source: &str, key: &str, entries: &[String]) -> Result<ReleaseAgeExclude, LoadError> {
  ReleaseAgeExclude::parse(entries).map_err(|reason| invalid_value(source, key, reason))
}

fn invalid_value(source: &str, key: &str, reason: String) -> LoadError {
  LoadError::InvalidValue {
    path: source.to_string(),
    key: key.to_string(),
    reason,
  }
}
