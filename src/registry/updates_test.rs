use {
  crate::registry::updates::{age_cutoff_unix_seconds, is_too_recent, parse_rfc3339_to_unix_seconds},
  std::collections::HashMap,
};

#[test]
fn parses_rfc3339_with_milliseconds() {
  // 2024-01-15T10:30:00.000Z = 1705314600
  assert_eq!(parse_rfc3339_to_unix_seconds("2024-01-15T10:30:00.000Z"), Some(1705314600));
}

#[test]
fn parses_rfc3339_without_milliseconds() {
  assert_eq!(parse_rfc3339_to_unix_seconds("2024-01-15T10:30:00Z"), Some(1705314600));
}

#[test]
fn parses_unix_epoch() {
  assert_eq!(parse_rfc3339_to_unix_seconds("1970-01-01T00:00:00Z"), Some(0));
}

#[test]
fn rejects_non_z_timezone() {
  assert!(parse_rfc3339_to_unix_seconds("2024-01-15T10:30:00+00:00").is_none());
}

#[test]
fn rejects_too_short_input() {
  assert!(parse_rfc3339_to_unix_seconds("2024-01-15").is_none());
}

#[test]
fn rejects_invalid_month() {
  assert!(parse_rfc3339_to_unix_seconds("2024-13-15T10:30:00Z").is_none());
}

#[test]
fn parses_the_last_valid_day_hour_minute_and_a_leap_second() {
  // 2024-02-01T00:00:00Z
  assert_eq!(parse_rfc3339_to_unix_seconds("2024-01-31T23:59:60Z"), Some(1706745600));
}

#[test]
fn parses_seconds_and_dates_in_january_and_february() {
  assert_eq!(parse_rfc3339_to_unix_seconds("2024-01-15T10:30:15Z"), Some(1705314615));
  assert_eq!(parse_rfc3339_to_unix_seconds("2024-02-15T00:00:00Z"), Some(1707955200));
  assert_eq!(parse_rfc3339_to_unix_seconds("0000-01-01T00:00:00Z"), Some(-62167219200));
}

#[test]
fn rejects_each_out_of_range_day_hour_minute_and_second() {
  for timestamp in [
    "2024-01-00T10:30:00Z",
    "2024-01-32T10:30:00Z",
    "2024-01-15T24:30:00Z",
    "2024-01-15T10:60:00Z",
    "2024-01-15T10:30:61Z",
  ] {
    assert_eq!(parse_rfc3339_to_unix_seconds(timestamp), None, "{timestamp}");
  }
}

#[test]
fn cutoff_returns_none_when_filter_disabled() {
  assert_eq!(age_cutoff_unix_seconds(0), None);
}

#[test]
fn cutoff_subtracts_minutes_from_now() {
  let cutoff = age_cutoff_unix_seconds(60).expect("non-zero minutes produces a cutoff");
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .unwrap()
    .as_secs() as i64;
  // cutoff should be roughly 3600s in the past (1 hour)
  assert!((now - 3700..=now - 3500).contains(&cutoff));
}

#[test]
fn cutoff_for_an_enormous_age_does_not_overflow() {
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .unwrap()
    .as_secs() as i64;
  for minutes in [u64::MAX, i64::MAX as u64 / 60 + 1] {
    let cutoff = age_cutoff_unix_seconds(minutes).expect("non-zero minutes produces a cutoff");
    assert!(cutoff <= now - 3600, "cutoff for {minutes} minutes must be in the past");
  }
}

#[test]
fn version_with_no_known_publish_time_is_kept() {
  let times = HashMap::new();
  // any non-None cutoff
  assert!(!is_too_recent("1.0.0", &times, Some(0)));
}

#[test]
fn version_published_before_cutoff_is_kept() {
  let mut times = HashMap::new();
  times.insert("1.0.0".to_string(), "2020-01-01T00:00:00Z".to_string());
  // cutoff way in the future means published well before
  assert!(!is_too_recent("1.0.0", &times, Some(2_000_000_000)));
}

#[test]
fn version_published_after_cutoff_is_filtered() {
  let mut times = HashMap::new();
  // 2030-01-01
  times.insert("1.0.0".to_string(), "2030-01-01T00:00:00Z".to_string());
  // cutoff at 2020-01-01
  let cutoff_2020 = parse_rfc3339_to_unix_seconds("2020-01-01T00:00:00Z").unwrap();
  assert!(is_too_recent("1.0.0", &times, Some(cutoff_2020)));
}

#[test]
fn version_published_at_the_cutoff_is_kept() {
  let mut times = HashMap::new();
  times.insert("1.0.0".to_string(), "2020-01-01T00:00:00Z".to_string());
  let cutoff = parse_rfc3339_to_unix_seconds("2020-01-01T00:00:00Z");
  assert!(!is_too_recent("1.0.0", &times, cutoff));
}

#[test]
fn filter_disabled_keeps_recent_versions() {
  let mut times = HashMap::new();
  times.insert("1.0.0".to_string(), "2030-01-01T00:00:00Z".to_string());
  assert!(!is_too_recent("1.0.0", &times, None));
}

#[test]
fn malformed_timestamp_keeps_version() {
  let mut times = HashMap::new();
  times.insert("1.0.0".to_string(), "not-a-date".to_string());
  assert!(!is_too_recent("1.0.0", &times, Some(0)));
}

/// Hosts whose responses carry no publish times, so `minimumReleaseAge` cannot be applied to them
mod untimed_hosts {
  use {
    crate::test::{builder::TestBuilder, registry_client::MockFailure},
    serde_json::json,
    std::collections::{BTreeSet, HashMap},
  };

