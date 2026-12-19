#[cfg(test)]
#[path = "npmrc_test.rs"]
mod npmrc_test;

use {
  crate::{
    config_warning::ConfigWarning,
    env::Env,
    registry::config::{Auth, AuthEntry, MatchRule, RegistryConfig, Route, ScopeRoute},
  },
  base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::STANDARD},
  },
  itertools::Itertools,
  std::collections::{BTreeMap, BTreeSet},
};

/// Never sent unless prefixed with the registry they are for
pub(crate) const CREDENTIALS: [&str; 4] = ["_authToken", "_auth", "username", "_password"];

const PASSWORD: GeneralPurpose = GeneralPurpose::new(
  &alphabet::STANDARD,
  GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Every `key=value` before the first `[section]`, decoded as npm's ini parser does; unreadable lines are skipped
pub fn parse(text: &str) -> BTreeMap<String, String> {
  pairs(text).collect()
}

/// Every key as a list, as npm's ini parser reads `key[]=value`: a repeated plain key replaces a value, a `[]` key or one already a
/// list appends to it
pub fn parse_lists(text: &str) -> BTreeMap<String, Vec<String>> {
  pairs(text)
    .fold(BTreeMap::<String, (bool, Vec<String>)>::new(), |mut lists, (key, value)| {
      let (key, bracketed) = match key.strip_suffix("[]").filter(|name| !name.is_empty()) {
        Some(name) => (name.to_string(), true),
        None => (key, false),
      };
      let (is_list, values) = lists.entry(key).or_default();
      match bracketed || *is_list {
        true => {
          *is_list = true;
          values.push(value);
        }
        false => *values = vec![value],
      }
      lists
    })
    .into_iter()
    .map(|(key, (_, values))| (key, values))
    .collect()
}

/// `parse_lists`, with `${}` expanded only when the file is trusted, as `layer` does
pub(crate) fn layer_lists(text: &str, env: &Env, trusted: bool) -> BTreeMap<String, Vec<String>> {
  let env = trusted.then_some(env);
  parse_lists(text)
    .into_iter()
    .map(|(key, values)| (key, values.iter().map(|value| substitute(value, env)).collect()))
    .collect()
}

fn pairs(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
  text
    .strip_prefix('\u{feff}')
    .unwrap_or(text)
    .split(['\r', '\n'])
    .take_while(|line| !is_section(line))
    .filter(|line| !line.trim_start_matches(is_js_whitespace).starts_with([';', '#']))
    .filter_map(|line| line.split_once('='))
    .filter(|(key, _)| !key.is_empty())
    .map(|(key, value)| (decode(key), decode(value)))
}

/// Merges `(source, parsed)` layers so later layers win per key, then reads routes and auth from the result
pub fn derive(layers: &[(&str, BTreeMap<String, String>)]) -> (RegistryConfig, Vec<ConfigWarning>) {
  derive_with(layers, route)
}

/// `derive`, with `route` reading each registry url as `(text, source, key)` into a route and the credentials it holds
pub fn derive_with(
  layers: &[(&str, BTreeMap<String, String>)],
  route: fn(&str, &str, &str) -> (Route, Option<Auth>),
) -> (RegistryConfig, Vec<ConfigWarning>) {
  let merged: BTreeMap<&str, (&str, &str)> = layers
    .iter()
    .flat_map(|(source, values)| values.iter().map(move |(key, value)| (key.as_str(), (value.as_str(), *source))))
    .filter(|(key, (value, _))| !value.is_empty() || !is_route(key))
    .collect::<BTreeMap<_, _>>()
    .into_iter()
    // npm merges before checking truthiness, so an empty credential masks an earlier layer, but an empty route does not
    .filter(|(_, (value, _))| !value.is_empty())
    .collect();
  let prefixes: BTreeSet<&str> = merged
    .keys()
    .filter_map(|key| key.rsplit_once(':'))
    .filter(|(prefix, field)| prefix.starts_with("//") && CREDENTIALS.contains(field))
    .map(|(prefix, _)| prefix)
    .collect();
  let (auth, password_warnings): (Vec<AuthEntry>, Vec<ConfigWarning>) = prefixes
    .into_iter()
    .filter_map(|prefix| credential(&merged, prefix))
    .partition_result();
  let unscoped_warnings = CREDENTIALS.iter().filter_map(|field| {
    merged.get(field).map(|(_, source)| ConfigWarning {
      source: source.to_string(),
      key: field.to_string(),
      message: format!("is never sent: it must be prefixed with its registry, such as //registry.npmjs.org/:{field}"),
    })
  });
  let config = merged.iter().filter(|(key, _)| is_route(key)).fold(
    RegistryConfig {
      auth,
      ..RegistryConfig::default()
    },
    |mut config, (key, (value, source))| {
      let (route, auth) = route(value, source, key);
      let route = ScopeRoute {
        route,
        auth: auth.map(|auth| (auth, source.to_string())),
      };
      match key.strip_suffix(":registry") {
        Some(scope) => {
          config.scopes.insert(scope.to_string(), route);
        }
        None => config.default = route,
      }
      config
    },
  );
  let placeholder_warnings = merged
    .iter()
    .filter(|(key, (value, _))| is_route(key) && has_placeholder(value))
    .map(|(key, (_, source))| ConfigWarning {
      source: source.to_string(),
      key: key.to_string(),
      message: "holds ${}, which syncpack expands only in a user file or an environment variable, and only when the variable is set"
        .to_string(),
    });
  (
    config,
    unscoped_warnings.chain(password_warnings).chain(placeholder_warnings).collect(),
  )
}

/// A file's keys as npm reads them; a trusted one loses the credentials naming an unset variable, an untrusted one expands nothing
/// and loses the credentials which hold a placeholder, per `withhold`
pub(crate) fn layer(
  text: &str,
  env: &Env,
  trusted: bool,
  source: &str,
  normalise: impl Fn(String) -> Option<String>,
  warnings: &mut Vec<ConfigWarning>,
  withheld: &mut Vec<(String, String)>,
) -> BTreeMap<String, String> {
  match trusted {
    true => parse(text)
      .into_iter()
      .filter(|(key, value)| {
        let unset = key
          .rsplit(':')
          .next()
          .filter(|field| CREDENTIALS.contains(field))
          .and_then(|_| unset_variable(value, env));
        unset.iter().for_each(|name| {
          warnings.push(ConfigWarning {
            source: source.to_string(),
            key: key.clone(),
            message: format!("is not sent: the environment variable {name} is not set"),
          })
        });
        unset.is_none()
      })
      .map(|(key, value)| (replace_env(&key, env), replace_env(&value, env)))
      .collect(),
    false => unescape_env(withhold(parse(text), source, normalise, warnings, withheld)),
  }
}

/// A project file's keys without the credentials which hold a placeholder, each warned about, with the prefix `normalise` gives its key
/// kept in `withheld` beside the file
pub(crate) fn withhold(
  values: BTreeMap<String, String>,
  source: &str,
  normalise: impl Fn(String) -> Option<String>,
  warnings: &mut Vec<ConfigWarning>,
  withheld: &mut Vec<(String, String)>,
) -> BTreeMap<String, String> {
  values
    .into_iter()
    .filter(|(key, value)| {
      let held = (key.starts_with("//") || CREDENTIALS.contains(&key.as_str())) && (has_placeholder(key) || has_placeholder(value));
      if held {
        withheld
          .extend(normalise(key.clone()).and_then(|key| key.rsplit_once(':').map(|(prefix, _)| (prefix.to_string(), source.to_string()))));
        warnings.push(ConfigWarning {
          source: source.to_string(),
          key: key.clone(),
          message: "is not sent: syncpack does not expand ${} in the credentials of a project file".to_string(),
        });
      }
      !held
    })
    .collect()
}

/// `Route::from_url_text`, except a url still holding a placeholder is never fetched
pub(crate) fn route(text: &str, source: &str, key: &str) -> (Route, Option<Auth>) {
  match has_placeholder(text) {
    true => (
      Route::Invalid {
        source: source.to_string(),
        key: key.to_string(),
      },
      None,
    ),
    false => Route::from_url_text(text, source, key),
  }
}

/// The first `${NAME}` npm would expand in `text` whose variable is not set
fn unset_variable<'t>(text: &'t str, env: &Env) -> Option<&'t str> {
  placeholders(text)
    .filter(|(_, _, backslashes)| backslashes % 2 == 0)
    .filter_map(|(start, _, _)| reference(&text[start..]))
    .find(|(_, name, optional)| !optional && env.get(name).is_none())
    .map(|(_, name, _)| name)
}

