#[cfg(test)]
#[path = "bunfig_test.rs"]
mod bunfig_test;

use {
  crate::{
    config_warning::ConfigWarning,
    env::Env,
    registry::config::{Auth, RawReleaseAge, RawSetting, RegistryConfig, Route, ScopeRoute, npmrc},
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  percent_encoding::percent_decode_str,
  reqwest::Url,
  serde::Deserialize,
  std::collections::BTreeMap,
};

const REGISTRY_VARS: [&str; 3] = ["BUN_CONFIG_REGISTRY", "NPM_CONFIG_REGISTRY", "npm_config_registry"];
const TOKEN_VARS: [&str; 3] = ["BUN_CONFIG_TOKEN", "NPM_CONFIG_TOKEN", "npm_config_token"];
const AGE_KEY: &str = "minimumReleaseAge";
const EXCLUDE_KEY: &str = "minimumReleaseAgeExcludes";

/// The keys Bun's registry settings sit under; other keys are never parsed, so their type does not matter
#[derive(Default, Deserialize)]
#[serde(default)]
struct Bunfig {
  install: Install,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Install {
  registry: Option<Spelling>,
  /// In file order, so a later spelling of the same scope wins
  scopes: toml::Table,
  /// Read as any type, so a wrong one fails only when the setting is used
  #[serde(rename = "minimumReleaseAge")]
  minimum_release_age: Option<toml::Value>,
  #[serde(rename = "minimumReleaseAgeExcludes")]
  minimum_release_age_excludes: Option<toml::Value>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Spelling {
  Url(String),
  Table(Registry),
}

/// Any credential key replaces the credentials in the url as a set
#[derive(Default, Deserialize)]
struct Registry {
  url: Option<String>,
  token: Option<String>,
  username: Option<String>,
  password: Option<String>,
}

/// The files Bun reads, each with its source
pub struct Files<'a> {
  pub user_npmrc: Option<(&'a str, &'a str)>,
  /// Its placeholders are not expanded unless it is also the user file
  pub project_npmrc: Option<(&'a str, &'a str)>,
  pub project_trusted: bool,
  pub global_bunfig: Option<(&'a str, &'a str)>,
  /// Never trusted, as it sits in the working directory
  pub project_bunfig: Option<(&'a str, &'a str)>,
}

/// A bunfig file's source, whether it is the user's own, its registry, its scopes keyed without the `@`, and its release age settings
struct Layer<'a> {
  source: &'a str,
  trusted: bool,
  registry: Option<Registry>,
  scopes: Vec<(String, Registry)>,
  age: Option<RawSetting<String>>,
  /// `None` for an empty list, which Bun treats as unset
  exclude: Option<RawSetting<Vec<String>>>,
}

impl From<Spelling> for Registry {
  fn from(spelling: Spelling) -> Registry {
    let registry = match spelling {
      Spelling::Url(url) => Registry {
        url: Some(url),
        ..Registry::default()
      },
      Spelling::Table(registry) => registry,
    };
    Registry {
      url: registry.url.filter(|url| !url.is_empty()),
      ..registry
    }
  }
}

/// Merges the `.npmrc` then bunfig files, lowest first, so later layers win, then applies the env; an untrusted project file never names
/// a variable to expand
pub fn derive(files: &Files, env: &Env) -> Result<(RegistryConfig, Vec<ConfigWarning>), (String, String)> {
  let npmrc = npmrc_files(files);
  let layers = bunfig_layers(files)?;
  let mut warnings = vec![];
  let mut withheld = vec![];
  let parsed = parse_npmrc_files(&npmrc, env, &mut warnings, &mut withheld);
  let (npm, npm_warnings) = npmrc::derive_with(&parsed, route);
  warnings.extend(npm_warnings);
  let user_urls = user_urls(&npmrc, &parsed, &layers, env);
  let RegistryConfig { default, scopes, auth, .. } = npm;
  let lines = RegistryConfig {
    auth,
    ..RegistryConfig::default()
  };
  let mut merge = Merge {
    env,
    lines: &lines,
    user_urls: &user_urls,
    warnings: &mut warnings,
    withheld: &mut withheld,
  };
  let default = merge.default_route(&layers, default);
  let scopes = merge.scope_routes(&layers, scopes, &default.route);
  let env_registry = env_registry(env);
  let set_by_project = route_source(&layers, &parsed).filter(|_| env_registry.is_none() && !merge.is_user_named(&default.route));
  let default = match env_registry {
    Some((name, value)) => with_env_registry(default, name, value),
    None => default,
  };
  let config = RegistryConfig {
    default: ScopeRoute {
      auth: env_token(env, set_by_project, &mut warnings).or(default.auth),
      ..default
    },
    scopes,
    auth: lines.auth,
    unscoped_auth: true,
    withheld_keys: withheld,
    raw_release_age: release_age(&layers),
    ..RegistryConfig::default()
  };
  drop_replaced_route_warnings(&mut warnings, &config);
  Ok((config, warnings))
}

/// The user and project `.npmrc` files, with whether each is trusted
fn npmrc_files<'a>(files: &Files<'a>) -> Vec<(&'a str, &'a str, bool)> {
  [(files.user_npmrc, true), (files.project_npmrc, files.project_trusted)]
    .into_iter()
    .filter_map(|(file, trusted)| file.map(|(source, text)| (source, text, trusted)))
    .collect()
}

