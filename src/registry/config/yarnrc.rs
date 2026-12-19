#[cfg(test)]
#[path = "yarnrc_test.rs"]
mod yarnrc_test;

use {
  crate::{
    config_warning::ConfigWarning,
    disk::without_byte_order_mark,
    env::Env,
    registry::config::{
      Auth, AuthEntry, JSR_REGISTRY, MatchRule, RawReleaseAge, RawSetting, RegistryConfig, Route, ScopeRoute, YARN_REGISTRY, registry_keys,
      trim_slash,
    },
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  reqwest::Url,
  serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error as _, MapAccess, Visitor},
  },
  std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
  },
};

/// The keys Yarn reads at each level; other keys are never parsed, so their type does not matter
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
  #[serde(deserialize_with = "set_text")]
  npm_registry_server: Option<String>,
  #[serde(deserialize_with = "set_text")]
  npm_auth_token: Option<String>,
  #[serde(deserialize_with = "set_text")]
  npm_auth_ident: Option<String>,
  #[serde(deserialize_with = "set_text")]
  npm_always_auth: Option<String>,
  npm_scopes: BTreeMap<String, Settings>,
  /// Keyed as Yarn keys them, without one trailing slash
  #[serde(deserialize_with = "registries")]
  npm_registries: BTreeMap<String, Settings>,
}

/// Read apart from `Settings`, so a value of the wrong type fails only `update`; set even when null
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AgeGate {
  #[serde(deserialize_with = "present")]
  npm_minimal_age_gate: Option<Option<String>>,
}

/// Read apart from `Settings`, so a value of the wrong type fails only `update`; set even when null
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", bound = "T: Deserialize<'de> + Default")]
struct Preapproved<T> {
  #[serde(deserialize_with = "present")]
  npm_preapproved_packages: Option<Option<Vec<T>>>,
}

/// A file's source with its settings, and whether it is the user's own
type Layer<'a> = (&'a str, Settings, bool);

/// A file's source and text, and whether it is the user's own
type File<'a> = (&'a str, &'a str, bool);

const AGE_GATE: &str = "npmMinimalAgeGate";
const PREAPPROVED: &str = "npmPreapprovedPackages";

/// Auth, where it came from, the key that set it, and whether that source is the user's own
type Credential<'a> = (Auth, &'a str, String, bool);

/// Why a value from a file other than the user's own is not read
const UNEXPANDED: &str = "syncpack does not expand ${} in this file";

/// A key Yarn reads: its name, the env var which sets it over every file at the top level, and its parsed text
struct Key {
  name: &'static str,
  env: &'static str,
  text: fn(&Settings) -> Option<&String>,
}

const SERVER: Key = Key {
  name: "npmRegistryServer",
  env: "YARN_NPM_REGISTRY_SERVER",
  text: |settings| settings.npm_registry_server.as_ref(),
};
const TOKEN: Key = Key {
  name: "npmAuthToken",
  env: "YARN_NPM_AUTH_TOKEN",
  text: |settings| settings.npm_auth_token.as_ref(),
};
const IDENT: Key = Key {
  name: "npmAuthIdent",
  env: "YARN_NPM_AUTH_IDENT",
  text: |settings| settings.npm_auth_ident.as_ref(),
};
const ALWAYS_AUTH: Key = Key {
  name: "npmAlwaysAuth",
  env: "YARN_NPM_ALWAYS_AUTH",
  text: |settings| settings.npm_always_auth.as_ref(),
};

/// Where a key sits: the top level, `npmScopes.<scope>` or `npmRegistries.<registry>`
#[derive(Clone, Copy)]
enum Level<'a> {
  Top,
  Scope(&'a str),
  Registry(&'a str),
}

/// A piece of Yarn's `${}` syntax; the text between tokens is literal
enum Token<'t> {
  /// `\\`, `\$` or `\}`
  Escaped(char),
  /// `${NAME` with its operator `:-` or `-`, or with no operator when a `}` follows, which is left as the next token
  Variable(&'t str, &'t str),
  /// `${` which does not start a variable
  Unknown,
  Close,
}

/// The merged layers, read per key as Yarn reads them
struct Rc<'a> {
  layers: Vec<Layer<'a>>,
  env: &'a Env,
}

