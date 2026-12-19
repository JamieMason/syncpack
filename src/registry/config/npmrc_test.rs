use {
  crate::{
    config_warning::ConfigWarning,
    env::Env,
    registry::config::{
      AuthEntry, MatchRule, RegistryConfig, Route, ScopeRoute,
      config_test::{env, sent},
      npmrc::{derive, layer, parse, replace_env, route, unescape_env, withhold},
    },
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  std::collections::BTreeMap,
};

const SOURCE: &str = "rc";

fn parsed(text: &str, pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
  let env = env(pairs);
  parse(text)
    .into_iter()
    .map(|(key, value)| (replace_env(&key, &env), replace_env(&value, &env)))
    .collect()
}

fn value_of(text: &str, key: &str) -> Option<String> {
  parsed(text, &[]).get(key).cloned()
}

fn read(text: &str, pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  derive(&[(SOURCE, parsed(text, pairs))])
}

fn entry<'a>(config: &'a RegistryConfig, key: &str) -> Option<&'a AuthEntry> {
  config.auth.iter().find(|entry| entry.key == key)
}

fn sent_for_key(config: &RegistryConfig, key: &str) -> Option<String> {
  entry(config, key).map(|entry| entry.auth.header_text())
}

fn basic(userinfo: &str) -> String {
  format!("Basic {}", STANDARD.encode(userinfo))
}

fn bearer(token: &str) -> String {
  format!("Bearer {token}")
}

/// `(auth, source)` tied to the route itself
fn route_auth(route: &ScopeRoute) -> Option<(String, String)> {
  route.auth.as_ref().map(|(auth, source)| (auth.header_text(), source.clone()))
}

fn url_text(route: &Route) -> Option<String> {
  match route {
    Route::Valid(url) => Some(url.to_string()),
    Route::Invalid { .. } => None,
  }
}

fn invalid(route: &Route) -> Option<(String, String)> {
  match route {
    Route::Valid(_) => None,
    Route::Invalid { source, key } => Some((source.clone(), key.clone())),
  }
}

