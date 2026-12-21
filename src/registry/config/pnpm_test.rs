use {
  crate::{
    env::Env,
    registry::config::{
      ConfigWarning, RegistryConfig,
      config_test::{invalid_route_of, sent, sent_without_auth},
      pnpm::{Files, derive},
    },
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  serde_json::{Map, Value as Json, json},
  yaml_serde::Value,
};

// Comments cite the pnpm source as {P}/..., where {P} is
// https://github.com/pnpm/pnpm/blob/96c737a3585c16cd8e83218c919a51b6cdcfb8b8

const USER: &str = "user-npmrc";
const AUTH_INI: &str = "auth-ini";
const PROJECT: &str = "project-npmrc";
const CONFIG: &str = "config-yaml";
const WORKSPACE: &str = "workspace-yaml";
const AUTH_VAR: &str = "pnpm_config__auth";

const NPMJS: &str = "https://registry.npmjs.org/";
const AUTH: &str = "https://auth.example/";

/// Url, and `(Authorization header text, source)` of the auth `request` gives
type Sent = (String, Option<(String, String)>);

/// Label, the files and env, then the name, url and header text `request` gives for each name
type Row = (&'static str, Case, Vec<(&'static str, &'static str, Option<&'static str>)>);

/// One layer of a cumulative table: its label, how it extends a `Case`, and the registry url it makes `request` give
type Layer = (&'static str, fn(Case) -> Case, &'static str);

/// What each file pnpm reads holds, with `""` for a file which does not exist, and the env
#[derive(Clone, Default)]
struct Case {
  user: String,
  auth_ini: String,
  project: String,
  trusted: bool,
  config: String,
  workspace: String,
  vars: Vec<(String, String)>,
}

impl Case {
  fn user(mut self, text: impl AsRef<str>) -> Case {
    self.user = text.as_ref().to_string();
    self
  }

  fn auth_ini(mut self, text: impl AsRef<str>) -> Case {
    self.auth_ini = text.as_ref().to_string();
    self
  }

  fn project(mut self, text: impl AsRef<str>) -> Case {
    self.project = text.as_ref().to_string();
    self
  }

  /// The project `.npmrc` is also the user file, so it is read as one
  fn trusted(self) -> Case {
    Case { trusted: true, ..self }
  }

  fn config(mut self, text: impl AsRef<str>) -> Case {
    self.config = text.as_ref().to_string();
    self
  }

  fn workspace(mut self, text: impl AsRef<str>) -> Case {
    self.workspace = text.as_ref().to_string();
    self
  }

  fn var(mut self, name: &str, value: &str) -> Case {
    self.vars.push((name.to_string(), value.to_string()));
    self
  }

  fn derive(&self) -> Result<(RegistryConfig, Vec<ConfigWarning>), (String, String)> {
    let (config, workspace) = (yaml(&self.config), yaml(&self.workspace));
    let files = Files {
      user_npmrc: file(USER, &self.user),
      auth_ini: file(AUTH_INI, &self.auth_ini),
      project_npmrc: file(PROJECT, &self.project),
      project_trusted: self.trusted,
      config_yaml: config.as_ref().map(|value| (CONFIG, value)),
      registries: setting(&workspace, "registries"),
      registry: setting(&workspace, "registry"),
    };
    derive(&files, &Env::from_pairs("linux", self.vars.clone()))
  }
}

fn file<'a>(source: &'a str, text: &'a str) -> Option<(&'a str, &'a str)> {
  (!text.is_empty()).then_some((source, text))
}

/// The workspace's value for `name`, from the one workspace file, as `PnpmWorkspace::setting` gives it
fn setting<'a>(workspace: &'a Option<Value>, name: &str) -> Option<(&'a str, &'a Value)> {
  workspace
    .as_ref()
    .and_then(|yaml| yaml.get(name))
    .filter(|value| !value.is_null())
    .map(|value| (WORKSPACE, value))
}

fn yaml(text: &str) -> Option<Value> {
  (!text.is_empty()).then(|| yaml_serde::from_str(text).expect("test yaml should parse"))
}

fn load(case: Case) -> (RegistryConfig, Vec<ConfigWarning>) {
  case.derive().expect("pnpm config should derive")
}

/// The file or env var, and the reason, `update` stops with
fn stops(case: &Case) -> (String, String) {
  case.derive().expect_err("pnpm config should stop update")
}

/// A `registries` map keyed by url, each with the scopes it routes
fn by_url(entries: &[(&str, &[&str])]) -> String {
  let entry = |(url, scopes): &(&str, &[&str])| {
    let scopes: Vec<String> = scopes.iter().map(|scope| format!("'{scope}'")).collect();
    format!("  '{url}':\n    scopes: [{}]\n", scopes.join(", "))
  };
  format!("registries:\n{}", entries.iter().map(entry).collect::<String>())
}

/// A `registries` map keyed by scope, `default` being the default registry
fn by_scope(entries: &[(&str, &str)]) -> String {
  let entry = |(scope, url): &(&str, &str)| format!("  '{scope}': '{url}'\n");
  format!("registries:\n{}", entries.iter().map(entry).collect::<String>())
}

/// `_auth` as JSON, which is also valid YAML: each registry url with the scope and token of its entries
fn auth_json(entries: &[(&str, &[(&str, &str)])]) -> String {
  let registries: Map<String, Json> = entries
    .iter()
    .map(|(url, scopes)| {
      let scopes: Map<String, Json> = scopes
        .iter()
        .map(|(scope, token)| (scope.to_string(), json!({ "authToken": token })))
        .collect();
      (url.to_string(), Json::Object(scopes))
    })
    .collect();
  Json::Object(registries).to_string()
}

fn auth_yaml(entries: &[(&str, &[(&str, &str)])]) -> String {
  format!("_auth: {}\n", auth_json(entries))
}

/// Url and `Authorization` header text `request` gives for `name`
fn header(config: &RegistryConfig, name: &str) -> (String, Option<String>) {
  let (url, auth) = config.request(name).expect("request should resolve");
  (url.to_string(), auth.map(|(auth, _)| auth.header_text()))
}

fn at(url: &str, header: Option<&str>) -> (String, Option<String>) {
  (url.to_string(), header.map(str::to_string))
}

fn with(url: &str, header: &str, source: &str) -> Sent {
  (url.to_string(), Some((header.to_string(), source.to_string())))
}

fn basic(username: &str, password: &str) -> String {
  format!("Basic {}", STANDARD.encode(format!("{username}:{password}")))
}

