#[cfg(test)]
#[path = "pnpm_test.rs"]
mod pnpm_test;

use {
  crate::{
    config_warning::ConfigWarning,
    env::Env,
    registry::config::{NPM_REGISTRY, RegistryConfig, host_port, npmrc},
  },
  reqwest::Url,
  serde_json::Value as Json,
  std::collections::{BTreeMap, BTreeSet},
  yaml_serde::Value,
};

/// The fields of a `registries` declaration pnpm knows; `aliases` is refused in a file
const DECLARATION_FIELDS: [&str; 7] = [
  "serverType",
  "supportsTimeField",
  "networkConcurrency",
  "scopes",
  "prefix",
  "ecosystem",
  "packages",
];

/// The files pnpm reads, each with its source
pub struct Files<'a> {
  pub user_npmrc: Option<(&'a str, &'a str)>,
  pub auth_ini: Option<(&'a str, &'a str)>,
  /// Its placeholders are not expanded unless it is also the user file
  pub project_npmrc: Option<(&'a str, &'a str)>,
  pub project_trusted: bool,
  pub config_yaml: Option<(&'a str, &'a Value)>,
  /// The workspace's `registries` value, with the file which owns it
  pub registries: Option<(&'a str, &'a Value)>,
  /// The workspace's `registry` value, with the file which owns it
  pub registry: Option<(&'a str, &'a Value)>,
}

/// `.npmrc` keys from one source
type Layer<'s> = (&'s str, BTreeMap<String, String>);

/// The file or env var `update` stops on, and why
type Refusal = (String, String);

/// One `_auth` token: its registry url normalised, its credential key prefix, and its scope, `@` being the registry itself
struct JsonEntry {
  url: String,
  key: String,
  scope: String,
  token: String,
}

/// pnpm's layers, lowest first, read as `.npmrc` keys so later layers win per key
pub fn derive(files: &Files, env: &Env) -> Result<(RegistryConfig, Vec<ConfigWarning>), Refusal> {
  let mut warnings = vec![];
  let config_routes = files
    .config_yaml
    .map(|(source, yaml)| yaml_routes(source, yaml, |text| expand_strict(text, env)))
    .transpose()?;
  let workspace_registries = files
    .registries
    .map(|(source, registries)| registries_layer(source, registries, refuse_placeholder))
    .transpose()?;
  let workspace_registry = files
    .registry
    .map(|(source, registry)| registry_layer(source, registry, refuse_placeholder))
    .transpose()?;
  let config_auth = config_file_auth(files, env, &mut warnings)?;
  let env_auth = env_var_auth(env, &mut warnings)?;

  let mut withheld: Vec<(String, String)> = vec![];
  let mut layers = npmrc_layers(files, env, &mut warnings, &mut withheld);
  let helpers = token_helpers(&layers);
  layers.extend(env_key_layers(env, "npm_config_").chain(env_key_layers(env, "pnpm_config_")));
  layers.extend(config_routes.into_iter().chain(workspace_registries).chain(workspace_registry));

  let env_entries = env_auth.as_ref().map_or(&[][..], |(_, entries)| entries.as_slice());
  let (file_routes, env_routes) = auth_routes(&layers, config_auth.as_deref().unwrap_or_default(), env_entries);
  let config_source = files.config_yaml.map(|(source, _)| source);
  let auth_sources = config_source
    .zip(config_auth.as_deref())
    .into_iter()
    .chain(env_auth.as_ref().map(|(name, entries)| (*name, entries.as_slice())));
  layers.extend(auth_sources.map(|(source, entries)| (source, credential_keys(entries))));
  layers.extend(config_source.map(|source| (source, file_routes)));
  layers.extend(env_auth.as_ref().map(|(name, _)| (*name, env_routes)));
  layers.extend(env_registry_layer(env, &mut warnings));
  warnings.extend(token_helper_warnings(&helpers));

  let (mut config, npm_warnings) = npmrc::derive_with(&layers, npmrc::route);
  warnings.extend(npm_warnings);
  config.helper_keys = helpers.into_iter().map(|(_, prefix)| prefix).collect();
  config.withheld_keys = withheld;
  config.pnpm_keys = true;
  Ok((config, warnings))
}