impl Level<'_> {
  fn settings<'s>(self, (_, top, _): &'s Layer) -> Option<&'s Settings> {
    match self {
      Level::Top => Some(top),
      Level::Scope(scope) => top.npm_scopes.get(scope),
      Level::Registry(registry) => top.npm_registries.get(registry),
    }
  }

  fn path(self, key: &Key) -> String {
    match self {
      Level::Top => key.name.to_string(),
      Level::Scope(scope) => format!("npmScopes.{scope}.{}", key.name),
      Level::Registry(registry) => format!("npmRegistries.{}.{}", without_userinfo(registry), key.name),
    }
  }
}

/// Merges `(source, text, trusted)` layers, lowest first, so the closest layer wins per key, then reads routes and auth from the result
pub fn derive(layers: &[File], env: &Env) -> Result<(RegistryConfig, Vec<ConfigWarning>), (String, String)> {
  layers
    .iter()
    .map(|(source, text, trusted)| {
      parse(text)
        .map(|settings| (*source, settings, *trusted))
        .map_err(|reason| (source.to_string(), reason))
    })
    .collect::<Result<Vec<_>, _>>()
    .map(|parsed| {
      let (mut config, warnings) = Rc { layers: parsed, env }.config();
      config.raw_release_age = release_age(layers, env);
      (config, warnings)
    })
}

/// The nearest file's age gate, and every file's preapproved list, farthest first, as Yarn concatenates them
fn release_age(files: &[File], env: &Env) -> RawReleaseAge {
  RawReleaseAge {
    age: files.iter().rev().find_map(|file| age_gate(file, env)),
    exclude: files.iter().filter_map(|file| preapproved(file, env)).collect(),
  }
}

fn age_gate(&(source, text, trusted): &File, env: &Env) -> Option<RawSetting<String>> {
  let value = match read_alone::<AgeGate>(text) {
    Some(AgeGate { npm_minimal_age_gate }) => npm_minimal_age_gate.map(|gate| gate.ok_or_else(|| "must not be empty".to_string())),
    None => Some(Err("must be a duration, not a list or map".to_string())),
  };
  value.map(|value| RawSetting {
    source: source.to_string(),
    key: AGE_GATE.to_string(),
    value: value.and_then(|gate| read_text(&gate, trusted, env)),
  })
}

fn preapproved(&(source, text, trusted): &File, env: &Env) -> Option<RawSetting<Vec<String>>> {
  let not_a_list = || "must be a list of package names".to_string();
  let value = match read_alone::<Preapproved<String>>(text) {
    Some(Preapproved { npm_preapproved_packages }) => npm_preapproved_packages.map(|entries| entries.ok_or_else(not_a_list)),
    None => Some(Err(not_a_list())),
  };
  value.map(|value| RawSetting {
    source: source.to_string(),
    key: PREAPPROVED.to_string(),
    value: value
      .and_then(|entries| match has_null_entry(text, &entries) {
        true => Err("has an empty entry".to_string()),
        false => Ok(entries),
      })
      .and_then(|entries| {
        entries
          .iter()
          .map(|entry| read_text(entry, trusted, env))
          .filter(|entry| !entry.as_ref().is_ok_and(String::is_empty))
          .collect()
      }),
  })
}

/// A bare `-` reads as empty text but is null to Yarn, while `- null` and `- ~` stay text under its failsafe schema
fn has_null_entry(text: &str, entries: &[String]) -> bool {
  read_alone::<Preapproved<Option<String>>>(text)
    .and_then(|preapproved| preapproved.npm_preapproved_packages.flatten())
    .is_some_and(|nullable| {
      nullable
        .iter()
        .zip(entries)
        .any(|(nullable, entry)| nullable.is_none() && entry.is_empty())
    })
}