fn has_placeholder(text: &str) -> bool {
  placeholders(text).any(|(_, _, backslashes)| backslashes % 2 == 0)
}

/// Each `${...}` with a non-empty body free of `$`, `{` and `}`: its byte range and the backslashes before it
pub(crate) fn placeholders(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
  let mut at = 0;
  std::iter::from_fn(move || {
    loop {
      let start = at + text[at..].find("${")?;
      let body = &text[start + 2..];
      match body.find(['$', '{', '}']).filter(|&len| len > 0 && body[len..].starts_with('}')) {
        Some(len) => {
          at = start + len + 3;
          let before = &text[..start];
          return Some((start, at, before.len() - before.trim_end_matches('\\').len()));
        }
        None => at = start + 1,
      }
    }
  })
}

/// npm's env-replace: a run of `\` before `${NAME}` or `${NAME?}` is halved, and an odd run leaves it literal
pub fn replace_env(text: &str, env: &Env) -> String {
  substitute(text, Some(env))
}

/// A project file's keys and values as npm's env-replace leaves them where it would not expand: an odd run before `${X}` halved
pub(crate) fn unescape_env(values: BTreeMap<String, String>) -> BTreeMap<String, String> {
  values
    .into_iter()
    .map(|(key, value)| (substitute(&key, None), substitute(&value, None)))
    .collect()
}