/// The `_auth` entries of pnpm's config.yaml
fn config_file_auth(files: &Files, env: &Env, warnings: &mut Vec<ConfigWarning>) -> Result<Option<Vec<JsonEntry>>, Refusal> {
  files
    .config_yaml
    .and_then(|(source, yaml)| yaml.get("_auth").map(|auth| (source, auth)))
    .map(|(source, auth)| {
      serde_json::to_value(auth)
        .map_err(|_| (source.to_string(), "_auth must map each registry url to its scopes".to_string()))
        .and_then(|json| auth_entries(source, &json, env, warnings))
    })
    .transpose()
}

/// The `_auth` entries of the env var which sets them, with its name
fn env_var_auth(env: &Env, warnings: &mut Vec<ConfigWarning>) -> Result<Option<(&'static str, Vec<JsonEntry>)>, Refusal> {
  first_set_var(env, ["pnpm_config__auth", "PNPM_CONFIG__AUTH"])
    .map(|(name, text)| {
      serde_json::from_str::<Json>(text)
        .map_err(|_| (name.to_string(), "is not valid JSON".to_string()))
        .and_then(|json| auth_entries(name, &json, env, warnings))
        .map(|entries| (name, entries))
    })
    .transpose()
}

/// The first of `names` which is set to something, with its value
fn first_set_var<'e, const N: usize>(env: &'e Env, names: [&'static str; N]) -> Option<(&'static str, &'e str)> {
  names
    .into_iter()
    .find_map(|name| env.get(name).filter(|value| !value.is_empty()).map(|value| (name, value)))
}

/// The user, auth.ini and project `.npmrc` files, lowest first
fn npmrc_layers<'s>(
  files: &Files<'s>,
  env: &Env,
  warnings: &mut Vec<ConfigWarning>,
  withheld: &mut Vec<(String, String)>,
) -> Vec<Layer<'s>> {
  [
    (files.user_npmrc, true),
    (files.auth_ini, true),
    (files.project_npmrc, files.project_trusted),
  ]
  .into_iter()
  .filter_map(|(file, trusted)| file.map(|(source, text)| npmrc_layer(source, text, trusted, env, warnings, withheld)))
  .collect()
}

/// Each `//…:tokenHelper` key, with its source
fn token_helpers<'s>(layers: &[Layer<'s>]) -> Vec<(&'s str, String)> {
  layers
    .iter()
    .flat_map(|(source, values)| {
      values
        .keys()
        .filter_map(|key| key.strip_suffix(":tokenHelper").filter(|prefix| prefix.starts_with("//")))
        .map(move |prefix| (*source, prefix.to_string()))
    })
    .collect()
}

/// A layer for each env var named `<prefix>//…` in any case, which sets that one key
fn env_key_layers<'e>(env: &'e Env, prefix: &'static str) -> impl Iterator<Item = Layer<'e>> {
  env.with_prefix("").filter_map(move |(name, value)| {
    name
      .get(..prefix.len())
      .filter(|start| start.eq_ignore_ascii_case(prefix))
      .map(|_| &name[prefix.len()..])
      .filter(|key| !value.is_empty() && key.starts_with("//"))
      .and_then(|key| normalise(key.to_string()))
      .map(|key| (name, BTreeMap::from([(key, value.to_string())])))
  })
}

/// The routes the `_auth` entries add: the config file's for each key no
/// layer routes, then the env var's
fn auth_routes(
  layers: &[Layer],
  config_entries: &[JsonEntry],
  env_entries: &[JsonEntry],
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
  let env_scoped_routes: BTreeMap<String, String> = env_entries
    .iter()
    .filter(|entry| entry.scope != "@")
    .map(|entry| (route_key(&entry.scope), entry.url.clone()))
    .collect();
  let merged = merged_routes(layers);
  let scoped_urls: BTreeSet<String> = merged
    .iter()
    .filter(|(key, _)| **key != "registry" && !env_scoped_routes.contains_key(**key))
    .map(|(_, url)| normalise_url(url))
    .collect();
  let mut file_routes: BTreeMap<String, String> = config_entries
    .iter()
    .map(|entry| (route_key(&entry.scope), entry.url.clone()))
    .collect();
  file_routes.retain(|key, url| !merged.contains_key(key.as_str()) && (key != "registry" || !scoped_urls.contains(url)));
  let env_default = env_default_registry(&merged, &scoped_urls, env_entries);
  let env_routes = env_scoped_routes
    .into_iter()
    .chain(env_default.map(|url| ("registry".to_string(), url.to_string())))
    .collect();
  (file_routes, env_routes)
}

