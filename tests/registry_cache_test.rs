use std::{
  env, fs,
  path::PathBuf,
  process::Command,
  time::{SystemTime, UNIX_EPOCH},
};

const PACKAGE_JSON_WITH_REACT: &str = r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0" } }"#;

/// A temp dir used as both the cwd and `XDG_CACHE_HOME`, removed on drop.
struct Workspace(PathBuf);

impl Workspace {
  fn new(name: &str, package_json: &str) -> Self {
    let root = env::temp_dir().join(format!("syncpack-registry-cache-{}-{name}", std::process::id()));
    fs::create_dir_all(&root).expect("create workspace dir");
    fs::write(root.join("package.json"), package_json).expect("write package.json");
    Self(root)
  }

  fn cache_file(&self) -> PathBuf {
    self.0.join("syncpack").join("cache.json")
  }

  fn seed_cache(&self, contents: &str) {
    fs::create_dir_all(self.cache_file().parent().unwrap()).expect("create cache dir");
    fs::write(self.cache_file(), contents).expect("write cache.json");
  }

  /// Runs syncpack with an environment that cannot change which registry is
  /// asked for, or reach one: the user config is the workspace's, no
  /// `npm_config_*` variable gets through, and every proxy refuses the
  /// connection.
  fn run(&self, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_syncpack"));
    command
      .args(args)
      .current_dir(&self.0)
      .env("XDG_CACHE_HOME", &self.0)
      .env("HOME", &self.0)
      .env("USERPROFILE", &self.0)
      .env_remove("CLICOLOR_FORCE");
    for (name, _) in env::vars_os() {
      if name.to_string_lossy().to_ascii_lowercase().starts_with("npm_config_") {
        command.env_remove(name);
      }
    }
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
      command.env(name, "http://127.0.0.1:9");
    }
    for name in ["NO_PROXY", "no_proxy"] {
      command.env_remove(name);
    }
    let output = command.output().expect("failed to run syncpack");
    String::from_utf8_lossy(&output.stderr).into_owned()
  }
}

impl Drop for Workspace {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

#[test]
fn corrupt_cache_file_is_left_untouched_by_lint() {
  let workspace = Workspace::new("corrupt", PACKAGE_JSON_WITH_REACT);
  workspace.seed_cache("not valid json");

  workspace.run(&["lint"]);

  assert_eq!(fs::read_to_string(workspace.cache_file()).unwrap(), "not valid json");
}

/// A cache file with one entry for `url`, written just now
fn fresh_cache(url: &str, version: &str) -> String {
  let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
  format!(
    r#"{{
  "entries": {{
    "{url}": {{
      "cached_at": {now},
      "data": {{ "name": "react", "versions": ["{version}"] }}
    }}
  }}
}}"#
  )
}

#[test]
fn update_reads_fresh_cache_entries_and_leaves_the_file_untouched() {
  let workspace = Workspace::new("update-cache-hit", PACKAGE_JSON_WITH_REACT);
  let seed = fresh_cache("https://registry.npmjs.org/react", "99.0.0");
  workspace.seed_cache(&seed);

  let output = workspace.run(&["update", "--dry-run"]);

  assert!(output.contains("99.0.0"), "update ignored the cached entry:\n{output}");
  assert_eq!(
    fs::read_to_string(workspace.cache_file()).unwrap(),
    seed,
    "update rewrote a cache it only read"
  );
}

#[test]
fn update_asks_for_the_registry_in_the_project_npmrc_and_keys_the_cache_by_its_url_alone() {
  let workspace = Workspace::new("update-npmrc-registry", PACKAGE_JSON_WITH_REACT);
  fs::write(
    workspace.0.join(".npmrc"),
    "registry=https://corp.example/npm/\n//corp.example/npm/:_authToken=tok-secret-5e1d\n",
  )
  .expect("write .npmrc");
  let seed = fresh_cache("https://corp.example/npm/react", "99.0.0");
  workspace.seed_cache(&seed);

  let output = workspace.run(&["update", "--dry-run"]);

  assert!(
    output.contains("99.0.0"),
    "update did not look up the .npmrc registry's url:\n{output}"
  );
  assert!(!output.contains("tok-secret-5e1d"), "the token was printed:\n{output}");
  assert_eq!(fs::read_to_string(workspace.cache_file()).unwrap(), seed);
}

#[test]
fn update_prints_only_the_lines_of_the_chosen_log_levels() {
  let workspace = Workspace::new("update-log-levels", PACKAGE_JSON_WITH_REACT);
  workspace.seed_cache(&fresh_cache("https://registry.npmjs.org/react", "99.0.0"));

  let update_line = "   1x react 1.0.0 → 99.0.0";
  let output = workspace.run(&["update", "--dry-run"]);
  assert!(
    output.lines().any(|line| line == update_line),
    "the update is printed as it is:\n{output}"
  );
  assert!(!output.contains("registry cache loaded"), "a debug line was printed:\n{output}");

  let output = workspace.run(&["update", "--dry-run", "--log-levels", "debug"]);
  assert!(
    !output.lines().any(|line| line == update_line),
    "an info line was printed:\n{output}"
  );
}

#[test]
fn update_prints_debug_lines_logged_while_loading_the_cache() {
  let workspace = Workspace::new("update-debug-cache-load", PACKAGE_JSON_WITH_REACT);
  workspace.seed_cache(&fresh_cache("https://registry.npmjs.org/react", "99.0.0"));

  let output = workspace.run(&["update", "--dry-run", "--log-levels", "debug"]);

  assert!(output.contains("registry cache loaded from"), "{output}");
  assert!(output.contains("registry cache hit for"), "{output}");
}

#[test]
fn interactive_update_without_a_terminal_says_it_needs_one() {
  let workspace = Workspace::new("update-interactive-not-a-tty", PACKAGE_JSON_WITH_REACT);
  workspace.seed_cache(&fresh_cache("https://registry.npmjs.org/react", "99.0.0"));

  let output = workspace.run(&["update", "--dry-run", "--interactive"]);

  assert!(output.contains("! --interactive requires a TTY"), "{output}");
}

#[test]
fn update_says_so_when_nothing_is_outdated() {
  let workspace = Workspace::new("update-nothing-outdated", PACKAGE_JSON_WITH_REACT);
  workspace.seed_cache(&fresh_cache("https://registry.npmjs.org/react", "1.0.0"));

  let output = workspace.run(&["update", "--dry-run"]);

  assert!(output.contains("No issues found"), "{output}");
}
