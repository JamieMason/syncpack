use crate::{
  env::Env,
  registry::config::{
    ConfigWarning, RegistryConfig, RequestError,
    config_test::{BERRY_MARKER, env},
    yarnrc::{derive as derive_with_trust, expand},
  },
};

// Comments cite the Yarn source as {Y}/..., where {Y} is
// https://github.com/yarnpkg/berry/blob/62edcb0e2f62c93b7b2ec2ef6a79edeaf2e06b3c/packages

const SOURCE: &str = "rc";

const MAIN: &str = r#"npmRegistryServer: "https://main.example""#;
const R: &str = r#"npmRegistryServer: "https://r.example""#;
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

fn layered(layers: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  derive(layers, &env(&[])).expect("layers should derive")
}

const PROJECT: &str = "project";

/// A layer's source, yaml lines, and whether it is trusted
type Layer<'a> = (&'a str, Vec<&'a str>, bool);

/// Any other `.yarnrc.yml`: the working directory's or an ancestor's
fn project<'a>(lines: &[&'a str]) -> Layer<'a> {
  (PROJECT, lines.to_vec(), false)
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

#[test]
fn keys_that_are_not_read_are_ignored_whatever_their_type() {
  let (config, warnings) = read(&["nodeLinker: [a, b]", "plugins: [{path: x}]", "enableTelemetry: {a: 1}", R]);

  assert_eq!(header(&config, "react"), expected("https://r.example/react", None));
  assert!(warnings.is_empty(), "{warnings:?}");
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
