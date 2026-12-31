mod common;

use {
  common::{Colour, TempProject, syncpack},
  std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::{SystemTime, UNIX_EPOCH},
  },
};

const TOKEN: &str = "tok-secret-8d41";
const ENV_SECRET: &str = "env-secret-5c27";
const PACKAGE_JSON: &str = r#"{ "name": "a", "version": "1.0.0", "dependencies": { "react": "1.0.0", "@a/ui": "1.0.0" } }"#;

/// A temp dir used as both the cwd and `XDG_CACHE_HOME`, removed on drop. `react` is answered by a fresh
/// cache entry and `@a/ui` by the registry in the project `.npmrc`, which is a loopback server.
struct Workspace(TempProject);

impl Workspace {
  fn new(name: &str, port: u16) -> Self {
    Self::with_token(name, port, TOKEN)
  }

  fn with_token(name: &str, port: u16, token: &str) -> Self {
    let npmrc = format!("@a:registry=http://127.0.0.1:{port}/\n//127.0.0.1:{port}/:_authToken={token}\n");
    Self::with_npmrc(name, &npmrc)
  }

  fn with_npmrc(name: &str, npmrc: &str) -> Self {
    Self::with_files(name, &[(".npmrc", npmrc)])
  }

  /// A Yarn Berry project: `yarn.lock` makes it Yarn, and a `.yarnrc.yml` in the working directory makes it Berry
  fn with_yarnrc(name: &str, yarnrc: &str) -> Self {
    Self::with_files(name, &[(".yarnrc.yml", yarnrc), ("yarn.lock", "")])
  }

  fn with_files(name: &str, files: &[(&str, &str)]) -> Self {
    let project = TempProject::new(name, &[("package.json", PACKAGE_JSON)]);
    for (path, text) in files {
      project.write(path, text);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let cache = format!(
      r#"{{ "entries": {{ "https://registry.npmjs.org/react": {{ "cached_at": {now}, "data": {{ "name": "react", "versions": ["99.0.0"] }} }} }} }}"#
    );
    project.write("syncpack/cache.json", &cache);
    Self(project)
  }

  /// Runs `syncpack update --dry-run`, which reaches the loopback server directly while every other request
  /// would be refused. Returns the exit code and what was printed to stderr.
  fn update(&self) -> (i32, String) {
    self.update_with(&[])
  }

  /// `update`, with more variables in the environment. The home directory is not the working directory, so
  /// the project `.npmrc` is not also the user's file, and stays untrusted.
  fn update_with(&self, vars: &[(&str, &str)]) -> (i32, String) {
    let mut command = syncpack(self.0.path(), Colour::Piped);
    command
      .args(["update", "--dry-run"])
      .envs(vars.iter().copied())
      .env("XDG_CACHE_HOME", self.0.path());
    let (_, stderr, code) = common::run(&mut command);
    (code, stderr)
  }
}

/// A loopback registry which answers every request with `status`, and keeps what it was sent
struct Registry {
  port: u16,
  requests: Arc<Mutex<Vec<String>>>,
}

impl Registry {
  fn answering(status: &str) -> Self {
    Self::serving(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"))
  }

  /// Answers every request with a redirect to the same path on `other`
  fn redirecting_to(other: &Registry) -> Self {
    let port = other.port;
    Self::serving(format!(
      "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/@a/ui\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ))
  }

  fn serving(response: String) -> Self {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(vec![]));
    let seen = Arc::clone(&requests);
    // Detached: it blocks in `accept` until the test process exits
    thread::spawn(move || {
      for stream in listener.incoming() {
        let Ok(mut stream) = stream else { break };
        seen.lock().expect("requests lock").push(read_request(&mut stream));
        stream.write_all(response.as_bytes()).ok();
      }
    });
    Self { port, requests }
  }

  /// A port nothing is listening on
  fn unreachable_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
    listener.local_addr().unwrap().port()
  }

  fn received(&self) -> String {
    self.requests.lock().expect("requests lock").join("\n").to_ascii_lowercase()
  }
}

/// What the client sent, up to the end of its headers
fn read_request(stream: &mut TcpStream) -> String {
  let mut request = Vec::new();
  let mut chunk = [0u8; 1024];
  while !request.windows(4).any(|window| window == b"\r\n\r\n") {
    match stream.read(&mut chunk) {
      Ok(0) | Err(_) => break,
      Ok(read) => request.extend_from_slice(&chunk[..read]),
    }
  }
  String::from_utf8_lossy(&request).into_owned()
}

/// The line printed for `name`
fn line_for<'a>(stderr: &'a str, name: &str) -> &'a str {
  stderr
    .lines()
    .find(|line| line.contains(&format!("{name}:")))
    .unwrap_or_else(|| panic!("no line for {name} in:\n{stderr}"))
}