/// `replace_env`, except with no env a run which would expand is left as written
fn substitute(text: &str, env: Option<&Env>) -> String {
  let mut out = String::new();
  let mut rest = text;
  while let Some(at) = rest.find("${") {
    let (before, candidate) = rest.split_at(at);
    match reference(candidate) {
      Some((matched, name, optional)) => {
        let kept = before.trim_end_matches('\\');
        let escapes = before.len() - kept.len();
        let (escapes, value) = match (escapes % 2, env) {
          (1, _) => (escapes / 2, matched),
          (_, None) => (escapes, matched),
          (_, Some(env)) => (escapes / 2, env.get(name).or(optional.then_some("")).unwrap_or(matched)),
        };
        out.push_str(kept);
        out.push_str(&"\\".repeat(escapes));
        out.push_str(value);
        rest = &candidate[matched.len()..];
      }
      None => {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
      }
    }
  }
  out.push_str(rest);
  out
}

/// `${NAME}` or `${NAME?}` at the start of `text`: the matched text, the name and whether it is optional
fn reference(text: &str) -> Option<(&str, &str, bool)> {
  text.strip_prefix("${").and_then(|body| {
    let (name, after) = body.split_at(body.find(['$', '{', '}', '?']).unwrap_or(body.len()));
    let (optional, after) = after.strip_prefix('?').map_or((false, after), |after| (true, after));
    after
      .strip_prefix('}')
      .filter(|_| !name.is_empty())
      .map(|after| (&text[..text.len() - after.len()], name, optional))
  })
}

/// JavaScript's `trim()`, which also strips U+FEFF but keeps U+0085
pub fn js_trim(text: &str) -> &str {
  text.trim_matches(is_js_whitespace)
}

fn is_js_whitespace(char: char) -> bool {
  (char.is_whitespace() && char != '\u{85}') || char == '\u{feff}'
}

pub(crate) fn is_route(key: &str) -> bool {
  key == "registry" || (key.starts_with('@') && key.ends_with(":registry"))
}

fn is_section(line: &str) -> bool {
  line
    .strip_prefix('[')
    .and_then(|rest| rest.split_once(']'))
    .is_some_and(|(_, after)| js_trim(after).is_empty())
}

/// npm ini's `unsafe`: text wrapped in matching quotes is JSON-decoded when it can be, otherwise an unescaped `;` or `#` ends it
fn decode(text: &str) -> String {
  let text = js_trim(text);
  match ['"', '\'']
    .into_iter()
    .find(|quote| text.starts_with(*quote) && text.ends_with(*quote))
  {
    Some(quote) => {
      let json = match quote {
        '\'' => text.get(1..text.len() - 1).unwrap_or_default(),
        _ => text,
      };
      serde_json::from_str::<String>(json).unwrap_or_else(|_| json.to_string())
    }
    None => unescape(text),
  }
}

fn unescape(text: &str) -> String {
  let mut chars = text.chars();
  let mut out = String::new();
  while let Some(char) = chars.next() {
    match char {
      ';' | '#' => break,
      '\\' => match chars.next() {
        Some(escaped @ ('\\' | ';' | '#')) => out.push(escaped),
        Some(other) => {
          out.push('\\');
          out.push(other);
        }
        None => out.push('\\'),
      },
      _ => out.push(char),
    }
  }
  js_trim(&out).to_string()
}

/// npm-registry-fetch's order for one auth key: token, then `_auth`, then `username` with `_password`
fn credential(merged: &BTreeMap<&str, (&str, &str)>, prefix: &str) -> Option<Result<AuthEntry, ConfigWarning>> {
  let get = |field: &str| merged.get(format!("{prefix}:{field}").as_str()).copied();
  let entry = |auth: Auth, source: &str| AuthEntry {
    key: prefix.to_string(),
    rule: MatchRule::Prefix,
    auth,
    source: source.to_string(),
  };
  get("_authToken")
    .map(|(token, source)| Ok(entry(Auth::Bearer(token.to_string()), source)))
    .or_else(|| get("_auth").map(|(basic, source)| Ok(entry(Auth::Basic(basic.to_string()), source))))
    .or_else(|| {
      get("username").zip(get("_password")).map(|((username, _), (password, source))| {
        PASSWORD
          .decode(password)
          .map(|password| {
            let basic = STANDARD.encode(format!("{username}:{}", String::from_utf8_lossy(&password)));
            entry(Auth::Basic(basic), source)
          })
          .map_err(|_| ConfigWarning {
            source: source.to_string(),
            key: "_password".to_string(),
            message: "is not valid base64, so no credentials are sent for this registry".to_string(),
          })
      })
    })
}