/// `None` when the one key `T` reads holds the wrong type, as `parse` has already checked the rest of the file
fn read_alone<T: DeserializeOwned + Default>(text: &str) -> Option<T> {
  yaml_serde::from_str::<Option<T>>(without_byte_order_mark(text).1)
    .ok()
    .map(Option::unwrap_or_default)
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<Option<T>>, D::Error> {
  Option::<T>::deserialize(deserializer).map(Some)
}

/// The text expanded, unless a file other than the user's own names a variable in it
fn read_text(value: &str, trusted: bool, env: &Env) -> Result<String, String> {
  match !trusted && holds_variable(value) {
    true => Err(UNEXPANDED.to_string()),
    false => expand(value, env),
  }
}

/// Yarn's `${}` expansion: `${NAME}` must be set, `${NAME:-fallback}` also replaces an empty value and `${NAME-fallback}` only an unset one
fn expand(input: &str, env: &Env) -> Result<String, String> {
  let mut tokens = tokens(input);
  let mut output = String::new();
  let mut current = 0;
  let mut depth = 0;
  while let Some((start, end, token)) = tokens.next() {
    output.push_str(&input[current..start]);
    current = end;
    match token {
      Token::Escaped(char) => output.push(char),
      Token::Variable(name, operator) => {
        depth += 1;
        match (env.get(name).filter(|value| operator != ":-" || !value.is_empty()), operator) {
          (Some(value), _) => {
            output.push_str(value);
            current = skip(&mut tokens, &mut depth).unwrap_or(input.len());
          }
          (None, "") => return Err(format!("the environment variable {name} is not set")),
          (None, _) => {}
        }
      }
      Token::Close if depth == 0 => output.push('}'),
      Token::Close => depth -= 1,
      Token::Unknown => return Err("a `${` does not start ${NAME}, ${NAME:-fallback} or ${NAME-fallback}".to_string()),
    }
  }
  match depth {
    0 => Ok(output + &input[current..]),
    _ => Err("a `${` has no closing `}`".to_string()),
  }
}

/// Never quotes the text in an error, as it may hold a token; null text, such as only comments, has no settings
fn parse(text: &str) -> Result<Settings, String> {
  // Yarn's YAML parser ignores a leading byte order mark
  let text = without_byte_order_mark(text).1;
  // Checked whole first, so a repeated key fails here, though in Yarn the last value wins
  yaml_serde::from_str::<yaml_serde::Value>(text)
    .and_then(|_| yaml_serde::from_str::<Option<Settings>>(text))
    .map(Option::unwrap_or_default)
    .map_err(|error| {
      let at = error
        .location()
        .map(|at| format!(" at line {}, column {}", at.line(), at.column()))
        .unwrap_or_default();
      format!("It is not valid YAML, repeats a key, leaves a setting Yarn reads empty, or has a list or map where Yarn expects text{at}")
    })
}

/// Yarn rejects a read key left empty, so it never falls through to a lower layer or a default
fn set_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
  Option::<String>::deserialize(deserializer).and_then(|text| text.map(Some).ok_or_else(|| D::Error::custom("a setting is empty")))
}

/// Keys which match once trimmed are one entry, so the later one in the file replaces the earlier one whole
fn registries<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<String, Settings>, D::Error> {
  struct Registries;
  impl<'de> Visitor<'de> for Registries {
    type Value = BTreeMap<String, Settings>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
      formatter.write_str("a map of registries")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
      let mut registries = BTreeMap::new();
      while let Some((registry, settings)) = map.next_entry::<String, Settings>()? {
        registries.insert(trim_slash(&registry).to_string(), settings);
      }
      Ok(registries)
    }
  }
  deserializer.deserialize_map(Registries)
}

/// Tokens lazily, as Yarn's `matchAll` finds them, with the byte range of each
fn tokens(input: &str) -> impl Iterator<Item = (usize, usize, Token<'_>)> {
  let mut at = 0;
  std::iter::from_fn(move || {
    input[at..]
      .char_indices()
      .find_map(|(offset, _)| token(&input[at + offset..]).map(|(len, token)| (at + offset, len, token)))
      .map(|(start, len, token)| {
        at = start + len;
        (start, at, token)
      })
  })
}

fn token(rest: &str) -> Option<(usize, Token<'_>)> {
  let mut chars = rest.chars();
  match (chars.next(), chars.next()) {
    (Some('\\'), Some(escaped @ ('\\' | '$' | '}'))) => Some((2, Token::Escaped(escaped))),
    (Some('$'), Some('{')) => Some(variable(&rest[2..]).map_or((2, Token::Unknown), |(name, operator)| {
      (2 + name.len() + operator.len(), Token::Variable(name, operator))
    })),
    (Some('}'), _) => Some((1, Token::Close)),
    _ => None,
  }
}

