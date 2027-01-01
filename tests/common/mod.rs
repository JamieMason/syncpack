// Each test file is its own crate and uses only some of this
#![allow(dead_code)]

use std::{
  env, fs,
  path::{Path, PathBuf},
  process::Command,
  sync::atomic::{AtomicUsize, Ordering},
};

/// The variables of the parent environment which syncpack is given
const PASSED_THROUGH: &[&str] = &["PATH", "SystemRoot", "PATHEXT", "TEMP", "TMP", "TMPDIR", "LLVM_PROFILE_FILE"];

/// A project on the real disk, removed when dropped.
pub struct TempProject(PathBuf);

impl TempProject {
  /// A folder of its own holding `files`, as `(relative path, contents)`
  pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let root = env::temp_dir().join(format!("syncpack-test-{}-{count}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp project");
    let project = Self(root);
    for (relative_path, contents) in files {
      project.write(relative_path, contents);
    }
    project
  }

  pub fn path(&self) -> &Path {
    &self.0
  }

  pub fn write(&self, relative_path: &str, contents: &str) {
    let path = self.0.join(relative_path);
    fs::create_dir_all(path.parent().unwrap()).expect("create parent dir");
    fs::write(path, contents).expect("write file");
  }
}

impl Drop for TempProject {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

/// A checked-in fixture project
pub fn fixture(name: &str) -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name)
}

/// Fails the test, saying why, when there is no Node.js to load a JavaScript
/// config file with
pub fn assert_node_is_installed() {
  let found = Command::new("node")
    .arg("--version")
    .output()
    .is_ok_and(|output| output.status.success());
  assert!(found, "this test needs Node.js: install `node` and put it on the PATH");
}

pub enum Colour {
  /// As syncpack decides for piped output
  Piped,
  /// As when `CLICOLOR_FORCE` is set
  Forced,
}

/// syncpack run in `dir`, in an environment holding only what is set here: no
/// user or system config of git or a package manager is read, and every proxy
/// refuses the connection, except to 127.0.0.1.
pub fn syncpack(dir: &Path, colour: Colour) -> Command {
  let mut command = Command::new(env!("CARGO_BIN_EXE_syncpack"));
  command.current_dir(dir).env_clear();
  for name in PASSED_THROUGH {
    if let Some(value) = env::var_os(name) {
      command.env(name, value);
    }
  }
  // Never created
  let home = env::temp_dir().join(format!("syncpack-test-no-home-{}", std::process::id()));
  command
    .env("HOME", &home)
    .env("USERPROFILE", &home)
    .env("GIT_CONFIG_SYSTEM", home.join("gitconfig"));
  for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
    command.env(name, "http://127.0.0.1:9");
  }
  for name in ["NO_PROXY", "no_proxy"] {
    command.env(name, "127.0.0.1");
  }
  if let Colour::Forced = colour {
    command.env("CLICOLOR_FORCE", "1");
  }
  command
}

/// Runs `command`, returning its stdout, stderr and exit code. Being killed by
/// a signal or panicking is never an exit code to assert on, so fails the test.
pub fn run(command: &mut Command) -> (String, String, i32) {
  let output = command.output().expect("failed to run syncpack");
  let code = match output.status.code() {
    // 101 is the exit code of a panic
    None | Some(101) => panic!(
      "syncpack crashed, status: {}\nstderr:\n{}",
      output.status,
      String::from_utf8_lossy(&output.stderr)
    ),
    Some(code) => code,
  };
  (
    String::from_utf8(output.stdout).expect("syncpack stdout was not valid UTF-8"),
    String::from_utf8(output.stderr).expect("syncpack stderr was not valid UTF-8"),
    code,
  )
}
