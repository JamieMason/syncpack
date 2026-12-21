use crate::{
  disk::{PackageManager, PnpmWorkspace},
  registry::{
    config::RawReleaseAge,
    release_age::{DEFAULT_MINIMUM_RELEASE_AGE, bun_duration_to_minutes, days_to_minutes, resolve, yarn_duration_to_minutes},
  },
  test::mock::pnpm_yaml_file_from_str,
};

fn yaml(contents: &str) -> PnpmWorkspace {
  PnpmWorkspace::from_root(pnpm_yaml_file_from_str(contents))
}

fn minutes(rcfile_minutes: Option<u64>, pnpm_workspace: Option<&PnpmWorkspace>) -> u64 {
  resolve(
    rcfile_minutes,
    None,
    PackageManager::Pnpm,
    pnpm_workspace,
    &RawReleaseAge::default(),
  )
  .unwrap()
  .minutes
}

#[test]
fn rcfile_value_wins_over_pnpm_yaml() {
  let pnpm_workspace = yaml("minimumReleaseAge: 60\n");
  assert_eq!(minutes(Some(120), Some(&pnpm_workspace)), 120);
}

#[test]
fn rcfile_value_of_zero_wins_over_pnpm_yaml() {
  let pnpm_workspace = yaml("minimumReleaseAge: 60\n");
  assert_eq!(minutes(Some(0), Some(&pnpm_workspace)), 0);
}

#[test]
fn pnpm_yaml_used_when_rcfile_silent() {
  let pnpm_workspace = yaml("minimumReleaseAge: 60\n");
  assert_eq!(minutes(None, Some(&pnpm_workspace)), 60);
}

#[test]
fn pnpm_yaml_zero_used_when_rcfile_silent() {
  let pnpm_workspace = yaml("minimumReleaseAge: 0\n");
  assert_eq!(minutes(None, Some(&pnpm_workspace)), 0);
}

#[test]
fn falls_back_to_default_when_rcfile_silent_and_pnpm_yaml_silent() {
  let pnpm_workspace = yaml("packages:\n  - 'pkgs/*'\n");
  assert_eq!(minutes(None, Some(&pnpm_workspace)), DEFAULT_MINIMUM_RELEASE_AGE);
}

#[test]
fn falls_back_to_default_when_no_pnpm_yaml() {
  assert_eq!(minutes(None, None), DEFAULT_MINIMUM_RELEASE_AGE);
}

#[test]
fn pnpm_yaml_age_is_ignored_for_other_package_managers() {
  for yaml_age in ["abc", "60"] {
    let pnpm_workspace = yaml(&format!("minimumReleaseAge: {yaml_age}\n"));
    for package_manager in [
      PackageManager::Npm,
      PackageManager::Yarn,
      PackageManager::Bun,
      PackageManager::Unknown,
    ] {
      let policy = resolve(None, None, package_manager, Some(&pnpm_workspace), &RawReleaseAge::default())
        .unwrap_or_else(|e| panic!("{package_manager:?} {yaml_age}: {e}"));
      assert_eq!(policy.minutes, DEFAULT_MINIMUM_RELEASE_AGE, "{package_manager:?} {yaml_age}");
    }
  }
}

#[test]
fn pnpm_yaml_exclude_list_is_ignored_for_other_package_managers() {
  let pnpm_workspace = yaml("minimumReleaseAgeExclude:\n  - foo\n");
  let policy = resolve(None, None, PackageManager::Npm, Some(&pnpm_workspace), &RawReleaseAge::default()).unwrap();
  assert!(!policy.exclude.is_exempt("foo", "1.0.0"));
  let policy = resolve(None, None, PackageManager::Pnpm, Some(&pnpm_workspace), &RawReleaseAge::default()).unwrap();
  assert!(policy.exclude.is_exempt("foo", "1.0.0"));
}

#[test]
fn days_convert_to_whole_minutes_rounding_up_without_float_error() {
  let cases = [
    ("0.1", 144),
    ("0.5", 720),
    ("7", 10080),
    ("0", 0),
    ("0.0014", 3),
    (" 7 ", 10080),
    (".5", 720),
    ("1.1", 1584),
  ];
  for (days, expected) in cases {
    assert_eq!(days_to_minutes(days), Ok(expected), "{days:?}");
  }
}

#[test]
fn days_which_are_not_a_non_negative_finite_number_are_rejected() {
  for days in ["abc", "-1", "", "Infinity", "NaN", "0x10", "1e30"] {
    assert!(days_to_minutes(days).is_err(), "{days:?}");
  }
}

#[test]
fn yarn_durations_convert_to_whole_minutes_with_bare_numbers_as_minutes() {
  let cases = [
    ("60", 60),
    ("1d", 1440),
    ("1.5d", 2160),
    ("2h", 120),
    ("1w", 10080),
    ("30s", 1),
    ("1ms", 1),
    ("5m", 5),
    (".5", 1),
    ("0", 0),
    ("0d", 0),
    ("0.1h", 6),
    ("1h", 60),
    ("180s", 3),
    ("600000ms", 10),
    ("1.1h", 66),
  ];
  for (duration, expected) in cases {
    assert_eq!(yarn_duration_to_minutes(duration), Ok(expected), "{duration:?}");
  }
}

#[test]
fn yarn_durations_which_do_not_match_yarns_format_are_rejected() {
  let long = "9".repeat(400);
  // 2^64 minutes is one more than a u64 holds
  for duration in [
    " 5",
    "5 ",
    "1d 2h",
    "-1",
    "+1",
    "1e3",
    "5.",
    "5D",
    "",
    "abc",
    "1x",
    long.as_str(),
    "18446744073709551616",
  ] {
    assert!(yarn_duration_to_minutes(duration).is_err(), "{duration:?}");
  }
}

#[test]
fn bun_durations_convert_to_whole_minutes_with_bare_numbers_as_seconds() {
  let cases = [
    ("0", 0),
    ("60", 1),
    ("90", 2),
    ("1", 1),
    ("1.5", 1),
    ("90m", 90),
    ("12 hours", 720),
    ("3d", 4320),
    ("2 weeks", 20160),
    ("1.5h", 90),
    ("1e3", 17),
    ("0s", 0),
    (".5h", 30),
    ("90 m", 90),
    ("5\tm", 5),
    ("+5", 1),
    ("+0", 0),
    ("-0", 0),
    ("5\nm", 5),
    ("5\rm", 5),
    ("5\u{0C}m", 5),
    ("120sec", 2),
    ("180secs", 3),
    ("240second", 4),
    ("300seconds", 5),
    ("2min", 2),
    ("3mins", 3),
    ("4minute", 4),
    ("5minutes", 5),
    ("2hr", 120),
    ("3hrs", 180),
    ("4hour", 240),
    ("5hours", 300),
    ("2day", 2880),
    ("3days", 4320),
    ("2w", 20160),
    ("3week", 30240),
    (".5", 1),
  ];
  for (duration, expected) in cases {
    assert_eq!(bun_duration_to_minutes(duration), Ok(expected), "{duration:?}");
  }
}

#[test]
fn bun_durations_which_do_not_match_buns_format_are_rejected() {
  let cases = [
    "",
    "abc",
    "-1",
    "-5m",
    "1D",
    "3 Days",
    "1ms",
    "1y",
    "inf",
    "nan",
    "1.2.3m",
    "5m ",
    "99999999999999999999w",
    "-5",
    "5\u{A0}m",
    "5\u{0B}m",
    "5\u{3000}m",
  ];
  for duration in cases {
    assert!(bun_duration_to_minutes(duration).is_err(), "{duration:?}");
  }
}