/// A name starting with a letter, then `:-`, `-` or a `}`
fn variable(body: &str) -> Option<(&str, &str)> {
  let (name, after) = body.split_at(
    body
      .find(|char: char| !char.is_ascii_alphanumeric() && char != '_')
      .unwrap_or(body.len()),
  );
  [":-", "-"]
    .into_iter()
    .find(|operator| after.starts_with(operator))
    .or(after.starts_with('}').then_some(""))
    .filter(|_| name.starts_with(|char: char| char.is_ascii_alphabetic()))
    .map(|operator| (name, operator))
}

/// Whether Yarn would read an environment variable into the text
fn holds_variable(text: &str) -> bool {
  tokens(text).any(|(_, _, token)| matches!(token, Token::Variable(..)))
}

/// Passes over an unused fallback without expanding it, to just after the `}` that closes it
fn skip<'t>(tokens: &mut impl Iterator<Item = (usize, usize, Token<'t>)>, depth: &mut usize) -> Option<usize> {
  let limit = *depth;
  tokens.find_map(|(_, end, token)| match token {
    Token::Variable(..) => {
      *depth += 1;
      None
    }
    Token::Close => {
      *depth -= 1;
      (*depth < limit).then_some(end)
    }
    Token::Escaped(_) | Token::Unknown => None,
  })
}

/// What every route's credentials are resolved against
struct Routing<'r, 's> {
  /// The credentials of each `npmRegistries` entry
  registries: &'r BTreeMap<&'s str, Option<Credential<'s>>>,
  default_route: &'r Route,
  /// The top-level credentials, if they may be sent to the default route
  top_auth: &'r Option<Credential<'s>>,
}

impl<'r, 's> Routing<'r, 's> {
  fn top_url(&self) -> Option<&'r Url> {
    valid_url(self.default_route)
  }

  /// The `npmRegistries` entry for `url`. The first key found shadows the rest, even when it has no credentials
  fn entry_for(&self, url: &Url) -> Option<(&'s str, Option<&'r Credential<'s>>)> {
    registry_keys(url)
      .find_map(|key| self.registries.get_key_value(key))
      .map(|(registry, credential)| (*registry, credential.as_ref()))
  }

  fn default_entry(&self) -> Option<(&'s str, Option<&'r Credential<'s>>)> {
    self.top_url().and_then(|url| self.entry_for(url))
  }
}

impl<'a> Rc<'a> {
  fn config(&self) -> (RegistryConfig, Vec<ConfigWarning>) {
    let mut warnings = vec![];
    let registries = self.registry_credentials(&mut warnings);
    let (default_route, url_auth) = self.default_route();
    let user_urls = self.user_urls();
    let top_auth = self.send(
      self.credential(Level::Top, &mut warnings).or(url_auth),
      &default_route,
      &user_urls,
      &mut warnings,
    );
    let routing = Routing {
      registries: &registries,
      default_route: &default_route,
      top_auth: &top_auth,
    };
    let default_entry = routing.default_entry();
    // An `npmRegistries` entry for a route's registry replaces the top-level credentials there, even when it has none
    let default_auth = default_entry.map_or_else(|| top_auth.clone(), |_| None);
    let scopes = self.scope_routes(&routing, &user_urls, &mut warnings);
    let withheld_keys = self.withheld_keys(&routing, &scopes);
    let always_level = default_entry.map_or(Level::Top, |(registry, _)| Level::Registry(registry));
    let always_auth = self.always_auth(always_level, &mut warnings);
    let unscoped_credential = default_entry.map_or(default_auth.as_ref(), |(_, credential)| credential);
    warnings.extend(always_auth_warning(always_level, always_auth, unscoped_credential));
    let auth = exact_auth_entries(&routing, &scopes);
    let config = RegistryConfig {
      default: ScopeRoute {
        route: default_route,
        auth: default_auth.map(|(auth, source, ..)| (auth, source.to_string())),
      },
      scopes,
      auth,
      unscoped_auth: always_auth.is_some_and(|(always, _)| always),
      withheld_keys,
      ..RegistryConfig::default()
    };
    (config, warnings)
  }