// ini decoding: https://github.com/npm/ini/blob/v7.0.0/lib/ini.js lines 112-169 (decode) and 230-271 (unsafe)
#[test]
fn ini_decoding_follows_npm_ini() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, Option<&str>)] = &[
    ("plain pair", "a=b", "a", Some("b")),
    ("spaces around the equals sign", "a = b", "a", Some("b")),
    ("tabs around the equals sign", "a\t=\tb", "a", Some("b")),
    ("outer whitespace", "  a  =  b  ", "a", Some("b")),
    ("inner whitespace is kept", "k=a b  c", "k", Some("a b  c")),
    ("only the first equals sign splits", "a=b=c", "a", Some("b=c")),
    ("trailing equals signs are kept", "a=dXNlcjpwYXNzMQ==", "a", Some("dXNlcjpwYXNzMQ==")),
    ("semicolon starts a trailing comment", "a=b ; c", "a", Some("b")),
    ("hash starts a trailing comment", "a=b # c", "a", Some("b")),
    ("hash without a space", "a=b#c", "a", Some("b")),
    ("semicolon without a space", "a=b;c", "a", Some("b")),
    ("escaped semicolon", r"a=x\;y", "a", Some("x;y")),
    ("escaped hash", r"a=x\#y", "a", Some("x#y")),
    ("escaped backslash", r"a=x\\y", "a", Some("x\\y")),
    ("other escapes are kept", r"a=x\qy", "a", Some("x\\qy")),
    ("trailing backslash is kept", "a=1\\", "a", Some("1\\")),
    ("empty value", "a=", "a", Some("")),
    ("double quotes are removed", r#"a="v""#, "a", Some("v")),
    ("double quoted value is json decoded", r#"a="a\nb""#, "a", Some("a\nb")),
    ("double quoted semicolon", r#"a="x;y""#, "a", Some("x;y")),
    ("single quotes are removed", "a='v'", "a", Some("v")),
    ("single quoted hash", "a='x#y'", "a", Some("x#y")),
    ("quote followed by a comment is not quoted", r##"a="v" # c"##, "a", Some("\"v\"")),
    ("undecodable double quoted value keeps its raw text", r#"a="bad\q""#, "a", Some(r#""bad\q""#)),
    ("unbalanced quote is kept", "a=\"x", "a", Some("\"x")),
    ("true is not coerced", "a=true", "a", Some("true")),
    ("quoted number stays text", r#"a="1""#, "a", Some("1")),
    ("last duplicate wins", "a=b\na=c", "a", Some("c")),
    ("semicolon comment lines", "; c\n# o\n  ; indented\na=1", "a", Some("1")),
    ("comment lines are not keys", "; c=1\n# o=2\na=1", "c", None),
    ("blank lines and crlf", "a=1\r\nb=2\r\n\r\nc=3", "c", Some("3")),
    ("crlf leaves no carriage return", "a=1\r\nb=2\r\n", "a", Some("1")),
    ("byte order mark is stripped", "\u{feff}a=1", "a", Some("1")),
    ("byte order mark inside the text is trimmed from a key", "engine-strict=true\n\u{feff}@acme:registry=https://acme.example/\n", "@acme:registry", Some("https://acme.example/")),
    ("trailing byte order mark is trimmed from a value", "a=b\u{feff}", "a", Some("b")),
    ("trailing no-break space is trimmed from a value", "a=b\u{a0}", "a", Some("b")),
    ("trailing next-line character is kept in a value", "//r.example/:_authToken=tok\u{85}", "//r.example/:_authToken", Some("tok\u{85}")),
    ("leading next-line character is kept in a key", "\u{85}@acme:registry=https://acme.example/", "\u{85}@acme:registry", Some("https://acme.example/")),
    ("leading next-line character stops a key being a scope route", "\u{85}@acme:registry=https://acme.example/", "@acme:registry", None),
    ("line starting with equals is skipped", "=x\na=1", "a", Some("1")),
    ("bare word line is ignored", "bare\na=1", "bare", None),
    ("keys before a section are kept", "a=1\n[s]\nb=2", "a", Some("1")),
    ("keys after a section header are ignored", "a=1\n[s]\nb=2", "b", None),
    ("keys after a second section header are ignored", "[s]\nb=2\n[t]\nc=3", "c", None),
  ];
  for (label, text, key, expected) in rows {
    assert_eq!(value_of(text, key).as_deref(), *expected, "{label}: {text:?}");
  }
}

#[test]
fn lines_that_cannot_be_read_are_ignored_and_never_fail_the_parse() {
  let garbage = "\u{0}\u{0}\n=\n==\n[\n[x\n\\\n   \n";
  assert!(parsed(garbage, &[]).is_empty());
  assert_eq!(value_of(&format!("{garbage}a=1"), "a").as_deref(), Some("1"));
}

// env expansion: https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/env-replace.js, applied after the ini decode
#[test]
fn env_expansion_follows_npm_env_replace() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str)] = &[
    ("set variable", "a=${A}", "x"),
    ("unset variable stays literal", "a=${B}", "${B}"),
    ("unset optional variable is empty", "a=${B?}", ""),
    ("empty variable is empty", "a=${E}", ""),
    ("set optional variable", "a=${A?}", "x"),
    ("default syntax is not supported", "a=${A:-d}", "${A:-d}"),
    ("spaces are part of the name", "a=${ A }", "${ A }"),
    ("empty name stays literal", "a=${}", "${}"),
    ("escaped dollar", r"a=\${A}", "${A}"),
    ("ini unescapes a double backslash first", r"a=\\${A}", "${A}"),
    ("three backslashes", r"a=\\\${A}", "\\x"),
    ("four backslashes", r"a=\\\\${A}", "\\x"),
    ("dollar before an expansion", "a=$${A}", "$x"),
    ("adjacent expansions", "a=${A}${A}", "xx"),
    ("expansion inside text", "a=x-${A}-y", "x-x-y"),
    ("quoted value", r#"a="${A}""#, "x"),
    ("two escaped expansions", r"a=\${A}\${A}", "${A}${A}"),
    ("expanded text is not expanded again", "a=${NESTED}", "${A}"),
    ("hash in a variable survives", "a=${P}", "a#b"),
    ("hash in a variable survives a trailing comment", "a=${P} # c", "a#b"),
  ];
  let pairs = [("A", "x"), ("E", ""), ("NESTED", "${A}"), ("P", "a#b")];
  for (label, text, expected) in rows {
    assert_eq!(
      parsed(text, &pairs).get("a").map(String::as_str),
      Some(*expected),
      "{label}: {text:?}"
    );
  }
}

// npm's env-replace tests `env[name] !== undefined`, so an empty value is a value on Windows too
#[test]
fn empty_variable_on_windows_expands_to_empty_so_no_auth_is_sent() {
  let env = Env::from_pairs("windows", [("t", "")]);
  let map: BTreeMap<_, _> = parse("//r.example/:_authToken=${T}\n")
    .into_iter()
    .map(|(key, value)| (key, replace_env(&value, &env)))
    .collect();
  assert_eq!(map.get("//r.example/:_authToken").map(String::as_str), Some(""));

  let (config, _) = derive(&[(SOURCE, map)]);
  assert!(config.auth.is_empty(), "{:?}", config.auth);
}

#[test]
fn env_vars_are_expanded_in_keys_as_well_as_values() {
  let pairs = [("A", "x")];
  assert_eq!(parsed("${A}=1\nk${B?}j=2", &pairs).get("x").map(String::as_str), Some("1"));
  assert_eq!(parsed("k${B?}j=2", &pairs).get("kj").map(String::as_str), Some("2"));
}

#[test]
fn project_id_in_an_auth_key_is_expanded_so_the_token_matches_its_registry() {
  let text = "//gitlab.example.com/api/v4/projects/${CI_PROJECT_ID}/packages/npm/:_authToken=${CI_JOB_TOKEN}\n\
              @scope:registry=https://gitlab.example.com/api/v4/projects/${CI_PROJECT_ID}/packages/npm/\n";
  let (config, warnings) = read(text, &[("CI_PROJECT_ID", "123"), ("CI_JOB_TOKEN", "tok")]);

  let key = "//gitlab.example.com/api/v4/projects/123/packages/npm/";
  let found = entry(&config, key).expect("expanded key should have an entry");
  assert_eq!(found.auth.header_text(), "Bearer tok");
  assert_eq!(found.rule, MatchRule::Prefix);
  assert_eq!(found.source, SOURCE);
  assert_eq!(
    url_text(&config.scopes["@scope"].route),
    Some("https://gitlab.example.com/api/v4/projects/123/packages/npm/".to_string())
  );
  assert_eq!(
    sent(&config, "@scope/pkg"),
    (
      "https://gitlab.example.com/api/v4/projects/123/packages/npm/@scope%2fpkg".to_string(),
      Some(("Bearer tok".to_string(), SOURCE.to_string()))
    )
  );
  assert!(warnings.is_empty());
}

#[test]
fn auth_keys_stay_literal_when_expansion_is_off() {
  let text = "//gitlab.example.com/api/v4/projects/${CI_PROJECT_ID}/packages/npm/:_authToken=${CI_JOB_TOKEN}";
  let layers = [(SOURCE, parse(text))];
  let (config, _) = derive(&layers);

  assert_eq!(config.auth.len(), 1);
  assert_eq!(
    sent_for_key(&config, "//gitlab.example.com/api/v4/projects/${CI_PROJECT_ID}/packages/npm/"),
    Some("Bearer ${CI_JOB_TOKEN}".to_string())
  );
}

#[test]
fn auth_key_with_a_port_keeps_its_port_and_path() {
  let (config, _) = read("//r.example:8443/npm/:_authToken=tok", &[]);
  assert_eq!(sent_for_key(&config, "//r.example:8443/npm/"), Some("Bearer tok".to_string()));
  assert_eq!(config.auth.len(), 1);
}

#[test]
fn auth_token_is_sent_as_a_bearer_prefix_entry_from_its_source() {
  let (config, warnings) = read("//r.example/:_authToken=tok", &[]);
  let found = entry(&config, "//r.example/").expect("token entry");
  assert_eq!(found.auth.header_text(), "Bearer tok");
  assert_eq!(found.rule, MatchRule::Prefix);
  assert_eq!(found.source, SOURCE);
  assert!(warnings.is_empty());
}

#[test]
fn auth_is_kept_as_written_and_always_auth_is_ignored_without_a_warning() {
  let text = "//artifactory.example.com/artifactory/api/npm/npm-repo/:_auth=dXNlcjpwYXNzMQ==\n\
              always-auth=true\n\
              //artifactory.example.com/artifactory/api/npm/npm-repo/:always-auth=true\n";
  let (config, warnings) = read(text, &[]);

  assert_eq!(config.auth.len(), 1);
  assert_eq!(
    sent_for_key(&config, "//artifactory.example.com/artifactory/api/npm/npm-repo/"),
    Some("Basic dXNlcjpwYXNzMQ==".to_string())
  );
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn spaces_tabs_and_crlf_around_auth_lines_parse_like_the_compact_form() {
  let bearer = Some("Bearer tok".to_string());
  let basic = Some("Basic Ym9iOnNlY3JldA==".to_string());
  #[rustfmt::skip]
  let rows: &[(&str, &str, &Option<String>)] = &[
    ("compact token", "//r.example/:_authToken=tok", &bearer),
    ("spaced token", "//r.example/:_authToken = tok", &bearer),
    ("tabbed token with crlf", "//r.example/:_authToken\t=\ttok\r\n", &bearer),
    ("indented and padded token", "  //r.example/:_authToken  =  tok  ", &bearer),
    ("token between crlf lines", "//r.example/:always-auth = true\r\n//r.example/:_authToken = tok\r\n", &bearer),
    ("compact basic", "//r.example/:username=bob\n//r.example/:_password=c2VjcmV0", &basic),
    ("spaced basic with crlf", "//r.example/:username = bob\r\n//r.example/:_password = c2VjcmV0\r\n", &basic),
    ("tabbed basic", "//r.example/:username\t=\tbob\n//r.example/:_password\t=\tc2VjcmV0\n", &basic),
  ];
  for (label, text, expected) in rows {
    let (config, _) = read(text, &[]);
    assert_eq!(&sent_for_key(&config, "//r.example/"), *expected, "{label}: {text:?}");
  }
}

// token, then _auth, then username with _password: https://github.com/npm/npm-registry-fetch/blob/v20.0.2/lib/auth.js lines 160-168
#[test]
fn one_credential_wins_per_key_in_the_order_token_then_auth_then_username_and_password() {
  let user = "//r.example/:username=bob\n//r.example/:_password=c2VjcmV0\n";
  #[rustfmt::skip]
  let rows: &[(&str, String, &str)] = &[
    ("token beats everything", format!("//r.example/:_auth=QUJD\n{user}//r.example/:_authToken=tok"), "Bearer tok"),
    ("_auth beats username and password", format!("{user}//r.example/:_auth=QUJD"), "Basic QUJD"),
    ("username and password alone", user.to_string(), "Basic Ym9iOnNlY3JldA=="),
    ("empty token falls through to _auth", "//r.example/:_authToken=\n//r.example/:_auth=QUJD".to_string(), "Basic QUJD"),
    ("empty _auth falls through to username and password", format!("//r.example/:_auth=\n{user}"), "Basic Ym9iOnNlY3JldA=="),
  ];
  for (label, text, expected) in rows {
    let (config, _) = read(text, &[]);
    assert_eq!(sent_for_key(&config, "//r.example/").as_deref(), Some(*expected), "{label}");
    assert_eq!(config.auth.len(), 1, "{label}");
  }
}

#[test]
fn password_is_decoded_from_base64_before_the_basic_credential_is_built() {
  // base64("bob:secret"), not base64("bob:c2VjcmV0")
  let text = "//r.example/:username=bob\n//r.example/:_password=c2VjcmV0";
  let (config, _) = read(text, &[]);
  assert_eq!(sent_for_key(&config, "//r.example/"), Some("Basic Ym9iOnNlY3JldA==".to_string()));
  assert_ne!(sent_for_key(&config, "//r.example/"), Some("Basic Ym9iOmMyVmpjbVYw".to_string()));
}

#[test]
fn password_decoding_accepts_padded_and_unpadded_base64() {
  for password in ["c2VjcmV0cA", "c2VjcmV0cA=="] {
    let text = format!("//r.example/:username=bob\n//r.example/:_password={password}");
    let (config, _) = read(&text, &[]);
    assert_eq!(
      sent_for_key(&config, "//r.example/"),
      Some("Basic Ym9iOnNlY3JldHA=".to_string()),
      "{password}"
    );
  }
}

#[test]
fn username_alone_or_password_alone_gives_no_auth() {
  for text in ["//r.example/:username=bob", "//r.example/:_password=c2VjcmV0"] {
    let (config, _) = read(text, &[]);
    assert!(config.auth.is_empty(), "{text}");
  }
}

#[test]
fn undecodable_password_skips_that_basic_entry_and_warns_without_the_value() {
  let text = "//r.example/:username=bob\n//r.example/:_password=n0t*base64!\n//other.example/:_authToken=tok";
  let (config, warnings) = read(text, &[]);

  assert_eq!(sent_for_key(&config, "//r.example/"), None);
  assert_eq!(sent_for_key(&config, "//other.example/"), Some("Bearer tok".to_string()));
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0].source, SOURCE);
  assert_eq!(warnings[0].key, "_password");
  assert!(!format!("{:?} {}", warnings[0], warnings[0].message).contains("n0t*base64!"));
}

#[test]
fn undecodable_password_warning_never_holds_a_value_expanded_into_its_auth_key() {
  let text = "//${AWS_SECRET_ACCESS_KEY}/:username=x\n//${AWS_SECRET_ACCESS_KEY}/:_password=!";
  let (config, warnings) = read(text, &[("AWS_SECRET_ACCESS_KEY", "npm_SECRETVALUE")]);

  assert!(config.auth.is_empty());
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  let warning = &warnings[0];
  for text in [&warning.key, &warning.message, &warning.source, &format!("{warning:?}")] {
    assert!(!text.contains("npm_SECRETVALUE"), "value leaked into {text}");
  }
  assert_eq!(warning.source, SOURCE);
  assert_eq!(warning.key, "_password");
}

#[test]
fn unscoped_credentials_are_never_sent_and_warn_that_they_need_a_registry_prefix() {
  let text = "_authToken=s3cr3t-token\n_auth=s3cr3t-basic\nusername=s3cr3t-user\n_password=s3cr3t-pass\nalways-auth=true\n";
  let (config, warnings) = read(text, &[]);

  assert!(config.auth.is_empty());
  let mut keys: Vec<&str> = warnings.iter().map(|warning| warning.key.as_str()).collect();
  keys.sort();
  assert_eq!(keys, vec!["_auth", "_authToken", "_password", "username"]);
  for warning in &warnings {
    assert_eq!(warning.source, SOURCE);
    assert!(warning.message.contains("prefixed"), "{}", warning.message);
  }
  let dump = format!("{warnings:?}");
  assert!(!dump.contains("s3cr3t"), "value leaked into {dump}");
}

#[test]
fn credentials_whose_key_does_not_start_with_a_registry_are_ignored_without_a_warning() {
  let text = "@acme:_authToken=tok\nhttps://r.example/:username=bob\nhttps://r.example/:_password=n0t*base64!\n";
  let (config, warnings) = read(text, &[]);

  assert!(config.auth.is_empty());
  assert!(warnings.is_empty(), "{warnings:?}");
  assert_eq!(sent(&config, "react"), ("https://registry.npmjs.org/react".to_string(), None));
}

#[test]
fn registry_keys_become_the_default_route_and_scope_routes_keyed_with_their_at_sign() {
  let (config, warnings) = read("registry=https://r.example/npm/\n@acme:registry=https://acme.example/", &[]);

  assert_eq!(url_text(&config.default.route), Some("https://r.example/npm/".to_string()));
  assert_eq!(url_text(&config.scopes["@acme"].route), Some("https://acme.example/".to_string()));
  assert!(config.scopes["@acme"].auth.is_none());
  assert!(config.default.auth.is_none());
  assert_eq!(config.scopes.len(), 1);
  assert!(config.auth.is_empty());
  assert!(warnings.is_empty());
}

#[test]
fn registry_keys_without_a_usable_url_become_invalid_routes_not_errors() {
  let (config, _) = read("registry=not a url", &[]);
  assert_eq!(invalid(&config.default.route), Some((SOURCE.to_string(), "registry".to_string())));

  let (config, _) = read("registry=${UNSET}", &[]);
  assert_eq!(invalid(&config.default.route), Some((SOURCE.to_string(), "registry".to_string())));

  let (config, _) = read("@s:registry=ftp://x", &[]);
  assert_eq!(
    invalid(&config.scopes["@s"].route),
    Some((SOURCE.to_string(), "@s:registry".to_string()))
  );
  assert_eq!(url_text(&config.default.route), Some("https://registry.npmjs.org/".to_string()));
}

#[test]
fn empty_registry_values_leave_the_default_route_alone() {
  let (config, _) = read("registry=\n@s:registry=", &[]);
  assert_eq!(url_text(&config.default.route), Some("https://registry.npmjs.org/".to_string()));
  assert!(config.scopes.is_empty());
}

#[test]
fn credentials_in_the_default_registry_url_attach_to_the_default_route_and_never_become_a_key_entry() {
  let (config, _) = read("registry=https://bob:pw@r.example/npm/", &[]);

  assert_eq!(url_text(&config.default.route), Some("https://r.example/npm/".to_string()));
  assert_eq!(route_auth(&config.default), Some((basic("bob:pw"), SOURCE.to_string())));
  assert!(config.auth.is_empty());
}

#[test]
fn credentials_in_a_scope_registry_url_attach_to_that_scope_and_never_become_a_key_entry() {
  let (config, _) = read("@s:registry=https://bob:pw@s.example:8443/x/", &[]);

  assert_eq!(url_text(&config.scopes["@s"].route), Some("https://s.example:8443/x/".to_string()));
  assert_eq!(route_auth(&config.scopes["@s"]), Some((basic("bob:pw"), SOURCE.to_string())));
  assert!(config.default.auth.is_none());
  assert!(config.auth.is_empty());
}

/// Each row is (package, url it is fetched from, auth it is sent from `SOURCE`)
fn assert_requests(text: &str, rows: &[(&str, &str, Option<String>)]) {
  let (config, _) = read(text, &[]);
  for (name, url, auth) in rows {
    let expected = (url.to_string(), auth.clone().map(|auth| (auth, SOURCE.to_string())));
    assert_eq!(sent(&config, name), expected, "{name}");
  }
}

#[test]
fn scope_credentials_are_not_sent_to_the_default_registry_on_the_same_host() {
  assert_requests(
    "registry=https://r.example/npm/\n@s:registry=https://bob:pw@r.example/",
    &[
      ("pkg", "https://r.example/npm/pkg", None),
      ("@s/x", "https://r.example/@s%2fx", Some(basic("bob:pw"))),
    ],
  );
}

#[test]
fn scopes_on_one_host_each_keep_the_credentials_from_their_own_registry_url() {
  assert_requests(
    "@a:registry=https://alice:1@r.example/\n@b:registry=https://bob:2@r.example/",
    &[
      ("@a/x", "https://r.example/@a%2fx", Some(basic("alice:1"))),
      ("@b/x", "https://r.example/@b%2fx", Some(basic("bob:2"))),
    ],
  );
}

#[test]
fn default_and_scope_on_one_host_each_keep_the_credentials_from_their_own_registry_url() {
  assert_requests(
    "registry=https://dflt:pw@r.example/\n@s:registry=https://scope:pw@r.example/",
    &[
      ("pkg", "https://r.example/pkg", Some(basic("dflt:pw"))),
      ("@other/x", "https://r.example/@other%2fx", Some(basic("dflt:pw"))),
      ("@s/x", "https://r.example/@s%2fx", Some(basic("scope:pw"))),
    ],
  );
}

#[test]
fn scope_without_credentials_on_the_default_host_does_not_get_the_default_credentials() {
  assert_requests(
    "registry=https://dflt:pw@r.example/\n@s:registry=https://r.example/s/",
    &[
      ("pkg", "https://r.example/pkg", Some(basic("dflt:pw"))),
      ("@s/x", "https://r.example/s/@s%2fx", None),
    ],
  );
}

#[test]
fn default_registry_credentials_do_not_follow_jsr_packages_to_the_jsr_registry() {
  assert_requests(
    "registry=https://u:p@registry.npmjs.org/",
    &[
      ("@jsr/x", "https://npm.jsr.io/@jsr%2fx", None),
      ("react", "https://registry.npmjs.org/react", Some(basic("u:p"))),
    ],
  );
}

#[test]
fn custom_default_registry_credentials_do_not_follow_jsr_packages_to_the_jsr_registry() {
  assert_requests(
    "registry=https://u:p@mirror.example/\n//mirror.example/:_authToken=T",
    &[
      ("@jsr/x", "https://npm.jsr.io/@jsr%2fx", None),
      ("react", "https://mirror.example/react", Some(basic("u:p"))),
    ],
  );
}

#[test]
fn key_line_serves_every_package_on_its_host_when_no_route_has_credentials() {
  assert_requests(
    "registry=https://r.example/\n@s:registry=https://r.example/s/\n//r.example/:_authToken=T",
    &[
      ("pkg", "https://r.example/pkg", Some(bearer("T"))),
      ("@s/x", "https://r.example/s/@s%2fx", Some(bearer("T"))),
    ],
  );
}

#[test]
fn route_credentials_win_over_a_key_line_for_the_packages_on_that_route_only() {
  assert_requests(
    "registry=https://dflt:pw@r.example/\n@s:registry=https://bob:pw@r.example/\n@t:registry=https://r.example/t/\n//r.example/:_authToken=T",
    &[
      ("pkg", "https://r.example/pkg", Some(basic("dflt:pw"))),
      ("@s/x", "https://r.example/@s%2fx", Some(basic("bob:pw"))),
      ("@t/x", "https://r.example/t/@t%2fx", Some(bearer("T"))),
    ],
  );
}

/// The keys `withhold` keeps from `text` read with no expansion, its warnings, and the `(prefix, source)` pairs it records
fn withheld_from(text: &str) -> (Vec<String>, Vec<ConfigWarning>, Vec<(String, String)>) {
  let (mut warnings, mut withheld) = (vec![], vec![]);
  let kept = withhold(parse(text), SOURCE, Some, &mut warnings, &mut withheld);
  (kept.into_keys().collect(), warnings, withheld)
}

#[test]
fn withhold_drops_a_credential_holding_a_placeholder_and_records_its_prefix_and_a_warning() {
  /// Label, the file, the key dropped, its recorded prefix, and text no warning may hold
  type Row<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a str);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("a token", "//h.example/:_authToken=${TOK_VAR}", "//h.example/:_authToken", Some("//h.example/"), "TOK_VAR"),
    ("an _auth value", "//h.example/:_auth=${TOK_VAR}", "//h.example/:_auth", Some("//h.example/"), "TOK_VAR"),
    ("a username", "//h.example/:username=${TOK_VAR}", "//h.example/:username", Some("//h.example/"), "TOK_VAR"),
    ("a password", "//h.example/:_password=${TOK_VAR}", "//h.example/:_password", Some("//h.example/"), "TOK_VAR"),
    ("a quoted placeholder", r#"//h.example/:_authToken="${TOK_VAR}""#, "//h.example/:_authToken", Some("//h.example/"), "TOK_VAR"),
    ("a placeholder beside text", "//h.example/:_authToken=Bearer ${TOK_VAR}", "//h.example/:_authToken", Some("//h.example/"), "TOK_VAR"),
    ("a path in the prefix", "//h.example/npm/:_authToken=${TOK_VAR}", "//h.example/npm/:_authToken", Some("//h.example/npm/"), "TOK_VAR"),
    ("a placeholder in the key", "//${HOST}/npm/:_authToken=lit-secret", "//${HOST}/npm/:_authToken", Some("//${HOST}/npm/"), "lit-secret"),
    ("a bare token has no prefix to record", "_authToken=${TOK_VAR}", "_authToken", None, "TOK_VAR"),
    ("a bare password has no prefix to record", "_password=${TOK_VAR}", "_password", None, "TOK_VAR"),
  ];
  for (label, text, key, prefix, secret) in rows {
    let (kept, warnings, withheld) = withheld_from(text);

    assert!(kept.is_empty(), "{label}: {kept:?}");
    let recorded: Vec<(String, String)> = prefix.iter().map(|prefix| (prefix.to_string(), SOURCE.to_string())).collect();
    assert_eq!(withheld, recorded, "{label}");
    assert_eq!(warnings.len(), 1, "{label}: {warnings:?}");
    assert_eq!((warnings[0].source.as_str(), warnings[0].key.as_str()), (SOURCE, *key), "{label}");
    let dump = format!("{warnings:?}");
    assert!(!dump.contains(secret), "{label}: a warning holds {secret}: {dump}");
  }
}

#[test]
fn withhold_keeps_literal_credentials_and_keys_which_are_not_credentials() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &[&str])] = &[
    ("a literal token", "//h.example/:_authToken=lit-tok", &["//h.example/:_authToken"]),
    ("a literal bare token", "_authToken=lit-tok", &["_authToken"]),
    ("a registry which holds a placeholder", "registry=${REG}", &["registry"]),
    ("a scope registry which holds a placeholder", "@s:registry=https://r.example/${ID}/", &["@s:registry"]),
    ("a key which is not a credential", "email=${MAIL}", &["email"]),
    ("an escaped placeholder is literal text", r"//h.example/:_authToken=\${TOK}", &["//h.example/:_authToken"]),
    ("a placeholder without a closing brace", "//h.example/:_authToken=${TOK", &["//h.example/:_authToken"]),
    ("an empty placeholder", "//h.example/:_authToken=${}", &["//h.example/:_authToken"]),
  ];
  for (label, text, keys) in rows {
    let (kept, warnings, withheld) = withheld_from(text);

    assert_eq!(kept, *keys, "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
    assert!(withheld.is_empty(), "{label}: {withheld:?}");
  }
}

