#[cfg(test)]
#[path = "yarnrc_test.rs"]
mod yarnrc_test;

use {
  crate::{
    env::Env,
    registry::config::{ConfigWarning, RegistryConfig, Route, ScopeRoute, YARN_REGISTRY},
  },
  reqwest::Url,
  serde::{Deserialize, Deserializer, de::Error as _},
  std::collections::{BTreeMap, BTreeSet},
};

/// The keys Yarn reads at each level; other keys are never parsed, so their type does not matter
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
  #[serde(deserialize_with = "set_text")]
  npm_registry_server: Option<String>,
  npm_scopes: BTreeMap<String, Settings>,
}

/// A file's source with its settings, and whether it is the user's own
type Layer<'a> = (&'a str, Settings, bool);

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

/// Where a key sits: the top level or `npmScopes.<scope>`
#[derive(Clone, Copy)]
enum Level<'a> {
  Top,
  Scope(&'a str),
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
    }
  }

  fn path(self, key: &Key) -> String {
    match self {
      Level::Top => key.name.to_string(),
      Level::Scope(scope) => format!("npmScopes.{scope}.{}", key.name),
    }
  }
}

/// Merges `(source, text, trusted)` layers, lowest first, so the closest layer wins per key, then reads routes and auth from the result
pub fn derive(layers: &[(&str, &str, bool)], env: &Env) -> Result<(RegistryConfig, Vec<ConfigWarning>), (String, String)> {
  layers
    .iter()
    .map(|(source, text, trusted)| {
      parse(text)
        .map(|settings| (*source, settings, *trusted))
        .map_err(|reason| (source.to_string(), reason))
    })
    .collect::<Result<Vec<_>, _>>()
    .map(|layers| Rc { layers, env }.config())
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
  let text = text.strip_prefix('\u{feff}').unwrap_or(text);
  // Checked whole first, so a key repeated where Settings skips it still fails as it does in Yarn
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

impl<'a> Rc<'a> {
  fn config(&self) -> (RegistryConfig, Vec<ConfigWarning>) {
    let default_route = self
      .server(Level::Top)
      .unwrap_or_else(|| Route::Valid(Url::parse(YARN_REGISTRY).expect("yarn registry url is valid")));
    let scopes: BTreeMap<String, ScopeRoute> = self
      .layers
      .iter()
      .flat_map(|(_, top, _)| top.npm_scopes.keys().map(String::as_str))
      .collect::<BTreeSet<_>>()
      .into_iter()
      .map(|scope| {
        let route = self.server(Level::Scope(scope)).unwrap_or_else(|| default_route.clone());
        (format!("@{scope}"), ScopeRoute { route, auth: None })
      })
      .collect();
    let config = RegistryConfig {
      default: ScopeRoute {
        route: default_route,
        auth: None,
      },
      scopes,
      ..RegistryConfig::default()
    };
    (config, vec![])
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
    self.find(level, key).map(|found| {
      let (value, source, trusted) = found;
      let text = match Self::is_refused(&found) {
        true => Err(UNEXPANDED.to_string()),
        false => expand(value, self.env),
      };
      (text, source, trusted)
    })
  }

  /// The level's server as a route
  fn server(&self, level: Level) -> Option<Route> {
    self.get(level, &SERVER).map(|(text, source, _)| {
      let key = level.path(&SERVER);
      match text {
        Ok(text) => Route::from_url_text(&text, source, &key).0,
        Err(_) => Route::Invalid {
          source: source.to_string(),
          key,
        },
      }
    })
  }
}