  /// The credentials of each `npmRegistries` entry, by its key
  fn registry_credentials(&self, warnings: &mut Vec<ConfigWarning>) -> BTreeMap<&str, Option<Credential<'_>>> {
    self
      .layers
      .iter()
      .flat_map(|(_, top, _)| top.npm_registries.keys().map(String::as_str))
      .collect::<BTreeSet<_>>()
      .into_iter()
      .map(|registry| (registry, self.credential(Level::Registry(registry), warnings)))
      .collect()
  }

  /// The top-level `npmRegistryServer`, else Yarn's own registry
  fn default_route(&self) -> (Route, Option<Credential<'_>>) {
    self.server(Level::Top).unwrap_or_else(|| {
      let url = Url::parse(YARN_REGISTRY).expect("yarn registry url is valid");
      (Route::Valid(url), None)
    })
  }

  /// The route and credentials of each scope in `npmScopes`, keyed with its `@`
  fn scope_routes<'s>(
    &'s self,
    routing: &Routing<'_, 's>,
    user_urls: &BTreeSet<String>,
    warnings: &mut Vec<ConfigWarning>,
  ) -> BTreeMap<String, ScopeRoute> {
    self
      .layers
      .iter()
      .flat_map(|(_, top, _)| top.npm_scopes.keys().map(String::as_str))
      .collect::<BTreeSet<_>>()
      .into_iter()
      .map(|scope| (format!("@{scope}"), self.scope_route(scope, routing, user_urls, warnings)))
      .collect()
  }

  /// A scope's own server and credentials, else the default route's
  fn scope_route<'s>(
    &'s self,
    scope: &'s str,
    routing: &Routing<'_, 's>,
    user_urls: &BTreeSet<String>,
    warnings: &mut Vec<ConfigWarning>,
  ) -> ScopeRoute {
    let level = Level::Scope(scope);
    let (route, url_auth) = self.server(level).unwrap_or_else(|| (routing.default_route.clone(), None));
    let sent = self.send(self.credential(level, warnings).or(url_auth), &route, user_urls, warnings);
    let auth = sent.or_else(|| top_auth_for_scope(scope, &route, routing, warnings));
    ScopeRoute {
      route,
      auth: auth.map(|(auth, source, ..)| (auth, source.to_string())),
    }
  }

  /// Keyed by the route each refused credential would have gone to, so a refused request can name its file
  fn withheld_keys(&self, routing: &Routing, scopes: &BTreeMap<String, ScopeRoute>) -> Vec<(String, String)> {
    routing
      .registries
      .keys()
      .map(|registry| (Level::Registry(registry), Some(*registry)))
      .chain(std::iter::once((Level::Top, routing.top_url().map(Url::as_str))))
      .chain(
        scopes
          .iter()
          .map(|(name, scope)| (Level::Scope(&name[1..]), valid_url(&scope.route).map(Url::as_str))),
      )
      .filter_map(|(level, registry)| {
        self
          .refused(level)
          .zip(registry)
          .map(|(source, registry)| (nerf(registry), source.to_string()))
      })
      .collect()
  }

  /// The raw text of `key` from the closest layer that sets it, with its source and whether it is trusted
  fn find(&self, level: Level, key: &Key) -> Option<(&str, &str, bool)> {
    self
      .env
      .get_any_case(key.env)
      .filter(|_| matches!(level, Level::Top))
      .map(|value| (value, key.env, true))
      .or_else(|| {
        self.layers.iter().rev().find_map(|layer| {
          level
            .settings(layer)
            .and_then(key.text)
            .map(|value| (value.as_str(), layer.0, layer.2))
        })
      })
  }

  /// Whether a file other than the user's own names the value by variable, which is then not read
  fn is_refused((value, _, trusted): &(&str, &str, bool)) -> bool {
    !trusted && holds_variable(value)
  }

  /// The expanded text of `key` from the closest layer that sets it, or why it is not read, with its source and whether it is trusted
  fn get(&self, level: Level, key: &Key) -> Option<(Result<String, String>, &str, bool)> {
    self
      .find(level, key)
      .map(|(value, source, trusted)| (read_text(value, trusted, self.env), source, trusted))
  }

  /// The source of a credential at the level which a file other than the user's own names by variable
  fn refused(&self, level: Level) -> Option<&str> {
    [&TOKEN, &IDENT]
      .into_iter()
      .find_map(|key| self.find(level, key).filter(Self::is_refused).map(|(_, source, _)| source))
  }

  /// Servers the user's own file or environment names, and the built-in default, without a trailing slash
  fn user_urls(&self) -> BTreeSet<String> {
    self
      .env
      .get_any_case(SERVER.env)
      .into_iter()
      .chain(std::iter::once(YARN_REGISTRY))
      .filter_map(|text| self.url(text))
      .chain(
        self
          .layers
          .iter()
          .filter(|(.., trusted)| *trusted)
          .flat_map(|layer| self.layer_urls(layer)),
      )
      .collect()
  }

  /// Servers a layer sets at the top level or per scope, without a trailing slash, skipping any it is not read for
  fn layer_urls<'s>(&'s self, (_, top, trusted): &'s Layer) -> impl Iterator<Item = String> + 's {
    std::iter::once(top)
      .chain(top.npm_scopes.values())
      .filter_map(|settings| settings.npm_registry_server.as_deref())
      .filter(|text| *trusted || !holds_variable(text))
      .filter_map(|text| self.url(text))
  }

  fn url(&self, text: &str) -> Option<String> {
    expand(text, self.env)
      .ok()
      .and_then(|text| match Route::from_url_text(&text, "", "").0 {
        Route::Valid(url) => Some(trim_slash(url.as_str()).to_string()),
        Route::Invalid { .. } => None,
      })
  }

  /// Keeps a credential off a route that another file could point anywhere: one no user file or variable names, nor its own file
  fn send<'c>(
    &self,
    credential: Option<Credential<'c>>,
    route: &Route,
    user_urls: &BTreeSet<String>,
    warnings: &mut Vec<ConfigWarning>,
  ) -> Option<Credential<'c>> {
    credential.filter(|(_, source, key, trusted)| {
      let sent = valid_url(route).is_none_or(|url| {
        let url = trim_slash(url.as_str());
        user_urls.contains(url)
          || (!trusted
            && self
              .layers
              .iter()
              .filter(|layer| layer.0 == *source)
              .flat_map(|layer| self.layer_urls(layer))
              .any(|own| own == url))
      });
      warnings.extend((!sent).then(|| ConfigWarning {
        source: source.to_string(),
        key: key.clone(),
        message: "is not sent to the registry another file sets, as neither its own file nor a user file or variable names it".to_string(),
      }));
      sent
    })
  }

  /// A token, else an ident; an empty value counts as unset, and one that cannot be expanded is skipped
  fn credential(&self, level: Level, warnings: &mut Vec<ConfigWarning>) -> Option<Credential<'_>> {
    [(&TOKEN, Auth::Bearer as fn(String) -> Auth), (&IDENT, ident_auth)]
      .into_iter()
      .find_map(|(key, auth)| {
        self.get(level, key).and_then(|(text, source, trusted)| match text {
          Ok(text) if text.is_empty() => None,
          Ok(text) => Some((auth(text), source, level.path(key), trusted)),
          Err(reason) => {
            warnings.push(ConfigWarning {
              source: source.to_string(),
              key: level.path(key),
              message: format!("is not sent: {reason}"),
            });
            None
          }
        })
      })
  }

  /// The level's server as a route, with any credentials its url held
  fn server(&self, level: Level) -> Option<(Route, Option<Credential<'_>>)> {
    self.get(level, &SERVER).map(|(text, source, trusted)| {
      let key = level.path(&SERVER);
      match text {
        Ok(text) => {
          let (route, auth) = Route::from_url_text(&text, source, &key);
          (route, auth.map(|auth| (auth, source, key, trusted)))
        }
        Err(_) => (
          Route::Invalid {
            source: source.to_string(),
            key,
          },
          None,
        ),
      }
    })
  }

  /// Yarn's booleans, read after expansion; anything else counts as false
  fn always_auth(&self, level: Level, warnings: &mut Vec<ConfigWarning>) -> Option<(bool, &str)> {
    self.get(level, &ALWAYS_AUTH).map(|(text, source, _)| {
      let always = text
        .and_then(|text| match text.as_str() {
          "true" | "1" => Ok(true),
          "false" | "0" => Ok(false),
          _ => Err("must be true, false, 1 or 0".to_string()),
        })
        .unwrap_or_else(|reason| {
          warnings.push(ConfigWarning {
            source: source.to_string(),
            key: level.path(&ALWAYS_AUTH),
            message: format!("counts as false: {reason}"),
          });
          false
        });
      (always, source)
    })
  }
}

