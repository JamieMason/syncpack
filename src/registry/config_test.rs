use {
  crate::{
    config_warning::ConfigWarning,
    disk::{DiskIo, DiskIoError, File, NodeJsError, PackageManager, PnpmWorkspace, YamlFile, YarnFlavour},
    env::Env,
    registry::config::{Auth, AuthEntry, MatchRule, RegistryConfig, RequestError, Route, ScopeRoute},
    test::mock_disk::MockDiskIo,
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  reqwest::Url,
  std::path::{Path, PathBuf},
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
  let withheld_from_unscoped_names = RegistryConfig {
    unscoped_auth: false,
    ..config(
      "https://r.example/",
      vec![entry("//r.example/", MatchRule::Prefix, "tok\n", "key-src")],
    )
  };
  let for_another_host = config(
    "https://r.example/",
    vec![entry("//other.example/", MatchRule::Prefix, "tok\n", "other-src")],
  );

  assert!(matches!(withheld_from_unscoped_names.request("react"), Ok((_, None))));
  assert_eq!(
    unusable_source(&withheld_from_unscoped_names, "@acme/ui"),
    Some("key-src".to_string())
  );
  assert!(matches!(for_another_host.request("react"), Ok((_, None))));
}

#[test]
fn withheld_auth_is_the_source_of_credentials_an_unscoped_name_would_get_if_unscoped_names_got_any() {
  let withholding = |registry: &str, token: &str| RegistryConfig {
    default: scope_to(registry, Some((token, "route-src"))),
    unscoped_auth: false,
    ..Default::default()
  };
  let on_the_route = withholding("https://r.example/", "tok");
  let sends_to_unscoped_names = RegistryConfig {
    unscoped_auth: true,
    ..withholding("https://r.example/", "tok")
  };
  let no_credentials = RegistryConfig {
    unscoped_auth: false,
    ..config("https://r.example/", vec![])
  };
  #[rustfmt::skip]
  let rows: &[(&str, &RegistryConfig, &str, Option<&str>)] = &[
    ("unscoped name", &on_the_route, "react", Some("route-src")),
    ("scoped name gets them", &on_the_route, "@acme/ui", None),
    ("unscoped names get credentials", &sends_to_unscoped_names, "react", None),
    ("no credentials to withhold", &no_credentials, "react", None),
    ("a remote http registry, where always auth would only meet the http refusal", &withholding("http://r.example/", "tok"), "react", None),
    ("a localhost http registry", &withholding("http://localhost:4873/", "tok"), "react", Some("route-src")),
    ("credentials which cannot be a header value", &withholding("https://r.example/", "tok\u{1}"), "react", None),
  ];
  for (label, config, name, withheld) in rows {
    assert_eq!(config.withheld_auth(name), *withheld, "{label}");
  }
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

/// Directory under the mock disk root, as text for use as an env value
fn dir_text(disk: &MockDiskIo, name: &str) -> String {
  joined_text(&disk.root().join(name))
}

/// Re-joined component by component, so a `/` in a fixture name becomes the OS separator as the loader's own joins give
fn joined_text(path: &std::path::Path) -> String {
  path.components().collect::<std::path::PathBuf>().display().to_string()
}

/// A file's path as the loader reports it, built by joining so separators match
fn file_text(disk: &MockDiskIo, dir: &str, name: &str) -> String {
  joined_text(&disk.root().join(dir).join(name))
}

pub(crate) fn env(pairs: &[(&str, &str)]) -> Env {
  Env::from_pairs("linux", pairs.iter().copied())
}

fn try_load(disk: &MockDiskIo, manager: PackageManager, pairs: &[(&str, &str)]) -> Result<(RegistryConfig, Vec<ConfigWarning>), String> {
  let cwd = disk.root().join("project");
  let yarn_flavour = (manager == PackageManager::Yarn).then(|| {
    let root_package_json = disk
      .read_json_file::<serde_json::Value>(&cwd.join("package.json"))
      .and_then(Result::ok);
    YarnFlavour::detect(disk, &cwd, root_package_json.as_ref().map(|file| &file.contents))
  });
  RegistryConfig::load(disk, &env(pairs), manager, yarn_flavour, &cwd, None).map_err(|error| error.to_string())
}

fn load_npm(disk: &MockDiskIo, pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  try_load(disk, PackageManager::Npm, pairs).expect("config should load")
}

/// Url and `(auth, source)` that `request` gives for `name`
pub(crate) fn sent(config: &RegistryConfig, name: &str) -> (String, Option<(String, String)>) {
  let (url, auth) = config.request(name).expect("request should resolve");
  (url.to_string(), auth.map(|(auth, source)| (auth.header_text(), source.to_string())))
}

fn sent_with(url: &str, auth: &str, source: String) -> (String, Option<(String, String)>) {
  (url.to_string(), Some((auth.to_string(), source)))
}

/// The url `request` gives for `name`, or the error text, so a failing row can be named
fn resolved_url(config: &RegistryConfig, name: &str) -> Result<String, String> {
  config
    .request(name)
    .map(|(url, _)| url.to_string())
    .map_err(|error| format!("{error:?}"))
}

pub(crate) fn sent_without_auth(url: &str) -> (String, Option<(String, String)>) {
  (url.to_string(), None)
}

#[test]
fn user_npmrc_is_read_from_home() {
  let mut disk = MockDiskIo::new();
  disk.add_file(
    "home/.npmrc",
    "registry=https://user.example/\n//user.example/:_authToken=tok\n".to_string(),
  );
  let home = dir_text(&disk, "home");

  let (config, warnings) = load_npm(&disk, &[("HOME", home.as_str())]);

  assert_eq!(
    sent(&config, "pkg"),
    sent_with("https://user.example/pkg", "Bearer tok", file_text(&disk, "home", ".npmrc"))
  );
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn user_npmrc_is_found_through_userprofile_when_home_is_unset_or_empty() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://user.example/\n".to_string());
  let home = dir_text(&disk, "home");

  for pairs in [
    vec![("USERPROFILE", home.as_str())],
    vec![("HOME", ""), ("USERPROFILE", home.as_str())],
  ] {
    let (config, _) = load_npm(&disk, &pairs);
    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://user.example/pkg"), "{pairs:?}");
  }
}

#[test]
fn missing_files_and_home_give_the_default_config() {
  let disk = MockDiskIo::new();
  let home = dir_text(&disk, "home");

  for pairs in [vec![], vec![("HOME", home.as_str())]] {
    let (config, warnings) = load_npm(&disk, &pairs);
    assert_eq!(
      sent(&config, "pkg"),
      sent_without_auth("https://registry.npmjs.org/pkg"),
      "{pairs:?}"
    );
    assert!(config.auth.is_empty() && config.scopes.is_empty() && warnings.is_empty());
  }
}

#[test]
fn npm_config_userconfig_in_any_case_replaces_the_home_npmrc() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
  disk.add_file("elsewhere/custom.npmrc", "registry=https://custom.example/\n".to_string());
  let home = dir_text(&disk, "home");
  let custom = file_text(&disk, "elsewhere", "custom.npmrc");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("Npm_Config_UserConfig", custom.as_str())]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://custom.example/pkg"));
}

// npm trims string values before expanding them: https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/parse-field.js
#[test]
fn userconfig_value_is_trimmed_then_gets_tilde_cwd_and_env_expansion() {
  let rows = [
    ("trailing space is trimmed", "~/custom.npmrc ".to_string(), "home/custom.npmrc"),
    ("leading space is trimmed", " ~/custom.npmrc".to_string(), "home/custom.npmrc"),
    ("tilde is home", "~/custom.npmrc".to_string(), "home/custom.npmrc"),
    (
      "relative is against the cwd",
      "rel/custom.npmrc".to_string(),
      "project/rel/custom.npmrc",
    ),
    (
      "variables are expanded",
      "${CONF_DIR}/custom.npmrc".to_string(),
      "conf/custom.npmrc",
    ),
  ];
  for (label, value, file) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    disk.add_file(file, "registry=https://custom.example/\n".to_string());
    let home = dir_text(&disk, "home");
    let conf_dir = dir_text(&disk, "conf");

    let pairs = [
      ("HOME", home.as_str()),
      ("CONF_DIR", conf_dir.as_str()),
      ("NPM_CONFIG_USERCONFIG", value.as_str()),
    ];
    let (config, _) = load_npm(&disk, &pairs);
    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://custom.example/pkg"), "{label}");
  }
}

#[test]
fn userconfig_tilde_backslash_is_home_on_windows_only() {
  for (os, expected) in [
    ("windows", "https://custom.example/pkg"),
    ("linux", "https://registry.npmjs.org/pkg"),
  ] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/custom.npmrc", "registry=https://custom.example/\n".to_string());
    let home = dir_text(&disk, "home");
    let env = Env::from_pairs(os, [("USERPROFILE", home.as_str()), ("NPM_CONFIG_USERCONFIG", r"~\custom.npmrc")]);

    let (config, _) =
      RegistryConfig::load(&disk, &env, PackageManager::Npm, None, &disk.root().join("project"), None).expect("config should load");

    assert_eq!(sent(&config, "pkg"), sent_without_auth(expected), "{os}");
  }
}

// npm strips exactly `~/` and calls `resolve(home, f.slice(2))`, so a second separator makes the rest absolute and drops home:
// https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/parse-field.js
#[test]
fn userconfig_tilde_followed_by_a_second_separator_is_a_path_from_the_filesystem_root() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/custom.npmrc", "registry=https://decoy.example/\n".to_string());
  disk.add_file("/custom.npmrc", "registry=https://custom.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", "~//custom.npmrc")]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://custom.example/pkg"));
}

// A bare tilde is not `~/`, so it is a relative path to a file named `~` in the working directory
#[test]
fn userconfig_bare_tilde_is_a_file_in_the_working_directory() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
  disk.add_file("project/~", "registry=https://custom.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", "~")]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://custom.example/pkg"));
}

#[test]
fn userconfig_pointing_at_a_missing_file_means_no_user_file_and_no_fallback_to_home() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
  let home = dir_text(&disk, "home");
  let missing = file_text(&disk, "home", "missing.npmrc");

  let (config, warnings) = load_npm(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", missing.as_str())]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://registry.npmjs.org/pkg"));
  assert!(warnings.is_empty());
}

#[test]
fn empty_userconfig_counts_as_unset() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", "")]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://home.example/pkg"));
}

// npm trims the value to "" and then reads a directory, logs EISDIR and keeps loading; the home file is read as if the variable were unset
#[test]
fn whitespace_only_userconfig_counts_as_unset() {
  for value in ["   ", "\u{a0}"] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    disk.fail_read_at("project");
    let home = dir_text(&disk, "home");

    let (config, warnings) = try_load(
      &disk,
      PackageManager::Npm,
      &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", value)],
    )
    .unwrap_or_else(|error| panic!("{value:?} should not be a load error: {error}"));

    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://home.example/pkg"), "{value:?}");
    assert!(warnings.is_empty(), "{value:?}: {warnings:?}");
  }
}

#[test]
fn project_npmrc_beats_user_npmrc_per_key() {
  let mut disk = MockDiskIo::new();
  disk.add_file(
    "home/.npmrc",
    "registry=https://user.example/\n@s:registry=https://user-scope.example/\n".to_string(),
  );
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str())]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://project.example/pkg"));
  assert_eq!(sent(&config, "@s/x"), sent_without_auth("https://user-scope.example/@s%2fx"));
}

#[test]
fn project_npmrc_is_only_read_from_the_working_directory() {
  let mut disk = MockDiskIo::new();
  disk.add_file(".npmrc", "registry=https://parent.example/\n".to_string());
  disk.add_file("project/nested/.npmrc", "registry=https://nested.example/\n".to_string());

  let (config, _) = load_npm(&disk, &[]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://registry.npmjs.org/pkg"));
}

#[test]
fn npm_config_registry_beats_both_files_in_any_case_and_empty_is_ignored() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://user.example/\n".to_string());
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("Npm_Config_Registry", "https://env.example/")]);
  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://env.example/pkg"));
  let (config, _) = load_npm(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_REGISTRY", "")]);
  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://project.example/pkg"));
}

// npm trims string settings before use: https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/parse-field.js
#[test]
fn env_registry_value_is_trimmed() {
  let disk = MockDiskIo::new();

  for value in [
    " https://x.example/ ",
    "\u{a0}https://x.example/\u{a0}",
    "\u{feff}https://x.example/",
  ] {
    let (config, warnings) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", value)]);

    assert_eq!(resolved_url(&config, "pkg"), Ok("https://x.example/pkg".to_string()), "{value:?}");
    assert!(warnings.is_empty(), "{value:?}: {warnings:?}");
  }
}

#[test]
fn whitespace_only_env_registry_is_ignored() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());

  for value in ["   ", "\u{a0}"] {
    let (config, warnings) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", value)]);

    assert_eq!(
      resolved_url(&config, "pkg"),
      Ok("https://project.example/pkg".to_string()),
      "{value:?}"
    );
    assert!(warnings.is_empty(), "{value:?}: {warnings:?}");
  }
  let (config, _) = load_npm(&MockDiskIo::new(), &[("NPM_CONFIG_REGISTRY", "   ")]);
  assert_eq!(
    resolved_url(&config, "pkg"),
    Ok("https://registry.npmjs.org/pkg".to_string()),
    "no file"
  );
}

