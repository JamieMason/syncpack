#![cfg(unix)]

mod common;

use {
  common::{Colour, TempProject, syncpack},
  std::{fs, os::unix::fs::PermissionsExt},
};

/// Only the binary's logger keeps what the threads of a walk log and prints it later
#[test]
fn a_directory_which_cannot_be_read_does_not_repeat_debug_lines() {
  let ws = TempProject::new(
    "unreadable-directory",
    &[
      ("package.json", r#"{"name":"root","version":"1.0.0","workspaces":["packages/*"]}"#),
      ("packages/a/package.json", r#"{"name":"a","version":"1.0.0"}"#),
    ],
  );
  let locked = ws.path().join("packages/locked");
  fs::create_dir_all(&locked).unwrap();
  let set_mode = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
  set_mode(0o000);
  if fs::read_dir(&locked).is_ok() {
    set_mode(0o755);
    eprintln!("skipped: the directory is still readable, permissions are not enforced for this user (running as root?)");
    return;
  }
  let (_stdout, stderr, code) = common::run(syncpack(ws.path(), Colour::Piped).args(["lint", "--log-levels", "debug"]));
  set_mode(0o755);
  assert_eq!(code, 0, "stderr:\n{stderr}");
  let fell_back = "? Walking on one thread, the walk on several threads met an error";
  assert!(stderr.lines().any(|line| line == fell_back), "stderr:\n{stderr}");
  let found: Vec<&str> = stderr.lines().filter(|line| line.starts_with("? Source patterns match ")).collect();
  assert!(!found.is_empty(), "stderr:\n{stderr}");
  let mut unique = found.clone();
  unique.sort();
  unique.dedup();
  assert_eq!(found.len(), unique.len(), "stderr:\n{stderr}");
}