/// The top-level credentials a scope with none of its own is sent with: none
/// when an `npmRegistries` entry covers its registry, and none, with a
/// warning, when it uses another registry than the default
fn top_auth_for_scope<'s>(
  scope: &str,
  route: &Route,
  routing: &Routing<'_, 's>,
  warnings: &mut Vec<ConfigWarning>,
) -> Option<Credential<'s>> {
  match valid_url(route) {
    Some(url) if routing.entry_for(url).is_some() => None,
    Some(url)
      if routing
        .top_url()
        .is_some_and(|top_url| trim_slash(top_url.as_str()) == trim_slash(url.as_str())) =>
    {
      routing.top_auth.clone()
    }
    Some(_) => {
      warnings.extend(routing.top_auth.as_ref().map(|(_, source, path, _)| ConfigWarning {
        source: source.to_string(),
        key: path.clone(),
        message: format!(
          "is not sent to @{scope}, which uses another registry: set npmScopes.{scope}.npmAuthToken, or add its registry to npmRegistries"
        ),
      }));
      None
    }
    None => None,
  }
}

/// Warn when `npmAlwaysAuth` and the default registry's credentials disagree
fn always_auth_warning(
  always_level: Level,
  always_auth: Option<(bool, &str)>,
  unscoped_credential: Option<&Credential>,
) -> Option<ConfigWarning> {
  match (always_auth, unscoped_credential) {
    (Some((true, source)), None) => Some(ConfigWarning {
      source: source.to_string(),
      key: always_level.path(&ALWAYS_AUTH),
      message: "is true, but the default registry has no credentials for npmAlwaysAuth to send".to_string(),
    }),
    (Some((false, _)) | None, Some((_, source, path, _))) => Some(ConfigWarning {
      source: source.to_string(),
      key: path.clone(),
      message: always_auth.map_or_else(
        || {
          let key = always_level.path(&ALWAYS_AUTH);
          format!("is sent only to scoped packages: set {key} to true to send it to unscoped packages too")
        },
        |(_, setting_source)| format!("is sent only to scoped packages, as npmAlwaysAuth is false in {setting_source}"),
      ),
    }),
    _ => None,
  }
}