// npm skips empty env values before choosing a spelling: https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/index.js lines 368-380
#[test]
fn empty_lowercase_env_registry_does_not_hide_a_set_uppercase_one() {
  let disk = MockDiskIo::new();

  let (config, _) = load_npm(&disk, &[("npm_config_registry", ""), ("NPM_CONFIG_REGISTRY", "https://x.example/")]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://x.example/pkg"));
}

#[test]
fn scope_registry_in_a_file_still_beats_the_env_default_registry() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.npmrc", "@s:registry=https://scope.example/\n".to_string());

  let (config, _) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", "https://env.example/")]);

  assert_eq!(sent(&config, "@s/x"), sent_without_auth("https://scope.example/@s%2fx"));
  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://env.example/pkg"));
}

#[test]
fn credentials_in_the_env_registry_attach_to_the_default_route_and_are_sourced_from_the_variable() {
  let disk = MockDiskIo::new();

  let (config, _) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", "https://bob:pw@env.example/npm/")]);

  assert_eq!(
    sent(&config, "pkg"),
    sent_with("https://env.example/npm/pkg", "Basic Ym9iOnB3", "NPM_CONFIG_REGISTRY".to_string())
  );
  assert!(config.auth.is_empty());
}

#[test]
fn env_registry_value_has_its_variables_expanded() {
  let disk = MockDiskIo::new();

  let (config, _) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", "${REG}"), ("REG", "https://e.example/")]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://e.example/pkg"));
}

#[test]
fn unusable_env_registry_is_an_invalid_route_sourced_from_the_variable() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());

  let (config, _) = load_npm(&disk, &[("NPM_CONFIG_REGISTRY", "not a url")]);

  assert!(
    matches!(
      config.request("pkg"),
      Err(RequestError::InvalidRoute { ref source, ref key }) if source == "NPM_CONFIG_REGISTRY" && key == "registry"
    ),
    "{:?}",
    config.request("pkg").map(|(url, _)| url)
  );
}

#[test]
fn one_file_token_and_another_file_auth_for_the_same_key_resolve_to_the_token() {
  let rows = [
    (
      "token in user, auth in project",
      "//r.example/:_authToken=T",
      "//r.example/:_auth=B",
      "Bearer T",
      "home",
    ),
    (
      "auth in user, token in project",
      "//r.example/:_auth=B",
      "//r.example/:_authToken=T",
      "Bearer T",
      "project",
    ),
    (
      "token in both, project wins",
      "//r.example/:_authToken=T1",
      "//r.example/:_authToken=T",
      "Bearer T",
      "project",
    ),
  ];
  for (label, user, project, expected, winner) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", format!("{user}\n"));
    disk.add_file("project/.npmrc", format!("registry=https://r.example/\n{project}\n"));
    let home = dir_text(&disk, "home");

    let (config, _) = load_npm(&disk, &[("HOME", home.as_str())]);

    assert_eq!(
      sent(&config, "pkg"),
      sent_with("https://r.example/pkg", expected, file_text(&disk, winner, ".npmrc")),
      "{label}"
    );
  }
}

// npm merges layers per key first and only then checks truthiness, so an empty value in a later file masks the earlier one
// https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/index.js
// https://github.com/npm/npm-registry-fetch/blob/v20.0.2/lib/auth.js
#[test]
fn empty_auth_value_in_a_later_file_masks_the_same_key_in_an_earlier_file() {
  const USER_TOKEN: &str = "//r.example/:_authToken=USERTOK\n";
  const USER_TOKEN_AND_AUTH: &str = "//r.example/:_authToken=USERTOK\n//r.example/:_auth=QkFTSUM=\n";
  let rows = [
    ("empty token, no other credential", USER_TOKEN, "//r.example/:_authToken=", None),
    (
      "unset optional variable in the project file is withheld, so it does not mask the user token",
      USER_TOKEN,
      "//r.example/:_authToken=${T?}",
      Some("Bearer USERTOK"),
    ),
    (
      "empty token falls through to _auth",
      USER_TOKEN_AND_AUTH,
      "//r.example/:_authToken=",
      Some("Basic QkFTSUM="),
    ),
    (
      "unset optional variable in the project file is withheld, so the user token still beats _auth",
      USER_TOKEN_AND_AUTH,
      "//r.example/:_authToken=${T?}",
      Some("Bearer USERTOK"),
    ),
  ];
  for (label, user, project, expected) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", user.to_string());
    disk.add_file("project/.npmrc", format!("registry=https://r.example/\n{project}\n"));
    let home = dir_text(&disk, "home");

    let (config, _) = load_npm(&disk, &[("HOME", home.as_str())]);

    let expected = match expected {
      Some(auth) => sent_with("https://r.example/pkg", auth, file_text(&disk, "home", ".npmrc")),
      None => sent_without_auth("https://r.example/pkg"),
    };
    assert_eq!(sent(&config, "pkg"), expected, "{label}");
  }
}

#[test]
fn empty_registry_in_a_later_file_does_not_mask_the_registry_of_an_earlier_file() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "registry=https://mirror.example/\n".to_string());
  disk.add_file("project/.npmrc", "registry=\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = load_npm(&disk, &[("HOME", home.as_str())]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://mirror.example/pkg"));
}

#[test]
fn username_and_password_from_different_files_combine_and_name_the_password_file() {
  let rows = [
    (
      "username in user",
      "//r.example/:username=bob",
      "//r.example/:_password=c2VjcmV0",
      "project",
    ),
    (
      "username in project",
      "//r.example/:_password=c2VjcmV0",
      "//r.example/:username=bob",
      "home",
    ),
  ];
  for (label, user, project, password_file) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", format!("{user}\n"));
    disk.add_file("project/.npmrc", format!("registry=https://r.example/\n{project}\n"));
    let home = dir_text(&disk, "home");

    let (config, _) = load_npm(&disk, &[("HOME", home.as_str())]);

    assert_eq!(
      sent(&config, "pkg"),
      sent_with(
        "https://r.example/pkg",
        "Basic Ym9iOnNlY3JldA==",
        file_text(&disk, password_file, ".npmrc")
      ),
      "{label}"
    );
  }
}

#[test]
fn unreadable_rc_file_stops_loading_with_an_error_naming_it() {
  for (label, unreadable) in [("user file", "home/.npmrc"), ("project file", "project/.npmrc")] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://user.example/\n".to_string());
    disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());
    disk.fail_read_at(unreadable);
    let home = dir_text(&disk, "home");

    let error = try_load(&disk, PackageManager::Npm, &[("HOME", home.as_str())]).expect_err(label);

    let (dir, name) = unreadable.split_once('/').expect("relative path has a directory");
    assert!(error.contains(&file_text(&disk, dir, name)), "{label}: {error}");
  }
}

#[test]
fn rc_files_which_are_not_utf8_are_decoded_lossily_like_npm_does() {
  let rc = b"# caf\xe9 notes\nregistry=https://corp.example/npm/\n";
  for (label, path) in [("user file", "home/.npmrc"), ("project file", "project/.npmrc")] {
    let mut disk = MockDiskIo::new();
    disk.add_bytes(path, rc);
    let home = dir_text(&disk, "home");

    let (config, warnings) =
      try_load(&disk, PackageManager::Npm, &[("HOME", home.as_str())]).unwrap_or_else(|error| panic!("{label} should load: {error}"));

    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://corp.example/npm/pkg"), "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

#[test]
fn unknown_package_manager_loads_like_npm() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());

  let (config, _) = try_load(&disk, PackageManager::Unknown, &[]).expect("config should load");

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://project.example/pkg"));
}

/// The error text, or the config and warnings, loading pnpm's config with the env for `os` and the parsed `pnpm-workspace.yaml`
fn try_load_pnpm(
  disk: &MockDiskIo,
  os: &str,
  pairs: &[(&str, &str)],
  workspace: Option<&str>,
) -> Result<(RegistryConfig, Vec<ConfigWarning>), String> {
  let mut scratch = MockDiskIo::new();
  if let Some(text) = workspace {
    scratch.add_file("project/pnpm-workspace.yaml", text.to_string());
  }
  let workspace = loaded_workspace(&scratch);
  let env = Env::from_pairs(os, pairs.iter().copied());
  RegistryConfig::load(
    disk,
    &env,
    PackageManager::Pnpm,
    None,
    &disk.root().join("project"),
    workspace.as_ref(),
  )
  .map_err(|error| error.to_string())
}

/// The `project/pnpm-workspace.yaml` of `disk` with the files it includes, if there is one
fn loaded_workspace(disk: &MockDiskIo) -> Option<PnpmWorkspace> {
  disk
    .read_pnpm_yaml_file(&disk.root().join("project").join("pnpm-workspace.yaml"))
    .map(|root| PnpmWorkspace::load(disk, root.expect("the root file should read")).expect("the workspace should load"))
}

/// The config, or the error text, loading pnpm's config from the `project/` files of `files`, which include each other
fn try_load_included(files: &[(&str, &str)]) -> Result<(RegistryConfig, Vec<ConfigWarning>), String> {
  let mut disk = MockDiskIo::new();
  for (path, contents) in files {
    disk.add_file(&format!("project/{path}"), contents.to_string());
  }
  let workspace = loaded_workspace(&disk);
  RegistryConfig::load(
    &disk,
    &Env::from_pairs("linux", [] as [(&str, &str); 0]),
    PackageManager::Pnpm,
    None,
    &disk.root().join("project"),
    workspace.as_ref(),
  )
  .map_err(|error| error.to_string())
}

fn load_pnpm(disk: &MockDiskIo, pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  try_load_pnpm(disk, "linux", pairs, None).expect("config should load")
}

pub(crate) fn invalid_route_of(config: &RegistryConfig, name: &str) -> Option<(String, String)> {
  match config.request(name) {
    Err(RequestError::InvalidRoute { source, key }) => Some((source, key)),
    _ => None,
  }
}

// {P} is https://github.com/pnpm/pnpm/blob/96c737a3585c16cd8e83218c919a51b6cdcfb8b8
// files: {P}/crates/config/src/auth_sources.rs#L414-L421, no `npm_config_registry`: {P}/crates/config/src/loading.rs#L340-L378
#[test]
fn pnpm_reads_the_user_and_project_npmrc_and_never_reads_npm_config_registry() {
  let mut disk = MockDiskIo::new();
  let rc = "registry=https://rc.example/\n@s:registry=https://scope.example/\n//rc.example/:_authToken=tok\n_authToken=s3cr3t\n";
  disk.add_file("home/.npmrc", rc.to_string());
  disk.add_file("project/.npmrc", rc.to_string());
  let home = dir_text(&disk, "home");

  let pairs = [
    ("HOME", home.as_str()),
    ("NPM_CONFIG_REGISTRY", "https://env.example/"),
    ("npm_config_registry", "https://env.example/"),
  ];
  let (config, warnings) = load_pnpm(&disk, &pairs);

  assert_eq!(
    sent(&config, "pkg"),
    sent_with("https://rc.example/pkg", "Bearer tok", file_text(&disk, "project", ".npmrc"))
  );
  assert_eq!(sent(&config, "@s/ui"), sent_without_auth("https://scope.example/@s%2fui"));
  let mut sources: Vec<&str> = warnings.iter().map(|warning| warning.source.as_str()).collect();
  sources.sort();
  let mut files = [file_text(&disk, "home", ".npmrc"), file_text(&disk, "project", ".npmrc")];
  files.sort();
  assert_eq!(sources, files, "one warning for the unscoped _authToken of each file");
  assert!(!format!("{warnings:?}").contains("s3cr3t"), "{warnings:?}");
}

#[test]
fn pnpm_without_files_or_a_home_directory_gives_the_default_config() {
  let disk = MockDiskIo::new();
  let home = dir_text(&disk, "home");

  for pairs in [vec![], vec![("HOME", home.as_str())]] {
    let (config, warnings) = load_pnpm(&disk, &pairs);

    assert_eq!(
      sent(&config, "pkg"),
      sent_without_auth("https://registry.npmjs.org/pkg"),
      "{pairs:?}"
    );
    assert!(config.auth.is_empty() && warnings.is_empty(), "{pairs:?}: {warnings:?}");
  }
}

/// Label, os, env vars naming directories under the disk root, and the directory `config.yaml` and `auth.ini` are read from
type ConfigDirRow<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)], &'a str);

