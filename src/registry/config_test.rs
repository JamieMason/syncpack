use {
  crate::{
    env::Env,
    registry::config::{Auth, AuthEntry, MatchRule, RegistryConfig, RequestError, Route, ScopeRoute},
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  reqwest::Url,
};

fn url(text: &str) -> Url {
  Url::parse(text).expect("test url should parse")
}

fn bearer(token: &str) -> Auth {
  Auth::Bearer(token.to_string())
}

fn entry(key: &str, rule: MatchRule, token: &str, source: &str) -> AuthEntry {
  AuthEntry {
    key: key.to_string(),
    rule,
    auth: bearer(token),
    source: source.to_string(),
  }
}

/// `auth` is (token, source).
fn scope_to(registry: &str, auth: Option<(&str, &str)>) -> ScopeRoute {
  ScopeRoute {
    route: Route::Valid(url(registry)),
    auth: auth.map(|(token, source)| (bearer(token), source.to_string())),
  }
}

fn config(default: &str, entries: Vec<AuthEntry>) -> RegistryConfig {
  RegistryConfig {
    default: scope_to(default, None),
    auth: entries,
    ..Default::default()
  }
}

fn prefix(registry: &str, key: &str) -> RegistryConfig {
  config(registry, vec![entry(key, MatchRule::Prefix, "tok", "hit")])
}

fn exact(registry: &str, key: &str) -> RegistryConfig {
  config(registry, vec![entry(key, MatchRule::Exact, "tok", "hit")])
}

fn resolved(config: &RegistryConfig, name: &str) -> String {
  config.resolve(name).expect("name should resolve to a url").to_string()
}

/// (token text, source) of the auth `auth_for` picks for the resolved url.
fn auth_hit(config: &RegistryConfig, name: &str) -> Option<(String, String)> {
  let url = config.resolve(name).expect("name should resolve to a url");
  config.auth_for(name, &url).map(|(auth, source)| {
    let (Auth::Bearer(token) | Auth::Basic(token)) = auth;
    (token.clone(), source.to_string())
  })
}

#[test]
fn default_config_keeps_todays_urls_and_sends_no_auth() {
  let config = RegistryConfig::default();
  let rows = [
    ("react", "https://registry.npmjs.org/react"),
    ("lodash.merge", "https://registry.npmjs.org/lodash.merge"),
    ("Mixed_Case", "https://registry.npmjs.org/Mixed_Case"),
    ("@lit-labs/ssr", "https://registry.npmjs.org/@lit-labs%2fssr"),
    ("@types/node", "https://registry.npmjs.org/@types%2fnode"),
    ("@jsr/luca__cases", "https://npm.jsr.io/@jsr%2fluca__cases"),
    ("@jsr/std__fmt", "https://npm.jsr.io/@jsr%2fstd__fmt"),
  ];
  for (name, expected) in rows {
    assert_eq!(resolved(&config, name), expected, "{name}");
    assert!(auth_hit(&config, name).is_none(), "{name} should have no auth");
  }
}

#[test]
fn registry_path_prefix_is_kept_and_scoped_names_are_sent_as_scope_percent_2f_name() {
  for registry in ["https://host.example.com/api/npm/repo", "https://host.example.com/api/npm/repo/"] {
    assert_eq!(
      resolved(&config(registry, vec![]), "pkg"),
      "https://host.example.com/api/npm/repo/pkg",
      "default registry {registry}"
    );
    let mut scoped = RegistryConfig::default();
    scoped.scopes.insert("@acme".to_string(), scope_to(registry, None));
    let on_default = resolved(&config(registry, vec![]), "@acme/pkg");
    let on_scope = resolved(&scoped, "@acme/pkg");
    assert_eq!(
      on_default, "https://host.example.com/api/npm/repo/@acme%2fpkg",
      "default registry {registry}"
    );
    assert_eq!(
      on_scope, "https://host.example.com/api/npm/repo/@acme%2fpkg",
      "scope registry {registry}"
    );
  }
}

#[test]
fn scoped_name_uses_its_scope_route_while_unscoped_and_unknown_scopes_use_the_default() {
  let mut config = config("https://registry.example.com/", vec![]);
  config
    .scopes
    .insert("@acme".to_string(), scope_to("https://acme.example.com/npm/", None));

  assert_eq!(resolved(&config, "@acme/ui"), "https://acme.example.com/npm/@acme%2fui");
  assert_eq!(resolved(&config, "react"), "https://registry.example.com/react");
  assert_eq!(resolved(&config, "@other/ui"), "https://registry.example.com/@other%2fui");
}

#[test]
fn two_scopes_on_one_host_each_get_their_own_token() {
  let mut config = RegistryConfig::default();
  config.scopes.insert(
    "@acme".to_string(),
    scope_to("https://npm.pkg.github.com/", Some(("tok-acme", "acme-src"))),
  );
  config.scopes.insert(
    "@widgets".to_string(),
    scope_to("https://npm.pkg.github.com/", Some(("tok-widgets", "widgets-src"))),
  );

  assert_eq!(auth_hit(&config, "@acme/a"), Some(("tok-acme".to_string(), "acme-src".to_string())));
  assert_eq!(
    auth_hit(&config, "@widgets/b"),
    Some(("tok-widgets".to_string(), "widgets-src".to_string()))
  );
}

#[test]
fn scope_token_is_not_sent_to_an_unscoped_package_on_the_same_host() {
  let mut config = config("https://npm.pkg.github.com/", vec![]);
  config.scopes.insert(
    "@acme".to_string(),
    scope_to("https://npm.pkg.github.com/", Some(("tok-acme", "acme-src"))),
  );

  assert_eq!(auth_hit(&config, "@acme/a"), Some(("tok-acme".to_string(), "acme-src".to_string())));
  assert!(auth_hit(&config, "left-pad").is_none());
}

#[test]
fn scope_token_wins_over_a_matching_url_key_which_still_serves_unscoped_packages() {
  let mut config = config(
    "https://npm.pkg.github.com/",
    vec![entry("//npm.pkg.github.com/", MatchRule::Prefix, "tok-url", "url-key")],
  );
  config.scopes.insert(
    "@acme".to_string(),
    scope_to("https://npm.pkg.github.com/", Some(("tok-acme", "acme-src"))),
  );

  assert_eq!(auth_hit(&config, "@acme/a"), Some(("tok-acme".to_string(), "acme-src".to_string())));
  assert_eq!(auth_hit(&config, "left-pad"), Some(("tok-url".to_string(), "url-key".to_string())));
}

#[test]
fn tokens_are_never_sent_to_a_url_their_key_does_not_match() {
  let mut config = RegistryConfig::default();
  config.scopes.insert(
    "@acme".to_string(),
    scope_to("https://acme.example.com/", Some(("tok-acme", "acme-src"))),
  );
  config.scopes.insert(
    "@a".to_string(),
    scope_to(
      "https://gitlab.example.com/api/v4/projects/1/packages/npm/",
      Some(("tok-a", "a-src")),
    ),
  );
  config.scopes.insert(
    "@b".to_string(),
    scope_to("https://h.example.com/api/npm/repo", Some(("tok-b", "b-src"))),
  );

  let evil_scoped = url("https://evil.example.com/@acme%2fa");
  let sibling_project = url("https://gitlab.example.com/api/v4/projects/2/packages/npm/@a%2fx");
  // shares a string prefix with the scope registry, which has no trailing slash, but is another path
  let sibling_path = url("https://h.example.com/api/npm/repo2/@b%2fx");
  assert!(config.auth_for("@acme/a", &evil_scoped).is_none());
  assert!(config.auth_for("@a/x", &sibling_project).is_none());
  assert!(config.auth_for("@b/x", &sibling_path).is_none());

  // `@a` is a string prefix of `@acme`, but only the whole scope picks the registry and token
  assert_eq!(resolved(&config, "@acme/a"), "https://acme.example.com/@acme%2fa");
  assert_eq!(auth_hit(&config, "@acme/a"), Some(("tok-acme".to_string(), "acme-src".to_string())));
}

/// Both keys match `https://h.example.com/npm/pkg`.
fn with_nested_keys(shorter_first: bool) -> RegistryConfig {
  let mut entries = vec![
    entry("//h.example.com/", MatchRule::Prefix, "tok-short", "short"),
    entry("//h.example.com/npm/", MatchRule::Prefix, "tok-long", "long"),
  ];
  if !shorter_first {
    entries.reverse();
  }
  config("https://h.example.com/npm/", entries)
}

#[test]
fn matches_registries_and_auth_like_the_tools_it_copies() {
  // The built-in jsr route applies under every default registry, so the explicit scope has to beat it.
  let mut jsr_scoped = RegistryConfig::default();
  jsr_scoped.scopes.insert(
    "@jsr".to_string(),
    scope_to("https://jsr.corp.example/", Some(("tok-jsr", "jsr-src"))),
  );

  // (label, config, package name, url the name resolves to, source of the auth entry that must match or none)
  let rows = [
    // https://github.com/npm/npm-registry-fetch/blob/v20.0.2/lib/auth.js
    (
      "prefix: key with trailing slash",
      prefix("https://registry.example.com/", "//registry.example.com/"),
      "pkg",
      "https://registry.example.com/pkg",
      Some("hit"),
    ),
    // The walk stops at `//host[:port]`, so a host-only key without a slash matches too.
    (
      "prefix: key without trailing slash",
      prefix("https://registry.example.com/", "//registry.example.com"),
      "pkg",
      "https://registry.example.com/pkg",
      Some("hit"),
    ),
    (
      "prefix: key at a parent path",
      prefix("https://host.example.com/api/npm/repo/", "//host.example.com/api/"),
      "pkg",
      "https://host.example.com/api/npm/repo/pkg",
      Some("hit"),
    ),
    (
      "prefix: key below the registry path",
      prefix("https://host.example.com/api/npm/repo/", "//host.example.com/api/npm/repo/sub/"),
      "pkg",
      "https://host.example.com/api/npm/repo/pkg",
      None,
    ),
    (
      "prefix: scoped name under a path prefix",
      prefix("https://host.example.com/repo/", "//host.example.com/repo/"),
      "@scope/pkg",
      "https://host.example.com/repo/@scope%2fpkg",
      Some("hit"),
    ),
    // The walk strips whole path segments, so project 123 never matches project 1234.
    (
      "prefix: gitlab project key does not match a sibling project",
      prefix(
        "https://gitlab.example.com/api/v4/projects/1234/packages/npm/",
        "//gitlab.example.com/api/v4/projects/123/packages/npm/",
      ),
      "pkg",
      "https://gitlab.example.com/api/v4/projects/1234/packages/npm/pkg",
      None,
    ),
    (
      "prefix: project key without trailing slash does not match a sibling project",
      prefix(
        "https://gitlab.example.com/api/v4/projects/1234/packages/npm/",
        "//gitlab.example.com/api/v4/projects/123",
      ),
      "pkg",
      "https://gitlab.example.com/api/v4/projects/1234/packages/npm/pkg",
      None,
    ),
    (
      "prefix: longest key wins, shorter key listed first",
      with_nested_keys(true),
      "pkg",
      "https://h.example.com/npm/pkg",
      Some("long"),
    ),
    (
      "prefix: longest key wins, longer key listed first",
      with_nested_keys(false),
      "pkg",
      "https://h.example.com/npm/pkg",
      Some("long"),
    ),
    // Keys are compared as written: only the request url is normalised.
    (
      "prefix: key with an explicit default port does not match",
      prefix("https://h.example.com/", "//h.example.com:443/"),
      "pkg",
      "https://h.example.com/pkg",
      None,
    ),
    (
      "prefix: key with an uppercase host does not match",
      prefix("https://registry.example.com/", "//Registry.Example.com/"),
      "pkg",
      "https://registry.example.com/pkg",
      None,
    ),
    (
      "prefix: request host is lowercased before matching",
      prefix("https://Registry.Example.com/", "//registry.example.com/"),
      "pkg",
      "https://registry.example.com/pkg",
      Some("hit"),
    ),
    (
      "prefix: host suffix is not a match",
      prefix("https://evil-npmjs.org/", "//npmjs.org/"),
      "pkg",
      "https://evil-npmjs.org/pkg",
      None,
    ),
    (
      "prefix: key host with extra labels after it is not a match",
      prefix("https://registry.npmjs.org.evil.com/", "//registry.npmjs.org/"),
      "pkg",
      "https://registry.npmjs.org.evil.com/pkg",
      None,
    ),
    // Without a trailing slash the key is still compared whole segments at a time.
    (
      "prefix: key without trailing slash does not match a host with extra labels",
      prefix("https://registry.npmjs.org.evil.com/", "//registry.npmjs.org"),
      "pkg",
      "https://registry.npmjs.org.evil.com/pkg",
      None,
    ),
    // The walk stops once the key is `//` or shorter, so a bare `//` key matches no host.
    (
      "prefix: bare double slash key matches no host",
      prefix("https://evil.example.com/", "//"),
      "pkg",
      "https://evil.example.com/pkg",
      None,
    ),
    (
      "prefix: subdomain of the key host is not a match",
      prefix("https://registry.npmjs.org/", "//npmjs.org/"),
      "pkg",
      "https://registry.npmjs.org/pkg",
      None,
    ),
    // https://github.com/npm/cli/blob/latest/workspaces/config/lib/nerf-dart.js
    (
      "prefix: non-default port is part of the key",
      prefix("https://h.example.com:8443/", "//h.example.com:8443/"),
      "pkg",
      "https://h.example.com:8443/pkg",
      Some("hit"),
    ),
    (
      "prefix: non-default port does not match a key without it",
      prefix("https://h.example.com:8443/", "//h.example.com/"),
      "pkg",
      "https://h.example.com:8443/pkg",
      None,
    ),
    (
      "prefix: default port is dropped from the request",
      prefix("https://h.example.com:443/", "//h.example.com/"),
      "pkg",
      "https://h.example.com/pkg",
      Some("hit"),
    ),
    // https://github.com/yarnpkg/berry/blob/master/packages/plugin-npm/sources/npmConfigUtils.ts
    (
      "exact: key without protocol",
      exact("https://npm.example.com/repo/", "//npm.example.com/repo"),
      "pkg",
      "https://npm.example.com/repo/pkg",
      Some("hit"),
    ),
    (
      "exact: key with protocol",
      exact("https://npm.example.com/repo/", "https://npm.example.com/repo"),
      "pkg",
      "https://npm.example.com/repo/pkg",
      Some("hit"),
    ),
    (
      "exact: key with protocol does not match a host with extra labels",
      exact("https://npm.example.com.evil.com/", "https://npm.example.com"),
      "pkg",
      "https://npm.example.com.evil.com/pkg",
      None,
    ),
    // Keys are compared whole, so a key that merely starts with the registry never matches.
    (
      "exact: key with protocol and extra host labels after the registry does not match",
      exact("https://npm.example.com/", "https://npm.example.com.evil.com"),
      "pkg",
      "https://npm.example.com/pkg",
      None,
    ),
    (
      "exact: key without protocol and extra host labels after the registry does not match",
      exact("https://npm.example.com/", "//npm.example.com.evil.com"),
      "pkg",
      "https://npm.example.com/pkg",
      None,
    ),
    (
      "exact: key without protocol and a port after the registry host does not match",
      exact("https://npm.example.com/", "//npm.example.com:8443"),
      "pkg",
      "https://npm.example.com/pkg",
      None,
    ),
    (
      "exact: no prefix walk to the host",
      exact("https://npm.example.com/repo/", "//npm.example.com"),
      "pkg",
      "https://npm.example.com/repo/pkg",
      None,
    ),
    // https://jsr.io/docs/npm-compatibility
    (
      "jsr: custom default registry does not serve @jsr packages",
      config("https://mirror.example.com/npm/", vec![]),
      "@jsr/std__fmt",
      "https://npm.jsr.io/@jsr%2fstd__fmt",
      None,
    ),
    (
      "jsr: an explicit @jsr scope wins over the jsr default and keeps its token",
      jsr_scoped,
      "@jsr/std__fmt",
      "https://jsr.corp.example/@jsr%2fstd__fmt",
      Some("jsr-src"),
    ),
    // Yarn classic default registry, https://github.com/yarnpkg/yarn/blob/master/src/constants.js `YARN_REGISTRY`
    (
      "yarn classic: its default registry serves other packages itself",
      config("https://registry.yarnpkg.com/", vec![]),
      "react",
      "https://registry.yarnpkg.com/react",
      None,
    ),
  ];

  for (label, config, name, expected_url, expected_source) in rows {
    assert_eq!(resolved(&config, name), expected_url, "url: {label}");
    let source = config.auth_for(name, &url(expected_url)).map(|(_, source)| source.to_string());
    assert_eq!(source.as_deref(), expected_source, "auth source: {label}");
  }
}

// https://github.com/npm/npm-registry-fetch/blob/v20.0.2/lib/auth.js, https://github.com/npm/cli/blob/latest/workspaces/config/lib/nerf-dart.js
// npm walks `//h.example/npm/@acme%2fui`, `//h.example/npm/`, `//h.example/npm`, `//h.example/`, `//h.example`
#[test]
fn a_scoped_name_matches_the_keys_npm_walks_for_its_escaped_url_and_no_others() {
  let registry = "https://h.example/npm/";
  let walked = [
    "//h.example/npm/@acme%2fui",
    "//h.example/npm/",
    "//h.example/npm",
    "//h.example/",
    "//h.example",
  ];
  let not_walked = ["//h.example/npm/@acme/", "//h.example/npm/@acme/ui"];

  for key in walked {
    let source = auth_hit(&prefix(registry, key), "@acme/ui").map(|(_, source)| source);
    assert_eq!(source.as_deref(), Some("hit"), "{key} should match");
  }
  for key in not_walked {
    let hit = auth_hit(&prefix(registry, key), "@acme/ui");
    assert!(hit.is_none(), "{key} should not match: {hit:?}");
  }
}

#[test]
fn unsafe_names_fail_and_never_produce_a_url() {
  let config = RegistryConfig::default();
  let names = [
    "",
    ".",
    "..",
    "../x",
    "@scope/..",
    "//evil.com/x",
    "https://evil.com/x",
    "a b",
    " lead",
    "trail ",
    "foo?x=1",
    "foo#frag",
    "foo/bar",
    "foo%2fbar",
    "foo:bar",
    ".hidden",
    "_private",
    "node_modules",
    "favicon.ico",
    "@scope",
    "@a/b/c",
    // `\` is a path separator in https urls, so these climb out of the registry path
    "a\\..\\x",
    "a\\..\\..\\..\\evil",
    "@\\..\\x/y",
    "@\\..\\..\\..\\evil/x",
  ];
  for name in names {
    assert!(
      matches!(config.resolve(name), Err(RequestError::UnsafeName)),
      "resolve should reject {name:?}"
    );
  }
}

#[test]
fn invalid_scope_route_fails_only_packages_in_that_scope() {
  let mut config = RegistryConfig::default();
  config.scopes.insert(
    "@broken".to_string(),
    ScopeRoute {
      route: Route::Invalid {
        source: "/repo/.npmrc".to_string(),
        key: "@broken:registry".to_string(),
      },
      auth: None,
    },
  );

  match config.resolve("@broken/pkg") {
    Err(RequestError::InvalidRoute { source, key }) => {
      assert_eq!(source, "/repo/.npmrc");
      assert_eq!(key, "@broken:registry");
    }
    _ => panic!("@broken/pkg should fail with InvalidRoute"),
  }
  assert!(matches!(config.request("@broken/pkg"), Err(RequestError::InvalidRoute { .. })));
  assert_eq!(resolved(&config, "react"), "https://registry.npmjs.org/react");
  assert_eq!(resolved(&config, "@other/pkg"), "https://registry.npmjs.org/@other%2fpkg");
}

#[test]
fn invalid_default_route_fails_every_unscoped_package_and_never_falls_back_to_npmjs() {
  let mut config = RegistryConfig {
    default: ScopeRoute {
      route: Route::Invalid {
        source: "NPM_CONFIG_REGISTRY".to_string(),
        key: "registry".to_string(),
      },
      auth: None,
    },
    ..Default::default()
  };
  config.scopes.insert("@ok".to_string(), scope_to("https://ok.example.com/", None));

  for name in ["react", "@unknown/pkg"] {
    match config.resolve(name) {
      Err(RequestError::InvalidRoute { source, key }) => {
        assert_eq!(source, "NPM_CONFIG_REGISTRY", "{name}");
        assert_eq!(key, "registry", "{name}");
      }
      _ => panic!("{name} should fail with InvalidRoute"),
    }
    assert!(
      matches!(config.request(name), Err(RequestError::InvalidRoute { .. })),
      "request {name}"
    );
  }
  assert_eq!(resolved(&config, "@ok/pkg"), "https://ok.example.com/@ok%2fpkg");
}

#[test]
fn jsr_packages_go_to_jsr_even_when_the_default_route_is_invalid() {
  let config = RegistryConfig {
    default: ScopeRoute {
      route: Route::Invalid {
        source: "NPM_CONFIG_REGISTRY".to_string(),
        key: "registry".to_string(),
      },
      auth: None,
    },
    ..Default::default()
  };

  assert_eq!(resolved(&config, "@jsr/x"), "https://npm.jsr.io/@jsr%2fx");
  assert_eq!(sent(&config, "@jsr/x"), sent_without_auth("https://npm.jsr.io/@jsr%2fx"));
}

#[test]
fn an_invalid_jsr_scope_route_fails_jsr_packages_and_never_falls_back_to_jsr() {
  let mut config = RegistryConfig::default();
  config.scopes.insert(
    "@jsr".to_string(),
    ScopeRoute {
      route: Route::Invalid {
        source: "/repo/.npmrc".to_string(),
        key: "@jsr:registry".to_string(),
      },
      auth: None,
    },
  );

  assert!(matches!(config.resolve("@jsr/x"), Err(RequestError::InvalidRoute { .. })));
}

/// Userinfo is percent-decoded before Basic encoding, and any part that is not UTF-8 once decoded is dropped, as reqwest does:
/// https://github.com/seanmonstar/reqwest/blob/v0.12.28/src/async_impl/request.rs (`extract_authority`)
#[test]
fn url_credentials_move_into_basic_auth_and_leave_the_url() {
  // the Basic payload sent for the userinfo, after checking the url lost it
  let sent = |userinfo: &str| {
    let text = format!("https://{userinfo}@h.example.com/");
    let (route, auth) = Route::from_url_text(&text, "/repo/.npmrc", "registry");
    let Route::Valid(url) = route else {
      panic!("{userinfo} should still be a valid route");
    };
    assert_eq!(url.as_str(), "https://h.example.com/", "{userinfo}");
    match auth {
      Some(Auth::Basic(b64)) => Some(b64),
      Some(Auth::Bearer(_)) => panic!("{userinfo} should never become bearer auth"),
      None => None,
    }
  };
  // (userinfo, decoded `username:password` text, or none when nothing is sent)
  let rows = [
    ("user:pass", Some("user:pass")),
    ("us%40er:p%3Ass", Some("us@er:p:ss")),
    ("tok", Some("tok:")),
    ("u:%FF", Some("u:")),
    ("%FF:p", None),
    (":%FF", None),
  ];
  for (userinfo, decoded) in rows {
    assert_eq!(sent(userinfo), decoded.map(|text| STANDARD.encode(text)), "{userinfo}");
  }
  // an invalid escape still sends credentials
  assert!(sent("a%zz:b").is_some());
}

#[test]
fn unusable_registry_text_is_an_invalid_route_with_its_source_and_key() {
  for text in [
    "ftp://registry.example.com/",
    "file:///tmp/registry",
    "not a url",
    "",
    "https:///npm/",
  ] {
    let (route, auth) = Route::from_url_text(text, "/repo/.npmrc", "registry");
    assert!(
      matches!(&route, Route::Invalid { source, key } if source == "/repo/.npmrc" && key == "registry"),
      "{text:?} should be invalid"
    );
    assert!(auth.is_none(), "{text:?}");
  }
}

#[test]
fn url_credentials_are_sent_only_to_their_own_host() {
  let (route, auth) = Route::from_url_text("https://user:pass@npm.example.com/", "/repo/.npmrc", "@co:registry");
  let mut config = RegistryConfig::default();
  let auth = auth.map(|auth| (auth, "/repo/.npmrc".to_string()));
  config.scopes.insert("@co".to_string(), ScopeRoute { route, auth });

  assert_eq!(resolved(&config, "@co/pkg"), "https://npm.example.com/@co%2fpkg");
  assert_eq!(
    auth_hit(&config, "@co/pkg"),
    Some(("dXNlcjpwYXNz".to_string(), "/repo/.npmrc".to_string()))
  );
  assert!(config.auth_for("@co/pkg", &url("https://evil.example.com/@co%2fpkg")).is_none());
  assert!(auth_hit(&config, "react").is_none());
}

#[test]
fn default_route_credentials_go_only_to_packages_routed_to_the_default_and_win_over_a_url_key() {
  let mut config = config(
    "https://npm.example.com/",
    vec![entry("//npm.example.com/", MatchRule::Prefix, "tok-url", "url-key")],
  );
  config.default.auth = Some((bearer("tok-default"), "default-src".to_string()));
  config.scopes.insert(
    "@own".to_string(),
    scope_to("https://own.example.com/", Some(("tok-own", "own-src"))),
  );
  config
    .scopes
    .insert("@bare".to_string(), scope_to("https://npm.example.com/bare/", None));
  let hit = |token: &str, source: &str| Some((token.to_string(), source.to_string()));

  assert_eq!(auth_hit(&config, "react"), hit("tok-default", "default-src"));
  assert_eq!(auth_hit(&config, "@unknown/x"), hit("tok-default", "default-src"));
  assert_eq!(auth_hit(&config, "@own/x"), hit("tok-own", "own-src"));
  // a scope with its own route and no credentials falls back to url keys, never to the default's credentials
  assert_eq!(auth_hit(&config, "@bare/x"), hit("tok-url", "url-key"));
  assert!(config.auth_for("react", &url("https://evil.example.com/react")).is_none());
}

#[test]
fn credentials_are_refused_over_http_except_to_localhost() {
  // (registry, key matching it, whether the credentials are refused)
  let rows = [
    ("http://registry.corp/", "//registry.corp/", true),
    ("http://localhost.evil.com/", "//localhost.evil.com/", true),
    ("http://evillocalhost/", "//evillocalhost/", true),
    ("http://127.0.0.1.evil.com/", "//127.0.0.1.evil.com/", true),
    ("http://203.0.113.5/", "//203.0.113.5/", true),
    ("http://192.168.1.10/", "//192.168.1.10/", true),
    ("http://10.0.0.1/", "//10.0.0.1/", true),
    ("http://0.0.0.0/", "//0.0.0.0/", true),
    ("http://[2001:db8::1]/", "//[2001:db8::1]/", true),
    ("http://[fe80::1]/", "//[fe80::1]/", true),
    ("http://localhost:4873/", "//localhost:4873/", false),
    ("http://127.0.0.1:4873/", "//127.0.0.1:4873/", false),
    ("http://127.5.5.5:4873/", "//127.5.5.5:4873/", false),
    ("http://[::1]:4873/", "//[::1]:4873/", false),
    ("https://registry.corp/", "//registry.corp/", false),
  ];
  for (registry, key, refused) in rows {
    let config = config(registry, vec![entry(key, MatchRule::Prefix, "tok", "hit")]);
    match (config.request("pkg"), refused) {
      (Err(RequestError::InsecureAuth { source }), true) => assert_eq!(source, "hit", "{registry}"),
      (Ok((_, Some(_))), false) => {}
      _ => panic!("{registry}: unexpected outcome"),
    }
  }
}

#[test]
fn scope_token_is_refused_over_http() {
  let mut config = RegistryConfig::default();
  config.scopes.insert(
    "@acme".to_string(),
    scope_to("http://registry.corp/", Some(("tok-acme", "acme-src"))),
  );

  assert!(matches!(
    config.request("@acme/pkg"),
    Err(RequestError::InsecureAuth { source }) if source == "acme-src"
  ));
}

/// The source named when `name` gets credentials which cannot be sent as an `Authorization` header
fn unusable_source(config: &RegistryConfig, name: &str) -> Option<String> {
  match config.request(name) {
    Err(RequestError::UnusableAuth { source }) => Some(source),
    Err(other) => panic!("{name}: {other:?}"),
    Ok(_) => None,
  }
}

#[test]
fn credentials_which_cannot_be_a_header_value_are_refused_with_their_source_wherever_they_are_set() {
  // `HeaderValue::from_str` refuses every control character except a tab, and DEL
  let tokens = [
    ("plain", "tok-abc", false),
    ("a tab inside", "tok\tabc", false),
    ("a trailing newline", "tok\n", true),
    ("a carriage return", "tok\r", true),
    ("a null", "tok\0abc", true),
    ("a unit separator", "tok\u{1f}", true),
    ("a delete", "tok\u{7f}", true),
  ];
  for (label, token, unusable) in tokens {
    let expected = |source: &str| unusable.then(|| source.to_string());
    let on_the_route = RegistryConfig {
      default: scope_to("https://r.example/", Some((token, "route-src"))),
      ..Default::default()
    };
    let by_url_key = config(
      "https://r.example/",
      vec![entry("//r.example/", MatchRule::Prefix, token, "key-src")],
    );
    let by_exact_key = config(
      "https://r.example/",
      vec![entry("//r.example", MatchRule::Exact, token, "exact-src")],
    );
    let basic = config(
      "https://r.example/",
      vec![AuthEntry {
        auth: Auth::Basic(token.to_string()),
        ..entry("//r.example/", MatchRule::Prefix, "", "basic-src")
      }],
    );
    let mut on_a_scope = RegistryConfig::default();
    on_a_scope
      .scopes
      .insert("@acme".to_string(), scope_to("https://scope.example/", Some((token, "scope-src"))));

    assert_eq!(unusable_source(&on_the_route, "react"), expected("route-src"), "{label}: route");
    assert_eq!(unusable_source(&by_url_key, "react"), expected("key-src"), "{label}: url key");
    assert_eq!(unusable_source(&by_exact_key, "react"), expected("exact-src"), "{label}: exact key");
    assert_eq!(unusable_source(&basic, "react"), expected("basic-src"), "{label}: basic");
    assert_eq!(unusable_source(&on_a_scope, "@acme/ui"), expected("scope-src"), "{label}: scope");
  }
}

#[test]
fn credentials_which_cannot_be_a_header_value_on_a_remote_http_registry_are_refused_for_http_first() {
  let config = RegistryConfig {
    default: scope_to("http://r.example/", Some(("tok\n", "route-src"))),
    ..Default::default()
  };

  assert!(matches!(
    config.request("react"),
    Err(RequestError::InsecureAuth { source }) if source == "route-src"
  ));
}

#[test]
fn credentials_which_would_not_be_sent_are_not_refused_for_being_unusable() {
  let for_another_host = config(
    "https://r.example/",
    vec![entry("//other.example/", MatchRule::Prefix, "tok\n", "other-src")],
  );

  assert!(matches!(for_another_host.request("react"), Ok((_, None))));
}

#[test]
fn http_registry_without_matching_auth_is_allowed() {
  let config = config(
    "http://registry.corp/",
    vec![entry("//other.example.com/", MatchRule::Prefix, "tok", "hit")],
  );

  let (url, auth) = config.request("pkg").expect("http registry with no auth should be allowed");
  assert_eq!(url.as_str(), "http://registry.corp/pkg");
  assert!(auth.is_none());
}

#[test]
fn debug_output_hides_tokens_and_shows_sources() {
  let mut config = config(
    "https://registry.example.com/",
    vec![
      entry("//registry.example.com/", MatchRule::Prefix, "tok-entry-7f3a91", "/home/me/.npmrc"),
      AuthEntry {
        key: "//other.example.com/".to_string(),
        rule: MatchRule::Exact,
        auth: Auth::Basic("b64-entry-c04e52".to_string()),
        source: "NPM_TOKEN_ENV".to_string(),
      },
    ],
  );
  config.scopes.insert(
    "@org".to_string(),
    scope_to("https://org.example.com/", Some(("tok-scope-2b8e6d", "ORG_TOKEN_ENV"))),
  );
  config.default.auth = Some((bearer("tok-default-5a17c3"), "DEFAULT_TOKEN_ENV".to_string()));

  let dump = format!("{config:?}");
  for secret in ["tok-entry-7f3a91", "b64-entry-c04e52", "tok-scope-2b8e6d", "tok-default-5a17c3"] {
    assert!(!dump.contains(secret), "{secret} leaked into {dump}");
  }
  for shown in [
    "[redacted]",
    "/home/me/.npmrc",
    "NPM_TOKEN_ENV",
    "ORG_TOKEN_ENV",
    "DEFAULT_TOKEN_ENV",
  ] {
    assert!(dump.contains(shown), "{shown} missing from {dump}");
  }
}

pub(crate) fn env(pairs: &[(&str, &str)]) -> Env {
  Env::from_pairs("linux", pairs.iter().copied())
}

/// Url and `(auth, source)` that `request` gives for `name`
pub(crate) fn sent(config: &RegistryConfig, name: &str) -> (String, Option<(String, String)>) {
  let (url, auth) = config.request(name).expect("request should resolve");
  (url.to_string(), auth.map(|(auth, source)| (auth.header_text(), source.to_string())))
}

pub(crate) fn sent_without_auth(url: &str) -> (String, Option<(String, String)>) {
  (url.to_string(), None)
}