/// The `npmRegistries` credentials of each route, keyed by the route's own
/// url, so an entry never reaches a route another key shadows it on. jsr is
/// a built-in route, so its entry is kept too
fn exact_auth_entries(routing: &Routing, scopes: &BTreeMap<String, ScopeRoute>) -> Vec<AuthEntry> {
  let jsr = Url::parse(JSR_REGISTRY).expect("jsr registry url is valid");
  std::iter::once(routing.default_route)
    .chain(scopes.values().map(|scope| &scope.route))
    .filter_map(valid_url)
    .chain(std::iter::once(&jsr))
    .filter_map(|url| {
      routing
        .entry_for(url)
        .and_then(|(_, credential)| credential)
        .map(|credential| (trim_slash(url.as_str()), credential))
    })
    .collect::<BTreeMap<_, _>>()
    .into_iter()
    .map(|(key, (auth, source, ..))| AuthEntry {
      key: key.to_string(),
      rule: MatchRule::Exact,
      auth: auth.clone(),
      source: source.to_string(),
    })
    .collect()
}

/// The `//host/path` key `withheld_placeholder` walks to for a registry
fn nerf(registry: &str) -> String {
  format!("//{}", trim_slash(registry.split_once("//").map_or(registry, |(_, rest)| rest)))
}

/// Yarn sends an ident holding a `:` as `user:password` to encode, and any other as already encoded
fn ident_auth(ident: String) -> Auth {
  match ident.contains(':') {
    true => Auth::Basic(STANDARD.encode(ident)),
    false => Auth::Basic(ident),
  }
}

fn valid_url(route: &Route) -> Option<&Url> {
  match route {
    Route::Valid(url) => Some(url),
    Route::Invalid { .. } => None,
  }
}

/// Drops any `user[:password]@` from a registry key's host part, since warnings are shown to users
fn without_userinfo(registry: &str) -> String {
  let start = registry.find("//").map_or(0, |at| at + 2);
  let authority = registry[start..].split('/').next().unwrap_or_default();
  authority.rfind('@').map_or_else(
    || registry.to_string(),
    |at| format!("{}{}", &registry[..start], &registry[start + at + 1..]),
  )
}