#[test]
fn withhold_drops_only_the_credentials_which_hold_a_placeholder_and_records_the_prefix_normalise_gives() {
  let text =
    "registry=https://h.example/\n//h.example/:_authToken=${TOK}\n//other.example/:_authToken=lit\n//third.example/:_password=${PW}\n";
  let (mut warnings, mut withheld) = (vec![], vec![]);

  let kept = withhold(
    parse(text),
    "project-rc",
    |key| key.strip_prefix("//").map(|rest| format!("//normalised/{rest}")),
    &mut warnings,
    &mut withheld,
  );

  assert_eq!(kept.keys().collect::<Vec<_>>(), ["//other.example/:_authToken", "registry"]);
  assert_eq!(
    withheld,
    [
      ("//normalised/h.example/".to_string(), "project-rc".to_string()),
      ("//normalised/third.example/".to_string(), "project-rc".to_string()),
    ]
  );
  let warned: Vec<_> = warnings
    .iter()
    .map(|warning| (warning.source.as_str(), warning.key.as_str()))
    .collect();
  assert_eq!(
    warned,
    [
      ("project-rc", "//h.example/:_authToken"),
      ("project-rc", "//third.example/:_password")
    ]
  );

  let (mut warnings, mut withheld) = (vec![], vec![]);
  let kept = withhold(parse(text), "project-rc", |_| None, &mut warnings, &mut withheld);
  assert_eq!(kept.keys().collect::<Vec<_>>(), ["//other.example/:_authToken", "registry"]);
  assert!(
    withheld.is_empty(),
    "a key normalise gives nothing for records no prefix: {withheld:?}"
  );
  assert_eq!(warnings.len(), 2, "{warnings:?}");
}