/// The global then project bunfig files, parsed
fn bunfig_layers<'a>(files: &Files<'a>) -> Result<Vec<Layer<'a>>, (String, String)> {
  [(files.global_bunfig, true), (files.project_bunfig, false)]
    .into_iter()
    .filter_map(|(file, trusted)| file.map(|(source, text)| parse(source, text, trusted).map_err(|reason| (source.to_string(), reason))))
    .collect()
}

/// Each `.npmrc` file's keys, with its credential keys nerfed as Bun reads them
fn parse_npmrc_files<'a>(
  npmrc: &[(&'a str, &str, bool)],
  env: &Env,
  warnings: &mut Vec<ConfigWarning>,
  withheld: &mut Vec<(String, String)>,
) -> Vec<(&'a str, BTreeMap<String, String>)> {
  npmrc
    .iter()
    .map(|(source, text, trusted)| {
      let values = npmrc::layer(text, env, *trusted, source, |key| Some(nerf_key(key)), warnings, withheld);
      (*source, values.into_iter().map(|(key, value)| (nerf_key(key), value)).collect())
    })
    .collect()
}

/// What the bunfig layers are merged over the `.npmrc` routes with
struct Merge<'m> {
  env: &'m Env,
  /// The `.npmrc` credential lines
  lines: &'m RegistryConfig,
  user_urls: &'m [Url],
  warnings: &'m mut Vec<ConfigWarning>,
  withheld: &'m mut Vec<(String, String)>,
}

