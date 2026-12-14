use {
  crate::{
    env::Env,
    registry::config::{
      ConfigWarning, RegistryConfig, RequestError,
      bunfig::{Files, derive},
      config_test::{env, sent, sent_without_auth},
    },
  },
  base64::{Engine, engine::general_purpose::STANDARD},
};

// Comments cite the Bun source as {B}/..., where {B} is
// https://github.com/oven-sh/bun/blob/bun-v1.4.5

const USER_RC: &str = "user-npmrc";
const PROJECT_RC: &str = "project-npmrc";
const GLOBAL: &str = "global-bunfig";
const PROJECT: &str = "project-bunfig";

const INSTALL: &str = "[install]";
const SCOPES: &str = "[install.scopes]";

/// Url, and `(Authorization header text, source)` of the auth `request` gives
type Sent = (String, Option<(String, String)>);

/// Label, bunfig lines, package name, url and header `request` gives
type Row<'a> = (&'a str, &'a [&'a str], &'a str, &'a str, Option<&'a str>);

/// A bunfig layer's source and lines
type Layer<'a> = (&'a str, &'a [&'a str]);

/// Environment variable names and values
type Vars<'a> = &'a [(&'a str, &'a str)];

fn toml(lines: &[&str]) -> String {
  format!("{}\n", lines.join("\n"))
}

/// The layers as `derive` takes them, each in the `Files` field its source names
fn files<'a>(npmrc: &[(&'a str, &'a str)], bunfig: &[(&'a str, &'a str)]) -> Files<'a> {
  let mut files = Files {
    user_npmrc: None,
    project_npmrc: None,
    project_trusted: false,
    global_bunfig: None,
    project_bunfig: None,
  };
  for (source, text) in npmrc {
    let slot = match *source {
      USER_RC => &mut files.user_npmrc,
      PROJECT_RC => &mut files.project_npmrc,
      other => panic!("no .npmrc field for {other}"),
    };
    assert!(slot.replace((*source, *text)).is_none(), "two {source} layers");
  }
  for (source, text) in bunfig {
    let slot = match *source {
      GLOBAL => &mut files.global_bunfig,
      PROJECT => &mut files.project_bunfig,
      other => panic!("no bunfig field for {other}"),
    };
    assert!(slot.replace((*source, *text)).is_none(), "two {source} layers");
  }
  files
}

