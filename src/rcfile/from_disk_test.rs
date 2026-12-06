use {
  crate::{
    disk::Disk,
    rcfile::{DEFAULT_MINIMUM_RELEASE_AGE, from_disk::resolve_minimum_release_age},
    test::mock::pnpm_yaml_file_from_str,
  },
  std::path::PathBuf,
};

fn empty_disk() -> Disk {
  Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files: Vec::new(),
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: None,
  }
}

#[test]
fn rcfile_value_wins_over_pnpm_yaml() {
  let mut disk = empty_disk();
  disk.pnpm_workspace = Some(pnpm_yaml_file_from_str("minimumReleaseAge: 60\n"));
  assert_eq!(resolve_minimum_release_age(Some(120), &disk), 120);
}

#[test]
fn rcfile_value_of_zero_wins_over_pnpm_yaml() {
  let mut disk = empty_disk();
  disk.pnpm_workspace = Some(pnpm_yaml_file_from_str("minimumReleaseAge: 60\n"));
  assert_eq!(resolve_minimum_release_age(Some(0), &disk), 0);
}

#[test]
fn pnpm_yaml_used_when_rcfile_silent() {
  let mut disk = empty_disk();
  disk.pnpm_workspace = Some(pnpm_yaml_file_from_str("minimumReleaseAge: 60\n"));
  assert_eq!(resolve_minimum_release_age(None, &disk), 60);
}

#[test]
fn pnpm_yaml_zero_used_when_rcfile_silent() {
  let mut disk = empty_disk();
  disk.pnpm_workspace = Some(pnpm_yaml_file_from_str("minimumReleaseAge: 0\n"));
  assert_eq!(resolve_minimum_release_age(None, &disk), 0);
}

#[test]
fn falls_back_to_default_when_rcfile_silent_and_pnpm_yaml_silent() {
  let mut disk = empty_disk();
  disk.pnpm_workspace = Some(pnpm_yaml_file_from_str("packages:\n  - 'pkgs/*'\n"));
  assert_eq!(resolve_minimum_release_age(None, &disk), DEFAULT_MINIMUM_RELEASE_AGE);
}

#[test]
fn falls_back_to_default_when_no_pnpm_yaml() {
  let disk = empty_disk();
  assert_eq!(resolve_minimum_release_age(None, &disk), DEFAULT_MINIMUM_RELEASE_AGE);
}

/// A config file which cannot be read must not fall back to the defaults:
/// https://github.com/JamieMason/syncpack/issues/351
mod a_config_file_which_cannot_be_read {
  use {crate::test::builder::TestBuilder, serde_json::json};

  async fn error_of(builder: TestBuilder) -> String {
    builder
      .with_package(json!({ "name": "pkg-a", "version": "0.0.0" }))
      .try_run_with_updates()
      .await
      .err()
      .expect("the config file cannot be read")
      .to_string()
  }

  #[tokio::test]
  async fn is_an_error_when_a_value_has_the_wrong_type() {
    let error = error_of(TestBuilder::new().with_config(json!({ "sortAz": "nope" }))).await;
    assert!(error.contains("sortAz") || error.contains("invalid type"), "{error}");
  }

  #[tokio::test]
  async fn is_an_error_when_a_value_group_has_an_unknown_strategy() {
    let error = error_of(TestBuilder::new().with_config(json!({
      "valueGroups": [{ "strategy": "overwrite", "values": { "license": "MIT" } }]
    })))
    .await;
    assert!(error.contains("overwrite"), "{error}");
  }

  #[tokio::test]
  async fn is_an_error_when_it_is_not_valid_json() {
    let error = error_of(TestBuilder::new().with_text_file(".syncpackrc", "{ \"sortAz\": [ }")).await;
    assert!(!error.is_empty(), "{error}");
  }

