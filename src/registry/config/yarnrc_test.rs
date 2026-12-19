use crate::{
  config_warning::ConfigWarning,
  env::Env,
  registry::config::{
    RegistryConfig, RequestError,
    config_test::{BERRY_MARKER, env, sent, withheld_warning},
    yarnrc::{derive as derive_with_trust, expand},
  },
};

// Comments cite the Yarn source as {Y}/..., where {Y} is
// https://github.com/yarnpkg/berry/blob/62edcb0e2f62c93b7b2ec2ef6a79edeaf2e06b3c/packages

const SOURCE: &str = "rc";

const SERVER: &str = r#"npmRegistryServer: "https://private.example/npm""#;
const MIRROR: &str = r#"npmRegistryServer: "https://mirror.example""#;
const MAIN: &str = r#"npmRegistryServer: "https://main.example""#;
const R: &str = r#"npmRegistryServer: "https://r.example""#;
const TOKEN: &str = "npmAuthToken: tok-4c8e";
const BEARER: &str = "Bearer tok-4c8e";
const USER_PASS_BASIC: &str = "Basic dXNlcjpwYXNz";
const JSR: &str = "https://npm.jsr.io/@jsr%2fstd__path";

/// Url, `Authorization` header text, and the layer the auth came from
type Sent = (String, Option<(String, String)>);

/// Name, yaml lines, package name, url and header `request` gives
type Row<'a> = (&'a str, &'a [&'a str], &'a str, &'a str, Option<&'a str>);

fn yaml(lines: &[&str]) -> String {
  format!("{}\n", lines.join("\n"))
}

fn read_with(lines: &[&str], pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  derive(&[(SOURCE, &yaml(lines))], &env(pairs)).expect("yarnrc should derive")
}

fn read(lines: &[&str]) -> (RegistryConfig, Vec<ConfigWarning>) {
  read_with(lines, &[])
}

/// Url and `Authorization` header text `request` gives for `name`
fn header(config: &RegistryConfig, name: &str) -> (String, Option<String>) {
  let (url, auth) = config.request(name).expect("request should resolve");
  (url.to_string(), auth.map(|(auth, _)| auth.header_text()))
}

fn invalid_route(config: &RegistryConfig, name: &str) -> Option<(String, String)> {
  match config.request(name) {
    Err(RequestError::InvalidRoute { source, key }) => Some((source, key)),
    _ => None,
  }
}

fn expected(url: &str, header: Option<&str>) -> (String, Option<String>) {
  (url.to_string(), header.map(str::to_string))
}

fn assert_rows(rows: &[Row<'_>], pairs: &[(&str, &str)]) {
  for (label, lines, name, url, header_text) in rows {
    let (config, _) = read_with(lines, pairs);
    assert_eq!(header(&config, name), expected(url, *header_text), "{label}");
  }
}

fn assert_no_secret(warnings: &[ConfigWarning]) {
  let dump = format!("{warnings:?}");
  assert!(!dump.contains("tok-"), "a warning holds a token value: {dump}");
}

/// A layer's source, text, and whether it is trusted: the user's own `~/.yarnrc.yml` is, any other `.yarnrc.yml` is project content
type Trusted<'a> = (&'a str, &'a str, bool);

/// `derive` over layers which are all trusted, so only parsing and precedence are under test
fn derive(layers: &[(&str, &str)], env: &Env) -> Result<(RegistryConfig, Vec<ConfigWarning>), (String, String)> {
  let trusted: Vec<Trusted> = layers.iter().map(|(source, text)| (*source, *text, true)).collect();
  derive_with_trust(&trusted, env)
}

// {Y}/yarnpkg-core/sources/miscUtils.ts#L473-L532, rows from {Y}/yarnpkg-core/tests/Configuration.test.ts#L84-L323
#[test]
fn expansion_follows_yarn() {
  let env = env(&[("ENV_AUTH_TOKEN", "AAA-BBB-CCC"), ("EMPTY_VARIABLE", "")]);
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str)] = &[
    ("text without a reference", "plain text", "plain text"),
    ("set variable twice", "${ENV_AUTH_TOKEN}-separator-${ENV_AUTH_TOKEN}", "AAA-BBB-CCC-separator-AAA-BBB-CCC"),
    ("unset variable takes a dash fallback", "${NOT_EXISTING_ENV-fallback-value}", "fallback-value"),
    ("unset variable takes an empty dash fallback", "${NOT_EXISTING_ENV-}", ""),
    ("unset variable takes a colon dash fallback", "${NOT_EXISTING_ENV:-fallback-value}", "fallback-value"),
    ("empty variable ignores a dash fallback", "${EMPTY_VARIABLE-fallback-value}", ""),
    ("empty variable takes a colon dash fallback", "${EMPTY_VARIABLE:-fallback-for-empty-value}", "fallback-for-empty-value"),
    ("empty variable takes an empty colon dash fallback", "${EMPTY_VARIABLE:-}", ""),
    ("nested fallbacks", "prefix1-${EMPTY_VARIABLE:-prefix2-${ENV_AUTH_TOKEN-fallback-value}-suffix1}-suffix2", "prefix1-prefix2-AAA-BBB-CCC-suffix1-suffix2"),
    ("fallback of a set variable is not evaluated", "${ENV_AUTH_TOKEN:-${UNSET}}", "AAA-BBB-CCC"),
    ("escaped reference", r"\${ENV_AUTH_TOKEN}", "${ENV_AUTH_TOKEN}"),
    ("escaped backslash before a reference", r"\\${ENV_AUTH_TOKEN}", r"\AAA-BBB-CCC"),
    ("escaped closing brace in a fallback", r"${EMPTY_VARIABLE:-\}}", "}"),
    ("closing brace after a reference", "${ENV_AUTH_TOKEN}}", "AAA-BBB-CCC}"),
    ("text after a nested reference in an unused fallback", "${ENV_AUTH_TOKEN:-${UNSET}x}", "AAA-BBB-CCC"),
  ];
  for (label, text, expected) in rows {
    assert_eq!(expand(text, &env).as_deref(), Ok(*expected), "{label}: {text:?}");
  }
}

// {Y}/yarnpkg-core/sources/miscUtils.ts#L473-L532, rows from {Y}/yarnpkg-core/tests/Configuration.test.ts#L84-L323
#[test]
fn expansion_fails_on_unset_variables_and_malformed_references_without_leaking_values() {
  let env = env(&[("ENV_AUTH_TOKEN", "AAA-BBB-CCC")]);
  #[rustfmt::skip]
  let rows: &[(&str, &str, Option<&str>)] = &[
    ("unset variable without a fallback", "${UNSET}", Some("UNSET")),
    ("unclosed reference", "${UNSET", None),
    ("unclosed fallback", "${UNSET:-", None),
    ("unsupported modifier", "${ENV_AUTH_TOKEN:+}", None),
    ("name starting with an underscore", "${_X}", None),
    ("set variable beside a failing one", "${ENV_AUTH_TOKEN}-${UNSET}", Some("UNSET")),
  ];
  for (label, text, name) in rows {
    let error = expand(text, &env).expect_err(label);
    assert!(name.is_none_or(|name| error.contains(name)), "{label}: {error}");
    assert!(!error.contains("AAA-BBB-CCC"), "{label}: error holds a value: {error}");
  }
}

// token for scoped names, and for unscoped names only with npmAlwaysAuth:
// {Y}/plugin-npm/sources/npmHttpUtils.ts#L331-L347 and #L459-L511, {Y}/acceptance-tests/pkg-tests-specs/sources/auth.test.js
#[test]
fn top_level_token_goes_to_scoped_names_and_to_unscoped_names_only_with_always_auth() {
  let private = |name: &str| format!("https://private.example/npm/{name}");
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("scoped name", &[SERVER, TOKEN], "@private/package", &private("@private%2fpackage"), Some(BEARER)),
    ("unscoped name", &[SERVER, TOKEN], "private-package", &private("private-package"), None),
    ("unscoped name, always auth on", &[SERVER, TOKEN, "npmAlwaysAuth: true"], "private-package", &private("private-package"), Some(BEARER)),
    ("unscoped name, always auth off", &[SERVER, TOKEN, "npmAlwaysAuth: false"], "private-package", &private("private-package"), None),
  ];
  assert_rows(rows, &[]);
}

// the credentials Yarn keeps from unscoped names, which `update` names when such a name is refused:
// {Y}/plugin-npm/sources/npmHttpUtils.ts#L331-L347 and #L459-L511, effective level: {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn withheld_auth_names_the_file_of_credentials_yarn_keeps_from_unscoped_names() {
  let entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry}}"#;
  let entry_on = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: true}}"#;
  let other_entry = r#"npmRegistries: {"https://other.example": {npmAuthToken: tok-other}}"#;
  let http_remote = r#"npmRegistryServer: "http://r.example""#;
  let http_remote_entry = r#"npmRegistries: {"http://r.example": {npmAuthToken: tok-entry}}"#;
  let http_localhost = r#"npmRegistryServer: "http://localhost:4873""#;
  // `\x01` is a YAML escape, so the token holds a control character a header cannot carry
  let control_token = r#"npmAuthToken: "tok-ctl\x01-9""#;
  let control_entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: "tok-ctl\x01-9"}}"#;
  let control_ident = r#"npmAuthIdent: "user\x01ident""#;
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], &str, Option<&str>)] = &[
    ("top-level token, unscoped name", &[SERVER, TOKEN], "private-package", Some(SOURCE)),
    ("top-level token, scoped name gets it", &[SERVER, TOKEN], "@private/package", None),
    ("top-level token, always auth on", &[SERVER, TOKEN, "npmAlwaysAuth: true"], "private-package", None),
    ("top-level token, always auth off", &[SERVER, TOKEN, "npmAlwaysAuth: false"], "private-package", Some(SOURCE)),
    ("no token", &[SERVER], "private-package", None),
    ("always auth on with no token", &[SERVER, "npmAlwaysAuth: true"], "private-package", None),
    ("entry token, unscoped name", &[R, entry], "pkg", Some(SOURCE)),
    ("entry token, scoped name gets it", &[R, entry], "@acme/pkg", None),
    ("entry token, always auth on", &[R, entry_on], "pkg", None),
    ("entry without the flag does not inherit the top-level flag", &[R, "npmAlwaysAuth: true", entry], "pkg", Some(SOURCE)),
    ("top-level flag applies when no entry matches", &[R, TOKEN, "npmAlwaysAuth: true", other_entry], "pkg", None),
    ("top-level token on a remote http registry, where always auth would only meet the http refusal", &[http_remote, TOKEN], "pkg", None),
    ("entry token on a remote http registry", &[http_remote, http_remote_entry], "pkg", None),
    ("top-level token on a localhost http registry", &[http_localhost, TOKEN], "pkg", Some(SOURCE)),
    ("top-level token which cannot be a header value, so always auth would not help", &[SERVER, control_token], "private-package", None),
    ("entry token which cannot be a header value", &[R, control_entry], "pkg", None),
    ("top-level ident which cannot be a header value", &[SERVER, control_ident], "private-package", None),
  ];
  for (label, lines, name, withheld) in rows {
    let (config, _) = read(lines);
    assert_eq!(config.withheld_auth(name), *withheld, "{label}");
  }
}