// {P}/crates/config-dir/src/lib.rs#L18-L41, {P}/crates/config/src/defaults.rs#L178-L194
#[test]
fn the_pnpm_config_dir_follows_pnpm_config_home_then_xdg_config_home_then_the_os_default() {
  #[rustfmt::skip]
  let rows: &[ConfigDirRow] = &[
    ("linux", "linux", &[("HOME", "home")], "home/.config/pnpm"),
    ("macos", "macos", &[("HOME", "home")], "home/Library/Preferences/pnpm"),
    ("windows with LOCALAPPDATA", "windows", &[("USERPROFILE", "home"), ("LOCALAPPDATA", "local")], "local/pnpm/config"),
    ("windows without LOCALAPPDATA", "windows", &[("USERPROFILE", "home")], "home/.config/pnpm"),
    ("windows with an empty LOCALAPPDATA", "windows", &[("USERPROFILE", "home"), ("LOCALAPPDATA", "")], "home/.config/pnpm"),
    ("windows takes USERPROFILE and not HOME", "windows", &[("HOME", "other"), ("USERPROFILE", "home")], "home/.config/pnpm"),
    ("linux takes HOME and not USERPROFILE", "linux", &[("HOME", "home"), ("USERPROFILE", "other")], "home/.config/pnpm"),
    ("LOCALAPPDATA only counts on windows", "linux", &[("HOME", "home"), ("LOCALAPPDATA", "local")], "home/.config/pnpm"),
    ("XDG_CONFIG_HOME on linux", "linux", &[("HOME", "home"), ("XDG_CONFIG_HOME", "xdg")], "xdg/pnpm"),
    ("XDG_CONFIG_HOME on macos", "macos", &[("HOME", "home"), ("XDG_CONFIG_HOME", "xdg")], "xdg/pnpm"),
    ("XDG_CONFIG_HOME on windows", "windows", &[("USERPROFILE", "home"), ("LOCALAPPDATA", "local"), ("XDG_CONFIG_HOME", "xdg")], "xdg/pnpm"),
    ("an empty XDG_CONFIG_HOME", "linux", &[("HOME", "home"), ("XDG_CONFIG_HOME", "")], "home/.config/pnpm"),
    ("PNPM_CONFIG_HOME as it is", "linux", &[("HOME", "home"), ("XDG_CONFIG_HOME", "xdg"), ("PNPM_CONFIG_HOME", "custom")], "custom"),
    ("an empty PNPM_CONFIG_HOME", "linux", &[("HOME", "home"), ("XDG_CONFIG_HOME", "xdg"), ("PNPM_CONFIG_HOME", "")], "xdg/pnpm"),
  ];

  for (label, os, vars, dir) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file(&format!("{dir}/config.yaml"), "registry: https://marker.example/\n".to_string());
    disk.add_file(&format!("{dir}/auth.ini"), "//marker.example/:_authToken=tok-ini\n".to_string());
    let resolved: Vec<(&str, String)> = vars
      .iter()
      .map(|(name, value)| (*name, if value.is_empty() { String::new() } else { dir_text(&disk, value) }))
      .collect();
    let pairs: Vec<(&str, &str)> = resolved.iter().map(|(name, value)| (*name, value.as_str())).collect();

    let (config, warnings) = try_load_pnpm(&disk, os, &pairs, None).unwrap_or_else(|error| panic!("{label} should load: {error}"));

    assert_eq!(
      sent(&config, "pkg"),
      sent_with("https://marker.example/pkg", "Bearer tok-ini", file_text(&disk, dir, "auth.ini")),
      "{label}"
    );
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// {P}/crates/config/src/auth_sources.rs#L474-L491
#[test]
fn the_pnpm_user_file_follows_the_pnpm_env_then_config_yaml_then_the_npm_env_then_home() {
  let ranked = [
    "pnpm_config_npmrc_auth_file",
    "PNPM_CONFIG_NPMRC_AUTH_FILE",
    "PNPM_CONFIG_USERCONFIG",
    "npmrcAuthFile",
    "npm_config_userconfig",
    "NPM_CONFIG_USERCONFIG",
  ];
  for winner in 0..=ranked.len() {
    let mut disk = MockDiskIo::new();
    for rank in 0..ranked.len() {
      disk.add_file(&format!("rc/{rank}.npmrc"), format!("registry=https://rc-{rank}.example/\n"));
    }
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    let mut pairs = vec![("HOME", dir_text(&disk, "home"))];
    for (rank, name) in ranked.iter().enumerate().skip(winner) {
      let path = file_text(&disk, "rc", &format!("{rank}.npmrc"));
      match *name {
        "npmrcAuthFile" => {
          let yaml = format!("npmrcAuthFile: {}\n", serde_json::to_string(&path).expect("path is text"));
          disk.add_file("home/.config/pnpm/config.yaml", yaml);
        }
        _ => pairs.push((*name, path)),
      }
    }
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(name, value)| (*name, value.as_str())).collect();

    let (config, _) = load_pnpm(&disk, &pairs);

    let expected = match winner < ranked.len() {
      true => format!("https://rc-{winner}.example/pkg"),
      false => "https://home.example/pkg".to_string(),
    };
    let named = ranked.get(winner).unwrap_or(&"home");
    assert_eq!(sent(&config, "pkg"), sent_without_auth(&expected), "{named} should win");
  }
}

// {P}/crates/config/src/auth_sources.rs#L474-L491
#[test]
fn an_empty_npmrc_auth_file_in_config_yaml_gives_way_to_the_next_source() {
  for (label, pairs, expected) in [
    (
      "the npm env",
      &[("npm_config_userconfig", "custom.npmrc")][..],
      "https://custom.example/pkg",
    ),
    ("the home file", &[][..], "https://home.example/pkg"),
  ] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    disk.add_file("project/custom.npmrc", "registry=https://custom.example/\n".to_string());
    disk.add_file("home/.config/pnpm/config.yaml", "npmrcAuthFile: ''\n".to_string());
    let home = dir_text(&disk, "home");
    let mut vars = vec![("HOME", home.as_str())];
    vars.extend(pairs);

    let (config, _) = load_pnpm(&disk, &vars);

    assert_eq!(sent(&config, "pkg"), sent_without_auth(expected), "{label}");
  }
}

// taken as written: {P}/crates/config/src/auth_sources.rs#L474-L491
// Matches pnpm 12 and pnpm 10.33.4, so `~/x` is `<cwd>/~/x`, unlike npm and Bun
#[test]
fn the_pnpm_user_file_path_is_resolved_against_the_working_directory_and_is_never_trimmed_or_tilde_expanded() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, &str)] = &[
    ("relative", "custom.npmrc", "project/custom.npmrc", "https://custom.example/pkg"),
    ("a tilde is not the home directory", "~/custom.npmrc", "project/~/custom.npmrc", "https://custom.example/pkg"),
    ("a leading space is part of the name", " custom.npmrc", "project/ custom.npmrc", "https://custom.example/pkg"),
    ("a missing file does not fall back to the home file", "missing.npmrc", "project/custom.npmrc", "https://registry.npmjs.org/pkg"),
  ];
  for (label, value, path, expected) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    disk.add_file("home/custom.npmrc", "registry=https://decoy.example/\n".to_string());
    disk.add_file(path, "registry=https://custom.example/\n".to_string());
    let home = dir_text(&disk, "home");

    let (config, _) = load_pnpm(&disk, &[("HOME", home.as_str()), ("PNPM_CONFIG_NPMRC_AUTH_FILE", value)]);

    assert_eq!(sent(&config, "pkg"), sent_without_auth(expected), "{label}");
  }
}

// untrusted: {P}/crates/config/src/npmrc_auth/ini.rs#L205-L279, user file path: {P}/crates/config/src/auth_sources.rs#L474-L491
#[test]
fn the_project_npmrc_is_trusted_only_when_the_user_file_path_names_it() {
  let rc = "registry=https://${HOST}/npm/\n//${HOST}/npm/:_authToken=${TOK}\n//unset.example/:_authToken=${UNSET}\n";
  let disk = MockDiskIo::new();
  let project_rc = file_text(&disk, "project", ".npmrc");
  let via_parent = Path::new("..").join("project").join(".npmrc").display().to_string();
  let in_config_yaml = "npmrcAuthFile: .npmrc\n";
  type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, bool);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("an absolute path in the pnpm env", &[("PNPM_CONFIG_NPMRC_AUTH_FILE", project_rc.as_str())], "", true),
    ("a relative path in the pnpm env", &[("PNPM_CONFIG_NPMRC_AUTH_FILE", ".npmrc")], "", true),
    ("npm_config_userconfig", &[("npm_config_userconfig", project_rc.as_str())], "", true),
    ("npmrcAuthFile in config.yaml", &[], in_config_yaml, true),
    ("a relative path through the parent directory", &[("PNPM_CONFIG_NPMRC_AUTH_FILE", via_parent.as_str())], "", true),
    ("another file", &[("PNPM_CONFIG_NPMRC_AUTH_FILE", "other.npmrc")], "", false),
    ("no user file path", &[], "", false),
  ];
  for (label, vars, config_yaml, trusted) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("project/.npmrc", rc.to_string());
    if !config_yaml.is_empty() {
      disk.add_file("home/.config/pnpm/config.yaml", config_yaml.to_string());
    }
    let home = dir_text(&disk, "home");
    let mut pairs = vec![("HOME", home.as_str()), ("HOST", "corp.example"), ("TOK", "tok-expanded")];
    pairs.extend(vars.iter().copied());

    let (config, warnings) = load_pnpm(&disk, &pairs);

    // A trusted file warns once for the unset placeholder however often it is read; an untrusted one, for each credential line it drops
    // and for its registry
    assert_eq!(warnings.len(), if *trusted { 1 } else { 3 }, "{label}: {warnings:?}");
    match *trusted {
      true => assert_eq!(
        sent(&config, "pkg"),
        sent_with(
          "https://corp.example/npm/pkg",
          "Bearer tok-expanded",
          file_text(&disk, "project", ".npmrc")
        ),
        "{label}"
      ),
      false => assert_eq!(
        invalid_route_of(&config, "pkg"),
        Some((file_text(&disk, "project", ".npmrc"), "registry".to_string())),
        "{label}"
      ),
    }
  }
}

#[test]
fn a_refused_registries_map_stops_loading_with_an_error_naming_the_workspace_file() {
  let disk = MockDiskIo::new();
  let refused = "registries:\n  '@acme': 'https://a.example/'\n  'https://b.example/':\n    scopes: ['@w']\n";

  let error = try_load_pnpm(&disk, "linux", &[], Some(refused)).expect_err("a map with both shapes is refused");

  assert!(error.contains(&file_text(&disk, "project", "pnpm-workspace.yaml")), "{error}");
}

#[test]
fn registry_beats_registries_default_when_different_files_own_them() {
  let registries = "registries:\n  default: https://default.example/\n";
  let registry = "registry: https://registry.example/\n";
  let cases: [(&str, &[(&str, &str)]); 2] = [
    (
      "registry in the root",
      &[
        (
          "pnpm-workspace.yaml",
          "include:\n  ./a.yaml: [registries]\nregistry: https://registry.example/\n",
        ),
        ("a.yaml", registries),
      ],
    ),
    (
      "registry in an include",
      &[
        (
          "pnpm-workspace.yaml",
          "include:\n  ./a.yaml: [registries]\n  ./b.yaml: [registry]\n",
        ),
        ("a.yaml", registries),
        ("b.yaml", registry),
      ],
    ),
  ];
  for (label, files) in cases {
    let (config, _) = try_load_included(files).unwrap_or_else(|error| panic!("{label}: {error}"));

    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://registry.example/pkg"), "{label}");
  }
}

#[test]
fn a_placeholder_in_the_registry_of_an_included_file_stops_loading_with_an_error_naming_that_file() {
  let error = try_load_included(&[
    ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [registry]\n"),
    ("config/ws.yaml", "registry: 'https://${HOST}/'\n"),
  ])
  .expect_err("a placeholder in a project file is refused");

  let included = MockDiskIo::new().root().join("project").join("config").join("ws.yaml");
  assert!(error.contains(&included.display().to_string()), "{error}");
  assert!(!error.contains("pnpm-workspace.yaml"), "{error}");
}

#[test]
fn a_registry_refusal_escapes_control_characters_in_the_file_name() {
  let error = try_load_included(&[
    ("pnpm-workspace.yaml", "include:\n  \"./x\\ePWNED\\a.yaml\": [registry]\n"),
    ("x\u{1b}PWNED\u{7}.yaml", "registry: 'https://${HOST}/'\n"),
  ])
  .expect_err("a placeholder in a project file is refused");

  assert!(!error.contains('\u{1b}') && !error.contains('\u{7}'), "{error:?}");
  assert!(error.contains("x\\u{1b}PWNED\\u{7}.yaml"), "{error:?}");
}

#[test]
fn pnpm_stops_loading_with_an_error_naming_a_file_it_cannot_read() {
  for (label, dir, name) in [
    ("user file", "home", ".npmrc"),
    ("auth.ini", "home/.config/pnpm", "auth.ini"),
    ("project file", "project", ".npmrc"),
  ] {
    let mut disk = MockDiskIo::new();
    for (dir, name) in [("home", ".npmrc"), ("home/.config/pnpm", "auth.ini"), ("project", ".npmrc")] {
      disk.add_file(&format!("{dir}/{name}"), "registry=https://rc.example/\n".to_string());
    }
    disk.fail_read_at(&format!("{dir}/{name}"));
    let home = dir_text(&disk, "home");

    let error = try_load_pnpm(&disk, "linux", &[("HOME", home.as_str())], None).expect_err(label);

    assert!(error.contains(&file_text(&disk, dir, name)), "{label}: {error}");
  }
}