impl Merge<'_> {
  /// Whether a user file or variable names the route, which counts for any route that is not a valid url
  fn is_user_named(&self, route: &Route) -> bool {
    !matches!(route, Route::Valid(url) if !self.user_urls.contains(url))
  }

  /// Credentials in an `.npmrc` registry url yield to an `.npmrc` line for that url
  fn yield_to_line(&self, scope: ScopeRoute) -> ScopeRoute {
    match &scope.route {
      Route::Valid(url) if self.lines.url_auth(url, url, None).is_some() => ScopeRoute { auth: None, ..scope },
      _ => scope,
    }
  }

  /// Note the registry an untrusted file named credentials for, as they are not sent there
  fn record_withheld(&mut self, registry: &Registry, source: &str, trusted: bool, scope: &ScopeRoute) {
    if let (false, true, Route::Valid(url)) = (trusted, holds_name(registry), &scope.route) {
      self.withheld.push((format!("//{}", nerf_dart(url.as_str())), source.to_string()));
    }
  }

  /// The `.npmrc` default route, then each bunfig's `install.registry` over it
  fn default_route(&mut self, layers: &[Layer], npm_default: ScopeRoute) -> ScopeRoute {
    let mut kept = self.yield_to_line(npm_default);
    for layer in layers {
      if let Some(registry) = &layer.registry {
        kept = resolve(
          registry,
          layer.source,
          "install.registry",
          layer.trusted,
          kept,
          self.env,
          self.warnings,
        );
        self.record_withheld(registry, layer.source, layer.trusted, &kept);
      }
    }
    kept
  }

  /// The `.npmrc` scope routes, then each bunfig's `install.scopes` over them
  fn scope_routes(
    &mut self,
    layers: &[Layer],
    npm_scopes: BTreeMap<String, ScopeRoute>,
    default_route: &Route,
  ) -> BTreeMap<String, ScopeRoute> {
    let mut scopes = npm_scopes
      .into_iter()
      .map(|(name, scope)| (name, self.yield_to_line(scope)))
      .collect();
    for layer in layers {
      for (name, registry) in &layer.scopes {
        self.merge_scope(&mut scopes, name, layer, registry, default_route);
      }
    }
    scopes
  }

  fn merge_scope(
    &mut self,
    scopes: &mut BTreeMap<String, ScopeRoute>,
    name: &str,
    layer: &Layer,
    registry: &Registry,
    default_route: &Route,
  ) {
    let key = format!("install.scopes.{name}");
    let name = format!("@{name}");
    let kept = scopes.remove(&name);
    let routed = registry.url.is_some() || kept.is_some();
    let route = kept.as_ref().map_or(default_route, |kept| &kept.route);
    let held = registry.url.is_none() && has_credentials(registry) && !self.is_user_named(route);
    if held {
      self.warnings.push(ConfigWarning {
        source: layer.source.to_string(),
        key: key.clone(),
        message: "is not sent: a project file set the registry for this scope, and no user file or variable names it".to_string(),
      });
    }
    let unrouted = ScopeRoute {
      route: default_route.clone(),
      auth: None,
    };
    let unset = Registry::default();
    let registry = if held { &unset } else { registry };
    let scope = resolve(
      registry,
      layer.source,
      &key,
      layer.trusted,
      kept.unwrap_or(unrouted),
      self.env,
      self.warnings,
    );
    self.record_withheld(registry, layer.source, layer.trusted, &scope);
    // With no route to keep, a scope without credentials counts as having no entry
    if routed || scope.auth.is_some() {
      scopes.insert(name, scope);
    }
  }
}

/// The first registry env var Bun reads which is set, trimmed
fn env_registry(env: &Env) -> Option<(&'static str, &str)> {
  REGISTRY_VARS.into_iter().find_map(|name| {
    env
      .get(name)
      .map(|value| value.trim_matches([' ', '\t', '\r', '\n']))
      .filter(|value| !value.is_empty())
      .map(|value| (name, value))
  })
}

/// The env var's registry replaces the default route, which keeps its
/// credentials only where the new route inherits them
fn with_env_registry(default: ScopeRoute, name: &str, value: &str) -> ScopeRoute {
  let (route, auth) = route(value, name, "registry");
  let kept = default.auth.filter(|_| inherits(&default.route, &route));
  ScopeRoute {
    route,
    auth: auth.map(|auth| (auth, name.to_string())).or(kept),
  }
}

/// A `.npmrc` route a bunfig or env registry replaced is never used, so its warning does not apply
fn drop_replaced_route_warnings(warnings: &mut Vec<ConfigWarning>, config: &RegistryConfig) {
  warnings.retain(|warning| {
    !npmrc::is_route(&warning.key)
      || matches!(
        warning.key.strip_suffix(":registry")
          .map_or(Some(&config.default.route), |name| config.scopes.get(name).map(|scope| &scope.route)),
        Some(Route::Invalid { source, key }) if *source == warning.source && *key == warning.key
      )
  });
}