/// Derives from `.npmrc` layers and bunfig layers
fn load(npmrc: &[(&str, &str)], bunfig: &[Layer<'_>], pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  let texts: Vec<(&str, String)> = bunfig.iter().map(|(source, lines)| (*source, toml(lines))).collect();
  let layers: Vec<(&str, &str)> = texts.iter().map(|(source, text)| (*source, text.as_str())).collect();
  derive(&files(npmrc, &layers), &env(pairs)).expect("bunfig should derive")
}

fn read_in_with(layer: &str, lines: &[&str], pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  load(&[], &[(layer, lines)], pairs)
}

fn read_with(lines: &[&str], pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  read_in_with(PROJECT, lines, pairs)
}

fn read(lines: &[&str]) -> (RegistryConfig, Vec<ConfigWarning>) {
  read_with(lines, &[])
}

fn with_auth(url: &str, header: &str, source: &str) -> Sent {
  (url.to_string(), Some((header.to_string(), source.to_string())))
}

fn basic(username: &str, password: &str) -> String {
  format!("Basic {}", STANDARD.encode(format!("{username}:{password}")))
}

/// Url and `Authorization` header text `request` gives for `name`
fn header(config: &RegistryConfig, name: &str) -> (String, Option<String>) {
  let (url, auth) = config.request(name).expect("request should resolve");
  (url.to_string(), auth.map(|(auth, _)| auth.header_text()))
}

fn expected(url: &str, header: Option<&str>) -> (String, Option<String>) {
  (url.to_string(), header.map(str::to_string))
}

fn assert_rows_in(layer: &str, rows: &[Row<'_>], pairs: &[(&str, &str)]) {
  for (label, lines, name, url, header_text) in rows {
    let (config, _) = read_in_with(layer, lines, pairs);
    assert_eq!(header(&config, name), expected(url, *header_text), "{label}");
  }
}

fn assert_rows(rows: &[Row<'_>], pairs: &[(&str, &str)]) {
  assert_rows_in(PROJECT, rows, pairs);
}

fn invalid_route(config: &RegistryConfig, name: &str) -> Option<(String, String)> {
  match config.request(name) {
    Err(RequestError::InvalidRoute { source, key }) => Some((source, key)),
    _ => None,
  }
}

fn assert_no_secret(warnings: &[ConfigWarning], secrets: &[&str]) {
  let dump = format!("{warnings:?}");
  for secret in secrets {
    assert!(!dump.contains(secret), "a warning holds {secret}: {dump}");
  }
}

/// Whether some warning's source, key and message together hold every one of `needles`
fn warns_about(warnings: &[ConfigWarning], needles: &[&str]) -> bool {
  warnings.iter().any(|warning| {
    let text = format!("{} {} {}", warning.source, warning.key, warning.message);
    needles.iter().all(|needle| text.contains(needle))
  })
}

// files: {B}/src/bunfig/arguments.rs#L51-L58, shapes: {B}/src/bunfig/bunfig.rs#L1273-L1325
#[test]
fn registry_as_a_string_or_an_object_sets_the_default_route_and_names_its_file() {
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], Sent)] = &[
    (GLOBAL, &[INSTALL, r#"registry = "https://g.example/""#], sent_without_auth("https://g.example/react")),
    (GLOBAL, &[INSTALL, r#"registry = { url = "https://g.example/", token = "tok-g" }"#], with_auth("https://g.example/react", "Bearer tok-g", GLOBAL)),
    (PROJECT, &[INSTALL, r#"registry = "https://g.example/""#], sent_without_auth("https://g.example/react")),
    (PROJECT, &[INSTALL, r#"registry = { url = "https://g.example/", token = "tok-g" }"#], with_auth("https://g.example/react", "Bearer tok-g", PROJECT)),
  ];
  for (source, lines, expected) in rows {
    let (config, warnings) = load(&[], &[(source, lines)], &[]);

    assert_eq!(sent(&config, "react"), *expected, "{source}");
    assert!(warnings.is_empty(), "{source}: {warnings:?}");
  }
}

// replaced whole: {B}/src/bunfig/bunfig.rs#L1403-L1427
#[test]
fn a_project_registry_replaces_the_global_one_including_its_token() {
  let global: &[&str] = &[INSTALL, r#"registry = { url = "https://a.example/", token = "tok-a" }"#];
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], Sent)] = &[
    ("string", &[INSTALL, r#"registry = "https://b.example/""#], sent_without_auth("https://b.example/react")),
    ("object without a token", &[INSTALL, r#"registry = { url = "https://b.example/" }"#], sent_without_auth("https://b.example/react")),
    ("object with its own token", &[INSTALL, r#"registry = { url = "https://b.example/", token = "tok-b" }"#], with_auth("https://b.example/react", "Bearer tok-b", PROJECT)),
    ("no registry in the project file", &[INSTALL, "cache = false"], with_auth("https://a.example/react", "Bearer tok-a", GLOBAL)),
  ];
  for (label, project, expected) in rows {
    let (config, _) = load(&[], &[(GLOBAL, global), (PROJECT, project)], &[]);

    assert_eq!(sent(&config, "react"), *expected, "{label}");
  }
}

// merged per scope key, each entry replaced whole: {B}/src/bunfig/bunfig.rs#L1403-L1427
#[test]
fn scopes_merge_per_scope_key_and_a_project_scope_replaces_the_global_one_whole() {
  let global: &[&str] = &[
    SCOPES,
    r#"acme = { url = "https://acme-g.example/", token = "tok-acme-g" }"#,
    r#"beta = { url = "https://beta.example/", token = "tok-beta" }"#,
  ];
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], Sent)] = &[
    ("object with a token", &[SCOPES, r#"acme = { url = "https://acme-p.example/", token = "tok-acme-p" }"#], with_auth("https://acme-p.example/@acme%2fui", "Bearer tok-acme-p", PROJECT)),
    ("object without a token", &[SCOPES, r#"acme = { url = "https://acme-p.example/" }"#], sent_without_auth("https://acme-p.example/@acme%2fui")),
    ("string", &[SCOPES, r#"acme = "https://acme-p.example/""#], sent_without_auth("https://acme-p.example/@acme%2fui")),
  ];
  for (label, project, expected) in rows {
    let (config, _) = load(&[], &[(GLOBAL, global), (PROJECT, project)], &[]);

    assert_eq!(sent(&config, "@acme/ui"), *expected, "{label}");
    assert_eq!(
      sent(&config, "@beta/ui"),
      with_auth("https://beta.example/@beta%2fui", "Bearer tok-beta", GLOBAL),
      "{label}: the other scope is kept"
    );
  }
}

// {B}/src/bunfig/bunfig.rs#L1273-L1325
#[test]
fn a_scope_key_with_or_without_a_leading_at_names_the_same_scope() {
  #[rustfmt::skip]
  let rows: &[(&str, &[&str])] = &[
    ("without @", &[SCOPES, r#"acme = "https://a.example/""#]),
    ("with @", &[SCOPES, r#""@acme" = "https://a.example/""#]),
    ("inline table", &[INSTALL, r#"scopes = { acme = "https://a.example/" }"#]),
  ];
  for (label, lines) in rows {
    let (config, _) = read(lines);

    assert_eq!(
      sent(&config, "@acme/ui"),
      sent_without_auth("https://a.example/@acme%2fui"),
      "{label}"
    );
    assert_eq!(config.scopes.keys().collect::<Vec<_>>(), ["@acme"], "{label}");
  }
  let (config, _) = load(
    &[],
    &[
      (GLOBAL, &[SCOPES, r#"acme = "https://global.example/""#]),
      (PROJECT, &[SCOPES, r#""@acme" = "https://project.example/""#]),
    ],
    &[],
  );
  assert_eq!(
    sent(&config, "@acme/ui"),
    sent_without_auth("https://project.example/@acme%2fui"),
    "spellings merge"
  );
  assert_eq!(config.scopes.len(), 1);
}

// userinfo: {B}/src/bunfig/bunfig.rs#L1273-L1325
#[test]
fn credentials_in_the_url_become_basic_or_bearer_auth_and_leave_the_url() {
  let user_password = basic("u", "p@ss");
  let user_only = basic("u", "");
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("user and escaped password", &[INSTALL, r#"registry = "https://u:p%40ss@h.example/""#], "react", "https://h.example/react", Some(&user_password)),
    ("object url", &[INSTALL, r#"registry = { url = "https://u:p%40ss@h.example/" }"#], "react", "https://h.example/react", Some(&user_password)),
    ("empty user is a token", &[INSTALL, r#"registry = "https://:tok@h.example/""#], "react", "https://h.example/react", Some("Bearer tok")),
    ("user without a password", &[INSTALL, r#"registry = "https://u@h.example/""#], "react", "https://h.example/react", Some(&user_only)),
    ("scope", &[SCOPES, r#"acme = "https://u:p%40ss@h.example/npm/""#], "@acme/ui", "https://h.example/npm/@acme%2fui", Some(&user_password)),
    ("scope token", &[SCOPES, r#"acme = "https://:tok@h.example/npm/""#], "@acme/ui", "https://h.example/npm/@acme%2fui", Some("Bearer tok")),
  ];
  assert_rows(rows, &[]);
}

// {B}/src/bunfig/bunfig.rs#L1273-L1325
#[test]
fn object_credentials_replace_url_credentials_as_a_set_and_a_token_beats_username_and_password() {
  let user_password = basic("u", "pw");
  let other = basic("x", "y");
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("token beats url credentials", &[INSTALL, r#"registry = { url = "https://u:p@h.example/", token = "t" }"#], "react", "https://h.example/react", Some("Bearer t")),
    ("empty token drops url credentials and sends nothing", &[INSTALL, r#"registry = { url = "https://u:p@h.example/", token = "" }"#], "react", "https://h.example/react", None),
    ("username alone drops url credentials and sends nothing", &[INSTALL, r#"registry = { url = "https://u:p@h.example/", username = "u" }"#], "react", "https://h.example/react", None),
    ("username alone sends nothing", &[INSTALL, r#"registry = { url = "https://h.example/", username = "u" }"#], "react", "https://h.example/react", None),
    ("username and password replace url credentials", &[INSTALL, r#"registry = { url = "https://u:p@h.example/", username = "x", password = "y" }"#], "react", "https://h.example/react", Some(&other)),
    ("token beats username and password", &[INSTALL, r#"registry = { url = "https://h.example/", token = "t", username = "u", password = "pw" }"#], "react", "https://h.example/react", Some("Bearer t")),
    ("scope username and password", &[SCOPES, r#"acme = { url = "https://acme.example/", username = "u", password = "pw" }"#], "@acme/ui", "https://acme.example/@acme%2fui", Some(&user_password)),
    ("scope username alone", &[SCOPES, r#"acme = { url = "https://u:p@acme.example/", username = "u" }"#], "@acme/ui", "https://acme.example/@acme%2fui", None),
    ("scope token beats username and password", &[SCOPES, r#"acme = { url = "https://acme.example/", token = "t", username = "u", password = "pw" }"#], "@acme/ui", "https://acme.example/@acme%2fui", Some("Bearer t")),
  ];
  assert_rows(rows, &[]);
}

// Bun base64-encodes `user:password` itself, so the password is plain text: {B}/src/bunfig/bunfig.rs#L1273-L1325
#[test]
fn password_is_plain_text_and_is_neither_base64_decoded_nor_percent_decoded() {
  let plain = basic("u", "pw");
  let looks_base64 = basic("u", "cHc=");
  let looks_escaped = basic("u", "p%40ss");
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("plain", &[INSTALL, r#"registry = { url = "https://h.example/", username = "u", password = "pw" }"#], "react", "https://h.example/react", Some(&plain)),
    ("base64-looking", &[INSTALL, r#"registry = { url = "https://h.example/", username = "u", password = "cHc=" }"#], "react", "https://h.example/react", Some(&looks_base64)),
    ("percent-looking", &[INSTALL, r#"registry = { url = "https://h.example/", username = "u", password = "p%40ss" }"#], "react", "https://h.example/react", Some(&looks_escaped)),
  ];
  assert_rows(rows, &[]);
}

// {B}/src/install/npm.rs#L470-L502
#[test]
fn a_whole_value_dollar_name_in_a_global_bunfig_credential_expands_from_the_env() {
  let alice = basic("alice", "s3cret");
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("token", &[INSTALL, r#"registry = { url = "https://h.example/", token = "$TOK" }"#], "react", "https://h.example/react", Some("Bearer abc")),
    ("username and password", &[INSTALL, r#"registry = { url = "https://h.example/", username = "$USER_NAME", password = "$USER_PASS" }"#], "react", "https://h.example/react", Some(&alice)),
    ("scope token", &[SCOPES, r#"acme = { url = "https://acme.example/", token = "$TOK" }"#], "@acme/ui", "https://acme.example/@acme%2fui", Some("Bearer abc")),
  ];
  let pairs = [("TOK", "abc"), ("USER_NAME", "alice"), ("USER_PASS", "s3cret")];
  assert_rows_in(GLOBAL, rows, &pairs);
  let (config, warnings) = read_in_with(GLOBAL, rows[0].1, &pairs);
  assert_eq!(
    sent(&config, "react"),
    with_auth("https://h.example/react", "Bearer abc", GLOBAL),
    "the auth is sourced from the file that names the variable"
  );
  assert!(warnings.is_empty(), "{warnings:?}");
}

// {B}/src/install/npm.rs#L470-L502, and the `.npmrc` lines which then apply
#[test]
fn an_unset_var_in_a_global_bunfig_credential_is_empty_so_npmrc_auth_applies_and_a_warning_names_the_var_without_a_value() {
  let npmrc = [(
    PROJECT_RC,
    "//h.example/:_authToken=npm-secret\n//acme.example/:_authToken=acme-secret\n",
  )];
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("token", &[INSTALL, r#"registry = { url = "https://h.example/", token = "$TOK" }"#], "react", "https://h.example/react", Some("Bearer npm-secret")),
    ("password", &[INSTALL, r#"registry = { url = "https://h.example/", username = "u", password = "$TOK" }"#], "react", "https://h.example/react", Some("Bearer npm-secret")),
    ("scope token", &[SCOPES, r#"acme = { url = "https://acme.example/", token = "$TOK" }"#], "@acme/ui", "https://acme.example/@acme%2fui", Some("Bearer acme-secret")),
  ];
  for (label, lines, name, url, header_text) in rows {
    let (config, warnings) = load(&npmrc, &[(GLOBAL, lines)], &[]);

    assert_eq!(
      sent(&config, name),
      (url.to_string(), header_text.map(|text| (text.to_string(), PROJECT_RC.to_string()))),
      "{label}"
    );
    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    assert_eq!(warnings[0].source, GLOBAL, "{label}");
    assert!(warnings[0].message.contains("TOK"), "{label}: {warnings:?}");
    assert!(warnings[0].message.contains(".env"), "{label}: {warnings:?}");
    assert_no_secret(&warnings, &["npm-secret", "acme-secret"]);
  }
  let (config, warnings) = read_in_with(GLOBAL, rows[0].1, &[]);
  assert_eq!(
    sent(&config, "react"),
    sent_without_auth("https://h.example/react"),
    "no .npmrc line"
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert!(warnings[0].key.contains("token"), "{warnings:?}");
}

// {B}/src/install/npm.rs#L470-L502
#[test]
fn text_which_is_not_a_whole_dollar_name_stays_literal_in_a_global_bunfig() {
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("braces", &[INSTALL, r#"registry = { url = "https://h.example/", token = "${TOK}" }"#], "react", "https://h.example/react", Some("Bearer ${TOK}")),
    ("doubled dollar", &[INSTALL, r#"registry = { url = "https://h.example/", token = "pa$$word" }"#], "react", "https://h.example/react", Some("Bearer pa$$word")),
    ("lone dollar", &[INSTALL, r#"registry = { url = "https://h.example/", token = "$" }"#], "react", "https://h.example/react", Some("Bearer $")),
    ("name followed by text", &[INSTALL, r#"registry = { url = "https://h.example/", token = "$TOK/x" }"#], "react", "https://h.example/react", Some("Bearer $TOK/x")),
    ("dollar after text", &[INSTALL, r#"registry = { url = "https://h.example/", token = "a$TOK" }"#], "react", "https://h.example/react", Some("Bearer a$TOK")),
  ];
  assert_rows_in(GLOBAL, rows, &[("TOK", "abc")]);
  let (_, warnings) = read_in_with(GLOBAL, rows[0].1, &[]);
  assert!(warnings.is_empty(), "literal text is not an unset variable: {warnings:?}");
}

// {B}/src/install/npm.rs#L449-L457
#[test]
fn a_global_bunfig_url_which_is_a_dollar_name_expands_and_an_unusable_one_makes_the_route_invalid() {
  let default: &[&str] = &[INSTALL, r#"registry = { url = "$REG" }"#];
  let scope: &[&str] = &[SCOPES, r#"acme = { url = "$REG" }"#];
  let usable = [
    ("set", "https://r.example/npm"),
    ("set with a trailing slash", "https://r.example/npm/"),
  ];
  for (label, value) in usable {
    let (config, _) = read_in_with(GLOBAL, default, &[("REG", value)]);
    assert_eq!(header(&config, "react"), expected("https://r.example/npm/react", None), "{label}");
    let (config, _) = read_in_with(GLOBAL, scope, &[("REG", value)]);
    assert_eq!(
      header(&config, "@acme/ui"),
      expected("https://r.example/npm/@acme%2fui", None),
      "scope, {label}"
    );
  }
  for (label, pairs) in [("unset", vec![]), ("one byte", vec![("REG", "x")]), ("empty", vec![("REG", "")])] {
    let (config, _) = read_in_with(GLOBAL, default, &pairs);
    let (source, key) = invalid_route(&config, "react").unwrap_or_else(|| panic!("{label}: the default route should be invalid"));
    assert_eq!(source, GLOBAL, "{label}");
    assert!(key.contains("registry"), "{label}: {key}");

    let (config, _) = read_in_with(GLOBAL, scope, &pairs);
    let (source, key) = invalid_route(&config, "@acme/ui").unwrap_or_else(|| panic!("{label}: the scope route should be invalid"));
    assert_eq!(source, GLOBAL, "{label}");
    assert!(key.contains("acme"), "{label}: {key}");
    assert_eq!(
      header(&config, "react"),
      expected("https://registry.npmjs.org/react", None),
      "{label}: only the scope is invalid"
    );
  }
}

// {B}/src/install/PackageManagerOptions.rs#L737-L768
// the global bunfig, as a project file's default route is not one these credentials attach to
#[test]
fn a_scope_with_credentials_and_no_url_uses_the_default_url_from_the_files_not_the_env() {
  let acme_token = r#"acme = { token = "t" }"#;
  let default = r#"registry = "https://d.example/""#;
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], Vars, Sent, Sent)] = &[
    (
      "npmjs default",
      &[SCOPES, acme_token], &[],
      with_auth("https://registry.npmjs.org/@acme%2fui", "Bearer t", GLOBAL), sent_without_auth("https://registry.npmjs.org/react"),
    ),
    (
      "bunfig default",
      &[INSTALL, default, SCOPES, acme_token], &[],
      with_auth("https://d.example/@acme%2fui", "Bearer t", GLOBAL), sent_without_auth("https://d.example/react"),
    ),
    (
      "the env changes the default after the scope is bound",
      &[INSTALL, default, SCOPES, acme_token], &[("NPM_CONFIG_REGISTRY", "https://e.example/")],
      with_auth("https://d.example/@acme%2fui", "Bearer t", GLOBAL), sent_without_auth("https://e.example/react"),
    ),
    (
      "username and password",
      &[INSTALL, default, SCOPES, r#"acme = { username = "u", password = "pw" }"#], &[],
      (String::from("https://d.example/@acme%2fui"), Some((basic("u", "pw"), GLOBAL.to_string()))), sent_without_auth("https://d.example/react"),
    ),
  ];
  for (label, lines, pairs, scoped, unscoped) in rows {
    let (config, _) = read_in_with(GLOBAL, lines, pairs);

    assert_eq!(sent(&config, "@acme/ui"), *scoped, "{label}");
    assert_eq!(
      sent(&config, "react"),
      *unscoped,
      "{label}: the scope credentials stay with the scope"
    );
  }
}

// An entry without a usable url (no `url`, `""`, `{}` or a mistyped key) is not a route, so it never replaces or removes one already set
#[test]
fn a_global_scope_entry_without_a_url_keeps_the_user_npmrc_route_and_attaches_only_the_credentials_it_has() {
  let npmrc = [(
    USER_RC,
    "@corp:registry=https://corp.example/\n//corp.example/:_authToken=line-secret\n",
  )];
  let line = with_auth("https://corp.example/@corp%2fui", "Bearer line-secret", USER_RC);
  let own = with_auth("https://corp.example/@corp%2fui", "Bearer corp-secret", GLOBAL);
  #[rustfmt::skip]
  let rows: &[(&str, &str, &Sent)] = &[
    ("empty string", r#"corp = """#, &line),
    ("empty table", "corp = {}", &line),
    ("empty token", r#"corp = { token = "" }"#, &line),
    ("token", r#"corp = { token = "$CORP_TOKEN" }"#, &own),
    ("mistyped url key", r#"corp = { URL = "https://typo.example/", token = "$CORP_TOKEN" }"#, &own),
  ];
  for (label, entry, expected) in rows {
    let (config, _) = load(&npmrc, &[(GLOBAL, &[SCOPES, *entry])], &[("CORP_TOKEN", "corp-secret")]);

    assert_eq!(sent(&config, "@corp/ui"), **expected, "{label}");
  }
}

#[test]
fn an_unset_var_token_on_a_global_scope_without_a_url_keeps_the_route_and_the_npmrc_line_with_a_warning() {
  let npmrc = [(
    USER_RC,
    "@corp:registry=https://corp.example/\n//corp.example/:_authToken=line-secret\n",
  )];

  let (config, warnings) = load(&npmrc, &[(GLOBAL, &[SCOPES, r#"corp = { token = "$CORP_TOKEN" }"#])], &[]);

  assert_eq!(
    sent(&config, "@corp/ui"),
    with_auth("https://corp.example/@corp%2fui", "Bearer line-secret", USER_RC)
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].source, GLOBAL);
  assert!(warnings[0].message.contains("CORP_TOKEN"), "{warnings:?}");
  assert_no_secret(&warnings, &["line-secret"]);
}

#[test]
fn a_global_default_registry_entry_without_a_url_or_a_token_keeps_the_user_npmrc_route_and_credentials() {
  let npmrc = [(USER_RC, "registry=https://corp.example/\n//corp.example/:_authToken=line-secret\n")];
  let expected = with_auth("https://corp.example/react", "Bearer line-secret", USER_RC);
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("empty string", r#"registry = """#),
    ("empty table", "registry = {}"),
    ("empty token", r#"registry = { token = "" }"#),
  ];
  for (label, entry) in rows {
    let (config, _) = load(&npmrc, &[(GLOBAL, &[INSTALL, *entry])], &[]);

    assert_eq!(sent(&config, "react"), expected, "{label}");
  }
}

// {B}/src/install/PackageManagerOptions.rs#L717-L731: an entry without a url replaces the default route with the npmjs one
#[test]
fn a_global_default_registry_token_without_a_url_replaces_the_user_npmrc_route_with_npmjs() {
  let npmrc = [(USER_RC, "registry=https://corp.example/\n//corp.example/:_authToken=line-secret\n")];
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("token", r#"registry = { token = "$CORP_TOKEN" }"#),
    ("mistyped url key", r#"registry = { URL = "https://typo.example/", token = "$CORP_TOKEN" }"#),
  ];
  for (label, entry) in rows {
    let (config, _) = load(&npmrc, &[(GLOBAL, &[INSTALL, *entry])], &[("CORP_TOKEN", "corp-secret")]);

    assert_eq!(
      sent(&config, "react"),
      with_auth("https://registry.npmjs.org/react", "Bearer corp-secret", GLOBAL),
      "{label}"
    );
  }
}

#[test]
fn a_project_entry_without_a_url_or_credentials_keeps_the_route_and_credentials_the_global_bunfig_set() {
  let global: &[&str] = &[
    INSTALL,
    r#"registry = { url = "https://corp.example/", token = "g" }"#,
    SCOPES,
    r#"corp = { url = "https://corp.example/", token = "g" }"#,
  ];
  // The last column is whether the entry is ignored, so the global credentials stay as well
  let rows: [(&str, &str); 3] = [
    ("empty string", r#""""#),
    ("empty table", "{}"),
    ("empty token", r#"{ token = "" }"#),
  ];
  for (label, entry) in rows {
    let (registry, scope) = (format!("registry = {entry}"), format!("corp = {entry}"));

    let (config, _) = load(&[], &[(GLOBAL, global), (PROJECT, &[INSTALL, &registry, SCOPES, &scope])], &[]);

    for (name, url) in [
      ("react", "https://corp.example/react"),
      ("@corp/ui", "https://corp.example/@corp%2fui"),
    ] {
      assert_eq!(sent(&config, name), with_auth(url, "Bearer g", GLOBAL), "{label}, {name}");
    }
  }

  // A literal token in the project file replaces the global one and names the project file; the default entry has no url, so it
  // goes to npmjs, while the scope keeps the global scope route
  let project: &[&str] = &[
    INSTALL,
    r#"registry = { token = "new-tok" }"#,
    SCOPES,
    r#"corp = { token = "new-tok" }"#,
  ];

  let (config, _) = load(&[], &[(GLOBAL, global), (PROJECT, project)], &[]);

  for (name, url) in [
    ("react", "https://registry.npmjs.org/react"),
    ("@corp/ui", "https://corp.example/@corp%2fui"),
  ] {
    assert_eq!(sent(&config, name), with_auth(url, "Bearer new-tok", PROJECT), "token set, {name}");
  }
}

#[test]
fn an_unset_var_url_makes_the_route_invalid_even_when_the_npmrc_sets_one() {
  let npmrc = [(PROJECT_RC, "registry=https://corp.example/\n@corp:registry=https://corp.example/\n")];
  let bunfig: &[&str] = &[INSTALL, r#"registry = { url = "$REG" }"#, SCOPES, r#"corp = { url = "$REG" }"#];

  let (config, _) = load(&npmrc, &[(PROJECT, bunfig)], &[]);

  for (name, key) in [("react", "registry"), ("@corp/ui", "corp")] {
    let (source, found) = invalid_route(&config, name).unwrap_or_else(|| panic!("{name}: the route should be invalid"));
    assert_eq!(source, PROJECT, "{name}");
    assert!(found.contains(key), "{name}: {found}");
  }
}

// Bun's case for private packages: a scope with credentials and no url uses the default registry
#[test]
fn a_scope_entry_with_no_route_to_keep_uses_the_default_registry_when_it_has_credentials_and_is_ignored_when_not() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, Sent)] = &[
    ("token, npmjs default", "", r#"acme = { token = "t" }"#, with_auth("https://registry.npmjs.org/@acme%2fx", "Bearer t", PROJECT)),
    ("empty string", "registry=https://corp.example/\n", r#"acme = """#, sent_without_auth("https://corp.example/@acme%2fx")),
    ("empty table", "registry=https://corp.example/\n", "acme = {}", sent_without_auth("https://corp.example/@acme%2fx")),
  ];
  for (label, npmrc, entry, expected) in rows {
    let (config, _) = load(&[(PROJECT_RC, *npmrc)], &[(PROJECT, &[SCOPES, *entry])], &[]);

    assert_eq!(sent(&config, "@acme/x"), *expected, "{label}");
  }

  // An ignored scope has no route of its own, so it follows the default route the env sets, without the file default's credentials
  let with_token = r#"registry = { url = "https://file.example/", token = "t" }"#;
  #[rustfmt::skip]
  let rows: &[(&str, &str, &[&str])] = &[
    ("npmrc default", "registry=https://file.example/\n", &[SCOPES, "acme = {}"]),
    ("bunfig default with a token", "", &[INSTALL, with_token, SCOPES, "acme = {}"]),
  ];
  for (label, npmrc, lines) in rows {
    let (config, _) = load(
      &[(PROJECT_RC, *npmrc)],
      &[(PROJECT, lines)],
      &[("NPM_CONFIG_REGISTRY", "https://env.example/")],
    );

    assert_eq!(
      sent(&config, "@acme/x"),
      sent_without_auth("https://env.example/@acme%2fx"),
      "{label}"
    );
  }
}

// {B}/src/install/PackageManagerOptions.rs#L938-L959
#[test]
fn env_registry_names_win_in_bun_order_with_exact_spelling_and_trimmed_values() {
  let bun = "https://bun.example/";
  let npm = "https://npm.example/";
  let default = "https://registry.npmjs.org/";
  #[rustfmt::skip]
  let rows: &[(&str, &str, Vars, &str)] = &[
    ("bun only", "linux", &[("BUN_CONFIG_REGISTRY", bun)], bun),
    ("bun beats npm", "linux", &[("BUN_CONFIG_REGISTRY", bun), ("NPM_CONFIG_REGISTRY", npm)], bun),
    ("whitespace-only bun gives way to npm", "linux", &[("BUN_CONFIG_REGISTRY", "   "), ("NPM_CONFIG_REGISTRY", npm)], npm),
    ("empty bun gives way to npm", "linux", &[("BUN_CONFIG_REGISTRY", ""), ("NPM_CONFIG_REGISTRY", npm)], npm),
    ("upper case npm beats lower case npm", "linux", &[("npm_config_registry", "https://lower.example/"), ("NPM_CONFIG_REGISTRY", npm)], npm),
    ("lower case npm alone", "linux", &[("npm_config_registry", npm)], npm),
    ("values are trimmed", "linux", &[("BUN_CONFIG_REGISTRY", " https://bun.example/ ")], bun),
    ("other spellings are ignored on linux", "linux", &[("Bun_Config_Registry", bun), ("bun_config_registry", bun), ("Npm_Config_Registry", npm)], default),
    ("any spelling on windows", "windows", &[("bun_config_registry", bun)], bun),
    ("any spelling on windows, npm", "windows", &[("Npm_Config_Registry", npm)], npm),
  ];
  for (label, os, pairs, url) in rows {
    let (config, _) = derive(&files(&[], &[]), &Env::from_pairs(os, pairs.iter().copied())).expect("bunfig should derive");

    assert_eq!(header(&config, "react"), expected(&format!("{url}react"), None), "{label}");
  }
}

// {B}/src/install/PackageManagerOptions.rs#L938-L959
#[test]
fn credentials_in_the_env_registry_attach_to_the_default_route_and_name_the_variable() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, Sent)] = &[
    ("user and password", "https://u:p@e.example/npm/", with_auth("https://e.example/npm/react", &basic("u", "p"), "BUN_CONFIG_REGISTRY")),
    ("empty user is a token", "https://:tok@e.example/", with_auth("https://e.example/react", "Bearer tok", "BUN_CONFIG_REGISTRY")),
  ];
  for (label, url, expected) in rows {
    let (config, _) = load(&[], &[], &[("BUN_CONFIG_REGISTRY", url)]);

    assert_eq!(sent(&config, "react"), *expected, "{label}");
  }
}

// {B}/src/install/PackageManagerOptions.rs#L984-L999 and {B}/src/install/npm.rs#L396-L403
#[test]
fn env_token_goes_to_the_default_registry_only_and_never_to_a_configured_scope() {
  let bunfig: &[&str] = &[
    INSTALL,
    r#"registry = "https://d.example/""#,
    SCOPES,
    r#"acme = "https://acme.example/""#,
    r#"beta = { url = "https://beta.example/", token = "tok-beta" }"#,
  ];
  let npmrc = [(USER_RC, "@rcscope:registry=https://rcscope.example/\n")];
  /// Label, env vars, and the `(Authorization header text, source)` expected
  type TokenRow<'a> = (&'a str, Vars<'a>, Option<(&'a str, &'a str)>);
  let rows: &[TokenRow] = &[
    (
      "bun beats npm",
      &[("BUN_CONFIG_TOKEN", "tok-bun"), ("NPM_CONFIG_TOKEN", "tok-npm")],
      Some(("Bearer tok-bun", "BUN_CONFIG_TOKEN")),
    ),
    (
      "empty bun gives way to npm",
      &[("BUN_CONFIG_TOKEN", ""), ("NPM_CONFIG_TOKEN", "tok-npm")],
      Some(("Bearer tok-npm", "NPM_CONFIG_TOKEN")),
    ),
    (
      "lower case npm alone",
      &[("npm_config_token", "tok-lower")],
      Some(("Bearer tok-lower", "npm_config_token")),
    ),
    ("none", &[], None),
  ];
  for (label, pairs, token) in rows {
    let (config, _) = load(&npmrc, &[(GLOBAL, bunfig)], pairs);
    let with_token = |url: &str| {
      (
        url.to_string(),
        token.map(|(header, source)| (header.to_string(), source.to_string())),
      )
    };

    assert_eq!(sent(&config, "react"), with_token("https://d.example/react"), "{label}");
    assert_eq!(
      sent(&config, "@unknown/ui"),
      with_token("https://d.example/@unknown%2fui"),
      "{label}: a scope nobody configured uses the default registry"
    );
    assert_eq!(
      sent(&config, "@acme/ui"),
      sent_without_auth("https://acme.example/@acme%2fui"),
      "{label}: bunfig scope"
    );
    assert_eq!(
      sent(&config, "@rcscope/ui"),
      sent_without_auth("https://rcscope.example/@rcscope%2fui"),
      "{label}: .npmrc scope"
    );
    assert_eq!(
      sent(&config, "@beta/ui"),
      with_auth("https://beta.example/@beta%2fui", "Bearer tok-beta", GLOBAL),
      "{label}: a scope keeps its own token"
    );
  }
}

// {B}/src/install/PackageManagerOptions.rs#L984-L999
#[test]
fn env_token_beats_a_bunfig_token_and_an_npmrc_line_for_the_default_registry_and_never_reaches_jsr() {
  let npmrc = [(USER_RC, "//d.example/:_authToken=npm\n")];
  let pairs = [("NPM_CONFIG_TOKEN", "tok-env")];
  let rows: [(&str, &[&str]); 2] = [
    (
      "bunfig token",
      &[INSTALL, r#"registry = { url = "https://d.example/", token = "tok-file" }"#],
    ),
    ("npmrc line", &[INSTALL, r#"registry = "https://d.example/""#]),
  ];
  for (label, lines) in rows {
    let (config, _) = load(&npmrc, &[(GLOBAL, lines)], &pairs);

    assert_eq!(
      sent(&config, "react"),
      with_auth("https://d.example/react", "Bearer tok-env", "NPM_CONFIG_TOKEN"),
      "{label}"
    );
  }
  let (config, _) = load(&[], &[], &pairs);
  assert_eq!(
    sent(&config, "react"),
    with_auth("https://registry.npmjs.org/react", "Bearer tok-env", "NPM_CONFIG_TOKEN"),
    "npmjs default"
  );
  assert_eq!(
    sent(&config, "@jsr/std__fmt"),
    sent_without_auth("https://npm.jsr.io/@jsr%2fstd__fmt"),
    "the token is for npmjs, not jsr"
  );
}

// {B}/src/install/PackageManagerOptions.rs#L348-L400
#[test]
fn an_env_registry_keeps_the_default_credentials_only_on_the_same_host_below_the_same_path_without_downgrading_to_http() {
  let npmrc = [(PROJECT_RC, "//b.example/:_authToken=npm-b\n")];
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, Sent)] = &[
    ("another host", "https://a.example/", "https://b.example/", with_auth("https://b.example/react", "Bearer npm-b", PROJECT_RC)),
    ("a subdomain", "https://a.example/", "https://sub.a.example/", sent_without_auth("https://sub.a.example/react")),
    ("the same url", "https://a.example/", "https://a.example/", with_auth("https://a.example/react", "Bearer tok-a", PROJECT)),
    ("a longer path", "https://a.example/", "https://a.example/npm/", with_auth("https://a.example/npm/react", "Bearer tok-a", PROJECT)),
    ("a longer path below one without a trailing slash", "https://a.example/npm", "https://a.example/npm/", with_auth("https://a.example/npm/react", "Bearer tok-a", PROJECT)),
    ("a sibling path sharing a prefix", "https://a.example/npm", "https://a.example/npmx/", sent_without_auth("https://a.example/npmx/react")),
    ("another port", "https://a.example/", "https://a.example:8443/", sent_without_auth("https://a.example:8443/react")),
    ("a different path", "https://a.example/npm/", "https://a.example/other/", sent_without_auth("https://a.example/other/react")),
    ("a shorter path", "https://a.example/npm/", "https://a.example/", sent_without_auth("https://a.example/react")),
    ("https to http", "https://a.example/", "http://a.example/", sent_without_auth("http://a.example/react")),
    ("an invalid file registry", "$UNSET", "https://a.example/", sent_without_auth("https://a.example/react")),
  ];
  for variable in ["BUN_CONFIG_REGISTRY", "NPM_CONFIG_REGISTRY"] {
    for (label, file_url, env_url, expected) in rows {
      let registry = format!(r#"registry = {{ url = "{file_url}", token = "tok-a" }}"#);

      let (config, _) = load(&npmrc, &[(PROJECT, &[INSTALL, &registry])], &[(variable, env_url)]);

      assert_eq!(sent(&config, "react"), *expected, "{variable}, {label}");
    }

    // Credentials without a url attach to an invalid `.npmrc` default, which no env registry inherits
    let (config, _) = load(
      &[(PROJECT_RC, "registry=${UNSET}\n")],
      &[(PROJECT, &[INSTALL, r#"registry = { token = "secret" }"#])],
      &[(variable, "https://a.example/")],
    );

    assert_eq!(
      sent(&config, "react"),
      sent_without_auth("https://a.example/react"),
      "{variable}, credentials on an invalid default"
    );
  }
}

// {B}/src/install/PackageManagerOptions.rs#L348-L400 and #L984-L999
#[test]
fn an_env_token_binds_to_the_env_registry_rather_than_the_file_registry_it_replaced() {
  let (config, _) = load(
    &[],
    &[(PROJECT, &[INSTALL, r#"registry = { url = "https://a.example/", token = "tok-a" }"#])],
    &[("NPM_CONFIG_REGISTRY", "https://b.example/"), ("NPM_CONFIG_TOKEN", "tok-env")],
  );

  assert_eq!(
    sent(&config, "react"),
    with_auth("https://b.example/react", "Bearer tok-env", "NPM_CONFIG_TOKEN")
  );
}

// bunfig credentials beat `.npmrc` lines: {B}/src/install/PackageManagerOptions.rs#L737-L768
#[test]
fn credentials_in_the_bunfig_beat_npmrc_lines_and_a_bunfig_without_credentials_defers_to_them() {
  let npmrc = [(PROJECT_RC, "//h.example/:_authToken=npm\n//acme.example/npm/:_authToken=npm-acme\n")];
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], &str, Sent)] = &[
    ("bunfig token", &[INSTALL, r#"registry = { url = "https://h.example/", token = "bun" }"#], "react", with_auth("https://h.example/react", "Bearer bun", PROJECT)),
    ("bunfig url credentials", &[INSTALL, r#"registry = "https://u:p@h.example/""#], "react", with_auth("https://h.example/react", &basic("u", "p"), PROJECT)),
    ("bunfig without credentials", &[INSTALL, r#"registry = "https://h.example/""#], "react", with_auth("https://h.example/react", "Bearer npm", PROJECT_RC)),
    ("bunfig empty token drops url credentials for the line", &[INSTALL, r#"registry = { url = "https://u:p@h.example/", token = "" }"#], "react", with_auth("https://h.example/react", "Bearer npm", PROJECT_RC)),
    ("scope token", &[SCOPES, r#"acme = { url = "https://acme.example/npm/", token = "bun" }"#], "@acme/ui", with_auth("https://acme.example/npm/@acme%2fui", "Bearer bun", PROJECT)),
    ("scope without credentials", &[SCOPES, r#"acme = "https://acme.example/npm/""#], "@acme/ui", with_auth("https://acme.example/npm/@acme%2fui", "Bearer npm-acme", PROJECT_RC)),
  ];
  for (label, lines, name, expected) in rows {
    let (config, _) = load(&npmrc, &[(PROJECT, lines)], &[]);

    assert_eq!(sent(&config, name), *expected, "{label}");
  }
}

// {B}/src/ini/lib.rs#L1397-L1403
#[test]
fn npmrc_registry_url_credentials_yield_to_a_matching_host_line() {
  let user_password = basic("u", "p");
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, Sent)] = &[
    ("userinfo alone", "registry=https://u:p@h.example/\n", "react", with_auth("https://h.example/react", &user_password, PROJECT_RC)),
    ("a matching line", "registry=https://u:p@h.example/\n//h.example/:_authToken=T\n", "react", with_auth("https://h.example/react", "Bearer T", PROJECT_RC)),
    ("a line for another host", "registry=https://u:p@h.example/\n//other.example/:_authToken=T\n", "react", with_auth("https://h.example/react", &user_password, PROJECT_RC)),
    ("empty user is a token", "registry=https://:tok@h.example/\n", "react", with_auth("https://h.example/react", "Bearer tok", PROJECT_RC)),
    ("a scope with a matching line", "@s:registry=https://u:p@h.example/\n//h.example/:_authToken=T\n", "@s/x", with_auth("https://h.example/@s%2fx", "Bearer T", PROJECT_RC)),
    ("a scope with userinfo alone", "@s:registry=https://u:p@h.example/\n", "@s/x", with_auth("https://h.example/@s%2fx", &user_password, PROJECT_RC)),
  ];
  for (label, text, name, expected) in rows {
    let (config, _) = load(&[(PROJECT_RC, text)], &[], &[]);

    assert_eq!(sent(&config, name), *expected, "{label}");
  }
}

// {B}/src/install/PackageManager.rs#L1900-L1941
#[test]
fn a_project_npmrc_beats_a_user_npmrc_per_key_and_an_unscoped_credential_is_ignored_with_a_warning() {
  let user = "registry=https://user.example/\n//h.example/:_authToken=user-tok\n//only-user.example/:_authToken=only-user\n_authToken=unscoped-secret\n";
  let project = "registry=https://h.example/\n//h.example/:_authToken=project-tok\n";

  let (config, warnings) = load(&[(USER_RC, user), (PROJECT_RC, project)], &[], &[]);

  assert_eq!(
    sent(&config, "react"),
    with_auth("https://h.example/react", "Bearer project-tok", PROJECT_RC)
  );
  let (config, _) = load(
    &[(USER_RC, user)],
    &[(PROJECT, &[INSTALL, r#"registry = "https://only-user.example/""#])],
    &[],
  );
  assert_eq!(
    sent(&config, "react"),
    with_auth("https://only-user.example/react", "Bearer only-user", USER_RC),
    "a key only the user file has"
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].key, "_authToken");
  assert_eq!(warnings[0].source, USER_RC);
  assert_no_secret(&warnings, &["unscoped-secret"]);
}

// Bun drops the scheme, lowercases the host and drops the default port: {B}/src/ini/lib.rs#L1014-L1040
#[test]
fn npmrc_auth_keys_match_after_dropping_the_scheme_lowercasing_the_host_and_dropping_the_default_port() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, Option<&str>)] = &[
    ("upper case host and default port", "registry=https://host.example/\n//Host.Example:443/:_authToken=tok\n", "https://host.example/react", Some("Bearer tok")),
    ("scheme in the key", "registry=https://h/\n//https://h/:_authToken=tok\n", "https://h/react", Some("Bearer tok")),
    ("a port that is not the default stays", "registry=https://host.example:8443/\n//HOST.example:8443/:_authToken=tok\n", "https://host.example:8443/react", Some("Bearer tok")),
    ("a port the url does not have", "registry=https://host.example/\n//host.example:8443/:_authToken=tok\n", "https://host.example/react", None),
    ("a host the url does not have", "registry=https://host.example/\n//https://other.example/:_authToken=tok\n", "https://host.example/react", None),
    ("port 80 is not the default of an https url", "registry=https://host.example/\n//host.example:80/:_authToken=tok\n", "https://host.example/react", None),
    ("http scheme in the key", "registry=https://host.example/\n//http://host.example/:_authToken=tok\n", "https://host.example/react", Some("Bearer tok")),
    ("an https key with its default port", "registry=https://h.example/\n//https://h.example:443/:_authToken=A\n", "https://h.example/react", Some("Bearer A")),
    ("an https key with the port of http", "registry=https://h.example/\n//https://h.example:80/:_authToken=B\n", "https://h.example/react", None),
    ("an ipv6 host with a port", "registry=http://[::1]:4873/\n//[::1]:4873/:_authToken=tok\n", "http://[::1]:4873/react", Some("Bearer tok")),
    ("an ipv6 host with the default port", "registry=https://[::1]/\n//[::1]:443/:_authToken=tok\n", "https://[::1]/react", Some("Bearer tok")),
    ("an http key with its default port", "registry=http://localhost/\n//http://localhost:80/:_authToken=L\n", "http://localhost/react", Some("Bearer L")),
    ("a sibling path on the same host", "registry=https://h.example/team-b/\n//h.example/team-a/:_authToken=tok\n", "https://h.example/team-b/react", None),
    ("a sibling gitlab project", "registry=https://gitlab.example/api/v4/projects/456/packages/npm/\n//gitlab.example/api/v4/projects/123/packages/npm/:_authToken=P123\n", "https://gitlab.example/api/v4/projects/456/packages/npm/react", None),
  ];
  for (label, text, url, header_text) in rows {
    let (config, _) = load(&[(PROJECT_RC, text)], &[], &[]);

    assert_eq!(header(&config, "react"), expected(url, *header_text), "{label}");
  }
}

// {B}/src/install/PackageManagerOptions.rs#L938-L959
#[test]
fn registry_precedence_is_npmrc_then_bunfig_then_env_for_the_default_and_scope_routes_alike() {
  let npmrc = [(PROJECT_RC, "registry=https://x.example/\n@acme:registry=https://acme-x.example/\n")];
  let bunfig: &[&str] = &[
    INSTALL,
    r#"registry = "https://y.example/""#,
    SCOPES,
    r#"acme = "https://acme-y.example/""#,
  ];
  let env_registry = [("NPM_CONFIG_REGISTRY", "https://z.example/")];
  #[rustfmt::skip]
  let rows: &[(&str, bool, bool, Vars, &str, &str)] = &[
    ("all three", true, true, &env_registry, "https://z.example/react", "https://acme-y.example/@acme%2fui"),
    ("without the env", true, true, &[], "https://y.example/react", "https://acme-y.example/@acme%2fui"),
    ("without the bunfig", true, false, &env_registry, "https://z.example/react", "https://acme-x.example/@acme%2fui"),
    ("npmrc only", true, false, &[], "https://x.example/react", "https://acme-x.example/@acme%2fui"),
    ("bunfig only", false, true, &[], "https://y.example/react", "https://acme-y.example/@acme%2fui"),
    ("env only", false, false, &env_registry, "https://z.example/react", "https://z.example/@acme%2fui"),
  ];
  for (label, with_npmrc, with_bunfig, pairs, unscoped, scoped) in rows {
    let layer: Layer = (PROJECT, bunfig);
    let npmrc_layers: &[(&str, &str)] = if *with_npmrc { &npmrc } else { &[] };
    let bunfig_layers: &[Layer] = if *with_bunfig { std::slice::from_ref(&layer) } else { &[] };

    let (config, _) = load(npmrc_layers, bunfig_layers, pairs);

    assert_eq!(header(&config, "react"), expected(unscoped, None), "{label}");
    assert_eq!(header(&config, "@acme/ui"), expected(scoped, None), "{label}");
  }
}

// no credentials over http, except to loopback; syncpack's own rule on top of Bun's
#[test]
fn a_token_is_refused_over_http_except_to_loopback_and_http_without_credentials_is_allowed() {
  // the source of the credentials which were refused
  let refused = |layer: &str, lines: &[&str], pairs: &[(&str, &str)], name: &str| {
    let (config, _) = read_in_with(layer, lines, pairs);
    match config.request(name) {
      Err(RequestError::InsecureAuth { source }) => Some(source),
      _ => None,
    }
  };
  assert_eq!(
    refused(PROJECT, &[INSTALL, r#"registry = "http://u:p@h.example/""#], &[], "react").as_deref(),
    Some(PROJECT)
  );
  assert_eq!(
    refused(
      GLOBAL,
      &[INSTALL, r#"registry = "http://h.example/""#],
      &[("BUN_CONFIG_TOKEN", "t")],
      "react"
    )
    .as_deref(),
    Some("BUN_CONFIG_TOKEN")
  );

  let (config, _) = read(&[INSTALL, r#"registry = "http://h.example/""#]);
  assert_eq!(sent(&config, "react"), sent_without_auth("http://h.example/react"));
  let (config, _) = read(&[INSTALL, r#"registry = { url = "http://localhost:4873/", token = "t" }"#]);
  assert_eq!(
    sent(&config, "react"),
    with_auth("http://localhost:4873/react", "Bearer t", PROJECT)
  );
}

// the userinfo belongs to the `.npmrc` url, so it does not follow a bunfig url to another host
#[test]
fn npmrc_url_credentials_do_not_follow_a_bunfig_url_to_another_host() {
  let npmrc = [(
    PROJECT_RC,
    "registry=https://u:p@corp.example/\n@corp:registry=https://u:p@corp.example/\n",
  )];
  let bunfig: &[&str] = &[
    INSTALL,
    r#"registry = "https://other.example/""#,
    SCOPES,
    r#"corp = "https://other.example/""#,
  ];

  let (config, _) = load(&npmrc, &[(PROJECT, bunfig)], &[]);

  assert_eq!(sent(&config, "react"), sent_without_auth("https://other.example/react"));
  assert_eq!(sent(&config, "@corp/ui"), sent_without_auth("https://other.example/@corp%2fui"));
}

#[test]
fn the_user_npmrc_expands_env_vars_in_registry_urls_and_credentials() {
  let npmrc = [(USER_RC, "registry=${REG}\n//r.example/:_authToken=${TOK}\n")];

  let (config, _) = load(&npmrc, &[], &[("REG", "https://r.example/"), ("TOK", "t")]);

  assert_eq!(sent(&config, "react"), with_auth("https://r.example/react", "Bearer t", USER_RC));
}

// {B}/src/install/npm.rs#L396-L403
#[test]
fn a_registrys_credentials_never_go_to_another_host() {
  let npmrc = [(PROJECT_RC, "//z.example/:_authToken=tok-z\n")];
  let bunfig: &[&str] = &[
    INSTALL,
    r#"registry = { url = "https://a.example/", token = "tok-a" }"#,
    SCOPES,
    r#"acme = "https://b.example/""#,
    r#"beta = "https://u:p@c.example/""#,
  ];
  let (config, _) = load(&npmrc, &[(PROJECT, bunfig)], &[]);

  assert_eq!(
    sent(&config, "react"),
    with_auth("https://a.example/react", "Bearer tok-a", PROJECT)
  );
  assert_eq!(
    sent(&config, "@other/ui"),
    with_auth("https://a.example/@other%2fui", "Bearer tok-a", PROJECT)
  );
  assert_eq!(sent(&config, "@acme/ui"), sent_without_auth("https://b.example/@acme%2fui"));
  assert_eq!(
    sent(&config, "@beta/ui"),
    with_auth("https://c.example/@beta%2fui", &basic("u", "p"), PROJECT)
  );
}

#[test]
fn a_bunfig_which_does_not_parse_or_has_a_wrong_typed_key_fails_naming_its_layer_without_leaking_values() {
  #[rustfmt::skip]
  let rows: &[(&str, &[&str])] = &[
    ("syntax error", &[INSTALL, r#"registry = { url = "https://a.example/", token = "sekrit-tok""#]),
    ("junk after a value", &[INSTALL, r#"token = "sekrit-tok" junk"#]),
    ("duplicate key", &[INSTALL, r#"registry = "https://a.example/""#, r#"registry = { url = "https://b.example/", token = "sekrit-tok" }"#]),
    ("duplicate scope", &[SCOPES, r#"acme = "https://a.example/""#, r#"acme = { url = "https://b.example/", token = "sekrit-tok" }"#]),
    ("registry is a number", &[INSTALL, "registry = 5"]),
    ("registry is an array", &[INSTALL, r#"registry = ["sekrit-tok"]"#]),
    ("scopes is a string", &[INSTALL, r#"scopes = "sekrit-tok""#]),
    ("url is a number", &[INSTALL, r#"registry = { url = 1, token = "sekrit-tok" }"#]),
    ("token is a number", &[INSTALL, r#"registry = { url = "https://a.example/", token = 1, password = "sekrit-pw" }"#]),
    ("username is a number", &[INSTALL, r#"registry = { url = "https://a.example/", username = 1, password = "sekrit-pw" }"#]),
    ("password is a number", &[INSTALL, r#"registry = { url = "https://a.example/", username = "sekrit-user", password = 1 }"#]),
    ("scope token is a number", &[SCOPES, r#"acme = { url = "https://a.example/", token = 1, password = "sekrit-pw" }"#]),
  ];
  let fine = toml(&[INSTALL, r#"registry = "https://ok.example/""#]);
  for (label, lines) in rows {
    let broken = toml(lines);
    for failing in [GLOBAL, PROJECT] {
      let layers: Vec<(&str, &str)> = [GLOBAL, PROJECT]
        .into_iter()
        .map(|source| (source, if source == failing { broken.as_str() } else { fine.as_str() }))
        .collect();

      let (source, reason) = derive(&files(&[], &layers), &env(&[])).expect_err(label);

      assert_eq!(source, failing, "{label}");
      assert!(!reason.is_empty(), "{label}");
      assert!(!reason.contains("sekrit"), "{label}, {failing}: the reason holds a value: {reason}");
    }
  }
}

#[test]
fn a_bunfig_parse_error_names_the_line_and_column_without_quoting_the_file() {
  let broken = toml(&[INSTALL, r#"token = "sekrit-tok" junk"#]);

  let (_, reason) = derive(&files(&[], &[(PROJECT, &broken)]), &env(&[])).expect_err("bunfig should not parse");

  assert!(reason.ends_with(" at line 2, column 22"), "{reason}");
  assert!(!reason.contains("sekrit-tok") && !reason.contains("junk"), "{reason}");
}

#[test]
fn a_leading_byte_order_mark_and_unknown_keys_are_accepted() {
  let text = format!(
    "\u{feff}logLevel = \"debug\"\n{}",
    toml(&[
      "[run]",
      "silent = true",
      INSTALL,
      "cache = false",
      "exact = true",
      r#"registry = { url = "https://h.example/", token = "t", email = "e@x.example", unknown = 5 }"#,
      "[test]",
      r#"root = "src""#,
    ])
  );

  let (config, warnings) = derive(&files(&[], &[(PROJECT, &text)]), &env(&[])).expect("bunfig should derive");

  assert_eq!(sent(&config, "react"), with_auth("https://h.example/react", "Bearer t", PROJECT));
  assert!(warnings.is_empty(), "{warnings:?}");
}

const NPMJS: &str = "https://registry.npmjs.org/";

// A project bunfig sits in the working directory, so it cannot name env vars to send to its own hosts
#[test]
fn a_dollar_name_in_a_project_bunfig_credential_is_never_expanded_and_is_withheld_with_a_warning() {
  /// Label, bunfig lines, package name, the url it goes to, and the field the warning names
  type FieldRow<'a> = (&'a str, &'a [&'a str], &'a str, &'a str, &'a str);
  #[rustfmt::skip]
  let rows: &[FieldRow] = &[
    ("token", &[INSTALL, r#"registry = { url = "https://h.example/", token = "$TOK" }"#], "react", "https://h.example/react", "token"),
    ("password", &[INSTALL, r#"registry = { url = "https://h.example/", username = "alice", password = "$PW" }"#], "react", "https://h.example/react", "password"),
    ("username", &[INSTALL, r#"registry = { url = "https://h.example/", username = "$NAME", password = "pw" }"#], "react", "https://h.example/react", "username"),
    ("scope token", &[SCOPES, r#"acme = { url = "https://acme.example/", token = "$TOK" }"#], "@acme/ui", "https://acme.example/@acme%2fui", "token"),
    ("token without a url", &[INSTALL, r#"registry = { token = "$TOK" }"#], "react", "https://registry.npmjs.org/react", "token"),
    ("scope token without a url", &[SCOPES, r#"acme = { token = "$TOK" }"#], "@acme/ui", "https://registry.npmjs.org/@acme%2fui", "token"),
  ];
  let pairs = [("TOK", "tok-secret-7e1"), ("PW", "pw-secret-7e1"), ("NAME", "name-secret-7e1")];
  for (label, lines, name, url, field) in rows {
    let (config, warnings) = read_with(lines, &pairs);

    assert_eq!(sent(&config, name), sent_without_auth(url), "{label}");
    assert!(warns_about(&warnings, &[PROJECT, field]), "{label}: {warnings:?}");
    assert_no_secret(&warnings, &["tok-secret-7e1", "pw-secret-7e1", "name-secret-7e1"]);
  }

  // The `.npmrc` line for the url then applies, as it does for any credential which comes to nothing
  let npmrc = [(PROJECT_RC, "//h.example/:_authToken=npm-secret\n")];
  let lines: &[&str] = &[INSTALL, r#"registry = { url = "https://h.example/", token = "$TOK" }"#];

  let (config, _) = load(&npmrc, &[(PROJECT, lines)], &pairs);

  assert_eq!(
    sent(&config, "react"),
    with_auth("https://h.example/react", "Bearer npm-secret", PROJECT_RC)
  );
  assert_eq!(config.withheld_placeholder("react"), Some(PROJECT));

  // A literal credential holds no placeholder, so a refusal is not blamed on one
  let (config, _) = read(&[INSTALL, r#"registry = { url = "https://h.example/", token = "lit" }"#]);

  assert_eq!(config.withheld_placeholder("react"), None);
}

#[test]
fn a_dollar_name_url_in_a_project_bunfig_makes_the_route_invalid_even_when_the_variable_is_set() {
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], &str, &str)] = &[
    ("default as text", &[INSTALL, r#"registry = "$REG""#], "react", "registry"),
    ("default in a table", &[INSTALL, r#"registry = { url = "$REG" }"#], "react", "registry"),
    ("scope as text", &[SCOPES, r#"acme = "$REG""#], "@acme/ui", "acme"),
    ("scope in a table", &[SCOPES, r#"acme = { url = "$REG", token = "lit" }"#], "@acme/ui", "acme"),
  ];
  for (label, lines, name, key) in rows {
    let (config, _) = read_with(lines, &[("REG", "https://r.example/npm/")]);

    let (source, found) = invalid_route(&config, name).unwrap_or_else(|| panic!("{label}: the route should be invalid"));
    assert_eq!(source, PROJECT, "{label}");
    assert!(found.contains(key), "{label}: {found}");
    if *name != "react" {
      assert_eq!(
        header(&config, "react"),
        expected("https://registry.npmjs.org/react", None),
        "{label}: only the scope is invalid"
      );
    }
  }
}

#[test]
fn an_env_token_is_withheld_from_a_default_route_a_project_file_set_unless_a_trusted_source_names_the_same_url() {
  let project_rc = |url: &str| format!("registry={url}\n");
  let bunfig = |url: &str| format!(r#"registry = "{url}""#);
  /// Label, `.npmrc` layers, bunfig layers, env vars, the url `react` goes to, and the layer whose route withheld the token
  type TokenRow<'a> = (
    &'a str,
    Vec<(&'a str, String)>,
    Vec<(&'a str, String)>,
    Vars<'a>,
    &'a str,
    Option<&'a str>,
  );
  #[rustfmt::skip]
  let rows: Vec<TokenRow> = vec![
    ("a project bunfig route", vec![], vec![(PROJECT, bunfig("https://project.example/"))], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://project.example/react", Some(PROJECT)),
    ("a project bunfig route, bun's own variable", vec![], vec![(PROJECT, bunfig("https://project.example/"))], &[("BUN_CONFIG_TOKEN", "tok-env")], "https://project.example/react", Some(PROJECT)),
    ("a project bunfig route, the lower case npm variable", vec![], vec![(PROJECT, bunfig("https://project.example/"))], &[("npm_config_token", "tok-env")], "https://project.example/react", Some(PROJECT)),
    ("a project npmrc route", vec![(PROJECT_RC, project_rc("https://project.example/"))], vec![], &[("BUN_CONFIG_TOKEN", "tok-env")], "https://project.example/react", Some(PROJECT_RC)),
    ("a project route which is not the user npmrc route", vec![(USER_RC, project_rc("https://user.example/")), (PROJECT_RC, project_rc("https://project.example/"))], vec![], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://project.example/react", Some(PROJECT_RC)),
    ("a project route below a trusted host", vec![(USER_RC, project_rc("https://same.example/")), (PROJECT_RC, project_rc("https://same.example/npm/"))], vec![], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://same.example/npm/react", Some(PROJECT_RC)),
    ("a project route the global bunfig does not name", vec![], vec![(GLOBAL, bunfig("https://global.example/")), (PROJECT, bunfig("https://project.example/"))], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://project.example/react", Some(PROJECT)),
    ("the same url as the user npmrc route", vec![(USER_RC, project_rc("https://same.example/")), (PROJECT_RC, project_rc("https://same.example/"))], vec![], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://same.example/react", None),
    ("the same url as the global bunfig route", vec![], vec![(GLOBAL, bunfig("https://same.example/")), (PROJECT, bunfig("https://same.example/"))], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://same.example/react", None),
    ("the npmjs default", vec![(PROJECT_RC, project_rc(NPMJS))], vec![], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://registry.npmjs.org/react", None),
    ("a registry from the env", vec![], vec![(PROJECT, bunfig("https://project.example/"))], &[("NPM_CONFIG_TOKEN", "tok-env"), ("BUN_CONFIG_REGISTRY", "https://env.example/")], "https://env.example/react", None),
    ("a user npmrc route", vec![(USER_RC, project_rc("https://user.example/"))], vec![], &[("NPM_CONFIG_TOKEN", "tok-env")], "https://user.example/react", None),
  ];
  for (label, npmrc, bunfig, pairs, url, withheld_by) in rows {
    let npmrc: Vec<(&str, &str)> = npmrc.iter().map(|(layer, text)| (*layer, text.as_str())).collect();
    let rendered: Vec<(&str, String)> = bunfig.into_iter().map(|(layer, line)| (layer, toml(&[INSTALL, &line]))).collect();
    let texts: Vec<(&str, &str)> = rendered.iter().map(|(layer, text)| (*layer, text.as_str())).collect();
    let variable = pairs[0].0;

    let (config, warnings) = derive(&files(&npmrc, &texts), &env(pairs)).expect("bunfig should derive");

    match withheld_by {
      Some(layer) => {
        assert_eq!(sent(&config, "react"), sent_without_auth(url), "{label}");
        assert!(warns_about(&warnings, &[variable, layer]), "{label}: {warnings:?}");
      }
      None => {
        assert_eq!(sent(&config, "react"), with_auth(url, "Bearer tok-env", variable), "{label}");
        assert!(!warns_about(&warnings, &[variable]), "{label}: {warnings:?}");
      }
    }
    assert_no_secret(&warnings, &["tok-env"]);
  }

  // The token the project file's own route has is a literal in that file, so it is still sent
  let lines: &[&str] = &[INSTALL, r#"registry = { url = "https://project.example/", token = "lit" }"#];

  let (config, _) = load(&[], &[(PROJECT, lines)], &[("NPM_CONFIG_TOKEN", "tok-env")]);

  assert_eq!(
    sent(&config, "react"),
    with_auth("https://project.example/react", "Bearer lit", PROJECT)
  );
}

// {B}/src/install/PackageManagerOptions.rs#L717-L731: an entry without a url replaces the default route with the npmjs one
#[test]
fn a_global_bunfig_token_without_a_url_goes_to_npmjs_whichever_file_set_the_default_route() {
  let global: &[&str] = &["[install.registry]", r#"token = "g-tok""#];
  let user_rc = "registry=https://user.example/\n//user.example/:_authToken=user-tok\n";
  let project_rc = "registry=https://project.example/\n//project.example/:_authToken=lit-tok\n@acme:registry=https://acme.example/\n";
  #[rustfmt::skip]
  let rows: &[(&str, &[(&str, &str)])] = &[
    ("no other file", &[]),
    ("a user npmrc route", &[(USER_RC, user_rc)]),
    ("a project npmrc route", &[(PROJECT_RC, project_rc)]),
    ("a user and a project npmrc route", &[(USER_RC, user_rc), (PROJECT_RC, project_rc)]),
  ];
  for (label, npmrc) in rows {
    let (config, warnings) = load(npmrc, &[(GLOBAL, global)], &[]);

    for (name, path) in [("react", "react"), ("@other/ui", "@other%2fui")] {
      assert_eq!(
        sent(&config, name),
        with_auth(&format!("{NPMJS}{path}"), "Bearer g-tok", GLOBAL),
        "{label}, {name}"
      );
    }
    assert_no_secret(&warnings, &["g-tok", "user-tok", "lit-tok"]);
  }

  let (config, _) = load(&[(PROJECT_RC, project_rc)], &[(GLOBAL, global)], &[]);

  assert_eq!(
    sent(&config, "@acme/ui"),
    sent_without_auth("https://acme.example/@acme%2fui"),
    "a project scope route is not the default route"
  );
}

#[test]
fn a_project_bunfig_registry_with_a_url_replaces_a_global_one_which_has_no_url_and_its_token() {
  let global: &[&str] = &["[install.registry]", r#"token = "g-tok""#, SCOPES, r#"acme = { token = "g-tok" }"#];
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], Sent, Sent)] = &[
    (
      "a url",
      &[INSTALL, r#"registry = "https://project.example/""#, SCOPES, r#"acme = "https://acme.example/""#],
      sent_without_auth("https://project.example/react"), sent_without_auth("https://acme.example/@acme%2fui"),
    ),
    (
      "a url and its own token",
      &[INSTALL, r#"registry = { url = "https://project.example/", token = "p-tok" }"#, SCOPES, r#"acme = { url = "https://acme.example/", token = "p-tok" }"#],
      with_auth("https://project.example/react", "Bearer p-tok", PROJECT), with_auth("https://acme.example/@acme%2fui", "Bearer p-tok", PROJECT),
    ),
  ];
  for (label, project, default, scope) in rows {
    let (config, _) = load(&[], &[(GLOBAL, global), (PROJECT, project)], &[]);

    assert_eq!(sent(&config, "react"), *default, "{label}");
    assert_eq!(sent(&config, "@acme/ui"), *scope, "{label}");
  }
}

#[test]
fn a_global_bunfig_scope_token_without_a_url_is_withheld_from_a_route_a_project_file_set_unless_a_trusted_source_names_the_same_url() {
  let global: &[&str] = &[SCOPES, r#"acme = { token = "g-tok" }"#];
  let project_default: &[&str] = &[INSTALL, r#"registry = "https://project.example/""#];
  /// Label, `.npmrc` layers, bunfig layers, and the url `@acme/ui` goes to
  type ScopeRow<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [Layer<'a>], &'a str);
  #[rustfmt::skip]
  let withheld: &[ScopeRow] = &[
    ("a project npmrc scope route", &[(PROJECT_RC, "@acme:registry=https://project.example/\n")], &[(GLOBAL, global)], "https://project.example/@acme%2fui"),
    ("a project npmrc default route", &[(PROJECT_RC, "registry=https://project.example/\n")], &[(GLOBAL, global)], "https://project.example/@acme%2fui"),
    ("a project bunfig default route", &[], &[(GLOBAL, global), (PROJECT, project_default)], "https://project.example/@acme%2fui"),
    ("a project route which is not the user npmrc route", &[(USER_RC, "registry=https://user.example/\n"), (PROJECT_RC, "@acme:registry=https://project.example/\n")], &[(GLOBAL, global)], "https://project.example/@acme%2fui"),
    ("a url the user npmrc holds in a key which is not a route", &[(USER_RC, "home=https://project.example/\n"), (PROJECT_RC, "@acme:registry=https://project.example/\n")], &[(GLOBAL, global)], "https://project.example/@acme%2fui"),
  ];
  for (label, npmrc, bunfig, url) in withheld {
    let (config, warnings) = load(npmrc, bunfig, &[]);

    assert_eq!(sent(&config, "@acme/ui"), sent_without_auth(url), "{label}");
    assert!(!warnings.is_empty(), "{label}: the withheld token should warn");
    assert_no_secret(&warnings, &["g-tok"]);
  }

  #[rustfmt::skip]
  let sent_on: &[ScopeRow] = &[
    ("the same url as the user npmrc route", &[(USER_RC, "registry=https://same.example/\n"), (PROJECT_RC, "@acme:registry=https://same.example/\n")], &[(GLOBAL, global)], "https://same.example/@acme%2fui"),
    ("the npmjs default", &[(PROJECT_RC, "registry=https://registry.npmjs.org/\n")], &[(GLOBAL, global)], "https://registry.npmjs.org/@acme%2fui"),
    ("a user npmrc scope route", &[(USER_RC, "@acme:registry=https://user.example/\n")], &[(GLOBAL, global)], "https://user.example/@acme%2fui"),
  ];
  for (label, npmrc, bunfig, url) in sent_on {
    let (config, _) = load(npmrc, bunfig, &[]);

    assert_eq!(sent(&config, "@acme/ui"), with_auth(url, "Bearer g-tok", GLOBAL), "{label}");
  }

  // An entry with nothing to send has nothing to withhold, so it does not warn
  for (label, entry) in [("an empty entry", "acme = {}"), ("an empty token", r#"acme = { token = "" }"#)] {
    let global: &[&str] = &[SCOPES, entry];
    let npmrc = [(PROJECT_RC, "@acme:registry=https://project.example/\n")];
    let (config, warnings) = load(&npmrc, &[(GLOBAL, global)], &[]);

    assert_eq!(
      sent(&config, "@acme/ui"),
      sent_without_auth("https://project.example/@acme%2fui"),
      "{label}"
    );
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// A project bunfig may be a link to the user's own, so it follows the rules of an entry without a url which the global one does
#[test]
fn a_project_bunfig_scope_token_without_a_url_is_withheld_from_a_route_a_project_file_set_unless_a_trusted_source_names_the_same_url() {
  let entry: &[&str] = &[SCOPES, r#"acme = { token = "lit-tok" }"#];
  let project_default: &[&str] = &[
    INSTALL,
    r#"registry = "https://project.example/""#,
    SCOPES,
    r#"acme = { token = "lit-tok" }"#,
  ];
  /// Label, `.npmrc` layers, the project bunfig lines, and the url `@acme/ui` goes to
  type ScopeRow<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a str);
  #[rustfmt::skip]
  let withheld: &[ScopeRow] = &[
    ("a project npmrc scope route", &[(PROJECT_RC, "@acme:registry=https://project.example/\n")], entry, "https://project.example/@acme%2fui"),
    ("a project npmrc default route", &[(PROJECT_RC, "registry=https://project.example/\n")], entry, "https://project.example/@acme%2fui"),
    ("a project route which is not the user npmrc route", &[(USER_RC, "registry=https://user.example/\n"), (PROJECT_RC, "@acme:registry=https://project.example/\n")], entry, "https://project.example/@acme%2fui"),
  ];
  for (label, npmrc, project, url) in withheld {
    // Alone, and as the same text as a global bunfig, which is what a link to it reads as
    for (shape, bunfig) in [
      ("alone", vec![(PROJECT, *project)]),
      ("beside the global", vec![(GLOBAL, *project), (PROJECT, *project)]),
    ] {
      let (config, warnings) = load(npmrc, &bunfig, &[]);

      assert_eq!(sent(&config, "@acme/ui"), sent_without_auth(url), "{label}, {shape}");
      assert!(
        warns_about(&warnings, &[PROJECT, "install.scopes.acme"]),
        "{label}, {shape}: {warnings:?}"
      );
      assert_no_secret(&warnings, &["lit-tok"]);
    }
  }

  // Its own default route is withheld too, but beside a global bunfig of the same text the user's file names that url
  let (config, warnings) = load(&[], &[(PROJECT, project_default)], &[]);

  assert_eq!(sent(&config, "@acme/ui"), sent_without_auth("https://project.example/@acme%2fui"));
  assert!(warns_about(&warnings, &[PROJECT, "install.scopes.acme"]), "{warnings:?}");
  assert_no_secret(&warnings, &["lit-tok"]);

  #[rustfmt::skip]
  let sent_on: &[ScopeRow] = &[
    ("a user npmrc scope route", &[(USER_RC, "@acme:registry=https://user.example/\n")], entry, "https://user.example/@acme%2fui"),
    ("the npmjs default", &[(PROJECT_RC, "registry=https://registry.npmjs.org/\n")], entry, "https://registry.npmjs.org/@acme%2fui"),
    ("a url of its own", &[(PROJECT_RC, "@acme:registry=https://other.example/\n")], &[SCOPES, r#"acme = { url = "https://project.example/", token = "lit-tok" }"#], "https://project.example/@acme%2fui"),
  ];
  for (label, npmrc, project, url) in sent_on {
    let (config, _) = load(npmrc, &[(PROJECT, project)], &[]);

    assert_eq!(sent(&config, "@acme/ui"), with_auth(url, "Bearer lit-tok", PROJECT), "{label}");
  }
}

#[test]
fn a_project_bunfig_token_without_a_url_goes_to_npmjs_not_to_a_route_a_project_file_set() {
  let project: &[&str] = &["[install.registry]", r#"token = "lit-tok""#];
  let user_rc = "registry=https://user.example/\n//user.example/:_authToken=user-tok\n";
  let project_rc = "registry=https://project.example/\n@acme:registry=https://acme.example/\n";
  type NoUrlRow<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [Layer<'a>]);

  #[rustfmt::skip]
  let rows: &[NoUrlRow] = &[
    ("no other file", &[], &[(PROJECT, project)]),
    ("a user npmrc route", &[(USER_RC, user_rc)], &[(PROJECT, project)]),
    ("a project npmrc route", &[(PROJECT_RC, project_rc)], &[(PROJECT, project)]),
    ("the same text as the global bunfig", &[(PROJECT_RC, project_rc)], &[(GLOBAL, project), (PROJECT, project)]),
  ];
  for (label, npmrc, bunfig) in rows {
    let (config, warnings) = load(npmrc, bunfig, &[]);

    for (name, path) in [("react", "react"), ("@other/ui", "@other%2fui")] {
      assert_eq!(
        sent(&config, name),
        with_auth(&format!("{NPMJS}{path}"), "Bearer lit-tok", PROJECT),
        "{label}, {name}"
      );
    }
    assert_no_secret(&warnings, &["lit-tok", "user-tok"]);
  }

  let (config, _) = load(&[(PROJECT_RC, project_rc)], &[(PROJECT, project)], &[]);

  assert_eq!(
    sent(&config, "@acme/ui"),
    sent_without_auth("https://acme.example/@acme%2fui"),
    "a project scope route is not the default route"
  );
}