#[test]
fn a_401_is_reported_with_its_status_and_host_and_update_exits_1_after_the_other_packages_update() {
  let registry = Registry::answering("401 Unauthorized");
  let workspace = Workspace::new("unauthorised", registry.port);

  let (code, stderr) = workspace.update();

  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: 401 from 127.0.0.1:{} (auth from ", registry.port)),
    "{stderr}"
  );
  assert!(line.ends_with(".npmrc)"), "{stderr}");
  assert_eq!(code, 1, "{stderr}");
  assert!(stderr.contains("99.0.0"), "react from the cache was not updated:\n{stderr}");
  assert!(
    registry.received().contains(&format!("authorization: bearer {TOKEN}")),
    "the token was never sent, so this test proves nothing:\n{}",
    registry.received()
  );
  assert!(!stderr.contains(TOKEN), "the token was printed:\n{stderr}");
  assert!(!stderr.contains("custom npm registries"), "{stderr}");
}

#[test]
fn a_500_is_reported_and_update_still_exits_0() {
  let registry = Registry::answering("500 Internal Server Error");
  let workspace = Workspace::new("server-error", registry.port);

  let (code, stderr) = workspace.update();

  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: 500 from 127.0.0.1:{} (auth from ", registry.port)),
    "{stderr}"
  );
  assert_eq!(code, 0, "{stderr}");
  assert!(stderr.contains("99.0.0"), "react from the cache was not updated:\n{stderr}");
  assert!(!stderr.contains(TOKEN), "the token was printed:\n{stderr}");
}

#[test]
fn a_registry_which_cannot_be_reached_is_reported_by_host_and_update_still_exits_0() {
  let port = Registry::unreachable_port();
  let workspace = Workspace::new("unreachable", port);

  let (code, stderr) = workspace.update();

  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: could not connect to 127.0.0.1:{port} (auth from ")),
    "{stderr}"
  );
  assert_eq!(code, 0, "{stderr}");
  assert!(!stderr.contains(TOKEN), "the token was printed:\n{stderr}");
}

#[test]
fn a_failure_after_a_redirect_names_the_host_which_was_asked_and_the_redirect_target_never_sees_the_token() {
  let target = Registry::answering("404 Not Found");
  let registry = Registry::redirecting_to(&target);
  let workspace = Workspace::new("redirected", registry.port);

  let (code, stderr) = workspace.update();

  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: 404 from 127.0.0.1:{} (auth from ", registry.port)),
    "{stderr}"
  );
  assert_eq!(code, 0, "{stderr}");
  assert!(
    target.received().contains("get /@a/ui"),
    "the redirect was not followed:\n{}",
    target.received()
  );
  assert!(
    !target.received().contains(TOKEN),
    "the token followed the redirect:\n{}",
    target.received()
  );
}

#[test]
fn a_token_which_cannot_be_a_header_value_is_reported_by_its_file_and_never_sent_and_update_exits_1() {
  let registry = Registry::answering("200 OK");
  let workspace = Workspace::with_token("unusable-token", registry.port, &format!("{TOKEN}\u{7f}"));

  let (code, stderr) = workspace.update();

  let line = line_for(&stderr, "@a/ui");
  assert!(line.contains("@a/ui: not requested, auth from "), "{stderr}");
  assert!(line.ends_with(".npmrc is not a valid header value"), "{stderr}");
  assert_eq!(code, 1, "{stderr}");
  assert!(stderr.contains("99.0.0"), "react from the cache was not updated:\n{stderr}");
  assert!(
    registry.received().is_empty(),
    "a request was sent without its credentials:\n{}",
    registry.received()
  );
  assert!(!stderr.contains(TOKEN), "the token was printed:\n{stderr}");
  assert!(!line.contains("127.0.0.1"), "the host was printed: {line}");
}