  #[tokio::test]
  async fn names_the_file_which_is_not_valid_json() {
    let error = error_of(TestBuilder::new().with_text_file(".syncpackrc.json", "{ \"sortAz\": [ }")).await;
    assert!(error.starts_with("Could not load config from .syncpackrc.json:"), "{error}");
  }

  #[tokio::test]
  async fn names_the_file_which_fails_validation() {
    let error = error_of(TestBuilder::new().with_config(json!({ "valueGroups": [{ "packages": ["a"] }] }))).await;
    assert!(error.starts_with("Could not load config from .syncpackrc:"), "{error}");
  }

  #[tokio::test]
  async fn a_javascript_config_file_is_found_through_the_injected_disk() {
    let error = error_of(TestBuilder::new().with_text_file("syncpack.config.js", "module.exports = {};")).await;
    assert!(error.starts_with("Could not load config from syncpack.config.js:"), "{error}");
  }

  #[tokio::test]
  async fn is_an_error_when_the_config_flag_names_a_file_which_does_not_exist() {
    let error = error_of(TestBuilder::new().with_flag("--config").with_flag("missing.json")).await;
    assert!(error.starts_with("Could not load config from missing.json:"), "{error}");
    assert!(error.contains("file not found"), "{error}");
  }

  #[tokio::test]
  async fn is_an_error_when_the_config_flag_names_a_directory() {
    let error = error_of(
      TestBuilder::new()
        .with_text_file("config/custom.json", "{}")
        .with_flag("--config")
        .with_flag("config"),
    )
    .await;
    assert!(error.starts_with("Could not load config from config:"), "{error}");
    assert!(error.contains("not a config file"), "{error}");
  }

  #[tokio::test]
  async fn the_config_flag_reads_a_file_named_syncpackrc_as_json() {
    let error = error_of(
      TestBuilder::new()
        .with_text_file("config/.syncpackrc", r#"{ "sortAz": "nope" }"#)
        .with_flag("--config")
        .with_flag("config/.syncpackrc"),
    )
    .await;
    assert!(error.starts_with("Could not load config from config/.syncpackrc:"), "{error}");
    assert!(error.contains("Failed to parse JSON"), "{error}");
  }

  #[tokio::test]
  async fn the_config_flag_reads_the_file_it_names_through_the_injected_disk() {
    let error = error_of(
      TestBuilder::new()
        .with_text_file("config/custom.json", r#"{ "sortAz": "nope" }"#)
        .with_flag("--config")
        .with_flag("config/custom.json"),
    )
    .await;
    assert!(error.starts_with("Could not load config from config/custom.json:"), "{error}");
  }

  #[tokio::test]
  async fn names_the_package_json_property_which_cannot_be_read() {
    let package_json = json!({ "name": "root", "config": { "syncpack": { "sortAz": "nope" } } });
    let error = error_of(TestBuilder::new().with_text_file("package.json", &package_json.to_string())).await;
    assert!(
      error.starts_with("Could not load config from the config.syncpack property of package.json:"),
      "{error}"
    );
  }
}

mod a_javascript_config_file_which_throws {
  use crate::rcfile::from_disk::JsRcfileError;

  fn message(import_error: &str, require_error: &str) -> String {
    JsRcfileError::ImportError {
      import_error: import_error.to_string(),
      require_error: require_error.to_string(),
    }
    .to_string()
  }

  #[test]
  fn shows_an_error_thrown_by_both_import_and_require_once() {
    let message = message("Error: boom\n    at import (a.js:1:7)", "Error: boom\n    at require (a.js:1:7)");
    assert_eq!(message.matches("Error: boom").count(), 1, "{message}");
    assert!(message.contains("at import (a.js:1:7)"), "{message}");
  }

  #[test]
  fn shows_both_errors_when_they_differ() {
    let message = message("SyntaxError: Cannot use import statement", "Error: boom");
    assert!(message.contains("SyntaxError: Cannot use import statement"), "{message}");
    assert!(message.contains("Error: boom"), "{message}");
  }
}