/// The registry the env var's unscoped entries route to, leaving out any url
/// a scope uses: of several, the one already routed to, else the last
fn env_default_registry<'e>(
  merged: &BTreeMap<&str, &str>,
  scoped_urls: &BTreeSet<String>,
  env_entries: &'e [JsonEntry],
) -> Option<&'e String> {
  let candidates: Vec<&String> = env_entries
    .iter()
    .filter(|entry| entry.scope == "@" && !scoped_urls.contains(&entry.url))
    .map(|entry| &entry.url)
    .collect();
  match merged.get("registry") {
    Some(current) if candidates.len() > 1 => candidates.iter().find(|url| ***url == normalise_url(current)).copied(),
    _ => candidates.last().copied(),
  }
}

/// The registry set by pnpm's env var, which wins over every file
fn env_registry_layer(env: &Env, warnings: &mut Vec<ConfigWarning>) -> Option<Layer<'static>> {
  first_set_var(env, ["PNPM_CONFIG_REGISTRY", "pnpm_config_registry"]).map(|(name, value)| {
    let registry = expand_warn(value, env, name, "registry", warnings);
    (name, BTreeMap::from([("registry".to_string(), registry)]))
  })
}

/// A warning for each `tokenHelper`, which syncpack never runs
fn token_helper_warnings<'h>(helpers: &'h [(&str, String)]) -> impl Iterator<Item = ConfigWarning> + 'h {
  helpers.iter().map(|(source, prefix)| {
    // scoped keys come first, so a general helper leaves them in place; a scoped helper stops every key after it
    let scope = prefix
      .trim_end_matches('/')
      .rsplit('/')
      .next()
      .filter(|last| is_package_scope(last));
    ConfigWarning {
      source: source.to_string(),
      key: format!("{prefix}:tokenHelper"),
      message: match scope {
        Some(scope) => format!("is never run by syncpack, so static credentials at this key and after it are not sent to {scope} packages"),
        None => {
          "is never run by syncpack, so the static credentials at this key and shorter general keys are not sent; scoped keys still apply"
            .to_string()
        }
      },
    }
  })
}

/// A `.npmrc` file's keys, expanded when trusted, with its unscoped credentials pinned to its own registry, else npm's
fn npmrc_layer<'s>(
  source: &'s str,
  text: &str,
  trusted: bool,
  env: &Env,
  warnings: &mut Vec<ConfigWarning>,
  withheld: &mut Vec<(String, String)>,
) -> Layer<'s> {
  let parsed = npmrc::parse(text);
  let values: BTreeMap<String, String> = match trusted {
    true => parsed
      .into_iter()
      .map(|(key, value)| {
        (
          expand_warn(&key, env, source, &key, warnings),
          expand_warn(&value, env, source, &key, warnings),
        )
      })
      .collect(),
    false => {
      let prefix = pinned_registry(&parsed, source).map(|(_, key)| key);
      let prefixed = |key: String| match npmrc::CREDENTIALS.contains(&key.as_str()) {
        true => prefix.as_ref().map(|prefix| format!("{prefix}:{key}")),
        false => normalise(key),
      };
      npmrc::unescape_env(npmrc::withhold(parsed, source, prefixed, warnings, withheld))
    }
  };
  let mut values: BTreeMap<String, String> = values
    .into_iter()
    .filter_map(|(key, value)| normalise(key).map(|key| (key, value)))
    .collect();
  let pinned = pinned_registry(&values, source);
  let unscoped: Vec<&str> = npmrc::CREDENTIALS.into_iter().filter(|field| values.contains_key(*field)).collect();
  warnings.extend(unscoped.first().map(|field| ConfigWarning {
    source: source.to_string(),
    key: field.to_string(),
    message: pinned.as_ref().map_or_else(
      || "is never sent, as the registry this file sets is not a usable url".to_string(),
      |(url, key)| {
        format!("is sent only to {url}, the registry this file sets or else npm's: prefix it with its registry, such as {key}:{field}")
      },
    ),
  }));
  for field in unscoped {
    let value = values.remove(field).unwrap_or_default();
    if let Some((_, key)) = &pinned {
      values.entry(format!("{key}:{field}")).or_insert(value);
    }
  }
  (source, values)
}