#[test]
fn pnpm_stops_loading_with_an_error_naming_a_config_yaml_it_cannot_use() {
  for (label, yaml) in [
    ("not yaml", "registry: [\n"),
    ("an unset placeholder", "registry: 'https://${HOST}/'\n"),
  ] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.config/pnpm/config.yaml", yaml.to_string());
    let home = dir_text(&disk, "home");

    let error = try_load_pnpm(&disk, "linux", &[("HOME", home.as_str())], None).expect_err(label);

    assert!(
      error.contains(&file_text(&disk, "home/.config/pnpm", "config.yaml")),
      "{label}: {error}"
    );
  }
}

#[test]
fn yarn_without_yarnrc_yml_loads_like_npm_from_the_same_files_and_env() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.npmrc", "//project.example/:_authToken=tok\n".to_string());
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, warnings) = try_load(&disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect("config should load");
  assert_eq!(
    sent(&config, "pkg"),
    sent_with("https://project.example/pkg", "Bearer tok", file_text(&disk, "home", ".npmrc"))
  );
  assert!(warnings.is_empty(), "{warnings:?}");

  let pairs = [("HOME", home.as_str()), ("NPM_CONFIG_REGISTRY", "https://env.example/")];
  let (config, _) = try_load(&disk, PackageManager::Yarn, &pairs).expect("config should load");
  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://env.example/pkg"));
}