/// The valid urls the user's files or npm's default name; a route a project file set gets a user-level credential only when one names it
fn user_urls(npmrc: &[(&str, &str, bool)], parsed: &[(&str, BTreeMap<String, String>)], layers: &[Layer], env: &Env) -> Vec<Url> {
  let npmrc_urls = parsed
    .iter()
    .zip(npmrc)
    .filter(|(_, (.., trusted))| *trusted)
    .flat_map(|((source, values), _)| {
      values
        .iter()
        .filter(|(key, value)| npmrc::is_route(key) && !value.is_empty())
        .map(|(key, value)| route(value, source, key).0)
    });
  let bunfig_urls = layers.iter().filter(|layer| layer.trusted).flat_map(|layer| {
    layer
      .registry
      .iter()
      .chain(layer.scopes.iter().map(|(_, registry)| registry))
      .filter_map(|registry| registry.url.as_deref())
      .map(|url| route(url_text(url, true, env), layer.source, "").0)
  });
  npmrc_urls
    .chain(bunfig_urls)
    .chain([RegistryConfig::default().default.route])
    .filter_map(|route| route.url().ok())
    .collect()
}

/// The file which set the default route, when it is not the npmjs default
fn route_source<'a>(layers: &[Layer<'a>], parsed: &[(&'a str, BTreeMap<String, String>)]) -> Option<&'a str> {
  layers
    .iter()
    .rev()
    .find(|layer| layer.registry.as_ref().is_some_and(|registry| registry.url.is_some()))
    .map(|layer| layer.source)
    .or_else(|| {
      parsed
        .iter()
        .rev()
        .find(|(_, values)| values.get("registry").is_some_and(|value| !value.is_empty()))
        .map(|(source, _)| *source)
    })
}

/// The env token, unless a project file set the default registry and no user file or variable names it
fn env_token(env: &Env, set_by_project: Option<&str>, warnings: &mut Vec<ConfigWarning>) -> Option<(Auth, String)> {
  let token = TOKEN_VARS.into_iter().find_map(|name| {
    env
      .get(name)
      .filter(|token| !token.is_empty())
      .map(|token| (Auth::Bearer(token.to_string()), name.to_string()))
  });
  match (token, set_by_project) {
    (Some((_, name)), Some(source)) => {
      warnings.push(ConfigWarning {
        source: source.to_string(),
        key: name,
        message: "is not sent to the registry this project file sets, as no user file or variable names it".to_string(),
      });
      None
    }
    (token, _) => token,
  }
}

/// Never quotes the text in an error, as it may hold a token
fn parse<'a>(source: &'a str, text: &str, trusted: bool) -> Result<Layer<'a>, String> {
  toml::from_str::<Bunfig>(text)
    .map_err(|error| {
      let at = error
        .span()
        .and_then(|span| text.get(..span.start))
        .map(|before| {
          let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
          format!(" at line {}, column {column}", before.matches('\n').count() + 1)
        })
        .unwrap_or_default();
      format!("It is not valid TOML, repeats a key, or has an [install] registry or scopes which is not a URL or a table of text{at}")
    })
    .and_then(|Bunfig { install }| {
      install
        .scopes
        .into_iter()
        .map(|(name, value)| {
          Spelling::deserialize(value)
            .map(|spelling| (name.strip_prefix('@').unwrap_or(&name).to_string(), spelling.into()))
            .map_err(|_| "A scope in [install.scopes] is not a URL or a table of text".to_string())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|scopes| Layer {
          source,
          trusted,
          registry: install.registry.map(Registry::from),
          scopes,
          age: install.minimum_release_age.map(|value| setting(source, AGE_KEY, age_text(value))),
          exclude: install
            .minimum_release_age_excludes
            .map(|value| setting(source, EXCLUDE_KEY, exclude_entries(value)))
            .filter(|exclude| !exclude.value.as_ref().is_ok_and(Vec::is_empty)),
        })
    })
}

/// Each setting comes from the last file which sets it, with no merging of lists
fn release_age(layers: &[Layer]) -> RawReleaseAge {
  RawReleaseAge {
    age: layers.iter().rev().find_map(|layer| layer.age.clone()),
    exclude: layers.iter().rev().find_map(|layer| layer.exclude.clone()).into_iter().collect(),
  }
}

fn setting<T>(source: &str, key: &str, value: Result<T, String>) -> RawSetting<T> {
  RawSetting {
    source: source.to_string(),
    key: key.to_string(),
    value,
  }
}

/// A number is seconds, so it becomes the text of that number
fn age_text(value: toml::Value) -> Result<String, String> {
  match value {
    toml::Value::Integer(seconds) => Ok(seconds.to_string()),
    toml::Value::Float(seconds) => Ok(seconds.to_string()),
    toml::Value::String(duration) => Ok(duration),
    _ => Err("must be a number of seconds or a duration, such as 3600 or \"1h\"".to_string()),
  }
}

fn exclude_entries(value: toml::Value) -> Result<Vec<String>, String> {
  value
    .as_array()
    .and_then(|items| items.iter().map(|item| item.as_str().map(str::to_string)).collect())
    .ok_or_else(|| "must be a list of package names".to_string())
}

/// A bunfig entry's route and credentials; one without a url keeps the route in `kept`, and its auth unless it has usable credentials,
/// except that a default entry's credentials go to npm's registry
fn resolve(
  registry: &Registry,
  source: &str,
  key: &str,
  trusted: bool,
  kept: ScopeRoute,
  env: &Env,
  warnings: &mut Vec<ConfigWarning>,
) -> ScopeRoute {
  let sourced = |auth: Auth| (auth, source.to_string());
  match registry.url.as_deref() {
    None => {
      let auth = credentials(registry, source, key, trusted, env, warnings).map(sourced);
      let route = match (&auth, key == "install.registry") {
        (Some(_), true) => RegistryConfig::default().default.route,
        _ => kept.route,
      };
      ScopeRoute {
        route,
        auth: auth.or(kept.auth),
      }
    }
    Some(url) => {
      let (route, url_auth) = route(url_text(url, trusted, env), source, key);
      let auth = match (&registry.token, &registry.username, &registry.password) {
        (None, None, None) => url_auth,
        _ => credentials(registry, source, key, trusted, env, warnings),
      };
      ScopeRoute {
        route,
        auth: auth.map(sourced),
      }
    }
  }
}

/// Bun reads `$NAME` or `$NAME/` from the env, and keeps the value only when it is longer than one byte; a project file's stays as text
fn url_text<'a>(url: &'a str, trusted: bool, env: &'a Env) -> &'a str {
  match url.strip_prefix('$').filter(|_| trusted) {
    Some(name) => env.get(name.trim_matches('/')).filter(|value| value.len() > 1).unwrap_or_default(),
    None => url,
  }
}

/// Bun's order: a token, else a username with a password, which is plain text
fn credentials(registry: &Registry, source: &str, key: &str, trusted: bool, env: &Env, warnings: &mut Vec<ConfigWarning>) -> Option<Auth> {
  let mut read = |field: &str, text: &Option<String>| {
    text
      .as_deref()
      .map(|text| expand(text, source, &format!("{key}.{field}"), trusted, env, warnings))
      .unwrap_or_default()
  };
  let token = read("token", &registry.token);
  let username = read("username", &registry.username);
  let password = read("password", &registry.password);
  match (token.is_empty(), username.is_empty() || password.is_empty()) {
    (false, _) => Some(Auth::Bearer(token)),
    (true, false) => Some(Auth::Basic(STANDARD.encode(format!("{username}:{password}")))),
    (true, true) => None,
  }
}

fn fields(registry: &Registry) -> impl Iterator<Item = &str> {
  [&registry.token, &registry.username, &registry.password]
    .into_iter()
    .filter_map(|field| field.as_deref())
}

fn has_credentials(registry: &Registry) -> bool {
  fields(registry).any(|field| !field.is_empty())
}

fn holds_name(registry: &Registry) -> bool {
  fields(registry).any(|field| dollar_name(field).is_some())
}

/// The `NAME` of a whole-value `$NAME`
fn dollar_name(text: &str) -> Option<&str> {
  text
    .strip_prefix('$')
    .filter(|name| !name.is_empty() && name.chars().all(|char| char.is_ascii_alphanumeric() || char == '_'))
}

/// Bun reads a whole-value `$NAME` from the env; an unset one, or one in a project file, is empty, so `.npmrc` lines can apply
fn expand(text: &str, source: &str, key: &str, trusted: bool, env: &Env, warnings: &mut Vec<ConfigWarning>) -> String {
  let warn = |message: String| ConfigWarning {
    source: source.to_string(),
    key: key.to_string(),
    message,
  };
  match dollar_name(text).map(|name| (name, trusted, env.get(name))) {
    None => text.to_string(),
    Some((name, false, _)) => {
      warnings.push(warn(format!(
        "is not sent: syncpack does not expand ${name} in the credentials of a project file"
      )));
      String::new()
    }
    Some((_, true, Some(value))) => value.to_string(),
    Some((name, true, None)) => {
      warnings.push(warn(format!(
        "is empty, as ${name} is not set: syncpack reads the environment but not .env files"
      )));
      String::new()
    }
  }
}

/// `Route::from_url_text`, except that Bun sends `:token@` as a bearer token
fn route(text: &str, source: &str, key: &str) -> (Route, Option<Auth>) {
  let (route, auth) = npmrc::route(text, source, key);
  let token = Url::parse(text).ok().and_then(|url| {
    url
      .password()
      .filter(|_| url.username().is_empty())
      .and_then(|password| percent_decode_str(password).decode_utf8().ok())
      .map(|token| Auth::Bearer(token.into_owned()))
  });
  (route, auth.map(|auth| token.unwrap_or(auth)))
}

/// Bun keeps the default registry's credentials for an env registry on the same host, at or below its path, without moving to http
fn inherits(old: &Route, new: &Route) -> bool {
  let segments = |url: &Url| {
    url
      .path()
      .split('/')
      .filter(|segment| !segment.is_empty())
      .map(str::to_string)
      .collect::<Vec<_>>()
  };
  match (old, new) {
    (Route::Valid(old), Route::Valid(new)) => {
      (old.host_str(), old.port()) == (new.host_str(), new.port())
        && (new.scheme() == "https" || old.scheme() != "https")
        && segments(new).starts_with(&segments(old))
    }
    _ => false,
  }
}

/// Bun matches each `//` key with its scheme dropped, its host lowercased and a default port dropped
fn nerf_key(key: String) -> String {
  key
    .strip_prefix("//")
    .and_then(|rest| rest.rsplit_once(':'))
    .map(|(registry, field)| format!("//{}:{field}", nerf_dart(registry)))
    .unwrap_or(key)
}

fn nerf_dart(registry: &str) -> String {
  // Without a scheme, https's port is dropped, as syncpack sends credentials over http only to loopback
  let (port, rest) = [("https://", ":443"), ("http://", ":80")]
    .into_iter()
    .find(|(scheme, _)| registry.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)))
    .map_or((":443", registry), |(scheme, port)| (port, &registry[scheme.len()..]));
  let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
  let host = host.to_ascii_lowercase();
  // In a bracketed IPv6 host only a colon after the `]` starts a port
  let host = host
    .strip_suffix(port)
    .filter(|host| !host.starts_with('[') || host.ends_with(']'))
    .unwrap_or(&host);
  format!("{host}{path}")
}
