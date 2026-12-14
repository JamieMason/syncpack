use crate::cli::{Cli, SortBy, Subcommand};

fn args(extra: &[&str]) -> Vec<String> {
  ["syncpack", "lint"].iter().chain(extra).map(|s| s.to_string()).collect()
}

#[test]
fn config_flag_is_resolved_against_the_working_directory() {
  let cli = Cli::parse(&args(&["--config", "config/custom.json"])).expect("--config should parse");
  assert_eq!(cli.config_path, Some(cli.cwd.join("config/custom.json")));
}

#[test]
fn config_flag_keeps_an_absolute_path() {
  let absolute = std::env::current_dir().unwrap().join("custom.json");
  let cli = Cli::parse(&args(&["--config", absolute.to_str().unwrap()])).expect("--config should parse");
  assert_eq!(cli.config_path, Some(absolute));
}

#[test]
fn config_flag_does_not_look_at_the_disk() {
  let cli = Cli::parse(&args(&["--config", "definitely-not-a-real-file.ts"])).expect("existence is checked when the config is loaded");
  assert!(cli.config_path.is_some());
}

#[test]
fn each_deprecated_command_is_recognised() {
  for (name, subcommand) in [
    ("fix-mismatches", Subcommand::FixMismatches),
    ("lint-semver-ranges", Subcommand::LintSemverRanges),
    ("list-mismatches", Subcommand::ListMismatches),
    ("prompt", Subcommand::Prompt),
    ("set-semver-ranges", Subcommand::SetSemverRanges),
  ] {
    let cli = Cli::parse(&["syncpack".to_string(), name.to_string()]).expect("a deprecated command should parse");
    assert_eq!(cli.subcommand, subcommand, "{name}");
  }
}

#[test]
fn update_is_only_interactive_when_asked() {
  let update = |extra: &[&str]| {
    let args: Vec<String> = ["syncpack", "update"].iter().chain(extra).map(|s| s.to_string()).collect();
    Cli::parse(&args).expect("update should parse")
  };
  assert!(!update(&[]).interactive);
  assert!(update(&["--interactive"]).interactive);
}

#[test]
fn sort_flag_chooses_count_or_name() {
  let cli = Cli::parse(&args(&["--sort", "count"])).expect("--sort count should parse");
  assert!(matches!(cli.sort, SortBy::Count));
  let cli = Cli::parse(&args(&[])).expect("lint should parse");
  assert!(matches!(cli.sort, SortBy::Name));
}

#[test]
fn specifier_types_flag_becomes_a_filter() {
  let cli = Cli::parse(&args(&["--specifier-types", "exact"])).expect("--specifier-types should parse");
  assert!(cli.filters.is_some());
}

#[test]
fn long_help_links_to_the_documentation() {
  let err = Cli::parse(&args(&["--help"])).expect_err("help arrives as an error");
  assert!(err.to_string().contains("Documentation: "), "{err}");
}

mod source_mode {
  use crate::{cli::Cli, rcfile::SourceMode};

  fn args(extra: &[&str]) -> Vec<String> {
    let mut v = vec!["syncpack".to_string(), "lint".to_string()];
    v.extend(extra.iter().map(|s| s.to_string()));
    v
  }

  #[test]
  fn defaults_to_none_when_omitted() {
    let cli = Cli::parse(&args(&[])).expect("default lint should parse");
    assert_eq!(cli.source_mode, None);
  }

  #[test]
  fn parses_extend() {
    let cli = Cli::parse(&args(&["--source-mode", "extend"])).expect("--source-mode extend should parse");
    assert_eq!(cli.source_mode, Some(SourceMode::Extend));
  }

  #[test]
  fn parses_replace() {
    let cli = Cli::parse(&args(&["--source-mode", "replace"])).expect("--source-mode replace should parse");
    assert_eq!(cli.source_mode, Some(SourceMode::Replace));
  }

  #[test]
  fn rejects_invalid_value() {
    let err = Cli::parse(&args(&["--source-mode", "merge"])).expect_err("invalid value must fail");
    let msg = format!("{err:?}");
    assert!(
      msg.contains("merge") || msg.contains("invalid value"),
      "expected clap-style invalid-value error, got: {msg}"
    );
  }
}