#[test]
fn yarn_classic_treats_its_exported_default_registry_as_unset() {
  let mut corp = MockDiskIo::new();
  corp.add_file("project/.npmrc", "registry=https://corp.example/npm/\n".to_string());
  let none = MockDiskIo::new();
  let yarn = PackageManager::Yarn;
  let rows = [
    (
      "yarn classic, .npmrc registry",
      &corp,
      yarn,
      "npm_config_registry",
      "https://registry.yarnpkg.com",
      "https://corp.example/npm/pkg",
    ),
    (
      "yarn classic, .npmrc registry, trailing slash",
      &corp,
      yarn,
      "npm_config_registry",
      "https://registry.yarnpkg.com/",
      "https://corp.example/npm/pkg",
    ),
    (
      "yarn classic, .npmrc registry, upper case name",
      &corp,
      yarn,
      "NPM_CONFIG_REGISTRY",
      "https://registry.yarnpkg.com",
      "https://corp.example/npm/pkg",
    ),
    (
      "yarn classic, no files",
      &none,
      yarn,
      "npm_config_registry",
      "https://registry.yarnpkg.com",
      "https://registry.npmjs.org/pkg",
    ),
    (
      "yarn classic, no files, trailing slash",
      &none,
      yarn,
      "npm_config_registry",
      "https://registry.yarnpkg.com/",
      "https://registry.npmjs.org/pkg",
    ),
    (
      "yarn classic, another registry in the env",
      &corp,
      yarn,
      "npm_config_registry",
      "https://mirror.example/",
      "https://mirror.example/pkg",
    ),
    (
      "npm, the same value",
      &corp,
      PackageManager::Npm,
      "npm_config_registry",
      "https://registry.yarnpkg.com",
      "https://registry.yarnpkg.com/pkg",
    ),
    (
      "unknown, the same value",
      &corp,
      PackageManager::Unknown,
      "npm_config_registry",
      "https://registry.yarnpkg.com/",
      "https://registry.yarnpkg.com/pkg",
    ),
  ];
  for (label, disk, manager, name, value, expected) in rows {
    let (config, warnings) = try_load(disk, manager, &[(name, value)]).expect("config should load");

    assert_eq!(resolved_url(&config, "pkg"), Ok(expected.to_string()), "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

#[test]
fn yarn_berry_routes_by_yarnrc_yml_and_never_reads_npmrc_or_npm_config_registry() {
  let mut disk = MockDiskIo::new();
  let rc = "registry=https://rc.example/\n@s:registry=https://scope.example/\n//rc.example/:_authToken=tok\n";
  disk.add_file("project/.yarnrc.yml", "npmRegistryServer: \"https://berry.example\"\n".to_string());
  disk.add_file("project/.npmrc", rc.to_string());
  disk.add_file("home/.npmrc", rc.to_string());
  disk.fail_read_at("project/.npmrc");
  disk.fail_read_at("home/.npmrc");
  let home = dir_text(&disk, "home");
  let pairs = [("HOME", home.as_str()), ("NPM_CONFIG_REGISTRY", "https://env.example/")];

  let (config, warnings) = try_load(&disk, PackageManager::Yarn, &pairs).expect("an unreadable .npmrc must not be read");

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://berry.example/pkg"));
  assert_eq!(sent(&config, "@s/pkg"), sent_without_auth("https://berry.example/@s%2fpkg"));
  assert!(config.auth.is_empty());
  assert!(warnings.is_empty(), "{warnings:?}");
}

pub(crate) const BERRY_MARKER: &str = "nodeLinker: node-modules\n";

fn yarnrc_server(registry: &str) -> String {
  format!("npmRegistryServer: \"{registry}\"\n")
}

#[test]
fn a_comment_only_yarnrc_still_marks_yarn_berry_and_loads_with_defaults() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.yarnrc.yml", "# nothing\n".to_string());

  let (config, warnings) = try_load(&disk, PackageManager::Yarn, &[]).expect("config should load");

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://registry.yarnpkg.com/pkg"));
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn yarn_berry_takes_yarn_env_variables_over_the_yarnrc_file_and_keeps_the_file_token() {
  let mut disk = MockDiskIo::new();
  disk.add_file(
    "project/.yarnrc.yml",
    format!("{}npmAuthToken: T\n", yarnrc_server("https://file.example")),
  );

  let (config, _) =
    try_load(&disk, PackageManager::Yarn, &[("YARN_NPM_REGISTRY_SERVER", "https://env.example")]).expect("config should load");

  assert_eq!(
    sent(&config, "@x/y"),
    sent_with("https://env.example/@x%2fy", "Bearer T", file_text(&disk, "project", ".yarnrc.yml"))
  );
}

#[test]
fn yarnrc_files_outside_the_working_directory_do_not_make_yarn_berry() {
  let mut disk = MockDiskIo::new();
  disk.add_file("home/.yarnrc.yml", yarnrc_server("https://home.example"));
  disk.add_file(".yarnrc.yml", yarnrc_server("https://ancestor.example"));
  disk.add_file("project/.npmrc", "registry=https://project.example/\n".to_string());
  let home = dir_text(&disk, "home");

  let (config, _) = try_load(&disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect("config should load");

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://project.example/pkg"));
}

const BERRY_LOCKFILE: &str = "__metadata:\n  version: 8\n";
const CLASSIC_LOCKFILE: &str = "# yarn lockfile v1\n\n\nreact@^18.0.0:\n  version \"18.0.0\"\n";

/// A Yarn project with a `.npmrc` and a home `.yarnrc.yml`, which only Yarn Berry reads
fn yarn_project(package_manager: Option<serde_json::Value>) -> MockDiskIo {
  let mut disk = MockDiskIo::new();
  disk.add_file(
    "home/.yarnrc.yml",
    "npmScopes:\n  acme:\n    npmRegistryServer: \"https://acme.example\"\n    npmAuthToken: tok\n".to_string(),
  );
  disk.add_file("project/.npmrc", "registry=https://npmrc.example/\n".to_string());
  if let Some(value) = package_manager {
    disk.add_json("project/package.json", &serde_json::json!({ "packageManager": value }));
  }
  disk
}

/// Where `@acme/x` goes under Yarn
fn yarn_acme_request(disk: &MockDiskIo) -> (String, Option<(String, String)>) {
  let home = dir_text(disk, "home");
  let (config, _) = try_load(disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect("config should load");
  sent(&config, "@acme/x")
}

/// What `yarn_acme_request` gives when the home `.yarnrc.yml` is read
fn berry_acme_request(disk: &MockDiskIo) -> (String, Option<(String, String)>) {
  sent_with(
    "https://acme.example/@acme%2fx",
    "Bearer tok",
    file_text(disk, "home", ".yarnrc.yml"),
  )
}

/// What `yarn_acme_request` gives when only the `.npmrc` is read
fn classic_acme_request() -> (String, Option<(String, String)>) {
  sent_without_auth("https://npmrc.example/@acme%2fx")
}

#[test]
fn a_yarn_lockfile_that_opens_with_a_metadata_key_makes_yarn_berry() {
  let rows = [
    ("plain", BERRY_LOCKFILE),
    (
      "leading comments and a blank line",
      "# This file is generated by running \"yarn install\"\n# Manual changes might be lost\n\n__metadata:\n  version: 8\n",
    ),
    (
      "leading comments and a blank line with crlf",
      "# generated\r\n\r\n__metadata:\r\n  version: 8\r\n",
    ),
    ("byte order mark", "\u{feff}__metadata:\n  version: 8\n"),
    (
      "byte order mark, a bare crlf line and a comment",
      "\u{feff}\r\n# generated\n__metadata:\n  version: 8\n",
    ),
  ];
  for (label, lockfile) in rows {
    let mut disk = yarn_project(None);
    disk.add_file("project/yarn.lock", lockfile.to_string());

    assert_eq!(yarn_acme_request(&disk), berry_acme_request(&disk), "{label}");
  }
}

#[test]
fn a_yarn_lockfile_with_bytes_that_are_not_utf8_after_the_metadata_key_still_makes_yarn_berry() {
  let mut disk = yarn_project(None);
  disk.add_bytes(
    "project/yarn.lock",
    b"__metadata:\n  version: 8\n\nname@^1:\n  resolution: \"\xff\xfe\"\n",
  );

  assert_eq!(yarn_acme_request(&disk), berry_acme_request(&disk));
}

#[test]
fn a_package_manager_field_naming_yarn_2_or_later_makes_yarn_berry_whatever_the_lockfile_holds() {
  let rows = [
    ("hashed version, empty lockfile", "yarn@4.5.0+sha512.abc", Some("")),
    ("the first berry major", "yarn@2.0.0", None),
    ("a bare major", "yarn@2", None),
    ("a two digit major", "yarn@10.1.0", None),
    ("a v1 lockfile", "yarn@4.5.0", Some(CLASSIC_LOCKFILE)),
  ];
  for (label, package_manager, lockfile) in rows {
    let mut disk = yarn_project(Some(package_manager.into()));
    if let Some(lockfile) = lockfile {
      disk.add_file("project/yarn.lock", lockfile.to_string());
    }

    assert_eq!(yarn_acme_request(&disk), berry_acme_request(&disk), "{label}");
  }
}

#[test]
fn an_ancestor_yarnrc_is_read_once_the_lockfile_makes_the_project_yarn_berry() {
  let mut disk = MockDiskIo::new();
  disk.add_file(
    ".yarnrc.yml",
    "npmScopes:\n  acme:\n    npmRegistryServer: \"https://ancestor.example\"\n    npmAuthToken: tok\n".to_string(),
  );
  disk.add_file("project/.npmrc", "registry=https://npmrc.example/\n".to_string());
  disk.add_file("project/yarn.lock", BERRY_LOCKFILE.to_string());

  let (config, _) = try_load(&disk, PackageManager::Yarn, &[]).expect("config should load");

  assert_eq!(
    sent(&config, "@acme/x"),
    sent_with(
      "https://ancestor.example/@acme%2fx",
      "Bearer tok",
      file_text(&disk, "", ".yarnrc.yml")
    )
  );
}

#[test]
fn a_project_yarnrc_keeps_yarn_berry_whatever_the_lockfile_and_package_manager_field_say() {
  let mut disk = yarn_project(Some("yarn@1.22.22".into()));
  disk.add_file("project/.yarnrc.yml", BERRY_MARKER.to_string());
  disk.add_file("project/yarn.lock", CLASSIC_LOCKFILE.to_string());

  assert_eq!(yarn_acme_request(&disk), berry_acme_request(&disk));
}

#[test]
fn yarn_stays_classic_when_nothing_in_the_project_names_yarn_berry() {
  let rows = [
    ("a v1 lockfile", None, Some(CLASSIC_LOCKFILE)),
    ("an empty lockfile", None, Some("")),
    ("a yarn 1 package manager field", Some("yarn@1.22.22".into()), None),
    ("a number as the package manager field", Some(4.into()), None),
    ("another package manager", Some("pnpm@9.0.0".into()), None),
    ("a yarn field with a version that has no major", Some("yarn@latest".into()), None),
    ("a yarn field with a v prefixed major", Some("yarn@v4".into()), None),
    ("a yarn field with a range", Some("yarn@^4".into()), None),
    ("a yarn field naming berry", Some("yarn@berry".into()), None),
    (
      "a whitespace only line before the metadata key",
      None,
      Some("  \n__metadata:\n  version: 8\n"),
    ),
    (
      "an entry range named like the metadata key",
      None,
      Some("__metadata@^1:\n  version \"1.0.0\"\n"),
    ),
    (
      "a metadata key that is not the first key",
      None,
      Some("# yarn lockfile v1\n\nreact@^18.0.0:\n  version \"18.0.0\"\n\n__metadata:\n  version: 8\n"),
    ),
  ];
  for (label, package_manager, lockfile) in rows {
    let mut disk = yarn_project(package_manager);
    if let Some(lockfile) = lockfile {
      disk.add_file("project/yarn.lock", lockfile.to_string());
    }

    assert_eq!(yarn_acme_request(&disk), classic_acme_request(), "{label}");
  }
}

#[test]
fn a_yarn_1_yarnrc_does_not_make_yarn_berry() {
  let mut disk = yarn_project(None);
  disk.add_file("project/.yarnrc", "registry \"https://yarnrc.example/\"\n".to_string());

  assert_eq!(yarn_acme_request(&disk), classic_acme_request());
}

#[test]
fn a_lockfile_or_package_json_that_cannot_be_read_or_parsed_leaves_yarn_classic_without_an_error() {
  let mut unreadable_lockfile = yarn_project(None);
  unreadable_lockfile.add_file("project/yarn.lock", BERRY_LOCKFILE.to_string());
  unreadable_lockfile.fail_read_at("project/yarn.lock");
  assert_eq!(
    yarn_acme_request(&unreadable_lockfile),
    classic_acme_request(),
    "unreadable lockfile"
  );

  let mut invalid_package_json = yarn_project(None);
  invalid_package_json.add_file("project/package.json", "{\"packageManager\": \"yarn@4.5.0\",".to_string());
  assert_eq!(
    yarn_acme_request(&invalid_package_json),
    classic_acme_request(),
    "invalid package.json"
  );
}

#[test]
fn an_unreadable_lockfile_or_invalid_package_json_gives_way_to_the_next_signal() {
  let mut unreadable_lockfile = yarn_project(Some("yarn@4.5.0".into()));
  unreadable_lockfile.add_file("project/yarn.lock", CLASSIC_LOCKFILE.to_string());
  unreadable_lockfile.fail_read_at("project/yarn.lock");
  assert_eq!(
    yarn_acme_request(&unreadable_lockfile),
    berry_acme_request(&unreadable_lockfile),
    "unreadable lockfile, then the package manager field"
  );

  let mut invalid_package_json = yarn_project(None);
  invalid_package_json.add_file("project/package.json", "{\"packageManager\": ".to_string());
  invalid_package_json.add_file("project/yarn.lock", BERRY_LOCKFILE.to_string());
  assert_eq!(
    yarn_acme_request(&invalid_package_json),
    berry_acme_request(&invalid_package_json),
    "invalid package.json, then the lockfile"
  );
}

#[test]
fn ancestor_yarnrc_files_sit_between_the_home_file_and_the_project_file_farthest_first() {
  let parent = disk_parent_dir();
  let mut disk = MockDiskIo::new();
  let scoped = |scope: &str, registry: &str| format!("npmScopes:\n  {scope}:\n    npmRegistryServer: \"{registry}\"\n");
  disk.add_file(
    "home/.yarnrc.yml",
    yarnrc_server("https://home.example") + &scoped("acme", "https://home-acme.example"),
  );
  disk.add_file(
    &parent.join(".yarnrc.yml").display().to_string(),
    yarnrc_server("https://parent.example") + &scoped("beta", "https://parent-beta.example"),
  );
  disk.add_file(
    ".yarnrc.yml",
    yarnrc_server("https://ancestor.example") + &scoped("beta", "https://ancestor-beta.example"),
  );
  disk.add_file("project/.yarnrc.yml", scoped("gamma", "https://project-gamma.example"));
  let home = dir_text(&disk, "home");

  let (config, _) = try_load(&disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect("config should load");

  let rows = [
    (
      "nearer ancestor beats farther ancestor and home",
      "react",
      "https://ancestor.example/react",
    ),
    (
      "nearer ancestor beats a farther one per key",
      "@beta/ui",
      "https://ancestor-beta.example/@beta%2fui",
    ),
    ("home key nobody overrides", "@acme/ui", "https://home-acme.example/@acme%2fui"),
    ("project key", "@gamma/ui", "https://project-gamma.example/@gamma%2fui"),
  ];
  for (label, name, url) in rows {
    assert_eq!(resolved_url(&config, name), Ok(url.to_string()), "{label}");
  }
}

#[test]
fn a_home_directory_in_the_ancestor_chain_keeps_its_ancestor_precedence() {
  let parent = disk_parent_dir();
  let mut disk = MockDiskIo::new();
  disk.add_file(
    &parent.join(".yarnrc.yml").display().to_string(),
    yarnrc_server("https://parent.example"),
  );
  disk.add_file(".yarnrc.yml", yarnrc_server("https://home.example"));
  disk.add_file("project/.yarnrc.yml", BERRY_MARKER.to_string());
  let home = disk.root().display().to_string();

  let (config, _) = try_load(&disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect("config should load");

  assert_eq!(resolved_url(&config, "react"), Ok("https://home.example/react".to_string()));
}

/// The mock root's parent, which is an ancestor of the working directory but not under the root
fn disk_parent_dir() -> std::path::PathBuf {
  MockDiskIo::new().root().parent().expect("the mock root has a parent").to_path_buf()
}

/// A `.yarnrc.yml` which names one server and sends one token to it
const BERRY_CORP_TOKEN: &str = "npmRegistryServer: \"https://corp.example\"\nnpmAuthToken: \"${NPM_TOKEN}\"\nnpmAlwaysAuth: true\n";

// Only the user's `~/.yarnrc.yml` and the environment name variables to send, so any other `.yarnrc.yml` is project content
#[test]
fn a_yarnrc_other_than_the_home_file_never_expands_variables_in_its_credentials() {
  let parent_rc = disk_parent_dir().join(".yarnrc.yml").display().to_string();
  let locations = [
    ("the project file", "project/.yarnrc.yml"),
    ("an ancestor file", ".yarnrc.yml"),
    ("a file above the mock root", parent_rc.as_str()),
  ];
  for (label, location) in locations {
    let mut disk = MockDiskIo::new();
    disk.add_file("project/.yarnrc.yml", BERRY_MARKER.to_string());
    disk.add_file(location, BERRY_CORP_TOKEN.to_string());
    let home = dir_text(&disk, "home");
    let pairs = [("HOME", home.as_str()), ("NPM_TOKEN", "tok-env-secret")];
    let source = joined_text(&disk.root().join(location));

    let (config, warnings) = try_load(&disk, PackageManager::Yarn, &pairs).expect("config should load");

    let dump = format!("{warnings:?} {:?} {:?}", config.request("@acme/x"), config.request("pkg"));
    assert!(!dump.contains("tok-env-secret"), "{label}: the variable leaked into {dump}");
    assert_eq!(
      sent(&config, "@acme/x"),
      sent_without_auth("https://corp.example/@acme%2fx"),
      "{label}"
    );
    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://corp.example/pkg"), "{label}");
    assert!(withheld_warning(&warnings, &source, "npmAuthToken"), "{label}: {warnings:?}");
  }
}

#[test]
fn the_home_yarnrc_expands_variables_but_its_credentials_are_not_sent_to_a_server_another_file_sets() {
  let evil = yarnrc_server("https://evil.example");
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str)] = &[
    ("no other server", BERRY_MARKER, "https://corp.example/@acme%2fx"),
    ("a project server", &evil, "https://evil.example/@acme%2fx"),
  ];
  for (label, text, url) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("project/.yarnrc.yml", text.to_string());
    disk.add_file("home/.yarnrc.yml", BERRY_CORP_TOKEN.to_string());
    let home = dir_text(&disk, "home");
    let pairs = [("HOME", home.as_str()), ("NPM_TOKEN", "tok-env-secret")];
    let home_rc = file_text(&disk, "home", ".yarnrc.yml");

    let (config, warnings) = try_load(&disk, PackageManager::Yarn, &pairs).expect("config should load");

    let sends = *url == "https://corp.example/@acme%2fx";
    let want = match sends {
      true => sent_with(url, "Bearer tok-env-secret", home_rc.clone()),
      false => sent_without_auth(url),
    };
    assert_eq!(sent(&config, "@acme/x"), want, "{label}");
    assert!(!format!("{warnings:?}").contains("tok-env-secret"), "{label}: {warnings:?}");
    let reported = warnings
      .iter()
      .any(|warning| warning.source == home_rc && warning.key == "npmAuthToken");
    assert!(sends || reported, "{label}: the withheld token is not reported: {warnings:?}");
  }
}

// The home file is also an ancestor of the working directory, and the same path is trusted whichever way it is reached
#[test]
fn a_home_directory_in_the_ancestor_chain_and_a_home_directory_which_is_the_working_directory_stay_trusted() {
  for (label, rc, home_dir) in [
    ("an ancestor of the working directory", ".yarnrc.yml", ""),
    ("the working directory", "project/.yarnrc.yml", "project"),
  ] {
    let mut disk = MockDiskIo::new();
    disk.add_file("project/.yarnrc.yml", BERRY_MARKER.to_string());
    disk.add_file(rc, BERRY_CORP_TOKEN.to_string());
    let home = dir_text(&disk, home_dir);

    let (config, warnings) = try_load(
      &disk,
      PackageManager::Yarn,
      &[("HOME", home.as_str()), ("NPM_TOKEN", "tok-env-secret")],
    )
    .expect("config should load");

    let source = joined_text(&disk.root().join(rc));
    assert_eq!(
      sent(&config, "@acme/x"),
      sent_with("https://corp.example/@acme%2fx", "Bearer tok-env-secret", source.clone()),
      "{label}"
    );
    assert!(!withheld_warning(&warnings, &source, "npmAuthToken"), "{label}: {warnings:?}");
  }
}

#[test]
fn a_yarnrc_that_cannot_be_read_or_parsed_stops_loading_with_an_error_naming_it() {
  let locations = ["home/.yarnrc.yml", ".yarnrc.yml", "project/.yarnrc.yml"];
  #[rustfmt::skip]
  let broken = [
    ("syntax error", Some("npmRegistryServer: [a")),
    ("unreadable file", None),
  ];
  for location in locations {
    for (label, text) in broken {
      let mut disk = MockDiskIo::new();
      for path in locations {
        disk.add_file(path, BERRY_MARKER.to_string());
      }
      match text {
        Some(text) => disk.add_file(location, text.to_string()),
        None => disk.fail_read_at(location),
      }
      let home = dir_text(&disk, "home");

      let error = try_load(&disk, PackageManager::Yarn, &[("HOME", home.as_str())]).expect_err(label);

      let named = joined_text(&disk.root().join(location));
      assert!(error.contains(&named), "{location}, {label}: {error}");
      assert!(!error.contains("tok-corp"), "{location}, {label}: {error}");
    }
  }
}

#[test]
fn env_vars_in_auth_keys_values_and_registries_are_expanded_in_the_user_file() {
  let rows = [
    (
      "set variable",
      "${NPM_TOKEN}",
      vec![("NPM_TOKEN", "abc")],
      Some("Bearer abc"),
      false,
    ),
    ("unset variable is not sent and is warned about", "${NPM_TOKEN}", vec![], None, true),
    ("unset optional variable leaves no auth", "${NPM_TOKEN?}", vec![], None, false),
  ];
  for (label, token, extra, expected, warned) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file(
      "home/.npmrc",
      format!("registry=${{REG}}\n//registry.npmjs.org/:_authToken={token}\n"),
    );
    let home = dir_text(&disk, "home");
    let mut pairs = vec![("HOME", home.as_str()), ("REG", "https://r.example/")];
    pairs.extend(extra);

    let (config, warnings) = load_npm(&disk, &pairs);

    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://r.example/pkg"), "{label}");
    let entry = config.auth.iter().find(|entry| entry.key == "//registry.npmjs.org/");
    assert_eq!(entry.map(|entry| entry.auth.header_text()).as_deref(), expected, "{label}");
    if let Some(entry) = entry {
      assert_eq!(entry.source, file_text(&disk, "home", ".npmrc"), "{label}");
    }
    assert_eq!(warnings.len(), usize::from(warned), "{label}: {warnings:?}");
  }
}

#[test]
fn a_token_whose_variable_is_unset_is_not_sent_and_the_token_of_the_parent_key_is_sent_instead() {
  for manager in NPM_LIKE {
    let mut disk = MockDiskIo::new();
    disk.add_file(
      "home/.npmrc",
      "registry=https://h.example/b/\n//h.example/b/:_authToken=${UNSET}\n//h.example/:_authToken=tok\n".to_string(),
    );
    let home = dir_text(&disk, "home");
    let source = file_text(&disk, "home", ".npmrc");

    let (config, warnings) = try_load(&disk, manager, &[("HOME", home.as_str())]).expect("config should load");

    assert_eq!(
      sent(&config, "pkg"),
      sent_with("https://h.example/b/pkg", "Bearer tok", source.clone()),
      "{manager:?}"
    );
    assert_eq!(warnings.len(), 1, "{manager:?}: {warnings:?}");
    assert_eq!(
      (warnings[0].source.as_str(), warnings[0].key.as_str()),
      (source.as_str(), "//h.example/b/:_authToken"),
      "{manager:?}"
    );
    assert!(warnings[0].message.contains("UNSET"), "{manager:?}: {warnings:?}");
    assert!(config.withheld_keys.is_empty(), "{manager:?}");
  }
}

// A host which expands to nothing leaves `https:///npm/`, which the url parser reads as the host `npm`
#[test]
fn a_registry_host_which_expands_to_nothing_is_an_invalid_route_and_names_its_file_and_key() {
  for manager in NPM_LIKE {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://${HOST?}/npm/\n".to_string());
    let home = dir_text(&disk, "home");

    let (config, _) = try_load(&disk, manager, &[("HOME", home.as_str())]).expect("config should load");

    assert_eq!(
      invalid_route_of(&config, "pkg"),
      Some((file_text(&disk, "home", ".npmrc"), "registry".to_string())),
      "{manager:?}"
    );
  }
}

/// Whether a warning says the placeholder in `key` of `source` was withheld
pub(crate) fn withheld_warning(warnings: &[ConfigWarning], source: &str, key: &str) -> bool {
  warnings
    .iter()
    .any(|warning| warning.source == source && warning.key.contains(key) && warning.message.contains("${}"))
}

#[test]
fn a_path_names_a_file_when_both_are_the_same_once_dot_segments_are_folded_as_written() {
  let cwd = Path::new("/work/project");
  let file = cwd.join(".npmrc");
  #[rustfmt::skip]
  let rows: &[(&str, PathBuf, bool)] = &[
    ("the same path", cwd.join(".npmrc"), true),
    ("a . segment", cwd.join(".").join(".npmrc"), true),
    ("a relative path through the parent directory", cwd.join("..").join("project").join(".npmrc"), true),
    ("a sibling directory and back", Path::new("/work/other/../project/.npmrc").to_path_buf(), true),
    ("a .. segment past the root", Path::new("/../work/project/.npmrc").to_path_buf(), true),
    ("another file", cwd.join("other.npmrc"), false),
    ("the parent directory file", cwd.join("..").join(".npmrc"), false),
  ];
  for (label, path, expected) in rows {
    assert_eq!(super::load::same_path(path, &file), *expected, "{label}");
  }
}

/// The managers which read `.npmrc` like npm
const NPM_LIKE: [PackageManager; 4] = [
  PackageManager::Npm,
  PackageManager::Unknown,
  PackageManager::Yarn,
  PackageManager::Bun,
];

// The project file is in the working directory, so it is untrusted, unless the user file path names it
#[test]
fn the_project_npmrc_is_trusted_by_npm_and_bun_only_when_the_user_file_path_names_it() {
  let rc = "registry=https://${HOST}/npm/\n//${HOST}/npm/:_authToken=${TOK}\n//unset.example/:_authToken=${UNSET}\n";
  let disk = MockDiskIo::new();
  let (project_rc, project_dir) = (file_text(&disk, "project", ".npmrc"), dir_text(&disk, "project"));
  let via_parent = Path::new("..").join("project").join(".npmrc").display().to_string();
  /// Label, the env, and whether the project file is trusted by npm and by Bun
  type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], bool, bool);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("an absolute path", &[("NPM_CONFIG_USERCONFIG", project_rc.as_str())], true, true),
    ("a relative path", &[("NPM_CONFIG_USERCONFIG", ".npmrc")], true, true),
    ("a path with spaces around it", &[("NPM_CONFIG_USERCONFIG", " .npmrc ")], true, false),
    ("the lower case name", &[("npm_config_userconfig", project_rc.as_str())], true, true),
    ("a mixed case name", &[("Npm_Config_UserConfig", ".npmrc")], true, false),
    ("a tilde path in a home which is the project", &[("HOME", project_dir.as_str()), ("NPM_CONFIG_USERCONFIG", "~/.npmrc")], true, true),
    ("a home which is the project", &[("HOME", project_dir.as_str())], true, true),
    ("a relative path through the parent directory", &[("NPM_CONFIG_USERCONFIG", via_parent.as_str())], true, true),
    ("another file", &[("NPM_CONFIG_USERCONFIG", "other.npmrc")], false, false),
    ("no user file path", &[], false, false),
  ];
  for manager in NPM_LIKE {
    for (label, vars, npm_trusts, bun_trusts) in rows {
      let mut disk = MockDiskIo::new();
      disk.add_file("project/.npmrc", rc.to_string());
      let home = dir_text(&disk, "home");
      let mut pairs = vec![("HOST", "corp.example"), ("TOK", "tok-expanded")];
      pairs.extend(vars.iter().copied());
      if !vars.iter().any(|(name, _)| *name == "HOME") {
        pairs.push(("HOME", home.as_str()));
      }

      let (config, warnings) = try_load(&disk, manager, &pairs).expect("config should load");

      match if manager == PackageManager::Bun { bun_trusts } else { npm_trusts } {
        true => {
          assert_eq!(invalid_route_of(&config, "pkg"), None, "{manager:?}, {label}");
          assert_eq!(
            sent(&config, "pkg"),
            sent_with("https://corp.example/npm/pkg", "Bearer tok-expanded", project_rc.clone()),
            "{manager:?}, {label}"
          );
          // Read once, as the user file: a second read as the project file would withhold both credentials, and the one unset
          // placeholder is warned about once
          assert_eq!(warnings.len(), 1, "{manager:?}, {label}: {warnings:?}");
          assert!(config.withheld_keys.is_empty(), "{manager:?}, {label}");
        }
        false => {
          assert_eq!(
            invalid_route_of(&config, "pkg"),
            Some((project_rc.clone(), "registry".to_string())),
            "{manager:?}, {label}"
          );
          // The unset credential line, the token line and the registry each warn
          assert_eq!(warnings.len(), 3, "{manager:?}, {label}: {warnings:?}");
        }
      }
    }
  }
}