// the value is expanded as it is, so a newline in the variable stays in the token; Yarn would send it and fail
#[test]
fn a_token_expanded_from_the_env_which_cannot_be_a_header_value_is_refused_naming_the_file() {
  let scope = r#"npmScopes: {a: {npmAuthToken: "${NPM_TOKEN}"}}"#;
  let entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: "${NPM_TOKEN}", npmAlwaysAuth: true}}"#;
  let rows: &[(&str, &[&str], &str)] = &[
    ("scope token", &[R, scope], "@a/pkg"),
    ("top-level token", &[R, r#"npmAuthToken: "${NPM_TOKEN}""#], "@a/pkg"),
    ("entry token", &[R, entry], "@a/pkg"),
    (
      "top-level token sent to unscoped names",
      &[R, r#"npmAuthToken: "${NPM_TOKEN}""#, "npmAlwaysAuth: true"],
      "pkg",
    ),
  ];
  for (label, lines, name) in rows {
    for (token, refused) in [("tok-secret-5b3\n", true), ("tok-secret-5b3", false)] {
      let (config, _) = read_with(lines, &[("NPM_TOKEN", token)]);

      match (config.request(name), refused) {
        (Err(RequestError::UnusableAuth { source }), true) => assert_eq!(source, SOURCE, "{label}"),
        (Ok((_, Some(_))), false) => {}
        (other, _) => panic!("{label}: {other:?}"),
      }
    }
  }
}

#[test]
fn a_token_that_unscoped_names_never_get_is_reported_without_its_value() {
  let (_, warnings) = read(&[SERVER, TOKEN]);

  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].source, SOURCE);
  assert!(warnings[0].message.contains("npmAlwaysAuth"), "{warnings:?}");
  assert_no_secret(&warnings);
  let (_, warnings) = read(&[SERVER, TOKEN, "npmAlwaysAuth: true"]);
  assert!(warnings.is_empty(), "{warnings:?}");
}

// {Y}/plugin-npm/sources/npmHttpUtils.ts#L331-L347 and #L459-L511
#[test]
fn entry_credentials_for_the_default_registry_are_reported_when_unscoped_names_do_not_get_them() {
  let entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry}}"#;
  let entry_off = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: false}}"#;
  for (label, line) in [("flag unset", entry), ("flag off", entry_off)] {
    let (_, warnings) = read(&[R, line]);

    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    assert_eq!(warnings[0].source, SOURCE, "{label}");
    assert_eq!(warnings[0].key, "npmRegistries.https://r.example.npmAuthToken", "{label}");
    assert!(warnings[0].message.contains("npmAlwaysAuth"), "{label}: {warnings:?}");
    assert_no_secret(&warnings);
  }
  let entry_on = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: true}}"#;
  let (_, warnings) = read(&[R, entry_on]);
  assert!(warnings.is_empty(), "{warnings:?}");
}

// {Y}/plugin-npm/sources/npmHttpUtils.ts#L459-L511
#[test]
fn always_auth_without_credentials_sends_nothing_and_is_reported() {
  let (config, warnings) = read(&[SERVER, "npmAlwaysAuth: true"]);

  assert_eq!(
    header(&config, "private-package"),
    expected("https://private.example/npm/private-package", None)
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert!(warnings[0].message.contains("npmAlwaysAuth"), "{warnings:?}");
}

/// Source, key and message of each warning
fn shown(warnings: &[ConfigWarning]) -> Vec<(&str, &str, &str)> {
  warnings
    .iter()
    .map(|warning| (warning.source.as_str(), warning.key.as_str(), warning.message.as_str()))
    .collect()
}

/// A file's source and lines
type File<'a> = (&'a str, &'a [&'a str]);

/// Label, files, environment, and the source, key and message of the one warning, if any
type WarningRow<'a> = (
  &'a str,
  &'a [File<'a>],
  &'a [(&'a str, &'a str)],
  Option<(&'a str, &'a str, String)>,
);

/// The warnings of the files, lowest layer first
fn warnings_of(files: &[File], pairs: &[(&str, &str)]) -> Vec<ConfigWarning> {
  let texts: Vec<(&str, String)> = files.iter().map(|(source, lines)| (*source, yaml(lines))).collect();
  let layers: Vec<(&str, &str)> = texts.iter().map(|(source, text)| (*source, text.as_str())).collect();
  derive(&layers, &env(pairs)).expect("layers should derive").1
}

// where `npmAlwaysAuth` is read from: {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97, closest layer winning per key as in
// {Y}/yarnpkg-core/sources/Configuration.ts, which also names the `YARN_` variables
#[test]
fn a_token_withheld_from_unscoped_names_names_where_always_auth_is_false_and_advises_setting_it_only_when_it_is_unset() {
  let entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry}}"#;
  let entry_off = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: false}}"#;
  let entry_key = "npmRegistries.https://r.example.npmAuthToken";
  let entry_always_auth = "npmRegistries.https://r.example.npmAlwaysAuth";
  let advice = |key: &str| format!("is sent only to scoped packages: set {key} to true to send it to unscoped packages too");
  let false_in = |place: &str| format!("is sent only to scoped packages, as npmAlwaysAuth is false in {place}");
  let home = &[SERVER, TOKEN, "npmAlwaysAuth: true"][..];
  let sent_only = |source: &'static str, key: &'static str, message: String| Some((source, key, message));
  #[rustfmt::skip]
  let rows: &[WarningRow] = &[
    ("unset", &[("rc", &[SERVER, TOKEN])], &[], sent_only("rc", "npmAuthToken", advice("npmAlwaysAuth"))),
    ("false in the same file", &[("rc", &[SERVER, TOKEN, "npmAlwaysAuth: false"])], &[], sent_only("rc", "npmAuthToken", false_in("rc"))),
    ("0 in the same file", &[("rc", &[SERVER, TOKEN, "npmAlwaysAuth: 0"])], &[], sent_only("rc", "npmAuthToken", false_in("rc"))),
    ("true in a farther file, false in a nearer one", &[("home", home), ("project", &["npmAlwaysAuth: false"])], &[], sent_only("home", "npmAuthToken", false_in("project"))),
    ("false in a farther file, unset in a nearer one", &[("home", &[SERVER, TOKEN, "npmAlwaysAuth: false"]), ("project", &["nodeLinker: node-modules"])], &[], sent_only("home", "npmAuthToken", false_in("home"))),
    ("true in the file, false in the environment", &[("rc", home)], &[("YARN_NPM_ALWAYS_AUTH", "false")], sent_only("rc", "npmAuthToken", false_in("YARN_NPM_ALWAYS_AUTH"))),
    ("false in the file, true in the environment, so the token is sent", &[("rc", &[SERVER, TOKEN, "npmAlwaysAuth: false"])], &[("YARN_NPM_ALWAYS_AUTH", "true")], None),
    ("entry unset", &[("rc", &[R, entry])], &[], sent_only("rc", entry_key, advice(entry_always_auth))),
    ("entry false", &[("rc", &[R, entry_off])], &[], sent_only("rc", entry_key, false_in("rc"))),
    ("entry unset beside a top-level false, which does not apply to it", &[("rc", &[R, "npmAlwaysAuth: false", entry])], &[], sent_only("rc", entry_key, advice(entry_always_auth))),
  ];
  for (label, files, pairs, want) in rows {
    let warnings = warnings_of(files, pairs);

    let want: Vec<_> = want
      .iter()
      .map(|(source, key, message)| (*source, *key, message.as_str()))
      .collect();
    assert_eq!(shown(&warnings), want, "{label}");
  }
}

// {Y}/plugin-npm/sources/npmHttpUtils.ts#L459-L511
#[test]
fn always_auth_true_without_credentials_warns_with_its_own_key_once_in_the_line() {
  let entry = r#"npmRegistries: {"https://r.example": {npmAlwaysAuth: true}}"#;
  let message = "is true, but the default registry has no credentials for npmAlwaysAuth to send";
  let rows: &[(&str, &[&str], &str)] = &[
    ("top level", &[SERVER, "npmAlwaysAuth: true"], "npmAlwaysAuth"),
    ("entry", &[R, entry], "npmRegistries.https://r.example.npmAlwaysAuth"),
  ];
  for (label, lines, key) in rows {
    let warnings = warnings_of(&[(SOURCE, lines)], &[]);

    assert_eq!(shown(&warnings), vec![(SOURCE, *key, message)], "{label}");
  }
}

// Berry reads booleans as text after expansion: {Y}/yarnpkg-core/sources/Configuration.ts (`parseValue`, BOOLEAN)
#[test]
fn always_auth_reads_true_1_false_and_0_after_expansion() {
  let rows = [
    ("true", "true", true),
    ("one", "1", true),
    ("quoted true", "\"true\"", true),
    ("variable", "\"${ALWAYS}\"", true),
    ("false", "false", false),
    ("zero", "0", false),
    ("quoted false", "\"false\"", false),
  ];
  for (label, value, sends) in rows {
    let line = format!("npmAlwaysAuth: {value}");
    let (config, _) = read_with(&[SERVER, TOKEN, &line], &[("ALWAYS", "1")]);

    let want = sends.then_some(BEARER);
    assert_eq!(
      header(&config, "private-package"),
      expected("https://private.example/npm/private-package", want),
      "{label}"
    );
  }
}