/// The registry a file's unscoped credentials are pinned to, its own else npm's, as its url and credential key prefix
fn pinned_registry(values: &BTreeMap<String, String>, source: &str) -> Option<(String, String)> {
  let registry = values
    .get("registry")
    .filter(|text| !text.is_empty())
    .map_or(NPM_REGISTRY, String::as_str);
  npmrc::route(registry, source, "registry")
    .0
    .url()
    .ok()
    .map(|url| (url.to_string(), nerf(&url)))
}

/// A yaml file's `registries`, then its `registry`, as `.npmrc` route keys, with `text` reading each url
fn yaml_routes<'s>(source: &'s str, yaml: &Value, text: impl Fn(&str) -> Result<String, String>) -> Result<Layer<'s>, Refusal> {
  let registries = yaml
    .get("registries")
    .map_or(Ok(BTreeMap::new()), |registries| registries_routes(source, registries, &text))?;
  let registry = yaml
    .get("registry")
    .map_or(Ok(None), |registry| registry_route(source, registry, &text))?;
  Ok((source, registries.into_iter().chain(registry).collect()))
}

/// The routes of a `registries` value as a layer of its own
fn registries_layer<'s>(source: &'s str, registries: &Value, text: impl Fn(&str) -> Result<String, String>) -> Result<Layer<'s>, Refusal> {
  registries_routes(source, registries, &text).map(|routes| (source, routes))
}

/// The route of a `registry` value as a layer of its own
fn registry_layer<'s>(source: &'s str, registry: &Value, text: impl Fn(&str) -> Result<String, String>) -> Result<Layer<'s>, Refusal> {
  registry_route(source, registry, &text).map(|route| (source, route.into_iter().collect()))
}

/// A `registry` url as the default route; a value which is not text routes nothing
fn registry_route(
  source: &str,
  registry: &Value,
  text: &impl Fn(&str) -> Result<String, String>,
) -> Result<Option<(String, String)>, Refusal> {
  registry
    .as_str()
    .map(|registry| text(registry).map_err(|reason| (source.to_string(), format!("registry {reason}"))))
    .transpose()
    .map(|url| url.map(|url| ("registry".to_string(), url)))
}

/// A `registries` value as `.npmrc` route keys
fn registries_routes(
  source: &str,
  registries: &Value,
  text: &impl Fn(&str) -> Result<String, String>,
) -> Result<BTreeMap<String, String>, Refusal> {
  let refuse = |reason: &str| (source.to_string(), format!("registries {reason}"));
  let entries: Vec<(&str, &Value)> = match registries {
    Value::Null => vec![],
    Value::Mapping(map) => map
      .iter()
      .map(|(key, value)| {
        key
          .as_str()
          .map(|key| (key, value))
          .ok_or_else(|| refuse("has a key which is not text"))
      })
      .collect::<Result<_, _>>()?,
    _ => return Err(refuse("is not a map")),
  };
  let scope_routes = entries.iter().filter(|(_, value)| value.is_string()).count();
  let routes = match scope_routes == entries.len() {
    true => entries
      .iter()
      .map(|(scope, url)| match scope.contains("://") {
        true => Err(refuse("has a url as a scope: a registry is a map with its scopes")),
        false => text(url.as_str().unwrap_or_default())
          .map(|url| (route_key(if *scope == "default" { "@" } else { scope }), url))
          .map_err(|reason| refuse(&reason)),
      })
      .collect::<Result<BTreeMap<_, _>, _>>()?,
    false if scope_routes > 0 => return Err(refuse("mixes scope keys with registry url keys")),
    false => declarations(&entries, text).map_err(|reason| refuse(&reason))?,
  };
  Ok(routes)
}