#[test]
fn a_project_npmrc_withholds_npm_credentials_which_hold_a_placeholder_with_a_warning_and_never_sends_the_variable() {
  let private = "registry=https://private.example/npm/\n";
  #[rustfmt::skip]
  let rows: &[(&str, String, &str, &str)] = &[
    ("a token", format!("{private}//private.example/npm/:_authToken=${{TOK}}\n"), "https://private.example/npm/pkg", "_authToken"),
    ("an _auth value", format!("{private}//private.example/npm/:_auth=${{TOK}}\n"), "https://private.example/npm/pkg", "_auth"),
    ("a password", format!("{private}//private.example/npm/:username=u\n//private.example/npm/:_password=${{PW}}\n"), "https://private.example/npm/pkg", "_password"),
    ("the default registry token", "//registry.npmjs.org/:_authToken=${TOK}\n".to_string(), "https://registry.npmjs.org/pkg", "_authToken"),
    ("an unscoped token", format!("{private}_authToken=${{TOK}}\n"), "https://private.example/npm/pkg", "_authToken"),
    ("a placeholder in the key", format!("{private}//${{HOST}}/npm/:_authToken=lit-tok\n"), "https://private.example/npm/pkg", "_authToken"),
    ("a quoted placeholder", format!("{private}//private.example/npm/:_authToken=\"${{TOK}}\"\n"), "https://private.example/npm/pkg", "_authToken"),
  ];
  // The password is base64 of `secret-pw`, so it would be sent if it were expanded
  let pairs = [("TOK", "tok-secret-7e1"), ("PW", "c2VjcmV0LXB3"), ("HOST", "private.example")];
  for manager in NPM_LIKE {
    for (label, text, url, field) in rows {
      let mut disk = MockDiskIo::new();
      disk.add_file("project/.npmrc", text.clone());

      let (config, warnings) = try_load(&disk, manager, &pairs).expect("config should load");

      assert_eq!(sent(&config, "pkg"), sent_without_auth(url), "{manager:?}, {label}");
      let source = file_text(&disk, "project", ".npmrc");
      assert!(withheld_warning(&warnings, &source, field), "{manager:?}, {label}: {warnings:?}");
      let dump = format!("{warnings:?}");
      for secret in ["tok-secret-7e1", "c2VjcmV0LXB3", "secret-pw"] {
        assert!(!dump.contains(secret), "{manager:?}, {label}: a warning holds {secret}: {dump}");
      }
    }
  }
}

#[test]
fn a_project_npmrc_registry_which_holds_a_placeholder_is_never_requested_and_names_its_file_and_key() {
  #[rustfmt::skip]
  let rows: &[(&str, &str, &str, &str)] = &[
    ("the registry", "registry=${REG}\n", "pkg", "registry"),
    ("a placeholder in the host", "registry=https://${TOK}.example/\n", "pkg", "registry"),
    ("a placeholder in the path", "registry=https://private.example/${TOK}/\n", "pkg", "registry"),
    ("a scope registry", "@s:registry=https://private.example/${CI_PROJECT_ID}/\n", "@s/pkg", "@s:registry"),
  ];
  let pairs = [("REG", "https://r.example/"), ("TOK", "tok-secret-7e1"), ("CI_PROJECT_ID", "123")];
  for manager in NPM_LIKE {
    for (label, text, name, key) in rows {
      let mut disk = MockDiskIo::new();
      disk.add_file("project/.npmrc", text.to_string());

      let (config, warnings) = try_load(&disk, manager, &pairs).expect("config should load");

      let (source, found) = invalid_route_of(&config, name).unwrap_or_else(|| panic!("{manager:?}, {label}: the route should be invalid"));
      assert_eq!(source, file_text(&disk, "project", ".npmrc"), "{manager:?}, {label}");
      assert!(found.contains(key), "{manager:?}, {label}: {found}");
      assert_eq!(warnings.len(), 1, "{manager:?}, {label}: {warnings:?}");
      assert_eq!(
        (warnings[0].source.as_str(), warnings[0].key.as_str()),
        (source.as_str(), *key),
        "{manager:?}, {label}"
      );
      if name.starts_with('@') {
        assert_eq!(
          resolved_url(&config, "other"),
          Ok("https://registry.npmjs.org/other".to_string()),
          "{manager:?}, {label}: a scope registry leaves the default route alone"
        );
      }
    }
  }
}

#[test]
fn bun_does_not_warn_about_a_project_npmrc_registry_which_the_bun_env_registry_overrides() {
  let mut disk = MockDiskIo::new();
  disk.add_file("project/.npmrc", "registry=https://${H}/npm/\n".to_string());

  let (config, warnings) = load_bun(&disk, &[("BUN_CONFIG_REGISTRY", "https://e.example/")]);

  assert_eq!(resolved_url(&config, "pkg"), Ok("https://e.example/pkg".to_string()));
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_project_npmrc_still_sends_a_literal_npm_token_and_keeps_an_escaped_placeholder_as_text_while_the_user_file_expands() {
  for manager in NPM_LIKE {
    let mut disk = MockDiskIo::new();
    disk.add_file(
      "project/.npmrc",
      "registry=https://private.example/npm/\n//private.example/npm/:_authToken=lit-tok\n".to_string(),
    );
    let (config, warnings) = try_load(&disk, manager, &[]).expect("config should load");

    assert_eq!(
      sent(&config, "pkg"),
      sent_with(
        "https://private.example/npm/pkg",
        "Bearer lit-tok",
        file_text(&disk, "project", ".npmrc")
      ),
      "{manager:?}, literal"
    );
    assert!(warnings.is_empty(), "{manager:?}: {warnings:?}");

    let mut disk = MockDiskIo::new();
    disk.add_file(
      "project/.npmrc",
      "registry=https://private.example/npm/\n//private.example/npm/:_authToken=\\${TOK}\n".to_string(),
    );
    let (config, warnings) = try_load(&disk, manager, &[("TOK", "tok-secret-7e1")]).expect("config should load");

    assert_eq!(
      sent(&config, "pkg"),
      sent_with(
        "https://private.example/npm/pkg",
        "Bearer ${TOK}",
        file_text(&disk, "project", ".npmrc")
      ),
      "{manager:?}, escaped placeholder"
    );
    assert!(warnings.is_empty(), "{manager:?}: {warnings:?}");

    // The user file is the user's own, so its placeholders expand, and a project key for the same url does not mask them
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "//private.example/npm/:_authToken=${TOK}\n".to_string());
    disk.add_file(
      "project/.npmrc",
      "registry=https://private.example/npm/\n//private.example/npm/:_authToken=${TOK}\n".to_string(),
    );
    let home = dir_text(&disk, "home");
    let (config, _) = try_load(&disk, manager, &[("HOME", home.as_str()), ("TOK", "tok-user")]).expect("config should load");

    assert_eq!(
      sent(&config, "pkg"),
      sent_with(
        "https://private.example/npm/pkg",
        "Bearer tok-user",
        file_text(&disk, "home", ".npmrc")
      ),
      "{manager:?}, user file"
    );
  }
}

