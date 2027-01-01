mod common;

use common::{Colour, Registry, TempProject, fresh_cache, syncpack};

const TOKEN: &str = "tok-secret-8d41";
const ENV_SECRET: &str = "env-secret-5c27";
const PACKAGE_JSON: &str = r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0", "@a/ui": "1.0.0" } }"#;

/// A temp dir used as both the cwd and `XDG_CACHE_HOME`, removed on drop. The project's config files name
/// a loopback server for `@a/ui` or for every package. `react` is cached for the npm registry only.
struct Workspace(TempProject);

impl Workspace {
  fn new(name: &str, files: &[(&str, &str)]) -> Self {
    let project = TempProject::new(name, &[("package.json", PACKAGE_JSON)]);
    for (path, text) in files {
      project.write(path, text);
    }
    project.write("syncpack/cache.json", &fresh_cache("https://registry.npmjs.org/react", "99.0.0"));
    Self(project)
  }

  /// Runs `syncpack update --dry-run` with `vars` also in the environment, which reaches the loopback server
  /// directly while every other request would be refused. The home directory is not the working directory, so
  /// a project `.npmrc` is not also the user's file, and stays untrusted. Returns the exit code and what was
  /// printed to stderr, as nothing goes to stdout.
  fn update(&self, vars: &[(&str, &str)]) -> (i32, String) {
    let mut command = syncpack(self.0.path(), Colour::Piped);
    command
      .args(["update", "--dry-run"])
      .envs(vars.iter().copied())
      .env("XDG_CACHE_HOME", self.0.path());
    let (stdout, stderr, code) = common::run(&mut command);
    assert_eq!(stdout, "", "{stderr}");
    (code, stderr)
  }
}

#[test]
fn a_401_to_the_token_which_was_sent_makes_update_exit_1_after_the_other_packages_update() {
  let registry = Registry::answering("401 Unauthorized");
  let port = registry.port;
  let npmrc = format!("@a:registry=http://127.0.0.1:{port}/\n//127.0.0.1:{port}/:_authToken={TOKEN}\n");
  let workspace = Workspace::new("unauthorised", &[(".npmrc", &npmrc)]);

  let (code, stderr) = workspace.update(&[]);

  assert_eq!(code, 1, "{stderr}");
  assert!(stderr.contains("99.0.0"), "react from the cache was not updated:\n{stderr}");
  assert!(
    registry.received().contains(&format!("authorization: bearer {TOKEN}")),
    "the token was never sent, so this test proves nothing:\n{}",
    registry.received()
  );
  assert!(!stderr.contains(TOKEN), "the token was printed:\n{stderr}");
}

#[test]
fn neither_a_project_npmrc_nor_a_project_yarnrc_can_send_an_environment_variable_to_the_registry_it_names() {
  // Each config file, and the variable the failure line says to set instead
  for (config_file, variable) in [(".npmrc", "NPM_CONFIG_USERCONFIG"), (".yarnrc.yml", "YARN_NPM_REGISTRY_SERVER")] {
    let registry = Registry::answering("401 Unauthorized");
    let port = registry.port;
    let workspace = if config_file == ".npmrc" {
      let npmrc = format!("registry=http://127.0.0.1:{port}/\n//127.0.0.1:{port}/:_authToken=${{SECRET_VAR}}\n");
      Workspace::new("env-secret", &[(config_file, &npmrc)])
    } else {
      // `yarn.lock` makes it Yarn, and a `.yarnrc.yml` in the working directory makes it Berry
      let yarnrc = format!("npmRegistryServer: \"http://127.0.0.1:{port}\"\nnpmAuthToken: \"${{SECRET_VAR}}\"\n");
      Workspace::new("yarn-env-secret", &[(config_file, &yarnrc), ("yarn.lock", "")])
    };

    let (code, stderr) = workspace.update(&[("SECRET_VAR", ENV_SECRET)]);

    assert!(
      registry.received().contains("get /@a%2fui"),
      "{config_file}: the registry was never asked for the package, so this test proves nothing:\n{}",
      registry.received()
    );
    assert!(
      !registry.received().contains(ENV_SECRET),
      "{config_file}: the variable reached the registry:\n{}",
      registry.received()
    );
    assert!(!stderr.contains(ENV_SECRET), "{config_file}: the variable was printed:\n{stderr}");
    let line = stderr
      .lines()
      .find(|line| line.contains("@a/ui:"))
      .unwrap_or_else(|| panic!("{config_file}: no line for @a/ui in:\n{stderr}"));
    assert!(
      line.contains(&format!("@a/ui: 401 from 127.0.0.1:{port} (no auth sent) - ")),
      "{config_file}: {stderr}"
    );
    assert!(line.contains(variable), "{config_file}: {stderr}");
    assert_eq!(code, 1, "{config_file}: {stderr}");
  }
}
