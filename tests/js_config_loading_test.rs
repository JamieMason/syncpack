use std::{path::PathBuf, process::Command};

fn fixture_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/js-config-loading")
}

fn run_syncpack(args: &[&str]) -> (String, String, i32) {
  run_syncpack_in(fixture_dir(), args)
}

fn run_syncpack_in(dir: PathBuf, args: &[&str]) -> (String, String, i32) {
  let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
    .args(args)
    .current_dir(dir)
    .output()
    .expect("failed to run syncpack");
  let stdout = String::from_utf8(output.stdout).unwrap();
  let stderr = String::from_utf8(output.stderr).unwrap();
  let code = output.status.code().unwrap_or(1);
  (stdout, stderr, code)
}

#[test]
fn loads_cjs_config_without_error() {
  let (_stdout, stderr, code) = run_syncpack(&["list"]);
  assert_eq!(code, 0, "syncpack list exited {code}\nstderr:\n{stderr}");
  assert!(
    !stderr.contains("ERR_UNSUPPORTED_ESM_URL_SCHEME"),
    "regression of issue #327:\n{stderr}"
  );
}

/// A JavaScript config file decides which package.json files are read: the
/// project's own workspaces unless it sets `source`.
mod sources {
  use {super::run_syncpack_in, std::path::PathBuf};

  fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/js-config-sources")
  }

  /// The package.json each instance of `foo` was found in, in output order
  fn packages_using_foo(args: &[&str]) -> Vec<String> {
    let (stdout, stderr, _) = run_syncpack_in(fixture_dir(), args);
    assert!(!stderr.contains("Node.js"), "config file failed to load:\n{stderr}");
    let fixture_dir = with_forward_slashes(fixture_dir().to_str().unwrap());
    stdout
      .lines()
      .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("a JSON object per line"))
      .filter(|instance| instance["dependency"] == "foo")
      .map(|instance| {
        let path = with_forward_slashes(instance["package"].as_str().expect("package is a string"));
        path.strip_prefix(&fixture_dir).expect("package is inside the fixture").to_string()
      })
      .collect()
  }

  /// Windows paths can mix both separators, e.g. `D:\repo\fixtures/js-config-sources`
  fn with_forward_slashes(path: &str) -> String {
    path.replace('\\', "/")
  }

  #[test]
  fn the_workspaces_are_read_when_the_config_sets_no_source() {
    let mut packages = packages_using_foo(&["json"]);
    packages.sort();
    assert_eq!(packages, vec!["/apps/a/package.json", "/libs/b/package.json"]);
  }

  #[test]
  fn only_the_sources_of_the_config_are_read_when_it_sets_source() {
    let packages = packages_using_foo(&["json", "--config", "apps-only.config.cjs"]);
    assert_eq!(packages, vec!["/apps/a/package.json"]);
  }

  #[test]
  fn cli_source_decides_the_files_whatever_the_config_sets() {
    let packages = packages_using_foo(&["json", "--config", "apps-only.config.cjs", "--source", "libs/*/package.json"]);
    assert_eq!(packages, vec!["/libs/b/package.json"]);
  }

  #[test]
  fn debug_logging_does_not_change_what_is_done() {
    let (quiet, _, _) = run_syncpack_in(fixture_dir(), &["json"]);
    let (verbose, _, _) = run_syncpack_in(fixture_dir(), &["json", "--log-levels", "error,warn,info,debug"]);
    assert!(!quiet.is_empty());
    assert_eq!(quiet, verbose);
  }

  #[test]
  fn debug_output_is_the_same_on_every_run() {
    let run = || {
      let (stdout, log, code) = run_syncpack_in(fixture_dir(), &["list", "--log-levels", "error,warn,info,debug"]);
      // Without the lines which report a duration
      let log: Vec<String> = log
        .lines()
        .filter(|line| !line.contains(" completed in "))
        .map(String::from)
        .collect();
      (stdout, log, code)
    };
    let first = run();
    assert!(
      first.1.iter().any(|line| line.contains("Source patterns match")),
      "the walk's own debug lines are present"
    );
    for attempt in 0..5 {
      assert!(run() == first, "debug output of run {attempt} differs from the first run");
    }
  }
}

#[test]
fn config_flag_naming_a_missing_file_is_an_error() {
  let (stdout, stderr, code) = run_syncpack(&["list", "--config", "definitely-not-a-real-file.json"]);
  assert_eq!(code, 1, "stdout:\n{stdout}\nstderr:\n{stderr}");
  assert!(
    format!("{stdout}{stderr}").contains("Could not load config from definitely-not-a-real-file.json:"),
    "stdout:\n{stdout}\nstderr:\n{stderr}"
  );
}

#[test]
fn config_flag_naming_a_directory_is_an_error() {
  let (stdout, stderr, code) = run_syncpack(&["list", "--config", "."]);
  assert_eq!(code, 1, "stdout:\n{stdout}\nstderr:\n{stderr}");
  assert!(
    format!("{stdout}{stderr}").contains("not a config file"),
    "stdout:\n{stdout}\nstderr:\n{stderr}"
  );
}