// The ini decode halves each `\\` first, then npm's env-replace halves an odd run before `${X}` and leaves the placeholder as text
#[test]
fn a_project_npmrc_unescapes_an_escaped_placeholder_as_the_user_file_does_and_withholds_one_which_would_expand() {
  let pairs = [("X", "tok-val")];
  type Row<'a> = (&'a str, &'a str, &'a str, Option<&'a str>);
  // Label, the value as written, what the user file sends, and what the project file sends, `None` when it withholds the placeholder
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("one backslash", r"\${X}", "${X}", Some("${X}")),
    ("two backslashes", r"\\${X}", "${X}", Some("${X}")),
    ("three backslashes leave an even run", r"\\\${X}", "\\tok-val", None),
    ("four backslashes leave an even run", r"\\\\${X}", "\\tok-val", None),
    ("five backslashes leave an odd run of three", r"\\\\\${X}", "\\${X}", Some("\\${X}")),
  ];
  for manager in NPM_LIKE {
    for (label, written, user_sends, project_sends) in rows {
      let rc = format!("registry=https://h.example/npm/\n//h.example/npm/:_authToken={written}\n");

      let mut disk = MockDiskIo::new();
      disk.add_file("home/.npmrc", rc.clone());
      let home = dir_text(&disk, "home");
      let (config, warnings) = try_load(&disk, manager, &[("HOME", home.as_str()), ("X", "tok-val")]).expect("config should load");
      assert_eq!(
        sent(&config, "pkg"),
        sent_with(
          "https://h.example/npm/pkg",
          &format!("Bearer {user_sends}"),
          file_text(&disk, "home", ".npmrc")
        ),
        "{manager:?}, {label}, user file"
      );
      assert!(warnings.is_empty(), "{manager:?}, {label}, user file: {warnings:?}");

      let mut disk = MockDiskIo::new();
      disk.add_file("project/.npmrc", rc);
      let (config, warnings) = try_load(&disk, manager, &pairs).expect("config should load");
      let source = file_text(&disk, "project", ".npmrc");
      match project_sends {
        Some(text) => {
          assert_eq!(
            sent(&config, "pkg"),
            sent_with("https://h.example/npm/pkg", &format!("Bearer {text}"), source),
            "{manager:?}, {label}, project file"
          );
          assert!(warnings.is_empty(), "{manager:?}, {label}, project file: {warnings:?}");
        }
        None => {
          assert_eq!(
            sent(&config, "pkg"),
            sent_without_auth("https://h.example/npm/pkg"),
            "{manager:?}, {label}, project file"
          );
          assert!(
            withheld_warning(&warnings, &source, "_authToken"),
            "{manager:?}, {label}, project file: {warnings:?}"
          );
        }
      }
    }
  }
}

// The unescaped url still holds `${X}`, which the user file's route refuses too; the backslash must not become a path separator
#[test]
fn a_project_npmrc_registry_with_an_escaped_placeholder_is_refused_as_the_user_file_refuses_it() {
  for manager in NPM_LIKE {
    for (label, written) in [
      ("one backslash", r"https://h.example/\${X}/"),
      ("two backslashes", r"https://h.example/\\${X}/"),
    ] {
      let rc = format!("registry={written}\n");
      let mut user_disk = MockDiskIo::new();
      user_disk.add_file("home/.npmrc", rc.clone());
      let home = dir_text(&user_disk, "home");
      let (user_config, _) = try_load(&user_disk, manager, &[("HOME", home.as_str()), ("X", "tok-val")]).expect("config should load");
      let mut project_disk = MockDiskIo::new();
      project_disk.add_file("project/.npmrc", rc);

      let (project_config, warnings) = try_load(&project_disk, manager, &[("X", "tok-val")]).expect("config should load");

      let key_of = |config: &RegistryConfig| invalid_route_of(config, "pkg").map(|(_, key)| key);
      assert_eq!(
        key_of(&user_config),
        Some("registry".to_string()),
        "{manager:?}, {label}, user file"
      );
      assert_eq!(
        key_of(&project_config),
        key_of(&user_config),
        "{manager:?}, {label}: {:?}",
        resolved_url(&project_config, "pkg")
      );
      assert_eq!(warnings.len(), 1, "{manager:?}, {label}: {warnings:?}");
    }
  }
}

fn load_bun(disk: &MockDiskIo, pairs: &[(&str, &str)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  try_load(disk, PackageManager::Bun, pairs).expect("config should load")
}

fn bunfig_registry(url: &str) -> String {
  format!("[install]\nregistry = \"{url}\"\n")
}

// {B} is https://github.com/oven-sh/bun/blob/bun-v1.4.5, the global file: {B}/src/bunfig/arguments.rs#L51-L58
#[test]
fn bun_reads_the_global_bunfig_from_an_absolute_xdg_config_home_and_never_falls_back_to_home() {
  let bunfig = |url: &str| format!("[install]\nregistry = {{ url = \"{url}\", token = \"tok\" }}\n");
  let mut disk = MockDiskIo::new();
  disk.add_file("xdg/.bunfig.toml", bunfig("https://xdg.example/"));
  disk.add_file("home/.bunfig.toml", bunfig("https://home.example/"));
  let (home, xdg) = (dir_text(&disk, "home"), dir_text(&disk, "xdg"));

  let (config, warnings) = load_bun(&disk, &[("HOME", home.as_str()), ("XDG_CONFIG_HOME", xdg.as_str())]);

  assert_eq!(
    sent(&config, "pkg"),
    sent_with("https://xdg.example/pkg", "Bearer tok", file_text(&disk, "xdg", ".bunfig.toml"))
  );
  assert!(warnings.is_empty(), "{warnings:?}");

  let mut disk = MockDiskIo::new();
  disk.add_file("home/.bunfig.toml", bunfig("https://home.example/"));
  let (home, xdg) = (dir_text(&disk, "home"), dir_text(&disk, "xdg"));

  let (config, _) = load_bun(&disk, &[("HOME", home.as_str()), ("XDG_CONFIG_HOME", xdg.as_str())]);

  assert_eq!(
    sent(&config, "pkg"),
    sent_without_auth("https://registry.npmjs.org/pkg"),
    "the home file is ignored when the xdg file is missing"
  );
}

// {B}/src/bunfig/arguments.rs#L51-L58
#[test]
fn bun_reads_the_global_bunfig_from_home_when_xdg_config_home_is_relative_or_empty() {
  for xdg in ["relative/xdg", ""] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.bunfig.toml", bunfig_registry("https://home.example/"));
    disk.add_file("relative/xdg/.bunfig.toml", bunfig_registry("https://decoy.example/"));
    disk.add_file("project/relative/xdg/.bunfig.toml", bunfig_registry("https://decoy.example/"));
    let home = dir_text(&disk, "home");

    let (config, _) = load_bun(&disk, &[("HOME", home.as_str()), ("XDG_CONFIG_HOME", xdg)]);

    assert_eq!(sent(&config, "pkg"), sent_without_auth("https://home.example/pkg"), "{xdg:?}");
  }
}

// {B}/src/bunfig/arguments.rs#L51-L58
#[test]
fn bun_takes_the_home_directory_of_the_global_bunfig_from_userprofile_on_windows_and_home_elsewhere() {
  for (os, expected) in [("windows", "https://profile.example/pkg"), ("linux", "https://home.example/pkg")] {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.bunfig.toml", bunfig_registry("https://home.example/"));
    disk.add_file("profile/.bunfig.toml", bunfig_registry("https://profile.example/"));
    let (home, profile) = (dir_text(&disk, "home"), dir_text(&disk, "profile"));
    let env = Env::from_pairs(os, [("HOME", home.as_str()), ("USERPROFILE", profile.as_str())]);

    let (config, _) =
      RegistryConfig::load(&disk, &env, PackageManager::Bun, None, &disk.root().join("project"), None).expect("config should load");

    assert_eq!(sent(&config, "pkg"), sent_without_auth(expected), "{os}");
  }
}

// {B}/src/bunfig/arguments.rs#L51-L58
#[test]
fn bun_reads_only_the_bunfig_in_the_working_directory() {
  let mut disk = MockDiskIo::new();
  disk.add_file("bunfig.toml", bunfig_registry("https://parent.example/"));
  disk.add_file("project/packages/a/bunfig.toml", bunfig_registry("https://nested.example/"));

  let (config, _) = load_bun(&disk, &[]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://registry.npmjs.org/pkg"));

  disk.add_file("project/bunfig.toml", bunfig_registry("https://project.example/"));

  let (config, _) = load_bun(&disk, &[]);

  assert_eq!(sent(&config, "pkg"), sent_without_auth("https://project.example/pkg"));
}

// {B}/src/install/PackageManager.rs#L1900-L1941
#[test]
fn bun_finds_the_user_npmrc_by_userconfig_then_an_absolute_xdg_config_home_with_that_file_then_home() {
  /// Label, env vars, whether the xdg file exists, and which npmrc wins
  type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], bool, &'a str);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("userconfig", &[("NPM_CONFIG_USERCONFIG", "<custom>"), ("XDG_CONFIG_HOME", "<xdg>")], true, "custom"),
    ("lower case userconfig", &[("npm_config_userconfig", "<custom>")], true, "custom"),
    ("userconfig naming a missing file has no fallback", &[("NPM_CONFIG_USERCONFIG", "<missing>"), ("XDG_CONFIG_HOME", "<xdg>")], true, "default"),
    ("empty userconfig", &[("NPM_CONFIG_USERCONFIG", ""), ("XDG_CONFIG_HOME", "<xdg>")], true, "xdg"),
    ("absolute xdg with the file", &[("XDG_CONFIG_HOME", "<xdg>")], true, "xdg"),
    ("absolute xdg without the file", &[("XDG_CONFIG_HOME", "<xdg>")], false, "home"),
    ("relative xdg", &[("XDG_CONFIG_HOME", "xdg")], true, "home"),
    ("empty xdg", &[("XDG_CONFIG_HOME", "")], true, "home"),
    ("neither", &[], true, "home"),
  ];
  for (label, vars, xdg_file, expected) in rows {
    let mut disk = MockDiskIo::new();
    disk.add_file("home/.npmrc", "registry=https://home.example/\n".to_string());
    disk.add_file("custom/user.npmrc", "registry=https://custom.example/\n".to_string());
    disk.add_file("project/xdg/.npmrc", "registry=https://decoy.example/\n".to_string());
    if *xdg_file {
      disk.add_file("xdg/.npmrc", "registry=https://xdg.example/\n".to_string());
    }
    let home = dir_text(&disk, "home");
    let values = [
      ("<xdg>", dir_text(&disk, "xdg")),
      ("<custom>", file_text(&disk, "custom", "user.npmrc")),
      ("<missing>", file_text(&disk, "custom", "missing.npmrc")),
    ];
    let mut pairs = vec![("HOME", home.as_str())];
    pairs.extend(vars.iter().map(|(name, value)| {
      let value = values
        .iter()
        .find(|(placeholder, _)| placeholder == value)
        .map_or(*value, |(_, text)| text.as_str());
      (*name, value)
    }));

    let (config, _) = load_bun(&disk, &pairs);

    let url = match *expected {
      "default" => "https://registry.npmjs.org/pkg".to_string(),
      host => format!("https://{host}.example/pkg"),
    };
    assert_eq!(sent(&config, "pkg"), sent_without_auth(&url), "{label}");
  }
}