/// The routes of `registries` keyed by url; an entry for another ecosystem routes nothing
fn declarations(entries: &[(&str, &Value)], text: &impl Fn(&str) -> Result<String, String>) -> Result<BTreeMap<String, String>, String> {
  let mut routed: BTreeMap<&str, String> = BTreeMap::new();
  entries.iter().try_fold(BTreeMap::new(), |mut routes, (url, declaration)| {
    let fields = declaration.as_mapping().ok_or("has a registry whose settings are not a map")?;
    let names: Vec<&str> = fields.keys().map(|name| name.as_str().unwrap_or_default()).collect();
    if names.iter().any(|name| !DECLARATION_FIELDS.contains(name)) {
      return Err("has a field pnpm does not know".to_string());
    }
    let authority = url
      .split_once("://")
      .map_or(*url, |(_, rest)| rest)
      .split('/')
      .next()
      .unwrap_or_default();
    if authority.contains('@') {
      return Err("has credentials in a registry url, which belong in .npmrc".to_string());
    }
    let url = text(url)?;
    let scopes: Vec<&str> = match fields.get("scopes") {
      None => vec![],
      Some(scopes) => scopes
        .as_sequence()
        .and_then(|scopes| scopes.iter().map(Value::as_str).collect::<Option<_>>())
        .ok_or("has scopes which are not a list of text")?,
    };
    if scopes.iter().any(|scope| !scope.starts_with('@')) {
      return Err("has a scope without an @".to_string());
    }
    let normalised = normalise_url(&url);
    if scopes
      .iter()
      .any(|scope| routed.insert(scope, normalised.clone()).is_some_and(|other| other != normalised))
    {
      return Err("routes a scope to two registries".to_string());
    }
    let npm = fields
      .get("ecosystem")
      .and_then(Value::as_str)
      .is_none_or(|ecosystem| ecosystem == "npm");
    if npm && fields.contains_key("packages") {
      return Err("has packages on an npm registry".to_string());
    }
    routes.extend(scopes.iter().filter(|_| npm).map(|scope| (route_key(scope), url.clone())));
    Ok(routes)
  })
}

/// `_auth`'s tokens in the order written; a key which is not a scope and holds no token is skipped
fn auth_entries(source: &str, json: &Json, env: &Env, warnings: &mut Vec<ConfigWarning>) -> Result<Vec<JsonEntry>, Refusal> {
  let refuse = |reason: &str| (source.to_string(), format!("_auth {reason}"));
  let registries = json.as_object().ok_or_else(|| refuse("must map each registry url to its scopes"))?;
  let mut entries = vec![];
  for (url, scopes) in registries {
    let (url, key) = Url::parse(url)
      .ok()
      .filter(|url| {
        matches!(url.scheme(), "http" | "https")
          && url.host_str().is_some()
          && url.username().is_empty()
          && url.password().is_none()
          && url.query().is_none()
          && url.fragment().is_none()
      })
      .map(|url| (normalise_url(url.as_str()), nerf(&url)))
      .ok_or_else(|| refuse("has a key which is not an http or https url without credentials, a query or a fragment"))?;
    let scopes = scopes.as_object().ok_or_else(|| refuse("must map each scope to its authToken"))?;
    for (scope, credentials) in scopes {
      if !scope.starts_with('@') && credentials.get("authToken").is_none() {
        warnings.push(ConfigWarning {
          source: source.to_string(),
          key: "_auth".to_string(),
          message: "has a field which is not a scope, which is skipped".to_string(),
        });
        continue;
      }
      if scope != "@" && !is_package_scope(scope) {
        return Err(refuse("has a scope which is not @ or a package scope such as @org"));
      }
      let token = credentials
        .as_object()
        .filter(|fields| fields.len() == 1)
        .and_then(|fields| fields.get("authToken"))
        .and_then(Json::as_str)
        .ok_or_else(|| refuse("must give each scope only an authToken, as text"))?;
      entries.push(JsonEntry {
        url: url.clone(),
        key: key.clone(),
        scope: scope.clone(),
        token: expand_warn(token, env, source, "_auth", warnings),
      });
    }
  }
  Ok(entries)
}

/// `_auth` tokens as `.npmrc` keys; a scope's token is for that scope's path on the registry
fn credential_keys(entries: &[JsonEntry]) -> BTreeMap<String, String> {
  entries
    .iter()
    .map(|entry| {
      let scope = match entry.scope.as_str() {
        "@" => String::new(),
        scope => format!("{scope}/"),
      };
      (format!("{}{scope}:_authToken", entry.key), entry.token.clone())
    })
    .collect()
}

/// The route keys the layers set, later layers winning
fn merged_routes<'l>(layers: &'l [Layer]) -> BTreeMap<&'l str, &'l str> {
  layers
    .iter()
    .flat_map(|(_, values)| values.iter())
    .filter(|(key, value)| npmrc::is_route(key) && !value.is_empty())
    .map(|(key, value)| (key.as_str(), value.as_str()))
    .collect()
}