#[test]
fn a_trusted_layer_drops_a_credential_whose_variable_is_unset_and_warns_naming_the_variable() {
  let (mut warnings, mut withheld) = (vec![], vec![]);

  let kept = layer(
    "//h.example/:_authToken=${NPM_TOKEN}",
    &env(&[]),
    true,
    SOURCE,
    Some,
    &mut warnings,
    &mut withheld,
  );

  assert!(kept.is_empty(), "{kept:?}");
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(
    (warnings[0].source.as_str(), warnings[0].key.as_str()),
    (SOURCE, "//h.example/:_authToken")
  );
  assert!(warnings[0].message.contains("NPM_TOKEN"), "{warnings:?}");
  assert!(withheld.is_empty(), "{withheld:?}");

  let kept = layer(
    "registry=${UNSET}\n//h.example/:_authToken=\\${NPM_TOKEN}",
    &env(&[]),
    true,
    SOURCE,
    Some,
    &mut vec![],
    &mut vec![],
  );

  assert_eq!(kept.len(), 2, "an escaped placeholder and a non-credential key stay: {kept:?}");
}

#[test]
fn unescape_env_halves_an_odd_run_of_backslashes_before_a_placeholder_in_keys_and_values() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str)] = &[
    ("one backslash", r"\${A}", "${A}"),
    ("three backslashes", r"\\\${A}", r"\${A}"),
    ("five backslashes", r"\\\\\${A}", r"\\${A}"),
    ("an odd run before an optional placeholder", r"\${A?}", "${A?}"),
    ("an odd run inside text", r"x-\${A}-y", "x-${A}-y"),
    ("each placeholder by its own run", r"\${A}\\${B}\\\${C}", r"${A}\\${B}\${C}"),
  ];
  for (label, text, expected) in rows {
    let as_value = unescape_env(BTreeMap::from([("k".to_string(), text.to_string())]));
    let as_key = unescape_env(BTreeMap::from([(text.to_string(), "v".to_string())]));

    assert_eq!(
      as_value,
      BTreeMap::from([("k".to_string(), expected.to_string())]),
      "{label}, as a value"
    );
    assert_eq!(
      as_key,
      BTreeMap::from([(expected.to_string(), "v".to_string())]),
      "{label}, as a key"
    );
  }
}

