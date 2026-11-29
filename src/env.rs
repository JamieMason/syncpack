#[cfg(test)]
#[path = "env_test.rs"]
mod env_test;

use std::{collections::BTreeMap, fmt};

/// Environment variables as plain data, so readers stay pure and tests need no process env
pub struct Env {
  /// As `std::env::consts::OS`, such as `linux` or `windows`
  pub os: String,
  vars: BTreeMap<String, String>,
}

impl fmt::Debug for Env {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Env").field("os", &self.os).finish_non_exhaustive()
  }
}

impl Env {
  /// Variables whose name or value is not UTF-8 are skipped
  pub fn from_process() -> Env {
    Env::from_pairs(
      std::env::consts::OS,
      std::env::vars_os().filter_map(|(name, value)| name.into_string().ok().zip(value.into_string().ok())),
    )
  }

  pub fn from_pairs<K: Into<String>, V: Into<String>>(os: &str, pairs: impl IntoIterator<Item = (K, V)>) -> Env {
    Env {
      os: os.to_string(),
      vars: pairs.into_iter().map(|(name, value)| (name.into(), value.into())).collect(),
    }
  }

  /// Exact name, except on Windows where names ignore case; an empty value is still a value
  pub fn get(&self, name: &str) -> Option<&str> {
    match self.os == "windows" {
      // Windows names are unique ignoring case, so any-case lookup finds the only one
      true => self.get_any_case(name),
      false => self.vars.get(name).map(String::as_str),
    }
  }

  /// Yarn's `YARN_*` lookup on every OS: the exact name, else the first name matching ignoring case; an empty value is still a value
  pub fn get_any_case(&self, name: &str) -> Option<&str> {
    self.vars.get(name).map(String::as_str).or_else(|| {
      self
        .vars
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
    })
  }

  /// npm's `npm_config_*` lookup: any case, empty values skipped, and the all-lowercase name wins when several match
  pub fn get_ignore_case(&self, name: &str) -> Option<&str> {
    let lowercase = name.to_ascii_lowercase();
    self
      .vars
      .iter()
      .filter(|(key, value)| !value.is_empty() && key.eq_ignore_ascii_case(name))
      .min_by_key(|(key, _)| **key != lowercase)
      .map(|(_, value)| value.as_str())
  }

  pub fn home(&self) -> Option<&str> {
    let non_empty = |name: &str| self.get(name).filter(|value| !value.is_empty());
    non_empty("HOME").or_else(|| non_empty("USERPROFILE"))
  }

  /// The rest of each name starting with `prefix` in its exact case, with its value
  pub fn with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    self
      .vars
      .iter()
      .filter_map(move |(name, value)| name.strip_prefix(prefix).map(|rest| (rest, value.as_str())))
  }
}
