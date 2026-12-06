use crate::cli::Cli;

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