  const NPMRC: &str = "@acme:registry=https://acme.example:8443/npm/\n@corp:registry=https://corp.example/npm/\n";
  const PUBLISHED: &str = "2020-01-01T00:00:00Z";

  fn hosts(hosts: &[&str]) -> BTreeSet<String> {
    hosts.iter().map(|host| host.to_string()).collect()
  }

  fn times(versions: &[&str]) -> HashMap<String, String> {
    versions
      .iter()
      .map(|version| (version.to_string(), PUBLISHED.to_string()))
      .collect()
  }

  /// `react` from the default registry, `@acme/ui` and `@acme/icons` from `acme.example:8443`, and
  /// `@corp/ui` from `corp.example`, each with the versions 1.0.0 and 1.0.1 and no publish times
  fn project(minimum_release_age: u64) -> TestBuilder {
    let versions = json!(["1.0.0", "1.0.1"]);
    TestBuilder::new()
      .with_config(json!({"minimumReleaseAge": minimum_release_age}))
      .with_package(json!({
        "name": "a",
        "version": "1.0.0",
        "dependencies": {"react": "^1.0.0", "@acme/ui": "^1.0.0", "@acme/icons": "^1.0.0", "@corp/ui": "^1.0.0"}
      }))
      .with_registry_updates(json!({"react": versions, "@acme/ui": versions, "@acme/icons": versions, "@corp/ui": versions}))
      .with_text_file(".npmrc", NPMRC)
  }

  async fn untimed_hosts(builder: TestBuilder) -> BTreeSet<String> {
    builder.run_with_updates().await.1.expect("update fetches updates").untimed_hosts
  }

  #[tokio::test]
  async fn every_host_whose_responses_have_no_times_is_recorded_once_and_a_host_with_times_is_not() {
    let builder = project(60).with_registry_times("@corp/ui", times(&["1.0.0", "1.0.1"]));

    // `@acme/ui` and `@acme/icons` share a host, which keeps its port
    assert_eq!(untimed_hosts(builder).await, hosts(&["acme.example:8443", "registry.npmjs.org"]));
  }

  #[tokio::test]
  async fn times_for_no_version_the_response_lists_are_no_times() {
    let builder = project(60)
      .with_registry_times("react", times(&["created", "modified", "9.9.9"]))
      .with_registry_times("@acme/ui", times(&["1.0.0"]))
      .with_registry_times("@acme/icons", times(&["1.0.0"]))
      .with_registry_times("@corp/ui", times(&["1.0.0"]));

    assert_eq!(untimed_hosts(builder).await, hosts(&["registry.npmjs.org"]));
  }

  #[tokio::test]
  async fn a_response_with_no_versions_has_nothing_to_enforce_so_its_host_is_not_recorded() {
    let builder = TestBuilder::new()
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"react": "^1.0.0"}}))
      .with_registry_updates(json!({"react": []}));

    assert_eq!(untimed_hosts(builder).await, hosts(&[]));
  }

  #[tokio::test]
  async fn an_excluded_glob_removes_every_host_it_covers() {
    let builder = project(60).with_config(json!({"minimumReleaseAge": 60, "minimumReleaseAgeExclude": ["@acme/*"]}));
    assert_eq!(untimed_hosts(builder).await, hosts(&["corp.example", "registry.npmjs.org"]));
  }

  #[tokio::test]
  async fn a_host_stays_untimed_while_one_of_its_packages_is_not_excluded() {
    let builder = project(60).with_config(json!({"minimumReleaseAge": 60, "minimumReleaseAgeExclude": ["@acme/ui"]}));
    assert_eq!(
      untimed_hosts(builder).await,
      hosts(&["acme.example:8443", "corp.example", "registry.npmjs.org"])
    );
  }

  #[tokio::test]
  async fn a_versioned_entry_leaves_its_host_untimed() {
    let builder = project(60).with_config(json!({"minimumReleaseAge": 60, "minimumReleaseAgeExclude": ["react@1.0.0"]}));
    assert_eq!(
      untimed_hosts(builder).await,
      hosts(&["acme.example:8443", "corp.example", "registry.npmjs.org"])
    );
  }

  #[tokio::test]
  async fn no_host_is_recorded_when_the_release_age_is_zero() {
    assert_eq!(untimed_hosts(project(0)).await, hosts(&[]));
  }

  #[tokio::test]
  async fn an_alias_is_excluded_by_the_package_it_is_requested_as_and_not_by_its_own_name() {
    let alias_project = |excluded: &str| {
      TestBuilder::new()
        .with_config(json!({"minimumReleaseAge": 60, "minimumReleaseAgeExclude": [excluded]}))
        .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"alias": "npm:@jsr/real@^1.0.0"}}))
        .with_registry_updates(json!({"alias": ["1.0.0", "1.0.1"]}))
    };

    assert_eq!(untimed_hosts(alias_project("alias")).await, hosts(&["npm.jsr.io"]));
    assert_eq!(untimed_hosts(alias_project("@jsr/real")).await, hosts(&[]));
  }

  #[tokio::test]
  async fn a_request_which_failed_records_no_host() {
    let builder = project(60)
      .with_registry_times("react", times(&["1.0.0"]))
      .with_registry_times("@corp/ui", times(&["1.0.0"]))
      .with_registry_failure("@acme/ui", MockFailure::Status(404))
      .with_registry_failure("@acme/icons", MockFailure::Status(404));

    assert_eq!(untimed_hosts(builder).await, hosts(&[]));
  }
}