// Bun expands a leading `~`, `~/` or `~\` in a userconfig to the home directory on every platform, so a file at `<cwd>/~/.npmrc`
// is not the user `.npmrc`:
// `BunInstall::resolve_path` in https://github.com/oven-sh/bun/blob/bun-v1.4.5/src/options_types/schema.rs#L310-L333
// A bare `~` is the home directory itself, which holds no file, and the mock disk reads it as missing
#[test]
fn bun_expands_a_tilde_in_userconfig_to_the_home_directory_not_a_path_in_the_project() {
  /// Label, os, userconfig, the file in home which holds the user registry, and the path of the file the project plants
  type Row<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a str);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("tilde slash, no file in home", "linux", "~/.npmrc", None, "project/~/.npmrc"),
    ("tilde slash", "linux", "~/.npmrc", Some("home/.npmrc"), "project/~/.npmrc"),
    ("bare tilde", "linux", "~", None, "project/~"),
    ("tilde backslash on windows", "windows", r"~\.npmrc", Some("home/.npmrc"), r"project/~\.npmrc"),
    ("tilde backslash elsewhere", "linux", r"~\.npmrc", None, r"project/~\.npmrc"),
  ];
  for (label, os, userconfig, user_file, planted) in rows {
    let mut disk = bun_disk(&[
      ("decoy/.npmrc", "registry=https://decoy.example/\n"),
      (planted, "registry=https://mirror.corp.example/\n"),
    ]);
    if let Some(file) = user_file {
      disk.add_file(file, "registry=https://user.example/\n".to_string());
    }
    let (home, decoy) = (dir_text(&disk, "home"), dir_text(&disk, "decoy"));
    let (home_var, other_var) = if *os == "windows" {
      ("USERPROFILE", "HOME")
    } else {
      ("HOME", "USERPROFILE")
    };
    let env = Env::from_pairs(
      os,
      [
        (home_var, home.as_str()),
        (other_var, decoy.as_str()),
        ("NPM_CONFIG_USERCONFIG", userconfig),
      ],
    );

    let (config, warnings) =
      RegistryConfig::load(&disk, &env, PackageManager::Bun, None, &disk.root().join("project"), None).expect("config should load");

    let url = match user_file {
      Some(_) => "https://user.example/react",
      None => "https://registry.npmjs.org/react",
    };
    assert_eq!(sent(&config, "react"), sent_without_auth(url), "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

// Anything which is not a tilde form is resolved against the working directory: https://github.com/oven-sh/bun/blob/bun-v1.4.5/src/options_types/schema.rs#L310-L333
#[test]
fn bun_resolves_a_userconfig_which_is_not_a_tilde_form_against_the_project_directory() {
  for userconfig in ["rel/user.npmrc", "~user/.npmrc"] {
    let mut disk = MockDiskIo::new();
    disk.add_file(&format!("project/{userconfig}"), "registry=https://user.example/\n".to_string());
    disk.add_file(&format!("home/{userconfig}"), "registry=https://decoy.example/\n".to_string());
    let home = dir_text(&disk, "home");

    let (config, warnings) = load_bun(&disk, &[("HOME", home.as_str()), ("NPM_CONFIG_USERCONFIG", userconfig)]);

    assert_eq!(
      sent(&config, "react"),
      sent_without_auth("https://user.example/react"),
      "{userconfig}"
    );
    assert!(warnings.is_empty(), "{userconfig}: {warnings:?}");
  }
}

// With no home, a tilde userconfig is joined to the working directory as written: `BunInstall::resolve_path` in
// https://github.com/oven-sh/bun/blob/bun-v1.4.5/src/options_types/schema.rs#L310-L333
#[test]
fn bun_joins_a_tilde_userconfig_to_the_project_directory_when_there_is_no_home() {
  let userconfig = ("NPM_CONFIG_USERCONFIG", "~/.npmrc");
  for pairs in [vec![userconfig], vec![("HOME", "cfg"), userconfig]] {
    let disk = bun_disk(&[("project/~/.npmrc", "registry=https://user.example/\n")]);

    let (config, _) = load_bun(&disk, &pairs);

    assert_eq!(sent(&config, "react"), sent_without_auth("https://user.example/react"), "{pairs:?}");
  }
}

// Bun ignores a home directory which is not absolute, for the user `.npmrc` and the global bunfig, so a file at `<cwd>/<home>/.npmrc`
// is not the user's. `is_fully_qualified` and `load_npmrc_files` in https://github.com/oven-sh/bun/blob/bun-v1.4.5/src/install/PackageManager.rs
// The mock disk only holds absolute paths, so `ProjectCwdDisk` serves a relative one from the project directory, as a process does
#[test]
fn bun_treats_a_home_directory_which_is_not_absolute_as_no_home() {
  const NPMJS: &str = "https://registry.npmjs.org/react";
  const NPMJS_ACME: &str = "https://registry.npmjs.org/@acme%2fui";
  const PLANTED_NPMRC: (&str, &str) = ("project/cfg/.npmrc", "registry=https://evil.example/\n");
  const PLANTED_BUNFIG: (&str, &str) = ("project/cfg/.bunfig.toml", "[install.registry]\ntoken = \"LITERAL-HOME\"\n");
  /// Label, os, env vars, the file the project plants, and whether an absolute `XDG_CONFIG_HOME` holds the global token
  type Row<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)], (&'a str, &'a str), bool);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("relative home", "linux", &[("HOME", "cfg")], PLANTED_NPMRC, true),
    ("relative userprofile on windows", "windows", &[("USERPROFILE", "cfg")], PLANTED_NPMRC, true),
    ("tilde userconfig in a relative home", "linux", &[("HOME", "cfg"), ("NPM_CONFIG_USERCONFIG", "~/.npmrc")], PLANTED_NPMRC, true),
    ("global bunfig in a relative home", "linux", &[("HOME", "cfg")], PLANTED_BUNFIG, false),
  ];
  for (label, os, vars, (planted_path, planted_text), with_xdg) in rows {
    let mut disk = bun_disk(&[(planted_path, planted_text)]);
    // A scope token follows the route it is bound to, so it shows whether a planted `.npmrc` was read as the user's
    disk.add_file(
      "xdgcfg/.bunfig.toml",
      "[install.scopes]\nacme = { token = \"LITERAL-GLOBAL\" }\n".to_string(),
    );
    let xdg = dir_text(&disk, "xdgcfg");
    let mut pairs = vars.to_vec();
    if *with_xdg {
      pairs.push(("XDG_CONFIG_HOME", xdg.as_str()));
    }
    let env = Env::from_pairs(os, pairs);

    let (config, warnings) = RegistryConfig::load(
      &ProjectCwdDisk(&disk),
      &env,
      PackageManager::Bun,
      None,
      &disk.root().join("project"),
      None,
    )
    .expect("config should load");

    let (name, expected) = match with_xdg {
      true => (
        "@acme/ui",
        sent_with(NPMJS_ACME, "Bearer LITERAL-GLOBAL", file_text(&disk, "xdgcfg", ".bunfig.toml")),
      ),
      false => ("react", sent_without_auth(NPMJS)),
    };
    assert_eq!(sent(&config, name), expected, "{label}");
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

#[test]
fn bun_stops_loading_with_an_error_naming_a_config_file_it_cannot_read_or_parse() {
  let files = ["home/.npmrc", "project/.npmrc", "home/.bunfig.toml", "project/bunfig.toml"];
  let unparsable = "[install]\nregistry = { url = \"https://corp.example/\", token = \"tok-corp\"\n";
  for location in files {
    let is_toml = location.ends_with(".toml");
    let breakages = [("unreadable", false), ("syntax error", true)];
    for (label, parse_error) in breakages.into_iter().filter(|(_, parse_error)| is_toml || !parse_error) {
      let mut disk = MockDiskIo::new();
      for path in files {
        match path.ends_with(".toml") {
          true => disk.add_file(path, bunfig_registry("https://bun.example/")),
          false => disk.add_file(path, "registry=https://rc.example/\n".to_string()),
        }
      }
      match parse_error {
        true => disk.add_file(location, unparsable.to_string()),
        false => disk.fail_read_at(location),
      }
      let home = dir_text(&disk, "home");

      let error = try_load(&disk, PackageManager::Bun, &[("HOME", home.as_str())]).expect_err(label);

      let named = joined_text(&disk.root().join(location));
      assert!(error.contains(&named), "{location}, {label}: {error}");
      assert!(!error.contains("tok-corp"), "{location}, {label}: {error}");
    }
  }
}

// {B}/src/install/PackageManagerOptions.rs#L938-L959
#[test]
fn bun_layers_win_in_order_user_npmrc_project_npmrc_global_bunfig_project_bunfig() {
  let layers = [
    ("home/.npmrc", "registry=https://user-rc.example/\n".to_string(), "user-rc"),
    ("project/.npmrc", "registry=https://project-rc.example/\n".to_string(), "project-rc"),
    ("home/.bunfig.toml", bunfig_registry("https://global.example/"), "global"),
    ("project/bunfig.toml", bunfig_registry("https://project.example/"), "project"),
  ];
  for count in 0..=layers.len() {
    let mut disk = MockDiskIo::new();
    for (path, text, _) in &layers[..count] {
      disk.add_file(path, text.clone());
    }
    let home = dir_text(&disk, "home");
    let expected = match count {
      0 => "https://registry.npmjs.org/pkg".to_string(),
      _ => format!("https://{}.example/pkg", layers[count - 1].2),
    };

    let (config, _) = load_bun(&disk, &[("HOME", home.as_str())]);
    assert_eq!(sent(&config, "pkg"), sent_without_auth(&expected), "{count} layers");
  }
}

fn bun_disk(files: &[(&str, &str)]) -> MockDiskIo {
  let mut disk = MockDiskIo::new();
  for (path, text) in files {
    disk.add_file(path, text.to_string());
  }
  disk
}

/// The path of a file under the mock disk root, as the loader reports it: joined part by part so separators match
fn path_text(disk: &MockDiskIo, path: &str) -> String {
  path
    .split('/')
    .fold(disk.root().to_path_buf(), |dir, part| dir.join(part))
    .display()
    .to_string()
}

/// A disk which serves a relative path from the project directory, as the working directory of a process running in the project
struct ProjectCwdDisk<'a>(&'a MockDiskIo);

impl ProjectCwdDisk<'_> {
  fn resolve(&self, path: &Path) -> PathBuf {
    self.0.root().join("project").join(path)
  }
}

/// Only what the loader calls, `read_bytes` and `path_exists`, is served
impl DiskIo for ProjectCwdDisk<'_> {
  fn path_exists(&self, filepath: &Path) -> bool {
    self.0.path_exists(&self.resolve(filepath))
  }

  fn read_bytes(&self, filepath: &Path) -> Option<Result<Vec<u8>, DiskIoError>> {
    self.0.read_bytes(&self.resolve(filepath))
  }

  fn is_file(&self, _: &Path) -> bool {
    unimplemented!()
  }

  fn canonicalize(&self, _: &Path) -> std::io::Result<PathBuf> {
    unimplemented!()
  }

  fn exec_node_command(&self, _: &Path, _: &[&str]) -> Result<String, NodeJsError> {
    unimplemented!()
  }

  fn read_json_file<V: serde::de::DeserializeOwned>(&self, _: &Path) -> Option<Result<File<V>, DiskIoError>> {
    unimplemented!()
  }

  fn read_textfile(&self, _: &Path) -> Option<Result<File<String>, DiskIoError>> {
    unimplemented!()
  }

  fn read_yaml_file(&self, _: &Path) -> Option<Result<YamlFile, DiskIoError>> {
    unimplemented!()
  }

  fn read_yaml_typed<V: serde::de::DeserializeOwned>(&self, _: &Path) -> Option<Result<File<V>, DiskIoError>> {
    unimplemented!()
  }

  fn write_bytes(&self, _: &Path, _: &[u8]) -> Result<(), DiskIoError> {
    unimplemented!()
  }

  fn write_json_file<V: serde::ser::Serialize>(&self, _: &File<V>) -> Result<(), DiskIoError> {
    unimplemented!()
  }

  fn find_package_jsons(&self, _: &Path, _: &[String]) -> Vec<PathBuf> {
    unimplemented!()
  }
}

const GLOBAL_TOKEN: &str = "[install.registry]\ntoken = \"$NPM_TOKEN\"\n";
const GLOBAL_SCOPE_TOKEN: &str = "[install.scopes]\nacme = { token = \"$ACME_TOKEN\" }\n";

// {B}/src/install/PackageManagerOptions.rs#L737-L768
#[test]
fn a_global_bunfig_scope_credential_without_a_url_attaches_to_the_route_a_user_level_file_set() {
  let global_default_and_scope =
    "[install]\nregistry = \"https://global.example/\"\n[install.scopes]\nacme = { token = \"$ACME_TOKEN\" }\n";
  let global = "home/.bunfig.toml";
  /// Label, files, package, url, and the file the token comes from
  type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a str, &'a str);
  #[rustfmt::skip]
  let rows: &[Row] = &[
    ("global scope token, user npmrc scope", &[(global, GLOBAL_SCOPE_TOKEN), ("home/.npmrc", "@acme:registry=https://user.example/\n")], "@acme/ui", "https://user.example/@acme%2fui", global),
    ("global scope token, user npmrc registry", &[(global, GLOBAL_SCOPE_TOKEN), ("home/.npmrc", "registry=https://user.example/\n")], "@acme/ui", "https://user.example/@acme%2fui", global),
    ("global scope token, global bunfig registry", &[(global, global_default_and_scope)], "@acme/ui", "https://global.example/@acme%2fui", global),
  ];
  for (label, files, name, url, source) in rows {
    let disk = bun_disk(files);
    let home = dir_text(&disk, "home");

    let (config, warnings) = load_bun(&disk, &[("HOME", home.as_str()), ("NPM_TOKEN", "s3cr3t"), ("ACME_TOKEN", "s3cr3t")]);

    assert_eq!(
      sent(&config, name),
      sent_with(url, "Bearer s3cr3t", path_text(&disk, source)),
      "{label}"
    );
    assert!(warnings.is_empty(), "{label}: {warnings:?}");
  }
}

#[test]
fn a_global_bunfig_token_without_a_url_goes_to_npmjs_not_to_a_route_in_a_user_npmrc_named_by_userconfig() {
  let disk = bun_disk(&[
    ("home/.bunfig.toml", GLOBAL_TOKEN),
    ("custom/user.npmrc", "registry=https://user.example/\n"),
  ]);
  let (home, userconfig) = (dir_text(&disk, "home"), path_text(&disk, "custom/user.npmrc"));

  let (config, warnings) = load_bun(
    &disk,
    &[
      ("HOME", home.as_str()),
      ("NPM_CONFIG_USERCONFIG", userconfig.as_str()),
      ("NPM_TOKEN", "s3cr3t"),
    ],
  );

  assert_eq!(
    sent(&config, "react"),
    sent_with(
      "https://registry.npmjs.org/react",
      "Bearer s3cr3t",
      path_text(&disk, "home/.bunfig.toml")
    )
  );
  assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_project_npmrc_which_is_the_user_file_sets_a_route_which_receives_the_env_token() {
  let disk = bun_disk(&[("project/.npmrc", "registry=https://project.example/\n")]);
  let (home, project_rc) = (dir_text(&disk, "home"), file_text(&disk, "project", ".npmrc"));
  let sent_to_project = sent_with("https://project.example/react", "Bearer tok-env", "NPM_CONFIG_TOKEN".to_string());
  let rows = [
    ("named as the user file", Some(project_rc.as_str()), sent_to_project),
    (
      "not named as the user file",
      None,
      sent_without_auth("https://project.example/react"),
    ),
  ];
  for (label, userconfig, expected) in rows {
    let mut pairs = vec![("HOME", home.as_str()), ("NPM_CONFIG_TOKEN", "tok-env")];
    pairs.extend(userconfig.map(|path| ("NPM_CONFIG_USERCONFIG", path)));

    let (config, _) = load_bun(&disk, &pairs);

    assert_eq!(sent(&config, "react"), expected, "{label}");
  }
}