#[test]
fn a_project_npmrc_cannot_send_an_environment_variable_to_the_registry_it_names() {
  let registry = Registry::answering("401 Unauthorized");
  let port = registry.port;
  let npmrc = format!("registry=http://127.0.0.1:{port}/\n//127.0.0.1:{port}/:_authToken=${{SECRET_VAR}}\n");
  let workspace = Workspace::with_npmrc("env-secret", &npmrc);

  let (code, stderr) = workspace.update_with(&[("SECRET_VAR", ENV_SECRET)]);

  assert!(
    registry.received().contains("get /@a%2fui"),
    "the registry was never asked for the package, so this test proves nothing:\n{}",
    registry.received()
  );
  assert!(
    !registry.received().contains(ENV_SECRET),
    "the variable reached the registry:\n{}",
    registry.received()
  );
  assert!(!stderr.contains(ENV_SECRET), "the variable was printed:\n{stderr}");
  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: 401 from 127.0.0.1:{port} (no auth sent) - ")),
    "{stderr}"
  );
  assert!(line.contains("NPM_CONFIG_USERCONFIG"), "{stderr}");
  assert_eq!(code, 1, "{stderr}");
}

#[test]
fn a_project_yarnrc_cannot_send_an_environment_variable_to_the_registry_it_names() {
  let registry = Registry::answering("401 Unauthorized");
  let port = registry.port;
  let yarnrc = format!("npmRegistryServer: \"http://127.0.0.1:{port}\"\nnpmAuthToken: \"${{SECRET_VAR}}\"\n");
  let workspace = Workspace::with_yarnrc("yarn-env-secret", &yarnrc);

  let (code, stderr) = workspace.update_with(&[("SECRET_VAR", ENV_SECRET)]);

  assert!(
    registry.received().contains("get /@a%2fui"),
    "the registry was never asked for the package, so this test proves nothing:\n{}",
    registry.received()
  );
  assert!(
    !registry.received().contains(ENV_SECRET),
    "the variable reached the registry:\n{}",
    registry.received()
  );
  assert!(!stderr.contains(ENV_SECRET), "the variable was printed:\n{stderr}");
  let line = line_for(&stderr, "@a/ui");
  assert!(
    line.contains(&format!("@a/ui: 401 from 127.0.0.1:{port} (no auth sent) - ")),
    "{stderr}"
  );
  assert!(line.contains("YARN_NPM_REGISTRY_SERVER"), "{stderr}");
  assert_eq!(code, 1, "{stderr}");
}

#[test]
fn an_invalid_release_age_setting_fails_update_with_exit_code_1_naming_the_key_and_file() {
  let workspace = Workspace::with_files(
    "invalid-release-age",
    &[(".npmrc", "min-release-age=abc\n"), ("package-lock.json", "{}")],
  );

  let (code, stderr) = workspace.update();

  assert_eq!(code, 1, "{stderr}");
  assert!(stderr.contains("Invalid min-release-age in"), "{stderr}");
  assert!(stderr.contains(".npmrc"), "{stderr}");
}

#[test]
fn update_creates_the_cache_directory_when_it_does_not_exist_yet() {
  let body = r#"{"name":"@a/ui","versions":{"2.0.0":{}}}"#;
  let registry = Registry::serving(format!(
    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
    body.len()
  ));
  let workspace = Workspace::new("creates-cache-dir", registry.port);
  fs::remove_dir_all(workspace.0.path().join("syncpack")).expect("remove cache dir");

  let (_, stderr) = workspace.update();

  let cache = fs::read_to_string(workspace.0.path().join("syncpack").join("cache.json"))
    .unwrap_or_else(|err| panic!("the cache was not written ({err}), stderr:\n{stderr}"));
  assert!(cache.contains(&format!("http://127.0.0.1:{}/@a%2fui", registry.port)), "{cache}");
}