#[test]
fn unescape_env_leaves_an_even_run_and_text_without_a_complete_placeholder_unchanged() {
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("no backslash", "${A}"),
    ("two backslashes", r"\\${A}"),
    ("four backslashes", r"\\\\${A}"),
    ("no placeholder", "plain text"),
    ("backslashes and no placeholder", r"a\\b\c"),
    ("a dollar name without braces", "$A"),
    ("a placeholder without a closing brace", "${A"),
    ("an odd run before a placeholder without a closing brace", r"\${A"),
    ("an empty placeholder", r"\${}"),
    ("an empty value", ""),
  ];
  for (label, text) in rows {
    let as_value = unescape_env(BTreeMap::from([("k".to_string(), text.to_string())]));
    let as_key = unescape_env(BTreeMap::from([(text.to_string(), "v".to_string())]));

    assert_eq!(
      as_value,
      BTreeMap::from([("k".to_string(), text.to_string())]),
      "{label}, as a value"
    );
    assert_eq!(as_key, BTreeMap::from([(text.to_string(), "v".to_string())]), "{label}, as a key");
  }
}

#[test]
fn route_makes_a_url_holding_a_placeholder_invalid_naming_its_source_and_key() {
  #[rustfmt::skip]
  let rows: &[(&str, &str)] = &[
    ("the whole url", "${REG}"),
    ("the host", "https://${HOST}.example/"),
    ("the path", "https://r.example/${ID}/"),
    ("the credentials", "https://user:${TOK}@r.example/"),
    ("an optional placeholder", "https://r.example/${ID?}/"),
    ("an even run of backslashes before it", r"https://r.example/\\${ID}/"),
  ];
  for (label, text) in rows {
    let (found, auth) = route(text, "project-rc", "@s:registry");

    assert_eq!(
      invalid(&found),
      Some(("project-rc".to_string(), "@s:registry".to_string())),
      "{label}"
    );
    assert!(auth.is_none(), "{label}");
  }
}