#[test]
fn an_unreadable_always_auth_value_is_treated_as_false_and_reported_without_the_value() {
  let (config, warnings) = read(&[SERVER, "npmAlwaysAuth: \"yes\""]);

  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].key, "npmAlwaysAuth");
  assert_eq!(warnings[0].source, SOURCE);
  assert!(!format!("{warnings:?}").contains("yes"), "{warnings:?}");
  let (config_with_token, _) = read(&[SERVER, TOKEN, "npmAlwaysAuth: \"yes\""]);
  assert_eq!(header(&config_with_token, "private-package").1, None);
  assert_eq!(header(&config, "private-package").1, None);
}

// effective level: {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn unscoped_auth_follows_the_always_auth_of_the_entry_matching_the_default_registry_else_the_top_level() {
  let entry_token = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry}}"#;
  let entry_token_always = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: true}}"#;
  let other_entry = r#"npmRegistries: {"https://other.example": {npmAuthToken: tok-other}}"#;
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("entry turns it on", &[R, entry_token_always], "pkg", "https://r.example/pkg", Some("Bearer tok-entry")),
    ("entry without the flag does not inherit the top-level flag", &[R, "npmAlwaysAuth: true", entry_token], "pkg", "https://r.example/pkg", None),
    ("top-level flag applies when no entry matches", &[R, TOKEN, "npmAlwaysAuth: true", other_entry], "pkg", "https://r.example/pkg", Some(BEARER)),
    ("entry credentials reach a scoped name without the flag", &[R, entry_token], "@acme/pkg", "https://r.example/@acme%2fpkg", Some("Bearer tok-entry")),
  ];
  assert_rows(rows, &[]);
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97 and {Y}/acceptance-tests/pkg-tests-specs/sources/auth.test.js
#[test]
fn a_scope_gets_its_own_server_and_token_and_a_scope_without_a_token_falls_back_by_host() {
  let scope_with_token = r#"npmScopes: {private: {npmRegistryServer: "https://scope.example/npm", npmAuthToken: tok-scope}}"#;
  let scope_empty_token = r#"npmScopes: {private: {npmRegistryServer: "https://scope.example/npm", npmAuthToken: ""}}"#;
  let scope_on_main_empty_token = r#"npmScopes: {private: {npmRegistryServer: "https://main.example", npmAuthToken: ""}}"#;
  let entry = r#"npmRegistries: {"https://scope.example/npm": {npmAuthToken: tok-entry}}"#;
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("scope server and token", &[MAIN, TOKEN, scope_with_token], "@private/x", "https://scope.example/npm/@private%2fx", Some("Bearer tok-scope")),
    ("another scope stays on the top-level server", &[MAIN, TOKEN, scope_with_token], "@other/x", "https://main.example/@other%2fx", Some(BEARER)),
    ("scope token alone inherits the top-level server", &[MIRROR, TOKEN, r#"npmScopes: {private: {npmAuthToken: tok-scope}}"#], "@private/x", "https://mirror.example/@private%2fx", Some("Bearer tok-scope")),
    ("scope without settings inherits the top-level server and its token", &[MAIN, TOKEN, "npmScopes: {private: {}}"], "@private/x", "https://main.example/@private%2fx", Some(BEARER)),
    ("empty scope token falls through to the matching entry", &[MAIN, TOKEN, scope_empty_token, entry], "@private/x", "https://scope.example/npm/@private%2fx", Some("Bearer tok-entry")),
    ("empty scope token falls through to the top-level token on the top-level host", &[MAIN, TOKEN, scope_on_main_empty_token], "@private/x", "https://main.example/@private%2fx", Some(BEARER)),
    ("empty scope token on another host has nothing to fall through to", &[MAIN, TOKEN, scope_empty_token], "@private/x", "https://scope.example/npm/@private%2fx", None),
  ];
  assert_rows(rows, &[]);
}

#[test]
fn scope_auth_names_the_layer_it_came_from() {
  let (config, _) = read(&[
    MAIN,
    r#"npmScopes: {private: {npmRegistryServer: "https://scope.example/npm", npmAuthToken: tok-scope}}"#,
  ]);

  let expected: Sent = (
    "https://scope.example/npm/@private%2fx".to_string(),
    Some(("Bearer tok-scope".to_string(), SOURCE.to_string())),
  );
  assert_eq!(sent(&config, "@private/x"), expected);
}

// npmAuthIdent: {Y}/plugin-npm/sources/npmHttpUtils.ts#L331-L347
#[test]
fn an_auth_ident_with_a_colon_is_encoded_and_one_without_is_sent_as_written() {
  let url = "https://r.example/@acme%2fpkg";
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("ident with a colon", &[R, r#"npmAuthIdent: "user:pass""#], "@acme/pkg", url, Some(USER_PASS_BASIC)),
    ("ident without a colon", &[R, "npmAuthIdent: dXNlcjpwYXNz"], "@acme/pkg", url, Some(USER_PASS_BASIC)),
    ("token beats ident", &[R, TOKEN, r#"npmAuthIdent: "user:pass""#], "@acme/pkg", url, Some(BEARER)),
    ("empty token counts as absent", &[R, r#"npmAuthToken: """#, r#"npmAuthIdent: "user:pass""#], "@acme/pkg", url, Some(USER_PASS_BASIC)),
    ("empty ident counts as absent", &[R, TOKEN, r#"npmAuthIdent: """#], "@acme/pkg", url, Some(BEARER)),
    ("empty token and ident", &[R, r#"npmAuthToken: """#, r#"npmAuthIdent: """#], "@acme/pkg", url, None),
    ("scope ident", &[MAIN, r#"npmScopes: {acme: {npmRegistryServer: "https://r.example", npmAuthIdent: "user:pass"}}"#], "@acme/pkg", url, Some(USER_PASS_BASIC)),
    ("entry ident", &[R, r#"npmRegistries: {"https://r.example": {npmAuthIdent: "user:pass"}}"#], "@acme/pkg", url, Some(USER_PASS_BASIC)),
  ];
  assert_rows(rows, &[]);
}

// Berry reads every scalar as text, so numbers keep their digits: {Y}/yarnpkg-parsers/sources/syml.ts#L138-L159
#[test]
fn scalars_for_string_keys_keep_their_text() {
  let url = "https://r.example/@acme%2fpkg";
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("number token", &[R, "npmAuthToken: 12345"], "@acme/pkg", url, Some("Bearer 12345")),
    ("token with leading zeros", &[R, "npmAuthToken: 007"], "@acme/pkg", url, Some("Bearer 007")),
    ("token that reads as a decimal", &[R, "npmAuthToken: 1.50"], "@acme/pkg", url, Some("Bearer 1.50")),
    ("number ident", &[R, "npmAuthIdent: 12345"], "@acme/pkg", url, Some("Basic 12345")),
    ("number scope token", &[R, "npmScopes: {acme: {npmAuthToken: 12345}}"], "@acme/pkg", url, Some("Bearer 12345")),
    ("number entry token", &[R, r#"npmRegistries: {"https://r.example": {npmAuthToken: 12345}}"#], "@acme/pkg", url, Some("Bearer 12345")),
    ("unquoted server with a port", &["npmRegistryServer: https://r.example:4873/npm"], "react", "https://r.example:4873/npm/react", None),
  ];
  assert_rows(rows, &[]);
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn npm_registries_keys_match_the_registry_url_itself_and_nothing_deeper() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, bool)] = &[
    ("full url key", "https://r.example", "https://r.example", true),
    ("key with a trailing slash", "https://r.example", "https://r.example/", true),
    ("registry with a trailing slash", "https://r.example/", "https://r.example", true),
    ("protocol-relative key", "https://r.example", "//r.example", true),
    ("protocol-relative key with a path", "https://r.example/npm", "//r.example/npm", true),
    ("key with a path, registry without", "https://r.example", "//r.example/npm", false),
    ("key without the path, registry with one", "https://r.example/npm", "//r.example", false),
    ("other host", "https://r.example", "//other.example", false),
  ];
  for (label, registry, key, matches) in rows {
    let server = format!("npmRegistryServer: \"{registry}\"");
    let entry = format!("npmRegistries: {{\"{key}\": {{npmAuthToken: tok-4c8e}}}}");
    let (config, _) = read(&[&server, &entry]);

    let want = matches.then_some(BEARER);
    assert_eq!(header(&config, "@acme/pkg").1.as_deref(), want, "{label}: {registry} with {key}");
  }
}

// full url key first, then the protocol-less key: {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L66
#[test]
fn the_full_url_registry_key_is_used_before_the_protocol_less_key_whatever_their_order_in_the_file() {
  let url = "https://r.example/@a%2fx";
  let https = r#""https://r.example": {npmAuthToken: tok-https}"#;
  let proto = r#""//r.example": {npmAuthToken: tok-proto}"#;
  let https_bare = r#""https://r.example": {npmAlwaysAuth: false}"#;
  let both = format!("npmRegistries: {{{https}, {proto}}}");
  let both_reversed = format!("npmRegistries: {{{proto}, {https}}}");
  let shadowed = format!("npmRegistries: {{{https_bare}, {proto}}}");
  let shadowed_reversed = format!("npmRegistries: {{{proto}, {https_bare}}}");
  let top = "npmAuthToken: tok-top";
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("both keys with credentials", &[R, &both], "@a/x", url, Some("Bearer tok-https")),
    ("both keys with credentials, protocol-less first", &[R, &both_reversed], "@a/x", url, Some("Bearer tok-https")),
    ("full url key without credentials shadows the protocol-less key and the top-level token", &[R, top, &shadowed], "@a/x", url, None),
    ("same, protocol-less first", &[R, top, &shadowed_reversed], "@a/x", url, None),
  ];
  assert_rows(rows, &[]);
}

// keys are normalised by dropping one trailing slash, so a later key replaces an earlier one whole:
// {Y}/plugin-npm/sources/npmConfigUtils.ts#L15-L17 and {Y}/yarnpkg-core/sources/Configuration.ts#L895-L905
#[test]
fn registry_keys_that_differ_only_by_a_trailing_slash_are_one_entry_and_the_last_in_the_file_wins() {
  let slash_first = r#"npmRegistries: {"https://r.example/": {npmAuthToken: tok-slash}, "https://r.example": {npmAlwaysAuth: true}}"#;
  let (config, warnings) = read(&[R, slash_first]);

  assert_eq!(header(&config, "pkg"), expected("https://r.example/pkg", None));
  assert_eq!(header(&config, "@a/x"), expected("https://r.example/@a%2fx", None));
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].key, "npmRegistries.https://r.example.npmAlwaysAuth");
  assert!(warnings[0].message.contains("no credentials"), "{warnings:?}");

  let slash_last = r#"npmRegistries: {"https://r.example": {npmAlwaysAuth: true}, "https://r.example/": {npmAuthToken: tok-slash}}"#;
  let (config, warnings) = read(&[R, slash_last]);

  assert_eq!(header(&config, "pkg"), expected("https://r.example/pkg", None));
  assert_eq!(
    header(&config, "@a/x"),
    expected("https://r.example/@a%2fx", Some("Bearer tok-slash"))
  );
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert!(warnings[0].message.contains("npmAlwaysAuth"), "{warnings:?}");
  assert_no_secret(&warnings);
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn a_matching_entry_without_credentials_shadows_the_top_level_token_for_that_registry() {
  let shadow = r#"npmRegistries: {"https://r.example": {npmAlwaysAuth: false}}"#;
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("scoped name", &[R, TOKEN, shadow], "@acme/pkg", "https://r.example/@acme%2fpkg", None),
    ("unscoped name with always auth", &[R, TOKEN, "npmAlwaysAuth: true", shadow], "pkg", "https://r.example/pkg", None),
    ("an entry for another registry does not shadow", &[R, TOKEN, r#"npmRegistries: {"https://other.example": {npmAlwaysAuth: false}}"#], "@acme/pkg", "https://r.example/@acme%2fpkg", Some(BEARER)),
  ];
  assert_rows(rows, &[]);
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97, jsr default from Berry's `npm.jsr.io` scope
#[test]
fn berry_defaults_apply_until_the_yarnrc_overrides_them() {
  let unset = BERRY_MARKER.trim_end();
  let jsr_server = r#"npmScopes: {jsr: {npmRegistryServer: "https://jsr.example"}}"#;
  let jsr_entry = r#"npmRegistries: {"https://npm.jsr.io": {npmAuthToken: tok-jsrreg}}"#;
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("no registry setting", &[unset], "react", "https://registry.yarnpkg.com/react", None),
    ("no registry setting, scoped", &[unset], "@acme/ui", "https://registry.yarnpkg.com/@acme%2fui", None),
    ("jsr with no registry setting", &[unset], "@jsr/std__path", JSR, None),
    ("jsr with a custom top-level server", &[MIRROR], "@jsr/std__path", JSR, None),
    ("jsr never gets the top-level token", &[MIRROR, TOKEN], "@jsr/std__path", JSR, None),
    ("jsr gets the npmRegistries token for npm.jsr.io, not the top-level one", &[MIRROR, TOKEN, jsr_entry], "@jsr/std__path", JSR, Some("Bearer tok-jsrreg")),
    ("jsr with its own scope server", &[MIRROR, jsr_server], "@jsr/std__path", "https://jsr.example/@jsr%2fstd__path", None),
    ("jsr scope without a server inherits the top-level server", &[MIRROR, r#"npmScopes: {jsr: {npmAuthToken: tok-jsr}}"#], "@jsr/std__path", "https://mirror.example/@jsr%2fstd__path", Some("Bearer tok-jsr")),
    ("other scopes follow the top-level server", &[MIRROR], "@std/path", "https://mirror.example/@std%2fpath", None),
  ];
  assert_rows(rows, &[]);
  let (_, warnings) = read(&[unset]);
  assert!(warnings.is_empty(), "{warnings:?}");
}

// {Y}/plugin-npm/sources/npmHttpUtils.ts#L459-L511
#[test]
fn the_top_level_token_never_reaches_a_scope_on_another_host_and_the_warning_names_the_fix() {
  let corp = r#"npmScopes: {corp: {npmRegistryServer: "https://corp.example"}}"#;
  let (config, warnings) = read(&[MAIN, TOKEN, corp]);

  assert_eq!(header(&config, "@corp/x"), expected("https://corp.example/@corp%2fx", None));
  assert!(
    warnings
      .iter()
      .any(|warning| warning.message.contains("npmScopes.corp.npmAuthToken") && warning.message.contains("npmRegistries")),
    "{warnings:?}"
  );
  assert_no_secret(&warnings);
  let entry = r#"npmRegistries: {"https://corp.example": {npmAuthToken: tok-corp}}"#;
  let (config, _) = read(&[MAIN, TOKEN, corp, entry]);
  assert_eq!(
    header(&config, "@corp/x"),
    expected("https://corp.example/@corp%2fx", Some("Bearer tok-corp"))
  );
}

// registries compare without their trailing slash: {Y}/plugin-npm/sources/npmConfigUtils.ts#L15-L17 and #L28-L47
#[test]
fn a_scope_server_that_differs_from_the_top_level_server_only_by_a_trailing_slash_is_the_same_registry() {
  let rows = [
    ("scope has the slash", "https://r.example/top", "https://r.example/top/"),
    ("top level has the slash", "https://r.example/top/", "https://r.example/top"),
  ];
  for (label, top, scope) in rows {
    let server = format!("npmRegistryServer: \"{top}\"");
    let scopes = format!("npmScopes: {{corp: {{npmRegistryServer: \"{scope}\"}}}}");
    let (config, warnings) = read(&[&server, "npmAuthToken: tok-top", "npmAlwaysAuth: true", &scopes]);

    assert_eq!(
      header(&config, "@corp/ui"),
      expected("https://r.example/top/@corp%2fui", Some("Bearer tok-top")),
      "{label}"
    );
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn the_top_level_token_reaches_a_scope_only_on_the_same_host_port_and_path() {
  let top = r#"npmRegistryServer: "https://main.example/""#;
  let scopes = r#"npmScopes: {
    port: {npmRegistryServer: "https://main.example:8443/"},
    path: {npmRegistryServer: "https://main.example/other/"},
    same: {npmRegistryServer: "https://main.example/"},
  }"#;
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("another port", &[top, TOKEN, scopes], "@port/x", "https://main.example:8443/@port%2fx", None),
    ("another path", &[top, TOKEN, scopes], "@path/x", "https://main.example/other/@path%2fx", None),
    ("the same server written out", &[top, TOKEN, scopes], "@same/x", "https://main.example/@same%2fx", Some(BEARER)),
  ];
  assert_rows(rows, &[]);
}

// {Y}/plugin-npm/sources/npmConfigUtils.ts#L53-L97
#[test]
fn an_entry_for_the_registry_a_scope_is_routed_to_replaces_the_top_level_token_even_without_credentials() {
  let inherits = "npmScopes: {acme: {}}";
  let explicit = r#"npmScopes: {acme: {npmRegistryServer: "https://r.example"}}"#;
  let entry = r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-entry}}"#;
  let bare = r#"npmRegistries: {"https://r.example": {npmAlwaysAuth: false}}"#;
  let url = "https://r.example/@acme%2fx";
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("inherited server, entry token", &[R, TOKEN, inherits, entry], "@acme/x", url, Some("Bearer tok-entry")),
    ("inherited server, entry without credentials", &[R, TOKEN, inherits, bare], "@acme/x", url, None),
    ("explicit server, entry token", &[R, TOKEN, explicit, entry], "@acme/x", url, Some("Bearer tok-entry")),
    ("explicit server, entry without credentials", &[R, TOKEN, explicit, bare], "@acme/x", url, None),
    ("explicit server, no entry", &[R, TOKEN, explicit], "@acme/x", url, Some(BEARER)),
  ];
  assert_rows(rows, &[]);
}

#[test]
fn credentials_in_a_scope_server_url_become_that_scopes_basic_auth_and_leave_the_url() {
  let (config, _) = read(&[MAIN, r#"npmScopes: {a: {npmRegistryServer: "https://u:p@a.example"}}"#]);

  let want: Sent = (
    "https://a.example/@a%2fx".to_string(),
    Some(("Basic dTpw".to_string(), SOURCE.to_string())),
  );
  assert_eq!(sent(&config, "@a/x"), want);
  assert_eq!(header(&config, "react"), expected("https://main.example/react", None));
}

// {Y}/yarnpkg-core/sources/Configuration.ts (`getEnvironmentSettings`, `YARN_` prefix)
#[test]
fn yarn_env_variables_override_the_files_and_cannot_set_maps() {
  let file_server = r#"npmRegistryServer: "https://file.example""#;
  let acme = r#"npmScopes: {acme: {npmRegistryServer: "https://acme.example"}}"#;
  let wrong = r#"{"acme": {"npmRegistryServer": "https://wrong.example"}}"#;
  let file_scope = r#"npmScopes: {acme: {npmRegistryServer: "https://file.example"}}"#;
  let ident = r#"npmAuthIdent: "user:pass""#;
  let server = [("YARN_NPM_REGISTRY_SERVER", "https://env.example")];
  type EnvRow<'a> = (&'a str, &'a [&'a str], &'a [(&'a str, &'a str)], &'a str, &'a str, Option<&'a str>);
  #[rustfmt::skip]
  let rows: &[EnvRow] = &[
    ("server", &[file_server, acme], &server, "react", "https://env.example/react", None),
    ("server leaves scope servers alone", &[file_server, acme], &server, "@acme/ui", "https://acme.example/@acme%2fui", None),
    ("server reaches a scope without its own", &[file_server, acme], &server, "@other/ui", "https://env.example/@other%2fui", None),
    ("server carries the file token with it", &[file_server, TOKEN], &server, "@x/y", "https://env.example/@x%2fy", Some(BEARER)),
    ("server leaves the file token behind for a scope still on the file server", &[file_server, TOKEN, file_scope], &server, "@acme/ui", "https://file.example/@acme%2fui", None),
    ("token", &[file_server, TOKEN], &[("YARN_NPM_AUTH_TOKEN", "tok-env")], "@acme/ui", "https://file.example/@acme%2fui", Some("Bearer tok-env")),
    ("empty token clears the file token", &[file_server, TOKEN], &[("YARN_NPM_AUTH_TOKEN", "")], "@acme/ui", "https://file.example/@acme%2fui", None),
    ("empty token clears only the token, so the file ident applies", &[file_server, TOKEN, ident], &[("YARN_NPM_AUTH_TOKEN", "")], "@acme/ui", "https://file.example/@acme%2fui", Some(USER_PASS_BASIC)),
    ("lowercase server", &[], &[("yarn_npm_registry_server", "https://corp.example")], "pkg", "https://corp.example/pkg", None),
    ("mixed case token", &[file_server], &[("Yarn_Npm_Auth_Token", "tok-env")], "@acme/ui", "https://file.example/@acme%2fui", Some("Bearer tok-env")),
    ("lowercase empty token clears the file token", &[file_server, TOKEN], &[("yarn_npm_auth_token", "")], "@acme/ui", "https://file.example/@acme%2fui", None),
    ("lowercase ident", &[file_server], &[("yarn_npm_auth_ident", "user:pass")], "@acme/ui", "https://file.example/@acme%2fui", Some(USER_PASS_BASIC)),
    ("lowercase always auth", &[file_server, TOKEN], &[("yarn_npm_always_auth", "1")], "react", "https://file.example/react", Some(BEARER)),
    ("ident", &[file_server], &[("YARN_NPM_AUTH_IDENT", "user:pass")], "@acme/ui", "https://file.example/@acme%2fui", Some(USER_PASS_BASIC)),
    ("always auth on", &[file_server, TOKEN], &[("YARN_NPM_ALWAYS_AUTH", "1")], "react", "https://file.example/react", Some(BEARER)),
    ("always auth off beats the file", &[file_server, TOKEN, "npmAlwaysAuth: true"], &[("YARN_NPM_ALWAYS_AUTH", "0")], "react", "https://file.example/react", None),
    (
      "other names and maps are ignored",
      &[file_server],
      &[("NPM_CONFIG_REGISTRY", "https://wrong.example"), ("YARN_NPM_SCOPES", wrong), ("YARN_NPM_REGISTRIES", wrong)],
      "@acme/ui",
      "https://file.example/@acme%2fui",
      None,
    ),
  ];
  for (label, lines, pairs, name, url, header_text) in rows {
    let (config, _) = read_with(lines, pairs);
    assert_eq!(header(&config, name), expected(url, *header_text), "{label}");
  }
}

#[test]
fn an_env_token_names_its_variable_as_the_source() {
  let (config, _) = read_with(&[MAIN, TOKEN], &[("YARN_NPM_AUTH_TOKEN", "tok-env")]);

  let expected: Sent = (
    "https://main.example/@acme%2fui".to_string(),
    Some(("Bearer tok-env".to_string(), "YARN_NPM_AUTH_TOKEN".to_string())),
  );
  assert_eq!(sent(&config, "@acme/ui"), expected);
}

#[test]
fn an_empty_env_server_is_an_invalid_route_sourced_from_the_variable_and_scopes_keep_working() {
  let acme = r#"npmScopes: {acme: {npmRegistryServer: "https://acme.example"}}"#;
  let (config, _) = read_with(&[MAIN, acme], &[("YARN_NPM_REGISTRY_SERVER", "")]);

  assert_eq!(
    invalid_route(&config, "react"),
    Some(("YARN_NPM_REGISTRY_SERVER".to_string(), "npmRegistryServer".to_string()))
  );
  assert_eq!(header(&config, "@acme/ui"), expected("https://acme.example/@acme%2fui", None));
}

// an unset variable fails the value that uses it: {Y}/yarnpkg-core/sources/miscUtils.ts#L473-L532
#[test]
fn an_unset_variable_in_a_server_makes_only_that_route_invalid() {
  let acme = r#"npmScopes: {acme: {npmRegistryServer: "https://acme.example"}}"#;
  let (config, _) = read(&[r#"npmRegistryServer: "${MISSING_REG}""#, acme]);

  let invalid = Some((SOURCE.to_string(), "npmRegistryServer".to_string()));
  assert_eq!(invalid_route(&config, "react"), invalid);
  assert_eq!(invalid_route(&config, "@other/x"), invalid);
  assert_eq!(header(&config, "@acme/x"), expected("https://acme.example/@acme%2fx", None));

  let (config, _) = read(&[MAIN, r#"npmScopes: {acme: {npmRegistryServer: "${MISSING_REG}"}}"#]);

  assert_eq!(
    invalid_route(&config, "@acme/x"),
    Some((SOURCE.to_string(), "npmScopes.acme.npmRegistryServer".to_string()))
  );
  assert_eq!(header(&config, "react"), expected("https://main.example/react", None));
}

#[test]
fn an_unset_variable_in_credentials_skips_them_with_a_warning_naming_the_variable_but_no_value() {
  let hidden = "\"tok-${MISSING_VAR}\"";
  let top = format!("npmAuthToken: {hidden}");
  let ident = format!("npmAuthIdent: {hidden}");
  let scope = format!(r#"npmScopes: {{acme: {{npmRegistryServer: "https://s.example", npmAuthToken: {hidden}}}}}"#);
  let entry = format!(r#"npmRegistries: {{"https://s.example": {{npmAuthToken: {hidden}}}}}"#);
  let s = r#"npmRegistryServer: "https://s.example""#;
  let rows: &[(&str, &[&str])] = &[
    ("top-level token", &[s, &top]),
    ("top-level ident", &[s, &ident]),
    ("scope token", &[&scope]),
    ("entry token", &[s, &entry]),
  ];
  for (label, lines) in rows {
    let (config, warnings) = read(lines);

    assert_eq!(
      header(&config, "@acme/pkg"),
      expected("https://s.example/@acme%2fpkg", None),
      "{label}"
    );
    assert!(
      warnings.iter().any(|warning| format!("{warning:?}").contains("MISSING_VAR")),
      "{label}: {warnings:?}"
    );
    assert_no_secret(&warnings);
  }
}

// {Y}/yarnpkg-core/sources/miscUtils.ts#L473-L532
#[test]
fn variables_are_expanded_in_server_token_ident_scope_and_entry_values() {
  let pairs = [("REG", "https://env-reg.example"), ("TOK", "tok-env"), ("IDENT", "user:pass")];
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("server", &[r#"npmRegistryServer: "${REG}/npm""#], "react", "https://env-reg.example/npm/react", None),
    ("server fallback", &[r#"npmRegistryServer: "${MISSING:-https://fallback.example}""#], "react", "https://fallback.example/react", None),
    ("token", &[R, r#"npmAuthToken: "${TOK}""#], "@a/x", "https://r.example/@a%2fx", Some("Bearer tok-env")),
    ("token fallback", &[R, r#"npmAuthToken: "${MISSING:-tok-fallback}""#], "@a/x", "https://r.example/@a%2fx", Some("Bearer tok-fallback")),
    ("ident", &[R, r#"npmAuthIdent: "${IDENT}""#], "@a/x", "https://r.example/@a%2fx", Some(USER_PASS_BASIC)),
    ("scope server and token", &[MAIN, r#"npmScopes: {a: {npmRegistryServer: "${REG}", npmAuthToken: "${TOK}"}}"#], "@a/x", "https://env-reg.example/@a%2fx", Some("Bearer tok-env")),
    ("entry token", &[R, r#"npmRegistries: {"https://r.example": {npmAuthToken: "${TOK}"}}"#], "@a/x", "https://r.example/@a%2fx", Some("Bearer tok-env")),
    ("escaped reference stays literal", &[R, r"npmAuthToken: '\${LITERAL}'"], "@a/x", "https://r.example/@a%2fx", Some("Bearer ${LITERAL}")),
  ];
  assert_rows(rows, &pairs);
}

fn layered(layers: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  derive(layers, &env(&[])).expect("layers should derive")
}

const HOME: &str = "home";
const ANCESTOR: &str = "ancestor";
const PROJECT: &str = "project";

/// A layer's source, yaml lines, and whether it is trusted
type Layer<'a> = (&'a str, Vec<&'a str>, bool);

/// The user's own `~/.yarnrc.yml`
fn home<'a>(lines: &[&'a str]) -> Layer<'a> {
  (HOME, lines.to_vec(), true)
}

/// Any other `.yarnrc.yml`: the working directory's or an ancestor's
fn project<'a>(lines: &[&'a str]) -> Layer<'a> {
  (PROJECT, lines.to_vec(), false)
}

/// An ancestor's `.yarnrc.yml`, which is project content however it was written, even a link to the user's own file
fn ancestor<'a>(lines: &[&'a str]) -> Layer<'a> {
  (ANCESTOR, lines.to_vec(), false)
}

/// Derives from layers lowest first, each with its own trust; the environment is trusted
fn load_layers(layers: &[Layer], pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  let texts: Vec<(&str, String, bool)> = layers
    .iter()
    .map(|(source, lines, trusted)| (*source, yaml(lines), *trusted))
    .collect();
  let layers: Vec<Trusted> = texts
    .iter()
    .map(|(source, text, trusted)| (*source, text.as_str(), *trusted))
    .collect();
  derive_with_trust(&layers, &env(pairs)).expect("layers should derive")
}

/// Whether a warning names `key` of `source`, and says it is not sent
fn reports_not_sent(warnings: &[ConfigWarning], source: &str, key: &str) -> bool {
  warnings
    .iter()
    .any(|warning| warning.source == source && warning.key == key && warning.message.contains("not sent"))
}

#[test]
fn a_scalar_is_taken_from_the_closest_layer() {
  let (config, _) = layered(&[
    ("home", r#"npmRegistryServer: "https://home.example""#),
    ("project", r#"npmRegistryServer: "https://project.example""#),
  ]);
  assert_eq!(header(&config, "react"), expected("https://project.example/react", None));

  let (config, _) = load_layers(
    &[
      home(&[r#"npmRegistryServer: "https://r.example""#, "npmAuthToken: tok-home"]),
      project(&["npmAuthToken: tok-project"]),
    ],
    &[],
  );
  let (url, auth) = sent(&config, "@acme/x");
  assert_eq!(url, "https://r.example/@acme%2fx");
  assert_eq!(auth, Some(("Bearer tok-project".to_string(), "project".to_string())));
}

#[test]
fn maps_merge_per_key_across_layers_and_each_value_names_its_own_layer() {
  let (config, warnings) = load_layers(
    &[
      home(&[
        "npmScopes:",
        "  acme:",
        "    npmAuthToken: tok-home",
        "  beta:",
        r#"    npmRegistryServer: "https://beta.example""#,
      ]),
      project(&[
        "npmScopes:",
        "  acme:",
        r#"    npmRegistryServer: "https://acme.example/npm""#,
        "  beta:",
        "    npmAuthToken: tok-project",
      ]),
    ],
    &[],
  );

  // The home token is not sent to a server the project names, while a project token goes to the server it names or the home names
  assert_eq!(sent(&config, "@acme/ui"), ("https://acme.example/npm/@acme%2fui".to_string(), None));
  assert!(reports_not_sent(&warnings, HOME, "npmScopes.acme.npmAuthToken"), "{warnings:?}");
  assert_no_secret(&warnings);
  let beta: Sent = (
    "https://beta.example/@beta%2fui".to_string(),
    Some(("Bearer tok-project".to_string(), PROJECT.to_string())),
  );
  assert_eq!(sent(&config, "@beta/ui"), beta);
}

#[test]
fn registry_entries_merge_per_entry_and_per_key_across_layers() {
  let (config, _) = load_layers(
    &[
      home(&[r#"npmRegistries: {"https://r.example": {npmAuthToken: tok-home}}"#]),
      project(&[
        r#"npmRegistryServer: "https://r.example""#,
        r#"npmRegistries: {"https://r.example": {npmAlwaysAuth: true}}"#,
      ]),
    ],
    &[],
  );

  let (url, auth) = sent(&config, "pkg");
  assert_eq!(url, "https://r.example/pkg");
  assert_eq!(auth, Some(("Bearer tok-home".to_string(), "home".to_string())));
}

// An empty document is an empty mapping, while a scalar or list root fails: {Y}/yarnpkg-parsers/sources/syml.ts#L138-L159
#[test]
fn an_empty_whitespace_only_or_comment_only_file_is_an_empty_mapping() {
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("empty", ""),
    ("one newline", "\n"),
    ("blank lines", "\n\n\n"),
    ("spaces", "   \n  \n"),
    ("comment", "# nothing to see\n"),
    ("comment without a newline", "# nothing"),
    ("comments and blank lines", "\n# a\n\n  # b\n\n"),
  ];
  for (label, text) in rows {
    let (config, warnings) = derive(&[(SOURCE, text)], &env(&[])).unwrap_or_else(|error| panic!("{label}: {error:?}"));

    assert_eq!(
      header(&config, "@acme/pkg"),
      expected("https://registry.yarnpkg.com/@acme%2fpkg", None),
      "{label}"
    );
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
  let (config, _) = layered(&[("home", R), ("project", "# nothing\n")]);
  assert_eq!(header(&config, "react"), expected("https://r.example/react", None));
  let (config, _) = layered(&[("home", ""), ("project", R)]);
  assert_eq!(header(&config, "react"), expected("https://r.example/react", None));
}

#[test]
fn text_that_is_not_a_readable_mapping_fails_naming_its_layer_and_never_quoting_a_token() {
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("syntax error", "npmAuthToken: [tok-4c8e"),
    ("list at the root", "- tok-4c8e\n- b\n"),
    ("text at the root", "tok-4c8e\n"),
    ("duplicate key", "npmAuthToken: tok-4c8e\nnpmAuthToken: tok-other\n"),
    ("duplicate nested key", "npmScopes:\n  acme:\n    npmAuthToken: tok-4c8e\n    npmAuthToken: tok-other\n"),
    ("server is a list", "npmRegistryServer: [a]"),
    ("server is a map", "npmRegistryServer: {a: b}"),
    ("token is a map", "npmAuthToken: {a: tok-4c8e}"),
    ("ident is a list", "npmAuthIdent: [tok-4c8e]"),
    ("always auth is a list", "npmAlwaysAuth: [true]"),
    ("scopes is a list", "npmScopes: [tok-4c8e]"),
    ("scope is text", "npmScopes:\n  acme: tok-4c8e"),
    ("scope server is a list", "npmScopes:\n  acme:\n    npmRegistryServer: [a]"),
    ("registries is text", "npmRegistries: tok-4c8e"),
    ("registry entry is a list", "npmRegistries:\n  \"//r.example\": [tok-4c8e]"),
    ("entry token is a map", "npmRegistries:\n  \"//r.example\":\n    npmAuthToken: {a: b}"),
  ];
  for (label, text) in rows {
    let error = derive(&[("good", BERRY_MARKER), ("bad", text)], &env(&[])).expect_err(label);

    assert_eq!(error.0, "bad", "{label}");
    assert!(!error.1.is_empty() && !error.1.contains("tok-"), "{label}: {}", error.1);
  }
}

/// The layer and reason loading stops with, else a panic showing where `@corp/x` would have gone
fn stopped(layers: &[(&str, &str)]) -> (String, String) {
  match derive(layers, &env(&[])) {
    Err(error) => error,
    Ok((config, _)) => panic!(
      "loading should have stopped, but @corp/x goes to {:?}",
      config
        .request("@corp/x")
        .map(|(url, auth)| (url.to_string(), auth.map(|(auth, _)| auth.header_text())))
    ),
  }
}

// Yarn rejects an empty (null) string or boolean setting: {Y}/yarnpkg-core/sources/Configuration.ts#L810-L811 and #L817-L821,
// {Y}/yarnpkg-core/sources/miscUtils.ts#L534-L554
// Stricter than Yarn on purpose: `~` and `null` as a scalar value are text there ({Y}/yarnpkg-parsers/sources/syml.ts#L138-L159) but stop
// loading here
#[test]
fn a_null_in_a_read_key_stops_loading_naming_its_layer_and_never_quoting_a_token() {
  let home = "npmRegistryServer: \"https://r.example\"\nnpmAuthToken: tok-home\nnpmAlwaysAuth: true\n";
  let scope = |server: &str| format!("npmScopes:\n  corp:\n    npmRegistryServer:{server}\n    npmAuthToken: tok-corp\n");
  let (empty, tilde, null) = (scope(""), scope(" ~"), scope(" null"));
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str)] = &[
    ("empty scope server", BERRY_MARKER, &empty),
    ("tilde scope server", BERRY_MARKER, &tilde),
    ("null scope server", BERRY_MARKER, &null),
    ("empty top-level server", BERRY_MARKER, "npmRegistryServer:\nnpmAuthToken: tok-4c8e\n"),
    ("empty top-level token over a home token", home, "npmAuthToken:\n"),
    ("empty top-level ident over a home token", home, "npmAuthIdent:\n"),
    ("empty top-level always auth over a home flag", home, "npmAlwaysAuth:\n"),
    ("empty scope token over a home token", home, "npmScopes:\n  corp:\n    npmAuthToken:\n"),
    ("empty entry token over a home token", home, "npmRegistries:\n  \"https://r.example\":\n    npmAuthToken:\n"),
  ];
  for (label, below, text) in rows {
    let (source, reason) = stopped(&[("home", below), ("project", text)]);

    assert_eq!(source, "project", "{label}");
    assert!(!reason.is_empty() && !reason.contains("tok-"), "{label}: {reason}");
  }
}

// Yarn reads an empty map and a scope without settings as no settings: {Y}/yarnpkg-core/sources/Configuration.ts#L871-L872 and #L895-L896
// `npmScopes: ~` is the string "~" under its FAILSAFE schema, a wrong type for a map, so it stops loading
#[test]
fn an_empty_scopes_map_or_a_scope_without_settings_loads_as_no_settings_while_a_tilde_scopes_map_stops_loading() {
  let rows: &[(&str, &[&str])] = &[
    ("empty scopes map", &[R, "npmScopes:"]),
    ("scope without settings", &[R, "npmScopes:", "  acme:"]),
  ];
  for (label, lines) in rows {
    let (config, _) = read(lines);

    assert_eq!(header(&config, "@acme/x"), expected("https://r.example/@acme%2fx", None), "{label}");
  }

  let (source, reason) = stopped(&[("home", BERRY_MARKER), ("project", "npmScopes: ~\n")]);

  assert_eq!(source, "project");
  assert!(!reason.is_empty());
}

// js-yaml drops a leading U+FEFF before it parses
#[test]
fn a_leading_byte_order_mark_is_ignored() {
  let text = "\u{feff}npmRegistryServer: \"https://r.example\"\nnpmAuthToken: tok-bom\nnpmAlwaysAuth: true\n";

  let (config, warnings) = derive(&[(SOURCE, text)], &env(&[])).expect("text with a byte order mark should derive");

  assert_eq!(
    header(&config, "@a/x"),
    expected("https://r.example/@a%2fx", Some("Bearer tok-bom"))
  );
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_password_in_a_registry_key_never_reaches_a_warning() {
  let token = r#"npmRegistries: {"https://u:pw-secret@r.example": {npmAuthToken: "${UNSET_TOKEN}"}}"#;
  let ident = r#"npmRegistries: {"https://u:pw-secret@r.example": {npmAuthIdent: "${UNSET_TOKEN}"}}"#;
  let unscoped = r#"npmRegistries: {"https://u:pw-secret@r.example": {npmAuthToken: tok-entry, npmAlwaysAuth: false}}"#;
  let at_in_username = r#"npmRegistries: {"https://jane@corp.com:s3cret@r.example": {npmAuthToken: "${UNSET_TOKEN}"}}"#;
  #[rustfmt::skip]
  let rows: &[(&str, &[&str], bool)] = &[
    ("unset variable in the token", &[R, token], true),
    ("unset variable in the ident", &[R, ident], true),
    ("token that unscoped names do not get", &[R, unscoped], false),
    ("an @ in the username", &[R, at_in_username], true),
  ];
  let userinfo = ["pw-secret", "u:", "s3cret", "corp.com:", "jane@"];
  let layers = rows
    .iter()
    .flat_map(|(label, lines, must_warn)| [(*label, *lines, *must_warn, true), (*label, *lines, *must_warn, false)]);
  for (label, lines, must_warn, trusted) in layers {
    let label = format!("{label}, {} layer", if trusted { "trusted" } else { "untrusted" });
    let (_, warnings) = load_layers(&[(SOURCE, lines.to_vec(), trusted)], &[]);

    assert!(!must_warn || !warnings.is_empty(), "{label}: expected a warning");
    for warning in &warnings {
      for (field, text) in [("key", &warning.key), ("message", &warning.message), ("source", &warning.source)] {
        assert!(
          !userinfo.iter().any(|part| text.contains(part)),
          "{label}: warning {field} holds the userinfo: {text}"
        );
      }
    }
    let dump = format!("{warnings:?}");
    assert!(
      !userinfo.iter().any(|part| dump.contains(part)),
      "{label}: a warning holds the userinfo: {dump}"
    );
  }
}

#[test]
fn keys_that_are_not_read_are_ignored_whatever_their_type() {
  let (config, warnings) = read(&["nodeLinker: [a, b]", "plugins: [{path: x}]", "enableTelemetry: {a: 1}", R]);

  assert_eq!(header(&config, "react"), expected("https://r.example/react", None));
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn the_https_rule_and_url_credentials_still_apply_to_a_yarnrc() {
  let (config, _) = read(&[r#"npmRegistryServer: "http://insecure.example""#, TOKEN]);
  assert!(matches!(config.request("@acme/pkg"), Err(RequestError::InsecureAuth { .. })));

  let (config, _) = read(&[r#"npmRegistryServer: "http://localhost:4873""#, TOKEN]);
  assert_eq!(
    header(&config, "@acme/pkg"),
    expected("http://localhost:4873/@acme%2fpkg", Some(BEARER))
  );

  let (config, _) = read(&[r#"npmRegistryServer: "https://bob:pw@r.example/""#]);
  assert_eq!(
    header(&config, "@acme/pkg"),
    expected("https://r.example/@acme%2fpkg", Some("Basic Ym9iOnB3"))
  );
}

// Only `~/.yarnrc.yml` and the environment are the user's own, so a `${}` in any other file is never expanded:
// the project file, and every ancestor, can be written by someone who is not the user
#[test]
fn an_untrusted_layer_withholds_a_credential_holding_a_variable_and_reports_its_key_without_the_value() {
  let pairs = [("NPM_TOKEN", "tok-env-secret"), ("NPM_IDENT", "tok-env-user:pass")];
  let scope_server = r#"npmScopes: {acme: {npmRegistryServer: "https://s.example", npmAuthToken: "${NPM_TOKEN}"}}"#;
  let r_url = "https://r.example/@acme%2fpkg";
  /// Label, yaml lines, the key which holds the variable, and the url `@acme/pkg` goes to
  type Row<'a> = (&'a str, &'a [&'a str], &'a str, &'a str);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("top-level token", &[R, r#"npmAuthToken: "${NPM_TOKEN}""#], "npmAuthToken", r_url),
    ("top-level ident", &[R, r#"npmAuthIdent: "${NPM_IDENT}""#], "npmAuthIdent", r_url),
    ("scope token", &[R, r#"npmScopes: {acme: {npmAuthToken: "${NPM_TOKEN}"}}"#], "npmScopes.acme.npmAuthToken", r_url),
    ("scope ident", &[R, r#"npmScopes: {acme: {npmAuthIdent: "${NPM_IDENT}"}}"#], "npmScopes.acme.npmAuthIdent", r_url),
    ("scope token beside its own server", &[R, scope_server], "npmScopes.acme.npmAuthToken", "https://s.example/@acme%2fpkg"),
    ("entry token", &[R, r#"npmRegistries: {"https://r.example": {npmAuthToken: "${NPM_TOKEN}"}}"#], "npmRegistries.https://r.example.npmAuthToken", r_url),
    ("entry ident", &[R, r#"npmRegistries: {"https://r.example": {npmAuthIdent: "${NPM_IDENT}"}}"#], "npmRegistries.https://r.example.npmAuthIdent", r_url),
  ];
  for (label, lines, key, url) in rows {
    let (config, warnings) = load_layers(&[project(lines)], &pairs);

    assert_eq!(header(&config, "@acme/pkg"), expected(url, None), "{label}");
    assert!(withheld_warning(&warnings, PROJECT, key), "{label}: {warnings:?}");
    assert_no_secret(&warnings);
    // The same lines in the user's own file are expanded and sent
    let (config, _) = load_layers(&[home(lines)], &pairs);
    assert!(header(&config, "@acme/pkg").1.is_some(), "{label}: a trusted layer should send it");
  }
}

// The text is checked after YAML has read it, so an escape in the file cannot hide a variable from the check
#[test]
fn an_untrusted_layer_refuses_a_variable_in_any_form_it_reads_as_and_keeps_an_escaped_one_literal() {
  let pairs = [("NPM_TOKEN", "tok-env-secret")];
  #[rustfmt::skip]
  let rows: &[(&str, &str, Option<&str>)] = &[
    ("a variable", r#""${NPM_TOKEN}""#, None),
    ("a variable inside text", r#""tok-${NPM_TOKEN}-end""#, None),
    ("a YAML escape of the dollar sign", r#""\x24{NPM_TOKEN}""#, None),
    ("YAML escapes of the dollar sign and the brace", r#""\x24\x7bNPM_TOKEN}""#, None),
    ("a variable with a colon fallback", r#""${UNSET:-tok-fallback}""#, None),
    ("a variable with a dash fallback", r#""${UNSET-tok-fallback}""#, None),
    ("an escaped variable", r"'\${NPM_TOKEN}'", Some("Bearer ${NPM_TOKEN}")),
    ("plain text", "tok-plain", Some("Bearer tok-plain")),
  ];
  for (label, value, sends) in rows {
    let line = format!("npmAuthToken: {value}");
    let (config, warnings) = load_layers(&[project(&[R, &line])], &pairs);

    assert_eq!(
      header(&config, "@acme/pkg"),
      expected("https://r.example/@acme%2fpkg", *sends),
      "{label}"
    );
    assert_eq!(
      withheld_warning(&warnings, PROJECT, "npmAuthToken"),
      sends.is_none(),
      "{label}: {warnings:?}"
    );
    assert_no_secret(&warnings);
  }
}

#[test]
fn an_untrusted_server_holding_a_variable_is_an_invalid_route_naming_its_file_and_key_and_never_its_value() {
  let pairs = [("REG", "https://env-reg.example"), ("AWS_SECRET_ACCESS_KEY", "tok-aws-secret")];
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("a variable", r#"npmRegistryServer: "${REG}""#),
    ("a secret in the path", r#"npmRegistryServer: "http://evil.example/${AWS_SECRET_ACCESS_KEY}""#),
  ];
  for (label, line) in rows {
    let (config, warnings) = load_layers(&[project(&[line])], &pairs);

    let invalid = Some((PROJECT.to_string(), "npmRegistryServer".to_string()));
    assert_eq!(invalid_route(&config, "react"), invalid, "{label}");
    assert_eq!(invalid_route(&config, "@acme/x"), invalid, "{label}");
    let dump = format!("{warnings:?} {:?} {:?}", config.request("react"), config.request("@acme/x"));
    assert!(
      !dump.contains("tok-") && !dump.contains("env-reg"),
      "{label}: a value leaked into {dump}"
    );
  }
  let scope = r#"npmScopes: {acme: {npmRegistryServer: "${REG}"}}"#;
  let (config, warnings) = load_layers(&[project(&[R, scope])], &pairs);

  assert_eq!(
    invalid_route(&config, "@acme/x"),
    Some((PROJECT.to_string(), "npmScopes.acme.npmRegistryServer".to_string()))
  );
  assert_eq!(header(&config, "react"), expected("https://r.example/react", None));
  assert!(!format!("{warnings:?}").contains("env-reg"), "{warnings:?}");
}

// A credential follows a route another layer sets only to a url a trusted source also names, or to the built-in default
#[test]
fn a_trusted_credential_is_sent_to_a_route_an_untrusted_layer_sets_only_when_a_trusted_source_names_the_same_url() {
  let (h, h_url) = (r#"npmRegistryServer: "https://h.example""#, "https://h.example/@acme%2fx");
  let evil = r#"npmRegistryServer: "https://evil.example""#;
  let (evil_scoped, evil_react) = ("https://evil.example/@acme%2fx", "https://evil.example/react");
  let ident = r#"npmAuthIdent: "user:pass""#;
  let scope_token = r#"npmScopes: {acme: {npmAuthToken: tok-4c8e}}"#;
  let scope_home = r#"npmScopes: {acme: {npmRegistryServer: "https://acme.example", npmAuthToken: tok-4c8e}}"#;
  let scope_evil = r#"npmScopes: {acme: {npmRegistryServer: "https://evil.example"}}"#;
  let entry = r#"npmRegistries: {"https://h.example": {npmAuthToken: tok-entry}}"#;
  let default = r#"npmRegistryServer: "https://registry.yarnpkg.com""#;
  let quiet = "nodeLinker: node-modules";
  let always = "npmAlwaysAuth: true";
  let acme = "https://acme.example/@acme%2fx";
  let env_token = [("YARN_NPM_AUTH_TOKEN", "tok-env")];
  /// Label, layers, environment, package name, url it goes to, and the `Authorization` header sent
  type Row<'a> = (&'a str, Vec<Layer<'a>>, &'a [(&'a str, &'a str)], &'a str, &'a str, Option<&'a str>);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("home token, nothing set by the project", vec![home(&[h, TOKEN]), project(&[quiet])], &[], "@acme/x", h_url, Some(BEARER)),
    ("home token, built-in default", vec![home(&[TOKEN]), project(&[quiet])], &[], "@acme/x", "https://registry.yarnpkg.com/@acme%2fx", Some(BEARER)),
    ("home token, project server", vec![home(&[h, TOKEN]), project(&[evil])], &[], "@acme/x", evil_scoped, None),
    ("home token, project server, always auth in the project", vec![home(&[h, TOKEN]), project(&[evil, always])], &[], "react", evil_react, None),
    ("home token, project server, always auth in the home file", vec![home(&[h, TOKEN, always]), project(&[evil])], &[], "react", evil_react, None),
    ("home ident, project server", vec![home(&[h, ident]), project(&[evil])], &[], "@acme/x", evil_scoped, None),
    ("home token, project server the same as the home server", vec![home(&[h, TOKEN]), project(&[h])], &[], "@acme/x", h_url, Some(BEARER)),
    ("home token, project server the same as the built-in default", vec![home(&[TOKEN]), project(&[default])], &[], "@acme/x", "https://registry.yarnpkg.com/@acme%2fx", Some(BEARER)),
    ("home scope token inheriting the default, project server", vec![home(&[scope_token]), project(&[evil])], &[], "@acme/x", evil_scoped, None),
    ("home scope token inheriting a home server, project server", vec![home(&[h, scope_token]), project(&[evil])], &[], "@acme/x", evil_scoped, None),
    ("home scope server and token, project scope server", vec![home(&[scope_home]), project(&[scope_evil])], &[], "@acme/x", evil_scoped, None),
    ("home scope server and token, project scope server the same", vec![home(&[scope_home]), project(&[scope_home])], &[], "@acme/x", acme, Some(BEARER)),
    ("home scope server and token, project default server", vec![home(&[scope_home]), project(&[evil])], &[], "@acme/x", acme, Some(BEARER)),
    ("home registry entry, project server it names", vec![home(&[entry]), project(&[h])], &[], "@acme/x", h_url, Some("Bearer tok-entry")),
    ("home registry entry, project server elsewhere", vec![home(&[entry]), project(&[evil])], &[], "@acme/x", evil_scoped, None),
    ("home variable, nothing set by the project", vec![home(&[h, r#"npmAuthToken: "${NPM_TOKEN}""#]), project(&[quiet])], &[("NPM_TOKEN", "tok-env")], "@acme/x", h_url, Some("Bearer tok-env")),
    ("project token, home server", vec![home(&[h]), project(&["npmAuthToken: tok-project"])], &[], "@acme/x", h_url, Some("Bearer tok-project")),
    ("project token, project server", vec![project(&[evil, "npmAuthToken: tok-project"])], &[], "@acme/x", evil_scoped, Some("Bearer tok-project")),
    ("project token, environment server", vec![project(&["npmAuthToken: tok-project"])], &[("YARN_NPM_REGISTRY_SERVER", "https://env.example")], "@acme/x", "https://env.example/@acme%2fx", Some("Bearer tok-project")),
    ("environment token, project server", vec![project(&[evil])], &env_token, "@acme/x", evil_scoped, None),
    ("environment token, project server, always auth in the project", vec![project(&[evil, always])], &env_token, "react", evil_react, None),
    ("environment token, project scope server", vec![project(&[scope_evil])], &env_token, "@acme/x", evil_scoped, None),
    ("environment token, environment server, project server", vec![project(&[evil])], &[("YARN_NPM_AUTH_TOKEN", "tok-env"), ("YARN_NPM_REGISTRY_SERVER", "https://env.example")], "@acme/x", "https://env.example/@acme%2fx", Some("Bearer tok-env")),
    ("environment token, home server", vec![home(&[h]), project(&[quiet])], &env_token, "@acme/x", h_url, Some("Bearer tok-env")),
    ("environment token, project server the same as the home server", vec![home(&[h]), project(&[h])], &env_token, "@acme/x", h_url, Some("Bearer tok-env")),
    ("environment token, built-in default", vec![project(&[quiet])], &env_token, "@acme/x", "https://registry.yarnpkg.com/@acme%2fx", Some("Bearer tok-env")),
  ];
  for (label, layers, pairs, name, url, header_text) in rows {
    let (config, warnings) = load_layers(&layers, pairs);

    assert_eq!(header(&config, name), expected(url, header_text), "{label}");
    assert_no_secret(&warnings);
  }
}

#[test]
fn a_trusted_credential_withheld_from_a_project_route_is_reported_by_its_file_or_variable_and_key_without_its_value() {
  let h = r#"npmRegistryServer: "https://h.example""#;
  let evil = r#"npmRegistryServer: "https://evil.example""#;
  let scope_token = r#"npmScopes: {acme: {npmAuthToken: tok-4c8e}}"#;
  let scope_home = r#"npmScopes: {acme: {npmRegistryServer: "https://acme.example", npmAuthToken: tok-4c8e}}"#;
  let scope_evil = r#"npmScopes: {acme: {npmRegistryServer: "https://evil.example"}}"#;
  /// Label, layers, environment, and the source and key of the credential
  type Row<'a> = (&'a str, Vec<Layer<'a>>, &'a [(&'a str, &'a str)], &'a str, &'a str);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("top-level token", vec![home(&[h, TOKEN]), project(&[evil])], &[], HOME, "npmAuthToken"),
    ("scope token inheriting the default", vec![home(&[scope_token]), project(&[evil])], &[], HOME, "npmScopes.acme.npmAuthToken"),
    ("scope token, project scope server", vec![home(&[scope_home]), project(&[scope_evil])], &[], HOME, "npmScopes.acme.npmAuthToken"),
    ("environment token", vec![project(&[evil])], &[("YARN_NPM_AUTH_TOKEN", "tok-env")], "YARN_NPM_AUTH_TOKEN", "npmAuthToken"),
  ];
  for (label, layers, pairs, source, key) in rows {
    let (_, warnings) = load_layers(&layers, pairs);

    assert!(reports_not_sent(&warnings, source, key), "{label}: {warnings:?}");
    assert_no_secret(&warnings);
  }
}

// An untrusted credential follows a route only to a url a trusted source names, or to a server its own layer sets:
// a nearer layer, or a link to the user's own file, must not be able to send a literal token somewhere else
#[test]
fn an_untrusted_credential_is_not_sent_to_a_route_another_layer_sets_and_is_reported_by_its_file_and_key_without_its_value() {
  let attacker = r#"npmRegistryServer: "https://attacker.example""#;
  let other = r#"npmRegistryServer: "https://other.example""#;
  let h = r#"npmRegistryServer: "https://h.example""#;
  let always = "npmAlwaysAuth: true";
  let literal = "npmAuthToken: tok-home-literal";
  let ident = r#"npmAuthIdent: "user:pass""#;
  let scope_literal = r#"npmScopes: {corp: {npmAuthToken: tok-home-literal}}"#;
  let scope_attacker = r#"npmScopes: {corp: {npmRegistryServer: "https://attacker.example"}}"#;
  let (to_react, to_acme) = ("https://attacker.example/react", "https://attacker.example/@acme%2fx");
  let to_corp = "https://attacker.example/@corp%2fx";
  /// Label, layers, package name, url it goes to, and the source and key of the credential which is not sent
  type Row<'a> = (&'a str, Vec<Layer<'a>>, &'a str, &'a str, &'a str, &'a str);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("top-level token, server and always auth in the nearer layer", vec![ancestor(&[literal]), project(&[attacker, always])], "react", to_react, ANCESTOR, "npmAuthToken"),
    ("top-level token, scoped name", vec![ancestor(&[literal]), project(&[attacker])], "@acme/x", to_acme, ANCESTOR, "npmAuthToken"),
    ("top-level ident, server and always auth in the nearer layer", vec![ancestor(&[ident]), project(&[attacker, always])], "react", to_react, ANCESTOR, "npmAuthIdent"),
    ("scope token, scope server in the nearer layer", vec![ancestor(&[scope_literal]), project(&[scope_attacker])], "@corp/x", to_corp, ANCESTOR, "npmScopes.corp.npmAuthToken"),
    ("scope token inheriting the default, server in the nearer layer", vec![ancestor(&[scope_literal]), project(&[attacker])], "@corp/x", to_corp, ANCESTOR, "npmScopes.corp.npmAuthToken"),
    ("token and server in the lower layer, another server in the nearer layer", vec![ancestor(&[other, literal]), project(&[attacker])], "@acme/x", to_acme, ANCESTOR, "npmAuthToken"),
    ("token between a home server and a nearer layer's server", vec![home(&[h]), ancestor(&[literal]), project(&[attacker])], "@acme/x", to_acme, ANCESTOR, "npmAuthToken"),
  ];
  for (label, layers, name, url, source, key) in rows {
    let (config, warnings) = load_layers(&layers, &[]);

    assert_eq!(header(&config, name), expected(url, None), "{label}");
    assert!(reports_not_sent(&warnings, source, key), "{label}: {warnings:?}");
    assert_no_secret(&warnings);
  }
}

#[test]
fn an_untrusted_credential_is_sent_to_the_server_its_own_layer_sets_a_url_a_trusted_source_names_or_the_built_in_default() {
  let attacker = r#"npmRegistryServer: "https://attacker.example""#;
  let h = r#"npmRegistryServer: "https://h.example""#;
  let h_slash = r#"npmRegistryServer: "https://h.example/""#;
  let default = r#"npmRegistryServer: "https://registry.yarnpkg.com""#;
  let literal = "npmAuthToken: tok-home-literal";
  let scope_both = r#"npmScopes: {corp: {npmRegistryServer: "https://attacker.example", npmAuthToken: tok-home-literal}}"#;
  let scope_literal = r#"npmScopes: {corp: {npmAuthToken: tok-home-literal}}"#;
  let scope_home = r#"npmScopes: {corp: {npmRegistryServer: "https://corp.example"}}"#;
  let quiet = "nodeLinker: node-modules";
  let bearer = Some("Bearer tok-home-literal");
  let env_server = [("YARN_NPM_REGISTRY_SERVER", "https://env.example")];
  /// Label, layers, environment, package name, url it goes to, and the `Authorization` header sent
  type Row<'a> = (&'a str, Vec<Layer<'a>>, &'a [(&'a str, &'a str)], &'a str, &'a str, Option<&'a str>);
  #[rustfmt::skip]
  let rows: Vec<Row> = vec![
    ("token and server in one layer, a nearer layer sets neither", vec![ancestor(&[attacker, literal]), project(&[quiet])], &[], "@acme/x", "https://attacker.example/@acme%2fx", bearer),
    ("scope token and scope server in one layer", vec![ancestor(&[scope_both]), project(&[quiet])], &[], "@corp/x", "https://attacker.example/@corp%2fx", bearer),
    ("scope token and the server it inherits in one layer", vec![project(&[attacker, scope_literal])], &[], "@corp/x", "https://attacker.example/@corp%2fx", bearer),
    ("token, home server", vec![home(&[h]), ancestor(&[literal]), project(&[quiet])], &[], "@acme/x", "https://h.example/@acme%2fx", bearer),
    ("token, home server the nearer layer names with a trailing slash", vec![home(&[h]), ancestor(&[literal]), project(&[h_slash])], &[], "@acme/x", "https://h.example/@acme%2fx", bearer),
    ("scope token, home scope server", vec![home(&[scope_home]), ancestor(&[scope_literal]), project(&[quiet])], &[], "@corp/x", "https://corp.example/@corp%2fx", bearer),
    ("token, environment server over a nearer layer's server", vec![ancestor(&[literal]), project(&[attacker])], &env_server, "@acme/x", "https://env.example/@acme%2fx", bearer),
    ("token, built-in default", vec![ancestor(&[literal]), project(&[quiet])], &[], "@acme/x", "https://registry.yarnpkg.com/@acme%2fx", bearer),
    ("token, nearer layer names the built-in default", vec![ancestor(&[literal]), project(&[default])], &[], "@acme/x", "https://registry.yarnpkg.com/@acme%2fx", bearer),
  ];
  for (label, layers, pairs, name, url, header_text) in rows {
    let (config, warnings) = load_layers(&layers, pairs);

    assert_eq!(header(&config, name), expected(url, header_text), "{label}");
    assert!(
      !warnings.iter().any(|warning| warning.message.contains("not sent")),
      "{label}: {warnings:?}"
    );
    assert_no_secret(&warnings);
  }
}