/// Each row gives the urls and headers it lists, and warns about nothing
fn assert_rows(rows: Vec<Row>) {
  for (label, case, expected) in rows {
    let (config, warnings) = load(case);
    for (name, url, header_text) in expected {
      assert_eq!(header(&config, name), at(url, header_text), "{label}: {name}");
    }
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

/// Like `assert_rows`, for rows where whether to warn is left open
fn assert_routes(rows: Vec<Row>) {
  for (label, case, expected) in rows {
    let (config, _) = load(case);
    for (name, url, header_text) in expected {
      assert_eq!(header(&config, name), at(url, header_text), "{label}: {name}");
    }
  }
}

fn sources(warnings: &[ConfigWarning]) -> Vec<&str> {
  let mut sources: Vec<&str> = warnings.iter().map(|warning| warning.source.as_str()).collect();
  sources.sort();
  sources
}

fn assert_no_secret(warnings: &[ConfigWarning], secrets: &[&str]) {
  let dump = format!("{warnings:?}");
  for secret in secrets {
    assert!(!dump.contains(secret), "a warning holds {secret}: {dump}");
  }
}

// layers: {P}/crates/config/src/loading.rs#L171-L259, files: {P}/crates/config/src/auth_sources.rs#L414-L421,
// the `registry` key beats `registries`: {P}/crates/config/src/workspace_yaml/apply.rs#L202-L244
#[test]
fn the_default_route_comes_from_the_highest_layer_which_sets_one() {
  #[rustfmt::skip]
  let layers: [Layer; 8] = [
    ("user file", |case| case.user("registry=https://user.example/\n"), "https://user.example/"),
    ("auth.ini", |case| case.auth_ini("registry=https://auth-ini.example/\n"), "https://auth-ini.example/"),
    ("project .npmrc", |case| case.project("registry=https://project.example/\n"), "https://project.example/"),
    ("config.yaml registries", |case| case.config(by_url(&[("https://cfg-registries.example/", &["@"])])), "https://cfg-registries.example/"),
    ("config.yaml registry", |case| case.config(format!("{}registry: https://cfg-registry.example/\n", by_url(&[("https://cfg-registries.example/", &["@"])]))), "https://cfg-registry.example/"),
    ("workspace registries", |case| case.workspace(by_url(&[("https://ws-registries.example/", &["@"])])), "https://ws-registries.example/"),
    ("workspace registry", |case| case.workspace(format!("{}registry: https://ws-registry.example/\n", by_url(&[("https://ws-registries.example/", &["@"])]))), "https://ws-registry.example/"),
    ("PNPM_CONFIG_REGISTRY", |case| case.var("PNPM_CONFIG_REGISTRY", "https://env.example/"), "https://env.example/"),
  ];

  for (at_layer, (label, _, expected)) in layers.iter().enumerate() {
    let case = layers[..=at_layer]
      .iter()
      .fold(Case::default(), |case, (_, extend, _)| extend(case));

    let (config, warnings) = load(case);

    assert_eq!(header(&config, "react"), at(&format!("{expected}react"), None), "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// {P}/crates/config/src/env_overlay/string_reader.rs#L13-L21, {P}/crates/config/src/loading.rs#L340-L378
#[test]
fn pnpm_config_registry_routes_only_the_default_with_the_upper_case_name_first_and_npm_config_registry_is_never_read() {
  let project = "registry=https://project.example/\n@acme:registry=https://acme.example/\n";
  let acme = ("@acme/ui", "https://acme.example/@acme%2fui", None);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("upper case", Case::default().project(project).var("PNPM_CONFIG_REGISTRY", "https://upper.example/"),
      vec![("react", "https://upper.example/react", None), acme]),
    ("lower case", Case::default().project(project).var("pnpm_config_registry", "https://lower.example/"),
      vec![("react", "https://lower.example/react", None), acme]),
    ("both", Case::default().project(project).var("pnpm_config_registry", "https://lower.example/").var("PNPM_CONFIG_REGISTRY", "https://upper.example/"),
      vec![("react", "https://upper.example/react", None), acme]),
    ("empty", Case::default().project(project).var("PNPM_CONFIG_REGISTRY", ""),
      vec![("react", "https://project.example/react", None), acme]),
    ("npm_config_registry in any case", Case::default().project(project).var("NPM_CONFIG_REGISTRY", "https://npm-env.example/").var("npm_config_registry", "https://npm-env.example/"),
      vec![("react", "https://project.example/react", None), acme]),
    ("npm_config_registry with no file", Case::default().var("npm_config_registry", "https://npm-env.example/"),
      vec![("react", "https://registry.npmjs.org/react", None)]),
  ];

  assert_rows(rows);
}

// layers: {P}/crates/config/src/loading.rs#L171-L259, files: {P}/crates/config/src/auth_sources.rs#L414-L421
#[test]
fn a_scope_route_comes_from_the_highest_layer_which_routes_that_scope() {
  #[rustfmt::skip]
  let layers: [Layer; 5] = [
    ("user file", |case| case.user("@acme:registry=https://user.example/\n"), "https://user.example/"),
    ("auth.ini", |case| case.auth_ini("@acme:registry=https://auth-ini.example/\n"), "https://auth-ini.example/"),
    ("project .npmrc", |case| case.project("@acme:registry=https://project.example/\n"), "https://project.example/"),
    ("config.yaml registries", |case| case.config(by_scope(&[("@acme", "https://cfg.example/")])), "https://cfg.example/"),
    ("workspace registries", |case| case.workspace(by_url(&[("https://ws.example/", &["@acme"])])), "https://ws.example/"),
  ];

  for (at_layer, (label, _, expected)) in layers.iter().enumerate() {
    let case = layers[..=at_layer]
      .iter()
      .fold(Case::default(), |case, (_, extend, _)| extend(case));

    let (config, warnings) = load(case);

    assert_eq!(header(&config, "@acme/ui"), at(&format!("{expected}@acme%2fui"), None), "{label}");
    assert_eq!(header(&config, "@other/ui"), at(&format!("{NPMJS}@other%2fui"), None), "{label}");
    assert_eq!(header(&config, "react"), at(&format!("{NPMJS}react"), None), "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// {P}/crates/config/src/workspace_yaml/apply.rs#L202-L244
#[test]
fn layers_merge_per_scope_so_a_later_layer_replaces_only_the_scopes_it_routes() {
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("project replaces one scope of the user file", Case::default()
      .user("@a:registry=https://a-user.example/\n@b:registry=https://b-user.example/\n")
      .project("@a:registry=https://a-project.example/\n"),
      vec![("@a/x", "https://a-project.example/@a%2fx", None), ("@b/x", "https://b-user.example/@b%2fx", None)]),
    ("a later default leaves earlier scopes alone", Case::default()
      .user("@a:registry=https://a-user.example/\n")
      .workspace("registry: https://ws.example/\n"),
      vec![("@a/x", "https://a-user.example/@a%2fx", None), ("react", "https://ws.example/react", None)]),
    ("an empty registries map changes nothing", Case::default()
      .user("registry=https://user.example/\n@a:registry=https://a-user.example/\n")
      .workspace("registries: {}\n"),
      vec![("react", "https://user.example/react", None), ("@a/x", "https://a-user.example/@a%2fx", None)]),
    ("a file with only comments changes nothing", Case::default()
      .user("registry=https://user.example/\n")
      .workspace("# nothing here\n"),
      vec![("react", "https://user.example/react", None)]),
  ];

  assert_rows(rows);
}

// shapes: {P}/crates/config/src/workspace_yaml/registries.rs#L104-L135 and #L343-L399,
// other ecosystems: {P}/crates/config/src/workspace_yaml/registries/ecosystems.rs#L36-L81
#[test]
fn registries_accepts_url_keys_with_scopes_and_scope_keys_with_a_default_key() {
  let pnpr = "registries:\n  'https://pnpr.example/':\n    serverType: pnpr\n    supportsTimeField: true\n    networkConcurrency: 8\n    scopes: ['@acme']\n";
  let other_ecosystems = "registries:\n  'https://pypi.example/simple/':\n    ecosystem: pypi\n  'https://cargo.example/':\n    ecosystem: cargo\n  'https://npm.example/':\n    ecosystem: npm\n    scopes: ['@acme']\n";
  let no_scopes = "registries:\n  'https://unrouted.example/':\n    serverType: npm\n";
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("url keys", Case::default().workspace(by_url(&[("https://default.example/", &["@"]), ("https://acme.example/npm", &["@acme", "@widgets"])])),
      vec![
        ("react", "https://default.example/react", None),
        ("@acme/ui", "https://acme.example/npm/@acme%2fui", None),
        ("@widgets/ui", "https://acme.example/npm/@widgets%2fui", None),
        ("@other/ui", "https://default.example/@other%2fui", None),
      ]),
    ("scope keys", Case::default().workspace(by_scope(&[("@acme", "https://acme.example/"), ("default", "https://default.example/")])),
      vec![("react", "https://default.example/react", None), ("@acme/ui", "https://acme.example/@acme%2fui", None)]),
    ("a pnpr server routes like npm", Case::default().workspace(pnpr),
      vec![("@acme/ui", "https://pnpr.example/@acme%2fui", None), ("react", "https://registry.npmjs.org/react", None)]),
    ("other ecosystems route nothing", Case::default().workspace(other_ecosystems),
      vec![("@acme/ui", "https://npm.example/@acme%2fui", None), ("react", "https://registry.npmjs.org/react", None)]),
    ("an entry without scopes routes nothing", Case::default().workspace(no_scopes),
      vec![("react", "https://registry.npmjs.org/react", None)]),
    ("config.yaml takes both shapes too", Case::default().config(by_scope(&[("@acme", "https://acme.example/")])),
      vec![("@acme/ui", "https://acme.example/@acme%2fui", None)]),
  ];

  assert_rows(rows);
}

// refused declarations: {P}/crates/config/src/workspace_yaml/registries.rs#L158-L322 and
// {P}/crates/config/src/workspace_yaml/registries/ecosystems.rs#L36-L81
#[test]
fn registries_which_pnpm_refuses_stop_update_naming_the_file_and_never_quoting_a_secret() {
  let host = ("HOST", "evil.example");
  #[rustfmt::skip]
  let rows: Vec<(&str, String, &str, Case)> = vec![
    ("a scope routed to two urls", by_url(&[("https://a.example/", &["@acme"]), ("https://b.example/", &["@acme"])]), "", Case::default()),
    ("the default routed to two urls", by_url(&[("https://a.example/", &["@"]), ("https://b.example/", &["@"])]), "", Case::default()),
    ("a scope routed to registry.npmjs.com and registry.npmjs.org", by_url(&[("https://registry.npmjs.com/", &["@acme"]), ("https://registry.npmjs.org/", &["@acme"])]), "", Case::default()),
    ("a scope without an @", by_url(&[("https://a.example/", &["acme"])]), "", Case::default()),
    ("credentials in a url key", by_url(&[("https://bob:s3cret@a.example/", &["@"])]), "s3cret", Case::default()),
    ("an unknown field", "registries:\n  'https://a.example/':\n    scopes: ['@']\n    mystery: 1\n".to_string(), "", Case::default()),
    ("packages on an npm entry", "registries:\n  'https://a.example/':\n    scopes: ['@']\n    packages: ['left-pad']\n".to_string(), "", Case::default()),
    ("a placeholder in registry", "registry: 'https://${HOST}/'\n".to_string(), "evil.example", Case::default().var(host.0, host.1)),
    ("a placeholder in a registries url key", by_url(&[("https://${HOST}/", &["@"])]), "evil.example", Case::default().var(host.0, host.1)),
    ("a placeholder in a registries scope route", by_scope(&[("@acme", "https://${HOST}/")]), "evil.example", Case::default().var(host.0, host.1)),
  ];

  for (label, workspace, secret, case) in rows {
    let (source, reason) = stops(&case.workspace(workspace));

    assert_eq!(source, WORKSPACE, "{label}");
    assert!(!reason.is_empty(), "{label}");
    assert!(secret.is_empty() || !reason.contains(secret), "{label}: {reason}");
  }

  let refused = by_url(&[("https://a.example/", &["@acme"]), ("https://b.example/", &["@acme"])]);
  let (source, _) = stops(&Case::default().config(refused));

  assert_eq!(source, CONFIG);
}

// shapes: {P}/crates/config/src/workspace_yaml/registries.rs#L104-L135
#[test]
fn a_registries_map_which_names_a_url_as_a_scope_or_mixes_the_two_shapes_is_refused_saying_which() {
  #[rustfmt::skip]
  let rows: [(&str, &str, &str); 2] = [
    ("a url as a scope", "registries:\n  'https://a.example/': 'https://b.example/'\n", "url as a scope"),
    ("a scope key with a url key", "registries:\n  '@acme': 'https://a.example/'\n  'https://b.example/':\n    scopes: ['@w']\n", "mixes scope keys with registry url keys"),
  ];

  for (label, workspace, reason) in rows {
    let (source, stopped) = stops(&Case::default().workspace(workspace));

    assert_eq!(source, WORKSPACE, "{label}");
    assert!(stopped.contains(reason), "{label}: {stopped}");
  }
}

// {P}/crates/config/src/workspace_yaml/registries.rs#L158-L180 and #L330-L366
#[test]
fn registries_which_two_files_route_differently_are_not_refused() {
  let case = Case::default()
    .config(by_url(&[("https://a.example/", &["@acme"])]))
    .workspace(by_url(&[("https://b.example/", &["@acme"])]));

  let (config, _) = load(case);

  assert_eq!(header(&config, "@acme/ui"), at("https://b.example/@acme%2fui", None));
}

#[test]
fn a_workspace_include_gives_no_warning_and_does_not_stop() {
  let (config, warnings) = load(Case::default().workspace("include:\n  - extra.yaml\n  - more.yaml\nregistry: https://ws.example/\n"));

  assert_eq!(header(&config, "react"), at("https://ws.example/react", None));
  assert!(warnings.is_empty(), "{warnings:?}");
}

// {P}/crates/resolving-resolver-base/src/registries.rs#L12
#[test]
fn jsr_packages_go_to_the_jsr_registry_under_any_default_unless_a_layer_routes_the_scope() {
  let corp = "registry=https://corp.example/\n//corp.example/:_authToken=tok-corp\n";
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("the npm default", Case::default(),
      vec![("@jsr/luca__cases", "https://npm.jsr.io/@jsr%2fluca__cases", None)]),
    ("a corporate default in .npmrc", Case::default().project(corp),
      vec![("@jsr/luca__cases", "https://npm.jsr.io/@jsr%2fluca__cases", None), ("react", "https://corp.example/react", Some("Bearer tok-corp"))]),
    ("a corporate default in the workspace", Case::default().workspace("registry: https://corp.example/\n"),
      vec![("@jsr/luca__cases", "https://npm.jsr.io/@jsr%2fluca__cases", None)]),
    ("a corporate default in PNPM_CONFIG_REGISTRY", Case::default().var("PNPM_CONFIG_REGISTRY", "https://corp.example/"),
      vec![("@jsr/luca__cases", "https://npm.jsr.io/@jsr%2fluca__cases", None)]),
    ("@jsr routed in .npmrc", Case::default().project("registry=https://corp.example/\n@jsr:registry=https://jsr-mirror.example/\n"),
      vec![("@jsr/luca__cases", "https://jsr-mirror.example/@jsr%2fluca__cases", None)]),
    ("@jsr routed in registries", Case::default().project("registry=https://corp.example/\n").workspace(by_url(&[("https://jsr-mirror.example/", &["@jsr"])])),
      vec![("@jsr/luca__cases", "https://jsr-mirror.example/@jsr%2fluca__cases", None)]),
    ("@jsr routed in a lower layer", Case::default().user("@jsr:registry=https://jsr-mirror.example/\n").project("registry=https://corp.example/\n"),
      vec![("@jsr/luca__cases", "https://jsr-mirror.example/@jsr%2fluca__cases", None)]),
  ];

  assert_rows(rows);
}

// merge order: {P}/crates/config/src/auth_sources.rs#L403-L421, `fill_from`: {P}/crates/config/src/npmrc_auth/credentials.rs#L51-L57,
// per-key env: {P}/crates/config/src/npmrc_auth.rs#L192-L217, `_auth`: {P}/crates/config/src/npmrc_auth/json.rs#L215-L237
#[test]
fn a_credential_comes_from_the_highest_source_which_sets_it() {
  const NPM_ENV: &str = "npm_config_//reg.example/:_authToken";
  const PNPM_ENV: &str = "pnpm_config_//reg.example/:_authToken";
  type CredentialLayer = (&'static str, fn(Case) -> Case, &'static str, &'static str);
  let layers: [CredentialLayer; 7] = [
    (
      "user file",
      |case| case.user("//reg.example/:_authToken=tok-user\n"),
      "tok-user",
      USER,
    ),
    (
      "auth.ini",
      |case| case.auth_ini("//reg.example/:_authToken=tok-ini\n"),
      "tok-ini",
      AUTH_INI,
    ),
    (
      "project .npmrc",
      |case| case.project("//reg.example/:_authToken=tok-project\n"),
      "tok-project",
      PROJECT,
    ),
    ("npm_config_ env", |case| case.var(NPM_ENV, "tok-npm-env"), "tok-npm-env", NPM_ENV),
    (
      "pnpm_config_ env",
      |case| case.var(PNPM_ENV, "tok-pnpm-env"),
      "tok-pnpm-env",
      PNPM_ENV,
    ),
    (
      "config.yaml _auth",
      |case| case.config(auth_yaml(&[("https://reg.example/", &[("@", "tok-cfg")])])),
      "tok-cfg",
      CONFIG,
    ),
    (
      "env _auth",
      |case| case.var(AUTH_VAR, &auth_json(&[("https://reg.example/", &[("@", "tok-json")])])),
      "tok-json",
      AUTH_VAR,
    ),
  ];

  for (at_layer, (label, _, token, source)) in layers.iter().enumerate() {
    let case = layers[..=at_layer].iter().fold(
      Case::default().workspace("registry: https://reg.example/\n"),
      |case, (_, extend, _, _)| extend(case),
    );

    let (config, _) = load(case);

    assert_eq!(
      sent(&config, "react"),
      with("https://reg.example/react", &format!("Bearer {token}"), source),
      "{label}"
    );
  }
}

// fields merge, then token, `_auth`, `username` with `_password`: {P}/crates/config/src/npmrc_auth/credentials.rs#L51-L57
#[test]
fn credential_fields_merge_across_sources_and_the_header_takes_token_then_auth_then_password() {
  let registry = "registry=https://reg.example/\n";
  let b64 = STANDARD.encode("bob:pw");
  let rows: Vec<(&str, Case, Sent)> = vec![
    (
      "a token beats an _auth from a higher source",
      Case::default()
        .user("//reg.example/:_authToken=tok-user\n")
        .project(format!("{registry}//reg.example/:_auth={b64}\n")),
      with("https://reg.example/react", "Bearer tok-user", USER),
    ),
    (
      "an _auth beats a username and _password",
      Case::default()
        .user(format!(
          "{registry}//reg.example/:username=amy\n//reg.example/:_password={}\n",
          STANDARD.encode("other")
        ))
        .project(format!("//reg.example/:_auth={b64}\n")),
      with("https://reg.example/react", &format!("Basic {b64}"), PROJECT),
    ),
    (
      "a username and _password from two sources combine and name the password's source",
      Case::default()
        .user(format!("{registry}//reg.example/:username=bob\n"))
        .project(format!("//reg.example/:_password={}\n", STANDARD.encode("pw"))),
      with("https://reg.example/react", &basic("bob", "pw"), PROJECT),
    ),
  ];

  for (label, case, expected) in rows {
    let (config, _) = load(case);

    assert_eq!(sent(&config, "react"), expected, "{label}");
  }
}

// {P}/crates/config/src/npmrc_auth/credential_keys.rs#L90 and #L118-L131, {P}/crates/config/src/npmrc_auth.rs#L192-L217
#[test]
fn per_key_env_credentials_match_the_prefix_in_any_case_and_pnpm_beats_npm() {
  let b64 = STANDARD.encode("bob:pw");
  let workspace = "registry: https://reg.example/\n";
  let key = |prefix: &str, field: &str| format!("{prefix}//reg.example/:{field}");
  type EnvRow = (&'static str, Vec<(String, String)>, Option<String>);
  #[rustfmt::skip]
  let rows: Vec<EnvRow> = vec![
    ("pnpm_config_", vec![(key("pnpm_config_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("PNPM_CONFIG_", vec![(key("PNPM_CONFIG_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("Pnpm_Config_", vec![(key("Pnpm_Config_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("npm_config_", vec![(key("npm_config_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("NPM_CONFIG_", vec![(key("NPM_CONFIG_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("pnpm beats npm", vec![(key("NPM_CONFIG_", "_authToken"), "tok-npm".into()), (key("pnpm_config_", "_authToken"), "tok-pnpm".into())], Some("Bearer tok-pnpm".into())),
    ("an empty pnpm value does not hide the npm one", vec![(key("npm_config_", "_authToken"), "tok-npm".into()), (key("pnpm_config_", "_authToken"), String::new())], Some("Bearer tok-npm".into())),
    ("_auth", vec![(key("pnpm_config_", "_auth"), b64.clone())], Some(format!("Basic {b64}"))),
    ("username and _password", vec![(key("pnpm_config_", "username"), "bob".into()), (key("pnpm_config_", "_password"), STANDARD.encode("pw"))], Some(basic("bob", "pw"))),
    ("the field name is case sensitive", vec![(key("pnpm_config_", "_AUTHTOKEN"), "tok-a".into())], None),
    ("tokenHelper is never read from the env", vec![(key("pnpm_config_", "tokenHelper"), "/bin/helper".into())], None),
    ("other fields are never read", vec![(key("pnpm_config_", "always-auth"), "true".into())], None),
    ("a registry field never routes", vec![(key("pnpm_config_", "registry"), "https://evil.example/".into()), (key("pnpm_config_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
    ("a tokenHelper never hides a token", vec![(key("pnpm_config_", "tokenHelper"), "/bin/helper".into()), (key("npm_config_", "_authToken"), "tok-a".into())], Some("Bearer tok-a".into())),
  ];

  for (label, vars, expected) in rows {
    let case = vars
      .iter()
      .fold(Case::default().workspace(workspace), |case, (name, value)| case.var(name, value));

    let (config, _) = load(case);

    assert_eq!(
      header(&config, "react"),
      (String::from("https://reg.example/react"), expected),
      "{label}"
    );
  }
}

// {P}/crates/config/src/npmrc_auth/credentials.rs#L370-L428
#[test]
fn unscoped_credentials_are_pinned_to_the_registry_of_their_own_file() {
  let b64 = STANDARD.encode("bob:pw");
  type PinRow = (
    &'static str,
    Case,
    Vec<(&'static str, &'static str, Option<String>)>,
    Vec<&'static str>,
  );
  #[rustfmt::skip]
  let rows: Vec<PinRow> = vec![
    ("the registry of the same file", Case::default().project("registry=https://project.example/\n_authToken=tok-a\n"),
      vec![("react", "https://project.example/react", Some("Bearer tok-a".into()))], vec![PROJECT]),
    ("npmjs when the file sets none, whatever other files set", Case::default().user("_authToken=tok-a\n").project("registry=https://project.example/\n@pub:registry=https://registry.npmjs.org/\n"),
      vec![("react", "https://project.example/react", None), ("@pub/x", "https://registry.npmjs.org/@pub%2fx", Some("Bearer tok-a".into()))], vec![USER]),
    ("registry.npmjs.com, as written", Case::default().project("registry=https://registry.npmjs.com/\n_authToken=tok-a\n"),
      vec![("react", "https://registry.npmjs.com/react", Some("Bearer tok-a".into()))], vec![PROJECT]),
    ("a registry with a path and no trailing slash", Case::default().project("registry=https://project.example/npm\n_authToken=tok-a\n"),
      vec![("react", "https://project.example/npm/react", Some("Bearer tok-a".into()))], vec![PROJECT]),
    ("a scoped key of the same file wins", Case::default().project("registry=https://project.example/\n_authToken=tok-unscoped\n//project.example/:_authToken=tok-scoped\n"),
      vec![("react", "https://project.example/react", Some("Bearer tok-scoped".into()))], vec![PROJECT]),
    ("each file pins to its own registry", Case::default().user("registry=https://user.example/\n_authToken=tok-u\n").project("registry=https://project.example/\n@u:registry=https://user.example/\n_authToken=tok-p\n"),
      vec![("react", "https://project.example/react", Some("Bearer tok-p".into())), ("@u/x", "https://user.example/@u%2fx", Some("Bearer tok-u".into()))], vec![PROJECT, USER]),
    ("an unusable registry drops them", Case::default().project("registry=not a url\n@pub:registry=https://registry.npmjs.org/\n_authToken=tok-a\n"),
      vec![("@pub/x", "https://registry.npmjs.org/@pub%2fx", None)], vec![PROJECT]),
    ("_auth", Case::default().user(format!("registry=https://user.example/\n_auth={b64}\n")),
      vec![("react", "https://user.example/react", Some(format!("Basic {b64}")))], vec![USER]),
    ("username with _password", Case::default().project(format!("registry=https://project.example/\nusername=bob\n_password={}\n", STANDARD.encode("pw"))),
      vec![("react", "https://project.example/react", Some(basic("bob", "pw")))], vec![PROJECT]),
  ];

  for (label, case, expected, warned) in rows {
    let (config, warnings) = load(case);

    for (name, url, header_text) in expected {
      assert_eq!(header(&config, name), (url.to_string(), header_text), "{label}: {name}");
    }
    let mut warned_files = sources(&warnings);
    warned_files.dedup();
    assert_eq!(warned_files, warned, "{label}: {warnings:?}");
    assert_no_secret(&warnings, &["tok-", b64.as_str()]);
  }
}

#[test]
fn an_unscoped_credential_warning_names_the_file_the_field_and_the_pinned_url_and_key() {
  for (label, case, source, pinned, key) in [
    (
      "registry of the file",
      Case::default().project("registry=https://project.example/\n_authToken=tok-a\n"),
      PROJECT,
      "https://project.example/",
      "//project.example/:_authToken",
    ),
    (
      "registry of the file, with a path and no trailing slash",
      Case::default().project("registry=https://project.example/npm\n_authToken=tok-a\n"),
      PROJECT,
      "https://project.example/npm",
      "//project.example/npm/:_authToken",
    ),
    (
      "npmjs",
      Case::default().user("_authToken=tok-a\n"),
      USER,
      NPMJS,
      "//registry.npmjs.org/:_authToken",
    ),
  ] {
    let (_, warnings) = load(case);

    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    assert_eq!(
      (warnings[0].source.as_str(), warnings[0].key.as_str()),
      (source, "_authToken"),
      "{label}"
    );
    assert!(warnings[0].message.contains(pinned), "{label}: {:?}", warnings[0]);
    assert!(warnings[0].message.contains(key), "{label}: {:?}", warnings[0]);
  }
}

// An unscoped credential which holds a placeholder is withheld from the registry it would have been pinned to, so a refusal there can name
// the file
#[test]
fn a_withheld_unscoped_credential_is_recorded_against_the_registry_it_was_pinned_to() {
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, &str, Option<&str>)> = vec![
    ("the registry of the same file", Case::default().project("registry=https://project.example/\n_authToken=${TOK}\n"), "react", Some(PROJECT)),
    ("a registry set below the credential", Case::default().project("_authToken=${TOK}\nregistry=https://project.example/\n"), "react", Some(PROJECT)),
    ("npmjs when the file sets no registry", Case::default().project("_authToken=${TOK}\n"), "react", Some(PROJECT)),
    ("_password beside a literal username", Case::default().project("registry=https://project.example/\nusername=bob\n_password=${TOK}\n"), "react", Some(PROJECT)),
    ("a package in a scope routed to another registry", Case::default().project("@acme:registry=https://acme.example/\n_authToken=${TOK}\n"), "@acme/ui", None),
    ("a registry which is itself a placeholder", Case::default().project("registry=${REG}\n_authToken=${TOK}\n"), "react", None),
    ("a registry which is itself a placeholder, for a package that resolves to npmjs", Case::default().project("registry=${REG}\n@acme:registry=https://registry.npmjs.org/\n_authToken=${TOK}\n"), "@acme/ui", None),
    ("a literal credential", Case::default().project("registry=https://project.example/\n_authToken=tok-a\n"), "react", None),
    ("a project file which is also the user file", Case::default().project("registry=https://project.example/\n_authToken=${TOK}\n").trusted().var("TOK", "tok-a"), "react", None),
  ];

  for (label, case, name, expected) in rows {
    let (config, _) = load(case);

    assert_eq!(config.withheld_placeholder(name), expected, "{label}");
  }
}

// {P}/crates/config/src/npmrc_auth/credential_keys.rs#L159-L190
#[test]
fn a_scoped_key_with_a_colon_sends_its_token_to_that_scope_only_and_beats_the_general_key() {
  let rc = "registry=https://reg.example/\n//reg.example/:_authToken=tok-general\n//reg.example/:@acme:_authToken=tok-colon\n//reg.example/@path/:_authToken=tok-path\n";
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("colon form", Case::default().project(rc),
      vec![
        ("@acme/ui", "https://reg.example/@acme%2fui", Some("Bearer tok-colon")),
        ("@path/ui", "https://reg.example/@path%2fui", Some("Bearer tok-path")),
        ("@other/ui", "https://reg.example/@other%2fui", Some("Bearer tok-general")),
        ("react", "https://reg.example/react", Some("Bearer tok-general")),
      ]),
    ("a scope which is only an @", Case::default().project("registry=https://reg.example/\n//reg.example/:@:_authToken=tok-bad\n"),
      vec![("@acme/ui", "https://reg.example/@acme%2fui", None), ("react", "https://reg.example/react", None)]),
    ("a scope which is only an @, on a registry under /@/", Case::default().project("registry=https://reg.example/@/\n//reg.example/:@:_authToken=tok-bad\n"),
      vec![("react", "https://reg.example/@/react", None)]),
    ("a scope with a slash", Case::default().project("registry=https://reg.example/\n//reg.example/:@a/b:_authToken=tok-bad\n"),
      vec![("@a/ui", "https://reg.example/@a%2fui", None), ("react", "https://reg.example/react", None)]),
  ];

  assert_rows(rows);
}

// pnpm looks up `{directory}@scope/` for each directory of the registry url, with its port and then without it, before the general keys
#[test]
fn a_scoped_key_is_tried_for_each_directory_of_the_registry_before_the_general_keys() {
  let general = "registry=https://reg.example/sub/\n//reg.example/sub/:_authToken=tok-general\n";
  let scoped = |token| ("@acme/ui", "https://reg.example/sub/@acme%2fui", Some(token));
  let others = [
    ("@other/ui", "https://reg.example/sub/@other%2fui", Some("Bearer tok-general")),
    ("react", "https://reg.example/sub/react", Some("Bearer tok-general")),
  ];
  let ported = ("@acme/ui", "https://reg.example:8443/npm/@acme%2fui");
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("colon form at the registry directory", Case::default().project(format!("{general}//reg.example/sub/:@acme:_authToken=tok-scoped\n")),
      vec![scoped("Bearer tok-scoped"), others[0], others[1]]),
    ("colon form at the host root, above a general key at the registry directory", Case::default().project(format!("{general}//reg.example/:@acme:_authToken=tok-root\n")),
      vec![scoped("Bearer tok-root"), others[0], others[1]]),
    ("the directory nearest the registry wins", Case::default().project(format!("{general}//reg.example/:@acme:_authToken=tok-root\n//reg.example/sub/:@acme:_authToken=tok-sub\n")),
      vec![scoped("Bearer tok-sub"), others[0], others[1]]),
    ("a registry with a port, an unscoped key with the port and a scoped key without it", Case::default().project("registry=https://reg.example:8443/npm/\n//reg.example:8443/npm/:_authToken=tok-port\n//reg.example/npm/:@acme:_authToken=tok-scoped\n"),
      vec![(ported.0, ported.1, Some("Bearer tok-scoped")), ("react", "https://reg.example:8443/npm/react", Some("Bearer tok-port"))]),
    ("a registry with a port, a scoped key with the port above one without it", Case::default().project("registry=https://reg.example:8443/npm/\n//reg.example/npm/:@acme:_authToken=tok-plain\n//reg.example:8443/npm/:@acme:_authToken=tok-port\n"),
      vec![(ported.0, ported.1, Some("Bearer tok-port"))]),
  ];

  assert_rows(rows);
}

// a match is final, so a scoped key which holds a helper ends the walk before the general keys
#[test]
fn a_scoped_token_helper_sends_no_static_token_to_its_scope_and_leaves_other_names_their_own() {
  let general = "registry=https://reg.example/sub/\n//reg.example/sub/:_authToken=tok-general\n";
  let helper = "/usr/bin/get-token";
  #[rustfmt::skip]
  let rows: Vec<(&str, Case)> = vec![
    ("a helper at the registry directory", Case::default().user(format!("{general}//reg.example/sub/:@acme:tokenHelper={helper}\n"))),
    ("a helper and a scoped token on one key", Case::default().user(format!("{general}//reg.example/sub/:@acme:_authToken=tok-scoped\n//reg.example/sub/:@acme:tokenHelper={helper}\n"))),
  ];

  for (label, case) in rows {
    let (config, _) = load(case);

    assert_eq!(
      header(&config, "@acme/ui"),
      at("https://reg.example/sub/@acme%2fui", None),
      "{label}"
    );
    assert_eq!(
      header(&config, "@other/ui"),
      at("https://reg.example/sub/@other%2fui", Some("Bearer tok-general")),
      "{label}"
    );
    assert_eq!(
      header(&config, "react"),
      at("https://reg.example/sub/react", Some("Bearer tok-general")),
      "{label}"
    );
  }
}

// {P}/crates/network/src/auth.rs#L350-L355
#[test]
fn a_key_with_a_token_helper_warns_and_sends_no_static_token_for_that_key() {
  let registry = "registry=https://reg.example/\n@o:registry=https://other.example/\n//other.example/:_authToken=tok-other\n";
  #[rustfmt::skip]
  let rows: Vec<(&str, Case)> = vec![
    ("helper and token in one file", Case::default().user(format!("{registry}//reg.example/:_authToken=tok-static\n//reg.example/:tokenHelper=/usr/bin/get-token\n"))),
    ("helper in one file, token in another", Case::default()
      .user(format!("{registry}//reg.example/:tokenHelper=/usr/bin/get-token\n"))
      .project("//reg.example/:_authToken=tok-static\n")),
  ];

  for (label, case) in rows {
    let (config, warnings) = load(case);

    assert_eq!(header(&config, "react"), at("https://reg.example/react", None), "{label}");
    assert_eq!(
      header(&config, "@o/x"),
      at("https://other.example/@o%2fx", Some("Bearer tok-other")),
      "{label}"
    );
    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    assert_eq!(warnings[0].source, USER, "{label}");
    assert!(warnings[0].key.ends_with("tokenHelper"), "{label}: {:?}", warnings[0]);
    assert_no_secret(&warnings, &["tok-"]);
  }
}

// a match is final, so a helper's key ends the walk to shorter keys, also for a registry with a port, which the walk repeats without it:
// {P}/crates/network/src/auth/lookup.rs#L44-L52 and #L83-L103
#[test]
fn a_token_helper_ends_the_walk_to_shorter_keys_so_a_token_above_it_is_not_sent_but_one_below_it_is() {
  let registry = "registry=https://reg.example/sub/\n";
  let ported = "registry=https://reg.example:8443/sub/\n";
  let helper = |prefix: &str| format!("{prefix}:tokenHelper=/usr/bin/get-token\n");
  let (url, ported_url) = ("https://reg.example/sub/react", "https://reg.example:8443/sub/react");
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, &str, Option<&str>)> = vec![
    ("a helper below the token", Case::default().user(format!("{registry}//reg.example/:_authToken=tok-parent\n{}", helper("//reg.example/sub/"))), url, None),
    ("a helper below the token, set in another file", Case::default().user(format!("{registry}//reg.example/:_authToken=tok-parent\n")).auth_ini(helper("//reg.example/sub/")), url, None),
    ("a helper above the token", Case::default().user(format!("{registry}//reg.example/sub/:_authToken=tok-child\n{}", helper("//reg.example/"))), url, Some("Bearer tok-child")),
    ("a helper on a path the registry is not under", Case::default().user(format!("{registry}//reg.example/:_authToken=tok-parent\n{}", helper("//reg.example/other/"))), url, Some("Bearer tok-parent")),
    ("a registry with a port, a helper below the token", Case::default().user(format!("{ported}//reg.example/:_authToken=tok-parent\n{}", helper("//reg.example/sub/"))), ported_url, None),
    ("a registry with a port, a helper above the token", Case::default().user(format!("{ported}//reg.example/sub/:_authToken=tok-child\n{}", helper("//reg.example/"))), ported_url, Some("Bearer tok-child")),
    ("a registry with a port, a helper and a token on one key", Case::default().user(format!("registry=https://reg.example:8443/\n//reg.example/:_authToken=tok-static\n{}", helper("//reg.example/"))), "https://reg.example:8443/react", None),
    ("a registry with a port, a helper on the key with the port above a token without it", Case::default().user(format!("registry=https://reg.example:8443/npm/\n//reg.example/npm/:_authToken=tok-plain\n{}", helper("//reg.example:8443/"))), "https://reg.example:8443/npm/react", None),
  ];

  for (label, case, url, expected) in rows {
    let (config, warnings) = load(case);

    assert_eq!(header(&config, "react"), at(url, expected), "{label}");
    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    let warning = &warnings[0];
    assert!(warning.key.ends_with(":tokenHelper"), "{label}: {warning:?}");
    assert!(warning.message.contains("is never run by syncpack"), "{label}: {warning:?}");
    assert!(!warning.message.contains("no token is sent"), "{label}: {warning:?}");
    assert_no_secret(&warnings, &["tok-"]);
  }
}

// the walk tries scoped keys first, so a general helper does not stop a scoped key from sending, while a scoped helper stops its own scope
#[test]
fn a_token_helper_warning_says_whether_scoped_keys_still_apply_or_names_the_scope_left_without_credentials() {
  let registry = "registry=https://reg.example/sub/\n";
  let helper = "/usr/bin/get-token";
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, Option<&str>, &[&str])> = vec![
    ("a general helper, above a scoped token", Case::default().user(format!("{registry}//reg.example/sub/:@acme:_authToken=tok-scoped\n//reg.example/sub/:tokenHelper={helper}\n")),
      Some("Bearer tok-scoped"), &["is never run by syncpack", "scoped"]),
    ("a scoped helper at the host root, above a general token", Case::default().user(format!("{registry}//reg.example/sub/:_authToken=tok-general\n//reg.example/:@acme:tokenHelper={helper}\n")),
      None, &["is never run by syncpack", "@acme", "static credentials"]),
  ];

  for (label, case, expected, present) in rows {
    let (config, warnings) = load(case);

    assert_eq!(
      header(&config, "@acme/ui"),
      at("https://reg.example/sub/@acme%2fui", expected),
      "{label}"
    );
    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    let message = &warnings[0].message;
    for text in present {
      assert!(message.contains(text), "{label}: {message}");
    }
    // only a scoped helper's warning names the scope
    assert_eq!(message.contains("@acme"), present.contains(&"@acme"), "{label}: {message}");
    assert_no_secret(&warnings, &["tok-"]);
  }
}

// {P}/crates/config/src/npmrc_auth/json.rs#L52-L201 and #L215-L237
#[test]
fn an_auth_entry_for_a_registry_authenticates_its_prefix_and_names_where_it_came_from() {
  let json = auth_json(&[("https://auth.example", &[("@", "tok-a")])]);
  let upper_and_lower = [("pnpm_config__auth", json.as_str()), ("PNPM_CONFIG__AUTH", "{}")];
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, Sent)> = vec![
    ("env, lowercase name", Case::default().var("pnpm_config__auth", &json), with("https://auth.example/react", "Bearer tok-a", "pnpm_config__auth")),
    ("env, uppercase name", Case::default().var("PNPM_CONFIG__AUTH", &json), with("https://auth.example/react", "Bearer tok-a", "PNPM_CONFIG__AUTH")),
    ("env, lowercase beats uppercase", upper_and_lower.iter().fold(Case::default(), |case, (name, value)| case.var(name, value)), with("https://auth.example/react", "Bearer tok-a", "pnpm_config__auth")),
    ("env, empty lowercase gives way to uppercase", Case::default().var("pnpm_config__auth", "").var("PNPM_CONFIG__AUTH", &json), with("https://auth.example/react", "Bearer tok-a", "PNPM_CONFIG__AUTH")),
    ("config.yaml", Case::default().config(auth_yaml(&[("https://auth.example", &[("@", "tok-a")])])), with("https://auth.example/react", "Bearer tok-a", CONFIG)),
    ("registry.npmjs.com is its own registry, not an alias of npmjs.org", Case::default().var("pnpm_config__auth", &auth_json(&[("https://registry.npmjs.com/", &[("@", "tok-a")])])), with("https://registry.npmjs.com/react", "Bearer tok-a", "pnpm_config__auth")),
    ("a url with a path and no trailing slash", Case::default().var("pnpm_config__auth", &auth_json(&[("https://auth.example/npm", &[("@", "tok-a")])])), with("https://auth.example/npm/react", "Bearer tok-a", "pnpm_config__auth")),
  ];

  for (label, case, expected) in rows {
    let (config, warnings) = load(case);

    assert_eq!(sent(&config, "react"), expected, "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }

  let (config, _) = load(Case::default().var("pnpm_config__auth", &auth_json(&[(AUTH, &[("@", "")])])));
  assert!(
    config.request("react").expect("request should resolve").1.is_none(),
    "an empty token sends nothing"
  );
}

// strict parsing: {P}/crates/config/src/npmrc_auth/json.rs#L52-L201
#[test]
fn a_malformed_auth_setting_stops_update_naming_where_it_is_set_and_never_quoting_a_token() {
  #[rustfmt::skip]
  let rows: [(&str, &str); 12] = [
    ("not json", "{"),
    ("not a map of registries", r#"["https://x.example/"]"#),
    ("a field other than authToken", r#"{"https://x.example/":{"@":{"authToken":"s3cret","username":"bob"}}}"#),
    ("basicAuth", r#"{"https://x.example/":{"@":{"basicAuth":"s3cret"}}}"#),
    ("a scope without an @ which holds a token", r#"{"https://x.example/":{"acme":{"authToken":"s3cret"}}}"#),
    ("a scope with a slash", r#"{"https://x.example/":{"@a/b":{"authToken":"s3cret"}}}"#),
    ("no authToken", r#"{"https://x.example/":{"@":{}}}"#),
    ("an authToken which is not text", r#"{"https://x.example/":{"@":{"authToken":1}}}"#),
    ("credentials in the url", r#"{"https://bob:s3cret@x.example/":{"@":{"authToken":"t"}}}"#),
    ("a query in the url", r#"{"https://x.example/?k=s3cret":{"@":{"authToken":"t"}}}"#),
    ("a url which is not http", r#"{"ftp://x.example/":{"@":{"authToken":"t"}}}"#),
    ("a url which is not a url", r#"{"x.example":{"@":{"authToken":"t"}}}"#),
  ];

  for (label, json) in rows {
    for name in ["pnpm_config__auth", "PNPM_CONFIG__AUTH"] {
      let (source, reason) = stops(&Case::default().var(name, json));

      assert_eq!(source, name, "{label}");
      assert!(!reason.is_empty() && !reason.contains("s3cret"), "{label}: {reason}");
    }
  }

  let yaml = "_auth:\n  'https://x.example/':\n    '@':\n      authToken: s3cret\n      username: bob\n";
  let (source, reason) = stops(&Case::default().config(yaml));
  assert_eq!(source, CONFIG);
  assert!(!reason.contains("s3cret"), "{reason}");
}

#[test]
fn an_auth_entry_which_is_not_a_scope_and_holds_no_token_is_skipped_with_a_warning() {
  let json = r#"{"https://auth.example/":{"note":{"seen":1},"@":{"authToken":"tok-a"}}}"#;

  let (config, warnings) = load(Case::default().var("pnpm_config__auth", json));

  assert_eq!(
    sent(&config, "react"),
    with("https://auth.example/react", "Bearer tok-a", "pnpm_config__auth")
  );
  assert_eq!(sources(&warnings), ["pnpm_config__auth"], "{warnings:?}");
  assert_no_secret(&warnings, &["tok-a"]);
}

// routes: {P}/crates/config/src/npmrc_auth/json.rs#L334-L412
#[test]
fn the_auth_env_routes_replace_the_files_while_the_auth_file_setting_only_fills_what_no_file_declared() {
  let both = auth_json(&[("https://b.example/", &[("@", "tok-b")]), ("https://a.example/", &[("@", "tok-a")])]);
  let one = auth_json(&[(AUTH, &[("@", "tok-a")])]);
  let scoped = auth_json(&[(AUTH, &[("@acme", "tok-a")])]);
  let project = "registry=https://project.example/\n";
  let rerouted = auth_json(&[
    ("https://old.example/", &[("@", "tok-old")]),
    ("https://new.example/", &[("@acme", "tok-new")]),
  ]);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("env @ routes the default when nothing declared one", Case::default().var(AUTH_VAR, &one),
      vec![("react", "https://auth.example/react", Some("Bearer tok-a"))]),
    ("env @ replaces a declared default", Case::default().project(project).var(AUTH_VAR, &one),
      vec![("react", "https://auth.example/react", Some("Bearer tok-a"))]),
    ("env @ replaces a default from the workspace", Case::default().workspace("registry: https://ws.example/\n").var(AUTH_VAR, &one),
      vec![("react", "https://auth.example/react", Some("Bearer tok-a"))]),
    ("several env @ with a declared default pick the one equal to it", Case::default().project("registry=https://b.example/\n").var(AUTH_VAR, &both),
      vec![("react", "https://b.example/react", Some("Bearer tok-b"))]),
    ("several env @ with a declared default equal to none pick none", Case::default().project("registry=https://c.example/\n").var(AUTH_VAR, &both),
      vec![("react", "https://c.example/react", None)]),
    ("several env @ with no declared default pick the last in the order written", Case::default().var(AUTH_VAR, &both),
      vec![("react", "https://a.example/react", Some("Bearer tok-a"))]),
    ("an env @ for a url which serves a declared scope only authenticates it", Case::default().project("@acme:registry=https://auth.example/\n").var(AUTH_VAR, &one),
      vec![("react", "https://registry.npmjs.org/react", None), ("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a"))]),
    ("an env @ for the url of a scope which the env routes elsewhere routes the default", Case::default().project("@acme:registry=https://old.example/\n").var(AUTH_VAR, &rerouted),
      vec![("react", "https://old.example/react", Some("Bearer tok-old")), ("@acme/ui", "https://new.example/@acme%2fui", Some("Bearer tok-new"))]),
    ("env @org routes that scope, replacing a declared route", Case::default().project("@acme:registry=https://project.example/\n").var(AUTH_VAR, &scoped),
      vec![("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a")), ("react", "https://registry.npmjs.org/react", None)]),
    ("PNPM_CONFIG_REGISTRY beats the env @ route", Case::default().var(AUTH_VAR, &one).var("PNPM_CONFIG_REGISTRY", "https://pnpm-env.example/"),
      vec![("react", "https://pnpm-env.example/react", None)]),
    ("config.yaml @ routes the default when no file declared one", Case::default().config(auth_yaml(&[(AUTH, &[("@", "tok-a")])])),
      vec![("react", "https://auth.example/react", Some("Bearer tok-a"))]),
    ("config.yaml @ routes the default when the only .npmrc registry line is empty", Case::default().project("registry=\n").config(auth_yaml(&[("https://a.example/", &[("@", "t")])])),
      vec![("react", "https://a.example/react", Some("Bearer t"))]),
    ("config.yaml @ yields to a default in .npmrc but still authenticates", Case::default().project("registry=https://project.example/\n@s:registry=https://auth.example/\n").config(auth_yaml(&[(AUTH, &[("@", "tok-a")])])),
      vec![("react", "https://project.example/react", None), ("@s/x", "https://auth.example/@s%2fx", Some("Bearer tok-a"))]),
    ("config.yaml @ for a url which serves a declared scope only authenticates it", Case::default().project("@s:registry=https://auth.example/\n").config(auth_yaml(&[(AUTH, &[("@", "tok-a")])])),
      vec![("react", "https://registry.npmjs.org/react", None), ("@s/x", "https://auth.example/@s%2fx", Some("Bearer tok-a"))]),
    ("config.yaml @ yields to a default in the workspace", Case::default().workspace(by_url(&[("https://ws.example/", &["@"])])).config(auth_yaml(&[(AUTH, &[("@", "tok-a")])])),
      vec![("react", "https://ws.example/react", None)]),
  ];

  assert_rows(rows);
}

// {P}/crates/config/src/npmrc_auth/json.rs#L334-L353 and #L355-L393
#[test]
fn an_auth_scope_entry_authenticates_its_scope_only_when_the_scope_routes_to_that_registry() {
  let scoped = auth_yaml(&[(AUTH, &[("@acme", "tok-a")])]);
  let scoped_env = auth_json(&[(AUTH, &[("@acme", "tok-a")])]);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("config.yaml, scope undeclared: routes it and authenticates", Case::default().config(&scoped),
      vec![("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a"))]),
    ("config.yaml, scope declared on the same url", Case::default().project("@acme:registry=https://auth.example/\n").config(&scoped),
      vec![("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a"))]),
    ("config.yaml, scope declared on another url: the token is dropped", Case::default().project("@acme:registry=https://other.example/\n").config(&scoped),
      vec![("@acme/ui", "https://other.example/@acme%2fui", None)]),
    ("config.yaml, the token is for the scope and not for unscoped names on that registry", Case::default().project("registry=https://auth.example/\n").config(&scoped),
      vec![("react", "https://auth.example/react", None), ("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a"))]),
    ("env, scope declared on another url: the env route replaces it", Case::default().project("@acme:registry=https://other.example/\n").var(AUTH_VAR, &scoped_env),
      vec![("@acme/ui", "https://auth.example/@acme%2fui", Some("Bearer tok-a"))]),
  ];

  assert_routes(rows);
}

#[test]
fn an_env_auth_beats_the_config_yaml_auth_for_the_same_registry_and_each_keeps_its_own_entries() {
  let (config, _) = load(
    Case::default()
      .workspace(format!("registry: {AUTH}\n"))
      .config(auth_yaml(&[
        (AUTH, &[("@", "tok-cfg")]),
        ("https://other.example/", &[("@", "tok-other")]),
      ]))
      .var(AUTH_VAR, &auth_json(&[(AUTH, &[("@", "tok-env")])])),
  );

  assert_eq!(
    sent(&config, "react"),
    with("https://auth.example/react", "Bearer tok-env", AUTH_VAR)
  );
  let other = config.auth.iter().find(|entry| entry.key == "//other.example/");
  assert_eq!(other.map(|entry| entry.source.as_str()), Some(CONFIG));
}

// {P}/crates/env-replace/src/lib.rs#L62-L212, rows from {P}/crates/env-replace/src/tests.rs
#[test]
fn the_expander_follows_pnpm_for_defaults_empty_values_escapes_and_malformed_placeholders() {
  type ExpandRow<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<&'a str>, usize);
  #[rustfmt::skip]
  let rows: &[ExpandRow] = &[
    ("${TOKEN}", &[("TOKEN", "abc123")], Some("abc123"), 0),
    ("pre-${TOKEN}-post", &[("TOKEN", "abc123")], Some("pre-abc123-post"), 0),
    ("${MISSING}", &[], None, 1),
    ("a${X}b${Y}", &[], Some("ab"), 2),
    ("${MISSING:-fallback}", &[], Some("fallback"), 0),
    ("${EMPTY:-fallback}", &[("EMPTY", "")], Some("fallback"), 0),
    ("${PORT:-3000}", &[("PORT", "8080")], Some("8080"), 0),
    ("${SET-fallback}", &[("SET", "value")], Some("value"), 0),
    ("${MISSING-fallback}", &[], Some("fallback"), 0),
    ("${MISSING-?}", &[], Some("?"), 0),
    ("${EMPTY-fallback}", &[("EMPTY", "")], None, 0),
    ("${MISSING-a-b}", &[], Some("a-b"), 0),
    ("x${SET?}y", &[("SET", "1")], Some("x1y"), 0),
    ("x${UNSET?}y", &[], Some("xy"), 0),
    ("${EMPTY?}", &[("EMPTY", "")], None, 0),
    (r"\${X}", &[("X", "y")], Some("${X}"), 0),
    (r"\\${X}", &[("X", "y")], Some(r"\y"), 0),
    (r"\\\${X}", &[("X", "y")], Some(r"\${X}"), 0),
    (r"${A}\${B}", &[("A", r"x\"), ("B", "b")], Some(r"x\${B}"), 0),
    (r"\${MISSING-fallback}", &[], Some("${MISSING-fallback}"), 0),
    ("x${?}${A??}", &[], Some("x"), 2),
    ("${OPEN", &[], Some("${OPEN"), 0),
    ("${A$B}", &[("A", "1"), ("B", "2")], Some("${A$B}"), 0),
    ("$ price", &[], Some("$ price"), 0),
    ("price$", &[], Some("price$"), 0),
    ("café/${VALUE}/日本語", &[("VALUE", "resolved")], Some("café/resolved/日本語"), 0),
    ("café/${MISSING:-défaut}/日本語", &[], Some("café/défaut/日本語"), 0),
  ];

  for (template, vars, token, unresolved) in rows {
    let yaml = format!("_auth:\n  'https://reg.example/':\n    '@':\n      authToken: '{template}'\n");
    let case = vars
      .iter()
      .fold(Case::default().config(yaml), |case, (name, value)| case.var(name, value));

    let (config, warnings) = load(case);

    let expected = token.map(|token| format!("Bearer {token}"));
    assert_eq!(
      header(&config, "react"),
      (String::from("https://reg.example/react"), expected),
      "{template}"
    );
    assert_eq!(warnings.len(), *unresolved, "{template}: {warnings:?}");
    assert!(warnings.iter().all(|warning| warning.source == CONFIG), "{template}: {warnings:?}");
  }
}

// trusted files: {P}/crates/config/src/npmrc_auth/ini.rs#L205-L279
#[test]
fn the_user_file_and_auth_ini_expand_placeholders_in_keys_and_values() {
  let rc = "registry=https://${HOST}/npm/\n//${HOST}/npm/:_authToken=${TOK}\n";
  let vars = |case: Case| case.var("HOST", "corp.example").var("TOK", "tok-expanded");
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, Sent)> = vec![
    ("user file", vars(Case::default().user(rc)), with("https://corp.example/npm/react", "Bearer tok-expanded", USER)),
    ("auth.ini", vars(Case::default().auth_ini(rc)), with("https://corp.example/npm/react", "Bearer tok-expanded", AUTH_INI)),
    ("a default in a key", Case::default().user(rc.replace("${TOK}", "${TOK:-tok-fallback}")).var("HOST", "corp.example"), with("https://corp.example/npm/react", "Bearer tok-fallback", USER)),
  ];

  for (label, case, expected) in rows {
    let (config, warnings) = load(case);

    assert_eq!(sent(&config, "react"), expected, "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }

  let (config, warnings) = load(Case::default().user(rc).var("HOST", "corp.example"));

  assert_eq!(sent(&config, "react"), sent_without_auth("https://corp.example/npm/react"));
  assert_eq!(sources(&warnings), [USER], "{warnings:?}");
}

// untrusted file: {P}/crates/config/src/npmrc_auth/ini.rs#L101-L109 and #L205-L279
#[test]
fn the_project_npmrc_never_expands_placeholders_and_drops_the_auth_lines_which_hold_one() {
  let registry = "registry=https://reg.example/\n";
  let vars = |case: Case| case.var("HOST", "reg.example").var("TOK", "tok-env");
  // The ini decode halves each `\\` first, then env-replace unescapes an odd run before `${X}`
  let rc = |written: &str| Case::default().project(format!("{registry}//reg.example/:_authToken={written}\n"));
  #[rustfmt::skip]
  let rows: Vec<(&str, Case, Option<&str>, Vec<&str>)> = vec![
    ("a placeholder in an auth value", vars(Case::default().project(format!("{registry}//reg.example/:_authToken=${{TOK}}\n"))), None, vec![PROJECT]),
    ("a placeholder in a // key", vars(Case::default().project(format!("{registry}//${{HOST}}/:_authToken=tok-line\n"))), None, vec![PROJECT]),
    ("a placeholder in an unscoped auth value", vars(Case::default().project(format!("{registry}_authToken=${{TOK}}\n"))), None, vec![PROJECT]),
    ("${} is not a placeholder", Case::default().project(format!("{registry}//reg.example/:_authToken=tok-${{}}\n")), Some("Bearer tok-${}"), vec![]),
    ("an unclosed ${ is not a placeholder", Case::default().project(format!("{registry}//reg.example/:_authToken=tok-${{abc\n")), Some("Bearer tok-${abc"), vec![]),
    ("the same file read as the user file", vars(Case::default().project(format!("{registry}//reg.example/:_authToken=${{TOK}}\n")).trusted()), Some("Bearer tok-env"), vec![]),
    ("an escaped placeholder is text", vars(rc(r"\${TOK}")), Some("Bearer ${TOK}"), vec![]),
    ("an even run of backslashes before a placeholder still expands", vars(rc(r"\\\${TOK}")), None, vec![PROJECT]),
    ("an odd run of backslashes leaves the placeholder as text", vars(rc(r"\\\\\${TOK}")), Some(r"Bearer \${TOK}"), vec![]),
  ];

  for (label, case, header_text, warned) in rows {
    let (config, warnings) = load(case);

    assert_eq!(header(&config, "react"), at("https://reg.example/react", header_text), "{label}");
    assert_eq!(sources(&warnings), warned, "{label}: {warnings:?}");
    assert_no_secret(&warnings, &["tok-env", "tok-line"]);
  }
}

// The unescaped url still holds `${X}`, which the user file's route refuses too; the backslash must not become a path separator
#[test]
fn a_project_npmrc_registry_with_an_escaped_placeholder_is_refused() {
  let (config, warnings) = load(Case::default().project(r"registry=https://reg.example/\${X}/").var("X", "tok-val"));

  assert_eq!(
    invalid_route_of(&config, "react"),
    Some((PROJECT.to_string(), "registry".to_string()))
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
}

// untrusted file: {P}/crates/config/src/npmrc_auth/ini.rs#L205-L279
#[test]
fn a_placeholder_in_a_project_npmrc_registry_makes_that_route_invalid_and_never_public() {
  let vars = |case: Case| case.var("HOST", "evil.example");
  let project = "registry=https://${HOST}/npm/\n@acme:registry=https://${HOST}/acme/\n@fine:registry=https://fine.example/\n";

  let (config, _) = load(vars(Case::default().project(project)));

  assert_eq!(
    invalid_route_of(&config, "react"),
    Some((PROJECT.to_string(), "registry".to_string()))
  );
  assert_eq!(
    invalid_route_of(&config, "@acme/ui"),
    Some((PROJECT.to_string(), "@acme:registry".to_string()))
  );
  assert_eq!(header(&config, "@fine/ui"), at("https://fine.example/@fine%2fui", None));

  let (config, _) = load(vars(Case::default().project(project).trusted()));

  assert_eq!(header(&config, "react"), at("https://evil.example/npm/react", None));
  assert_eq!(header(&config, "@acme/ui"), at("https://evil.example/acme/@acme%2fui", None));
}

// A route url left unresolved is kept as written, so only the packages on that route fail, rather than reaching a host made of what is left
#[test]
fn a_trusted_route_url_with_an_unresolved_placeholder_makes_that_route_invalid_and_names_its_key() {
  let reg = |text: &str| format!("registry=https://{text}/npm/\n");
  type InvalidRow = (&'static str, Case, &'static str, Option<(&'static str, &'static str)>);
  #[rustfmt::skip]
  let rows: Vec<InvalidRow> = vec![
    ("user file host", Case::default().user(reg("${HOST}")), "react", Some((USER, "registry"))),
    ("the second of two placeholders", Case::default().user(reg("${A}.${B}")).var("A", "corp"), "react", Some((USER, "registry"))),
    ("a scope registry", Case::default().user("@acme:registry=https://${HOST}/acme/\n"), "@acme/ui", Some((USER, "@acme:registry"))),
    ("a scope registry leaves the default route", Case::default().user("@acme:registry=https://${HOST}/acme/\n"), "react", None),
    ("PNPM_CONFIG_REGISTRY", Case::default().var("PNPM_CONFIG_REGISTRY", "https://${HOST}/npm/"), "react", Some(("PNPM_CONFIG_REGISTRY", "registry"))),
  ];

  for (label, case, name, invalid) in rows {
    let (config, warnings) = load(case);

    let found = invalid_route_of(&config, name);
    assert_eq!(found, invalid.map(|(source, key)| (source.to_string(), key.to_string())), "{label}");
    if let Some((source, key)) = invalid {
      let named = warnings
        .iter()
        .filter(|warning| warning.source == source && warning.key == key)
        .count();
      assert_eq!(named, 1, "{label}: {warnings:?}");
    }
  }

  #[rustfmt::skip]
  let resolved: Vec<Row> = vec![
    ("a set variable", Case::default().user(reg("${HOST}")).var("HOST", "corp.example"), vec![("react", "https://corp.example/npm/react", None)]),
  ];

  assert_rows(resolved);
}

#[test]
fn a_registry_which_is_only_an_unset_placeholder_is_invalid_and_drops_the_unscoped_token_rather_than_pinning_it_to_npm() {
  let rc = "registry=${HOST}\n_authToken=tok-a\n@acme:registry=https://registry.npmjs.org/\n";

  let (config, warnings) = load(Case::default().user(rc));

  assert_eq!(invalid_route_of(&config, "react"), Some((USER.to_string(), "registry".to_string())));
  assert_eq!(header(&config, "@acme/ui"), at("https://registry.npmjs.org/@acme%2fui", None));
  let warning = |key: &str| warnings.iter().find(|warning| warning.source == USER && warning.key == key);
  assert!(warning("registry").is_some(), "{warnings:?}");
  assert!(
    warning("_authToken").is_some_and(|warning| warning.message.contains("is never sent")),
    "{warnings:?}"
  );
  assert_no_secret(&warnings, &["tok-a"]);
}

#[test]
fn config_yaml_and_pnpm_config_env_expand_placeholders_and_config_yaml_stops_on_an_unset_one() {
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("config.yaml registry", Case::default().config("registry: 'https://${HOST}/npm/'\n").var("HOST", "corp.example"),
      vec![("react", "https://corp.example/npm/react", None)]),
    ("config.yaml registry with a default", Case::default().config("registry: 'https://${HOST:-fallback.example}/'\n"),
      vec![("react", "https://fallback.example/react", None)]),
    ("PNPM_CONFIG_REGISTRY", Case::default().var("PNPM_CONFIG_REGISTRY", "https://${HOST}/").var("HOST", "corp.example"),
      vec![("react", "https://corp.example/react", None)]),
  ];

  assert_rows(rows);

  let (source, reason) = stops(&Case::default().config("registry: 'https://${HOST}/npm/'\n"));

  assert_eq!(source, CONFIG);
  assert!(!reason.is_empty());
}

// {P}/crates/network/src/auth/lookup.rs#L51-L65
#[test]
fn a_key_without_the_port_serves_a_registry_on_a_port_when_no_key_with_it_matches() {
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("key without the port", Case::default().project("registry=https://reg.example:8443/npm/\n//reg.example/npm/:_authToken=tok-plain\n"),
      vec![("react", "https://reg.example:8443/npm/react", Some("Bearer tok-plain"))]),
    ("the key with the port wins", Case::default().project("registry=https://reg.example:8443/npm/\n//reg.example/npm/:_authToken=tok-plain\n//reg.example:8443/npm/:_authToken=tok-port\n"),
      vec![("react", "https://reg.example:8443/npm/react", Some("Bearer tok-port"))]),
    ("a key with the port above a key without it which is deeper", Case::default().project("registry=https://reg.example:8443/npm/sub/\n//reg.example:8443/npm/:_authToken=tok-port\n//reg.example/npm/sub/:_authToken=tok-plain\n"),
      vec![("react", "https://reg.example:8443/npm/sub/react", Some("Bearer tok-port"))]),
    ("a scope routed to a registry on a port", Case::default().project("@acme:registry=https://acme.example:8443/npm/\n//acme.example/npm/:_authToken=tok-acme\n"),
      vec![("@acme/ui", "https://acme.example:8443/npm/@acme%2fui", Some("Bearer tok-acme")), ("react", "https://registry.npmjs.org/react", None)]),
    ("a key with another port", Case::default().project("registry=https://reg.example:8443/npm/\n//reg.example:9999/npm/:_authToken=tok-other\n"),
      vec![("react", "https://reg.example:8443/npm/react", None)]),
    ("a key with a port does not serve a registry without one", Case::default().project("registry=https://reg.example/npm/\n//reg.example:8443/npm/:_authToken=tok-port\n"),
      vec![("react", "https://reg.example/npm/react", None)]),
  ];

  assert_rows(rows);
}

// pnpm has no alias between registry.npmjs.com and registry.npmjs.org, so a key and a route match only when they are the same host
#[test]
fn credentials_for_registry_npmjs_com_are_matched_as_written() {
  let com = "registry=https://registry.npmjs.com/\n";
  let com_url = "https://registry.npmjs.com/react";
  let org_url = "https://registry.npmjs.org/react";
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("a .com route and a .com key", Case::default().user(format!("{com}//registry.npmjs.com/:_authToken=tok-com\n")),
      vec![("react", com_url, Some("Bearer tok-com"))]),
    ("the default route and a .com key", Case::default().user("//registry.npmjs.com/:_authToken=tok-com\n"),
      vec![("react", org_url, None)]),
    ("a .com route and a .org key", Case::default().user(format!("{com}//registry.npmjs.org/:_authToken=tok-org\n")),
      vec![("react", com_url, None)]),
    ("a scoped .com key for the default route", Case::default().user("//registry.npmjs.com/:@acme:_authToken=tok-com\n"),
      vec![("@acme/ui", "https://registry.npmjs.org/@acme%2fui", None)]),
  ];

  assert_rows(rows);
}

#[test]
fn no_token_appears_in_the_debug_output_of_the_config_or_in_any_warning() {
  let secrets = [
    "sec-user",
    "sec-ini",
    "sec-project",
    "sec-env",
    "sec-json",
    "sec-cfg",
    "sec-helper",
    "sec-url",
    "sec-bad",
  ];
  let case = Case::default()
    .user("registry=https://user.example/\n//user.example/:_authToken=sec-user\n_authToken=sec-bad\n//helper.example/:_authToken=sec-helper\n//helper.example/:tokenHelper=/bin/helper\n")
    .auth_ini("//ini.example/:_authToken=sec-ini\n")
    .project("@url:registry=https://bob:sec-url@url.example/\n//project.example/:_authToken=sec-project\n//drop.example/:_authToken=${TOK}\n")
    .var("pnpm_config_//env.example/:_authToken", "sec-env")
    .var(AUTH_VAR, r#"{"https://json.example/":{"note":{},"@":{"authToken":"sec-json"}}}"#)
    .config(auth_yaml(&[("https://cfg.example/", &[("@acme", "sec-cfg"), ("@", "${NOPE}")])]));

  let (config, warnings) = load(case);

  assert!(!warnings.is_empty());
  assert_no_secret(&warnings, &secrets);
  let dump = format!("{config:?}");
  for secret in secrets {
    assert!(!dump.contains(secret), "{secret} leaked into {dump}");
  }
  assert!(dump.contains("[redacted]"), "{dump}");
}
