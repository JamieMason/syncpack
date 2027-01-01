mod common;

use {
  common::{Colour, Registry, TempProject, fresh_cache, syncpack},
  std::{fs, path::PathBuf},
};

const REACT_URL: &str = "https://registry.npmjs.org/react";

/// A temp dir used as the cwd, `XDG_CACHE_HOME` and home directory, removed on drop.
struct Workspace(TempProject);

impl Workspace {
  fn new(name: &str, package_json: &str) -> Self {
    Self(TempProject::new(name, &[("package.json", package_json)]))
  }

  fn cache_file(&self) -> PathBuf {
    self.0.path().join("syncpack").join("cache.json")
  }

  fn seed_cache(&self, contents: &str) {
    self.0.write("syncpack/cache.json", contents);
  }

  /// Runs syncpack with the workspace's `.npmrc` as the user config, returning its stdout, stderr and exit code
  fn run(&self, args: &[&str]) -> (String, String, i32) {
    let root = self.0.path();
    let mut command = syncpack(root, Colour::Piped);
    command
      .args(args)
      .env("XDG_CACHE_HOME", root)
      .env("HOME", root)
      .env("USERPROFILE", root);
    common::run(&mut command)
  }
}

#[test]
fn update_prints_debug_lines_logged_while_loading_the_cache_and_saves_it_under_xdg_cache_home() {
  let body = r#"{"name":"@a/ui","versions":{"2.0.0":{}}}"#;
  let registry = Registry::serving(format!(
    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
    body.len()
  ));
  let workspace = Workspace::new(
    "update-debug-cache",
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0", "@a/ui": "1.0.0" } }"#,
  );
  workspace
    .0
    .write(".npmrc", &format!("@a:registry=http://127.0.0.1:{}/\n", registry.port));
  workspace.seed_cache(&fresh_cache(REACT_URL, "99.0.0"));

  let (stdout, stderr, code) = workspace.run(&["update", "--dry-run", "--log-levels", "debug"]);

  assert_eq!((stdout.as_str(), code), ("", 0), "{stderr}");
  assert!(stderr.contains("registry cache loaded from"), "{stderr}");
  assert!(stderr.contains(&format!("registry cache hit for {REACT_URL}")), "{stderr}");
  let cache = fs::read_to_string(workspace.cache_file()).unwrap();
  assert!(cache.contains(&format!("http://127.0.0.1:{}/@a%2fui", registry.port)), "{cache}");
}

#[test]
fn interactive_update_without_a_terminal_says_it_needs_one() {
  let workspace = Workspace::new(
    "update-interactive-not-a-tty",
    r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0" } }"#,
  );
  workspace.seed_cache(&fresh_cache(REACT_URL, "99.0.0"));

  let (stdout, stderr, code) = workspace.run(&["update", "--dry-run", "--interactive"]);

  assert_eq!((stdout.as_str(), code), ("", 0), "{stderr}");
  assert!(stderr.contains("! --interactive requires a TTY"), "{stderr}");
}