#[test]
fn route_accepts_a_url_without_a_placeholder_with_the_credentials_it_holds() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, Option<&str>, Option<String>)] = &[
    ("a plain url", "https://r.example/npm/", Some("https://r.example/npm/"), None),
    ("a url with credentials", "https://u:p@r.example/", Some("https://r.example/"), Some(basic("u:p"))),
    ("braces without a dollar", "https://r.example/{id}/", Some("https://r.example/%7Bid%7D/"), None),
    ("a dollar without braces", "https://r.example/$ID/", Some("https://r.example/$ID/"), None),
  ];
  for (label, text, url, header) in rows {
    let (found, auth) = route(text, "project-rc", "registry");

    assert_eq!(url_text(&found).as_deref(), *url, "{label}");
    assert_eq!(auth.map(|auth| auth.header_text()), *header, "{label}");
  }
  let (found, _) = route("https://r.example/\\${ID}/", "project-rc", "registry");
  assert!(invalid(&found).is_none(), "an escaped placeholder is literal text");
}

mod lists {
  use crate::registry::config::npmrc::parse_lists;

  fn list_of(text: &str, key: &str) -> Option<Vec<String>> {
    parse_lists(text).get(key).cloned()
  }

  fn strings(items: &[&str]) -> Option<Vec<String>> {
    Some(items.iter().map(|s| s.to_string()).collect())
  }

  #[test]
  fn bracket_keys_collect_every_value_in_order() {
    assert_eq!(list_of("k[]=a\nk[]=b\nk[]=c\n", "k"), strings(&["a", "b", "c"]));
  }

  #[test]
  fn a_repeated_plain_key_keeps_the_last_value() {
    assert_eq!(list_of("k=a\nk=b\n", "k"), strings(&["b"]));
  }

  #[test]
  fn a_plain_key_then_bracket_keys_form_one_list() {
    assert_eq!(list_of("k=a\nk[]=b\n", "k"), strings(&["a", "b"]));
  }

  #[test]
  fn bracket_keys_then_a_plain_key_form_one_list() {
    assert_eq!(list_of("k[]=a\nk=b\n", "k"), strings(&["a", "b"]));
  }

  #[test]
  fn an_absent_key_has_no_list() {
    assert_eq!(list_of("other[]=a\n", "k"), None);
  }
}