fn route_key(scope: &str) -> String {
  match scope {
    "@" => "registry".to_string(),
    scope => format!("{scope}:registry"),
  }
}

/// pnpm's credential key: `PREFIX:@scope:FIELD` is `PREFIX@scope/:FIELD`; a bad scope drops the key
fn normalise(key: String) -> Option<String> {
  let Some((prefix, field)) = key.rsplit_once(':').filter(|_| key.starts_with("//")) else {
    return Some(key);
  };
  match prefix.split_once("/:") {
    None => Some(key),
    Some((base, scope)) => is_package_scope(scope).then(|| format!("{base}/{scope}/:{field}")),
  }
}

/// The credential key prefix of a registry url, such as `//host:port/path/`
fn nerf(url: &Url) -> String {
  let path = url.path();
  let slash = if path.ends_with('/') { "" } else { "/" };
  format!("//{}{path}{slash}", host_port(url))
}

/// A registry url with a trailing slash
fn normalise_url(url: &str) -> String {
  match url.ends_with('/') {
    true => url.to_string(),
    false => format!("{url}/"),
  }
}

fn is_package_scope(scope: &str) -> bool {
  scope.len() > 1 && scope.starts_with('@') && !scope.contains(['/', ':'])
}

fn refuse_placeholder(text: &str) -> Result<String, String> {
  match text.contains("${") {
    true => Err("holds ${}, which syncpack does not expand in a project file".to_string()),
    false => Ok(text.to_string()),
  }
}

fn expand_strict(text: &str, env: &Env) -> Result<String, String> {
  let (expanded, unresolved) = expand(text, env);
  match unresolved.is_empty() {
    true => Ok(expanded),
    false => Err(format!("names an environment variable which is not set: {}", unresolved.join(", "))),
  }
}

/// `expand`, with a warning for each placeholder left empty; a registry url keeps its text so `npmrc::route` refuses it, as
/// `https:///npm/` would otherwise read as the host `npm`
fn expand_warn(text: &str, env: &Env, source: &str, key: &str, warnings: &mut Vec<ConfigWarning>) -> String {
  let (expanded, unresolved) = expand(text, env);
  match npmrc::is_route(key) && !unresolved.is_empty() {
    true => text.to_string(),
    false => {
      warnings.extend(unresolved.into_iter().map(|placeholder| ConfigWarning {
        source: source.to_string(),
        key: key.to_string(),
        message: format!("has {placeholder} left empty, as that environment variable is not set"),
      }));
      expanded
    }
  }
}

/// pnpm's env-replace: `${X}`, `${X?}`, `${X-default}` and `${X:-default}`, with each placeholder nothing resolves left empty and returned
fn expand(text: &str, env: &Env) -> (String, Vec<String>) {
  let (mut out, unresolved, literal) = npmrc::placeholders(text).fold(
    (String::new(), vec![], 0),
    |(mut out, mut unresolved, literal), (start, end, backslashes)| {
      out.push_str(&text[literal..start - backslashes]);
      out.push_str(&"\\".repeat(backslashes / 2));
      let raw = &text[start..end];
      match (backslashes % 2, value(&raw[2..raw.len() - 1], env)) {
        (1, _) => out.push_str(raw),
        (_, Some(value)) => out.push_str(&value),
        (_, None) => unresolved.push(raw.to_string()),
      }
      (out, unresolved, end)
    },
  );
  out.push_str(&text[literal..]);
  (out, unresolved)
}

/// A placeholder's value, its default, or `None` when neither resolves it
fn value(inside: &str, env: &Env) -> Option<String> {
  let (name, default, default_on_empty) = match inside.split_once('-') {
    Some((name, default)) => (name.strip_suffix(':').unwrap_or(name), Some(default), name.ends_with(':')),
    None => match inside.strip_suffix('?').filter(|name| !name.is_empty() && !name.contains('?')) {
      Some(name) => (name, Some(""), false),
      None => (inside, None, false),
    },
  };
  env
    .get(name)
    .filter(|value| !value.is_empty() || (default.is_some() && !default_on_empty))
    .or(default)
    .map(str::to_string)
}
