mod bunfig;
#[cfg(test)]
#[path = "config_test.rs"]
mod config_test;
mod npmrc;
mod pnpm;
mod yarnrc;

use {
  crate::{
    disk::{DiskIo, DiskIoError, PackageManager},
    env::Env,
  },
  base64::{Engine, engine::general_purpose::STANDARD},
  percent_encoding::percent_decode_str,
  reqwest::{
    Url,
    header::{HeaderValue, InvalidHeaderValue},
  },
  std::{
    collections::BTreeMap,
    fmt,
    net::Ipv4Addr,
    path::{Component, Path, PathBuf},
  },
  thiserror::Error,
};

const NPM_REGISTRY: &str = "https://registry.npmjs.org/";
const JSR_REGISTRY: &str = "https://npm.jsr.io/";
// Yarn classic's built-in default, a public npm mirror it exports as `npm_config_registry` to scripts
const YARN_REGISTRY: &str = "https://registry.yarnpkg.com/";

/// Which registry each package is fetched from, and which credentials go with it
#[derive(Debug)]
pub struct RegistryConfig {
  pub default: ScopeRoute,
  /// Keyed by the scope with its `@`, such as `@acme`
  pub scopes: BTreeMap<String, ScopeRoute>,
  pub auth: Vec<AuthEntry>,
  /// Whether unscoped names get credentials; Yarn Berry sends them only with `npmAlwaysAuth`
  pub unscoped_auth: bool,
  /// pnpm `tokenHelper` key prefixes, where the walk stops as syncpack never runs them
  pub helper_keys: Vec<String>,
  /// Credential key prefixes, each with its file, kept from an untrusted project file because they held a placeholder
  pub withheld_keys: Vec<(String, String)>,
  /// pnpm's key walk: `{directory}@scope/` keys first, and the keys again without the port
  pub pnpm_keys: bool,
}

#[derive(Clone, Debug)]
pub enum Route {
  Valid(Url),
  Invalid { source: String, key: String },
}

#[derive(Debug)]
pub struct ScopeRoute {
  pub route: Route,
  /// Auth tied to this route and its source, sent only to packages routed here
  pub auth: Option<(Auth, String)>,
}

#[derive(Debug)]
pub struct AuthEntry {
  /// Such as `//host[:port]/path`
  pub key: String,
  pub rule: MatchRule,
  pub auth: Auth,
  /// Path of the file, or name of the env var, this entry came from
  pub source: String,
}

#[derive(Debug, PartialEq)]
pub enum MatchRule {
  /// npm, pnpm and Bun: the longest key which is a path prefix of the request url
  Prefix,
  /// Yarn `npmRegistries`: the registry url itself
  Exact,
}

#[derive(Clone)]
pub enum Auth {
  Bearer(String),
  /// base64 of `username:password`
  Basic(String),
}

/// The auth to send and where it came from
pub type SourcedAuth<'a> = (&'a Auth, &'a str);

/// A config line that is read but never acted on; never holds a value
#[derive(Debug)]
pub struct ConfigWarning {
  /// Path of the file, or name of the env var, the key came from
  pub source: String,
  pub key: String,
  pub message: String,
}

/// An rc file exists but cannot be read or parsed
#[derive(Debug, Error)]
pub enum LoadError {
  #[error("Failed to read {}\n\n{source}", .path.display())]
  Read { path: PathBuf, source: DiskIoError },
  #[error("Failed to parse {path}\n\n{reason}")]
  Parse { path: String, reason: String },
}

#[derive(Debug)]
pub enum RequestError {
  InvalidRoute {
    source: String,
    key: String,
  },
  UnsafeName,
  /// Names where the credentials came from, never the host they were for
  InsecureAuth {
    source: String,
  },
  /// The credentials hold a character an `Authorization` header cannot carry
  UnusableAuth {
    source: String,
  },
}

impl fmt::Debug for Auth {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Auth::Bearer(_) => f.write_str("Bearer([redacted])"),
      Auth::Basic(_) => f.write_str("Basic([redacted])"),
    }
  }
}

impl Auth {
  /// The `Authorization` header value; never log it
  pub fn header_text(&self) -> String {
    match self {
      Auth::Bearer(token) => format!("Bearer {token}"),
      Auth::Basic(encoded) => format!("Basic {encoded}"),
    }
  }

  /// Sensitive, so neither its Debug output nor HTTP/2 header compression exposes the credentials
  pub fn header_value(&self) -> Result<HeaderValue, InvalidHeaderValue> {
    HeaderValue::from_str(&self.header_text()).map(|mut value| {
      value.set_sensitive(true);
      value
    })
  }
}

impl Default for RegistryConfig {
  fn default() -> Self {
    RegistryConfig {
      default: ScopeRoute {
        route: Route::Valid(Url::parse(NPM_REGISTRY).expect("npm registry url is valid")),
        auth: None,
      },
      scopes: BTreeMap::new(),
      auth: vec![],
      unscoped_auth: true,
      helper_keys: vec![],
      withheld_keys: vec![],
      pnpm_keys: false,
    }
  }
}

impl Route {
  /// Credentials in the url move into the returned auth, so the stored url never holds them
  pub fn from_url_text(text: &str, source: &str, key: &str) -> (Route, Option<Auth>) {
    Url::parse(text)
      .ok()
      .filter(|url| matches!(url.scheme(), "http" | "https"))
      // the url parser reads `https:///npm/` as host `npm`
      .filter(|_| !text.contains(":///"))
      .and_then(|mut url| {
        let auth = basic(&url);
        url
          .set_password(None)
          .and_then(|()| url.set_username(""))
          .ok()
          .map(|()| (Route::Valid(url), auth))
      })
      .unwrap_or_else(|| {
        let route = Route::Invalid {
          source: source.to_string(),
          key: key.to_string(),
        };
        (route, None)
      })
  }

  fn url(&self) -> Result<Url, RequestError> {
    match self {
      Route::Valid(url) => Ok(url.clone()),
      Route::Invalid { source, key } => Err(RequestError::InvalidRoute {
        source: source.clone(),
        key: key.clone(),
      }),
    }
  }
}

impl ScopeRoute {
  fn registry(&self) -> Result<(Url, Option<SourcedAuth<'_>>), RequestError> {
    self
      .route
      .url()
      .map(|url| (url, self.auth.as_ref().map(|(auth, source)| (auth, source.as_str()))))
  }
}

impl RegistryConfig {
  /// Reads the npm config, which Yarn classic also follows, Yarn Berry's `.yarnrc.yml` files, Bun's `bunfig.toml` and `.npmrc` files,
  /// or pnpm's `.npmrc`, `auth.ini` and `config.yaml` files with the parsed `pnpm-workspace.yaml`
  pub fn load(
    io: &impl DiskIo,
    env: &Env,
    package_manager: PackageManager,
    cwd: &Path,
    pnpm_workspace: Option<&yaml_serde::Value>,
  ) -> Result<(RegistryConfig, Vec<ConfigWarning>), LoadError> {
    match package_manager {
      PackageManager::Npm | PackageManager::Unknown => load_npm(io, env, cwd, package_manager),
      // Only Yarn Berry reads `.yarnrc.yml` files, so without a sign of Berry in the project this is Yarn classic
      PackageManager::Yarn if !is_yarn_berry(io, cwd) => load_npm(io, env, cwd, package_manager),
      PackageManager::Yarn => load_yarn(io, env, cwd),
      PackageManager::Bun => load_bun(io, env, cwd),
      PackageManager::Pnpm => load_pnpm(io, env, cwd, pnpm_workspace),
    }
  }

  fn resolve(&self, name: &str) -> Result<Url, RequestError> {
    self.registry(name).map(|(registry, _)| package_url(&registry, name))
  }

  /// Only answers for the url `resolve` gives `name`, so no token reaches another host or path
  fn auth_for(&self, name: &str, url: &Url) -> Option<SourcedAuth<'_>> {
    self
      .registry(name)
      .ok()
      .filter(|(registry, _)| package_url(registry, name) == *url)
      .and_then(|(registry, route_auth)| route_auth.or_else(|| self.url_auth(&registry, url, Some(name))))
  }

  pub fn request(&self, name: &str) -> Result<(Url, Option<SourcedAuth<'_>>), RequestError> {
    self.request_sending(name, self.unscoped_auth || name.starts_with('@'))
  }

  /// The source of the credentials `request` keeps from the unscoped `name`, as Yarn does without `npmAlwaysAuth`
  pub fn withheld_auth(&self, name: &str) -> Option<&str> {
    let withheld = !self.unscoped_auth && !name.starts_with('@');
    withheld
      .then(|| self.request_sending(name, true).ok()?.1.map(|(_, source)| source))
      .flatten()
  }

  /// The untrusted project file whose credentials for the url `name` resolves to were withheld for holding a placeholder
  pub fn withheld_placeholder(&self, name: &str) -> Option<&str> {
    self.resolve(name).ok().and_then(|url| {
      let walk = self.key_walk(&url, Some(name));
      self
        .withheld_keys
        .iter()
        .find(|(key, _)| walk.contains(key))
        .map(|(_, source)| source.as_str())
    })
  }

  /// `request`, with the credentials of the route kept or dropped as `send_auth` says
  fn request_sending(&self, name: &str, send_auth: bool) -> Result<(Url, Option<SourcedAuth<'_>>), RequestError> {
    self.resolve(name).and_then(|url| {
      let auth = self.auth_for(name, &url).filter(|_| send_auth);
      match auth {
        Some((_, source)) if url.scheme() != "https" && !is_localhost(&url) => Err(RequestError::InsecureAuth {
          source: source.to_string(),
        }),
        Some((auth, source)) if auth.header_value().is_err() => Err(RequestError::UnusableAuth {
          source: source.to_string(),
        }),
        _ => Ok((url, auth)),
      }
    })
  }

  /// The registry `name` routes to, and the auth tied to that route
  fn registry(&self, name: &str) -> Result<(Url, Option<SourcedAuth<'_>>), RequestError> {
    Some(name)
      .filter(|name| is_safe_name(name))
      .ok_or(RequestError::UnsafeName)
      .and_then(|name| {
        let scope = name.split_once('/').map(|(scope, _)| scope);
        match scope.and_then(|scope| self.scopes.get(scope)) {
          Some(scoped) => scoped.registry(),
          // @jsr packages come from jsr whatever the default registry, unless a scope routes them
          None if scope == Some("@jsr") => Ok((Url::parse(JSR_REGISTRY).expect("jsr registry url is valid"), None)),
          None => self.default.registry(),
        }
      })
  }

  fn url_auth(&self, registry: &Url, url: &Url, name: Option<&str>) -> Option<SourcedAuth<'_>> {
    registry_keys(registry)
      .find_map(|key| self.auth.iter().find(|entry| entry.rule == MatchRule::Exact && entry.key == key))
      .or_else(|| {
        self
          .key_walk(url, name)
          .into_iter()
          .take_while(|key| !self.helper_keys.contains(key))
          .find_map(|candidate| {
            self
              .auth
              .iter()
              .find(|entry| entry.rule == MatchRule::Prefix && entry.key == candidate)
          })
      })
      .map(|entry| (&entry.auth, entry.source.as_str()))
  }

  /// pnpm's `{directory}@scope/` keys for `name`, then npm's walk up the path of `url`, then pnpm's walk again on the host without its port
  fn key_walk(&self, url: &Url, name: Option<&str>) -> Vec<String> {
    let path = url.path();
    let hosts = [
      Some(host_port(url)),
      self.pnpm_keys.then(|| url.host_str().unwrap_or_default().to_string()),
    ];
    let general: Vec<String> = hosts
      .into_iter()
      .flatten()
      .flat_map(|host| parent_keys(&format!("//{host}{path}")).map(str::to_string).collect::<Vec<_>>())
      .collect();
    let scope = name
      .filter(|_| self.pnpm_keys)
      .and_then(|name| name.split_once('/'))
      .map(|(scope, _)| scope);
    let scoped = scope.into_iter().flat_map(|scope| {
      general
        .iter()
        .filter(|key| key.ends_with('/'))
        .map(move |directory| format!("{directory}{scope}/"))
    });
    scoped.chain(general.iter().cloned()).collect()
  }
}

/// npm's layers, later winning per key: the user file, the project file, then `NPM_CONFIG_REGISTRY`
fn load_npm(
  io: &impl DiskIo,
  env: &Env,
  cwd: &Path,
  package_manager: PackageManager,
) -> Result<(RegistryConfig, Vec<ConfigWarning>), LoadError> {
  let project = cwd.join(".npmrc");
  let (user, project_trusted) = user_npmrc(npm_userconfig(env, cwd), &project);
  [user, Some(project)]
    .into_iter()
    .map(|path| path.map_or(Ok(None), |path| read_rc(io, &path)))
    .collect::<Result<Vec<_>, _>>()
    .map(|files| {
      let mut warnings = vec![];
      let mut withheld = vec![];
      let mut layers: Vec<(&str, BTreeMap<String, String>)> = files
        .iter()
        .zip([true, project_trusted])
        .filter_map(|(file, trusted)| {
          file.as_ref().map(|(source, text)| {
            (
              source.as_str(),
              npmrc::layer(text, env, trusted, source, Some, &mut warnings, &mut withheld),
            )
          })
        })
        .collect();
      layers.extend(
        env
          .get_ignore_case("NPM_CONFIG_REGISTRY")
          .map(npmrc::js_trim)
          .filter(|value| !value.is_empty())
          // Yarn classic exports its default to scripts even when `.npmrc` sets a registry, and its own install still uses `.npmrc`
          .filter(|value| package_manager != PackageManager::Yarn || ![YARN_REGISTRY, YARN_REGISTRY.trim_end_matches('/')].contains(value))
          .map(|value| {
            (
              "NPM_CONFIG_REGISTRY",
              BTreeMap::from([("registry".to_string(), npmrc::replace_env(value, env))]),
            )
          }),
      );
      let (mut config, npm_warnings) = npmrc::derive(&layers);
      warnings.extend(npm_warnings);
      config.withheld_keys = withheld;
      (config, warnings)
    })
}

/// Yarn Berry's layers, nearer winning per key: the home file, each ancestor of `cwd` from the root down, then `cwd`'s own
fn load_yarn(io: &impl DiskIo, env: &Env, cwd: &Path) -> Result<(RegistryConfig, Vec<ConfigWarning>), LoadError> {
  let nearest_first: Vec<PathBuf> = cwd.ancestors().map(|dir| dir.join(".yarnrc.yml")).collect();
  let home_rc = env.home().map(|home| Path::new(home).join(".yarnrc.yml"));
  // Only the home file is the user's own, wherever else it is also reached
  let trusted = |path: &Path| home_rc.as_deref().is_some_and(|home_rc| same_path(path, home_rc));
  home_rc
    .iter()
    .cloned()
    .chain(nearest_first.into_iter().rev())
    .map(|path| read_rc(io, &path).map(|file| file.map(|(source, text)| (source, text, trusted(&path)))))
    .collect::<Result<Vec<_>, _>>()
    .and_then(|files| {
      let layers: Vec<(&str, &str, bool)> = files
        .iter()
        .flatten()
        .map(|(source, text, trusted)| (source.as_str(), text.as_str(), *trusted))
        .collect();
      yarnrc::derive(&layers, env).map_err(|(path, reason)| LoadError::Parse { path, reason })
    })
}

/// Whether the project has a `.yarnrc.yml`, or `packageManager` or `yarn.lock` shows Yarn Berry
fn is_yarn_berry(io: &impl DiskIo, cwd: &Path) -> bool {
  io.path_exists(&cwd.join(".yarnrc.yml")) || package_manager_is_berry(io, cwd) || lockfile_is_berry(io, cwd)
}

/// Whether `packageManager` in `package.json` names `yarn@2` or later
fn package_manager_is_berry(io: &impl DiskIo, cwd: &Path) -> bool {
  io.read_json_file::<serde_json::Value>(&cwd.join("package.json"))
    .and_then(Result::ok)
    .and_then(|file| {
      let version = file.contents.get("packageManager")?.as_str()?.strip_prefix("yarn@")?;
      version.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()
    })
    .is_some_and(|major| major >= 2)
}

/// Whether the first key of `yarn.lock` is `__metadata`, which Berry writes and classic does not
fn lockfile_is_berry(io: &impl DiskIo, cwd: &Path) -> bool {
  io.read_bytes(&cwd.join("yarn.lock")).and_then(Result::ok).is_some_and(|lockfile| {
    lockfile
      .strip_prefix("\u{feff}".as_bytes())
      .unwrap_or(&lockfile)
      .split(|byte| *byte == b'\n')
      .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
      .find(|line| !line.is_empty() && !line.starts_with(b"#"))
      .is_some_and(|line| line.starts_with(b"__metadata:"))
  })
}

/// Bun's layers, later winning: the user and project `.npmrc`, then the global and project `bunfig.toml`
fn load_bun(io: &impl DiskIo, env: &Env, cwd: &Path) -> Result<(RegistryConfig, Vec<ConfigWarning>), LoadError> {
  let home = env
    .get(if env.os == "windows" { "USERPROFILE" } else { "HOME" })
    .map(Path::new)
    .filter(|home| home.is_absolute());
  let xdg = env.get("XDG_CONFIG_HOME").map(Path::new).filter(|xdg| xdg.is_absolute());
  let user_path = ["NPM_CONFIG_USERCONFIG", "npm_config_userconfig"]
    .into_iter()
    .find_map(|name| env.get(name).filter(|path| !path.is_empty()))
    .map(|path| {
      let tilde = path
        .strip_prefix('~')
        .and_then(|rest| rest.strip_prefix(['/', '\\']).or(rest.is_empty().then_some(rest)));
      // Bun expands a tilde on every OS, and with no home joins the path as written
      match (tilde, home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => cwd.join(path),
      }
    })
    .or_else(|| {
      xdg
        .map(|xdg| xdg.join(".npmrc"))
        .filter(|path| io.path_exists(path))
        .or_else(|| home.map(|home| home.join(".npmrc")))
    });
  let global_bunfig = xdg.or(home).map(|dir| dir.join(".bunfig.toml"));
  let project_npmrc = cwd.join(".npmrc");
  let (user_path, project_trusted) = user_npmrc(user_path, &project_npmrc);
  [user_path, Some(project_npmrc), global_bunfig, Some(cwd.join("bunfig.toml"))]
    .into_iter()
    .map(|path| path.map_or(Ok(None), |path| read_rc(io, &path)))
    .collect::<Result<Vec<_>, _>>()
    .and_then(|files| {
      let file = |at: usize| files[at].as_ref().map(|(source, text)| (source.as_str(), text.as_str()));
      let files = bunfig::Files {
        user_npmrc: file(0),
        project_npmrc: file(1),
        project_trusted,
        global_bunfig: file(2),
        project_bunfig: file(3),
      };
      bunfig::derive(&files, env).map_err(|(path, reason)| LoadError::Parse { path, reason })
    })
}

/// pnpm's files: the user `.npmrc`, `auth.ini` and `config.yaml` in its config directory, then the project `.npmrc`
fn load_pnpm(
  io: &impl DiskIo,
  env: &Env,
  cwd: &Path,
  workspace: Option<&yaml_serde::Value>,
) -> Result<(RegistryConfig, Vec<ConfigWarning>), LoadError> {
  let non_empty = |name: &str| env.get(name).filter(|value| !value.is_empty());
  let home = non_empty(if env.os == "windows" { "USERPROFILE" } else { "HOME" }).map(Path::new);
  let config_dir = non_empty("PNPM_CONFIG_HOME")
    .map(PathBuf::from)
    .or_else(|| non_empty("XDG_CONFIG_HOME").map(|xdg| Path::new(xdg).join("pnpm")))
    .or_else(|| match env.os.as_str() {
      "windows" => non_empty("LOCALAPPDATA")
        .map(|local| Path::new(local).join("pnpm").join("config"))
        .or_else(|| home.map(|home| home.join(".config").join("pnpm"))),
      "macos" => home.map(|home| home.join("Library").join("Preferences").join("pnpm")),
      _ => home.map(|home| home.join(".config").join("pnpm")),
    });
  let config_yaml = config_dir
    .as_ref()
    .map_or(Ok(None), |dir| read_rc(io, &dir.join("config.yaml")))?
    .map(|(path, text)| match yaml_serde::from_str::<yaml_serde::Value>(&text) {
      Ok(yaml) => Ok((path, yaml)),
      Err(_) => Err(LoadError::Parse {
        path,
        reason: "It is not valid YAML".to_string(),
      }),
    })
    .transpose()?;
  let user_path = [
    "pnpm_config_npmrc_auth_file",
    "PNPM_CONFIG_NPMRC_AUTH_FILE",
    "PNPM_CONFIG_USERCONFIG",
  ]
  .into_iter()
  .find_map(non_empty)
  .or_else(|| {
    config_yaml
      .as_ref()
      .and_then(|(_, yaml)| yaml.get("npmrcAuthFile"))
      .and_then(yaml_serde::Value::as_str)
      .filter(|path| !path.is_empty())
  })
  .or_else(|| ["npm_config_userconfig", "NPM_CONFIG_USERCONFIG"].into_iter().find_map(non_empty))
  .map(|path| cwd.join(path))
  .or_else(|| home.map(|home| home.join(".npmrc")));
  let project_path = cwd.join(".npmrc");
  let (user_path, project_trusted) = user_npmrc(user_path, &project_path);
  let workspace_source = cwd.join("pnpm-workspace.yaml").display().to_string();
  [user_path, config_dir.map(|dir| dir.join("auth.ini")), Some(project_path)]
    .into_iter()
    .map(|path| path.map_or(Ok(None), |path| read_rc(io, &path)))
    .collect::<Result<Vec<_>, _>>()
    .and_then(|files| {
      let file = |at: usize| files[at].as_ref().map(|(source, text)| (source.as_str(), text.as_str()));
      let files = pnpm::Files {
        user_npmrc: file(0),
        auth_ini: file(1),
        project_npmrc: file(2),
        project_trusted,
        config_yaml: config_yaml.as_ref().map(|(source, yaml)| (source.as_str(), yaml)),
        workspace: workspace.map(|yaml| (workspace_source.as_str(), yaml)),
      };
      pnpm::derive(&files, env).map_err(|(path, reason)| LoadError::Parse { path, reason })
    })
}

/// The user `.npmrc` to read and whether the project one is trusted; a user path naming the project file trusts it, so it is read once
fn user_npmrc(user: Option<PathBuf>, project: &Path) -> (Option<PathBuf>, bool) {
  let trusted = user.as_deref().is_some_and(|path| same_path(path, project));
  (user.filter(|_| !trusted), trusted)
}

/// Whether `path` reaches `file` once `.` and `..` are resolved as written; a symlink to it is not followed, so stays untrusted
// Lexical fold, as npm's `path.resolve`, so `link/../.npmrc` names `./.npmrc`
fn same_path(path: &Path, file: &Path) -> bool {
  let lexical = |path: &Path| {
    path.components().fold(PathBuf::new(), |mut out, component| {
      match component {
        Component::CurDir => {}
        Component::ParentDir => {
          out.pop();
        }
        other => out.push(other),
      }
      out
    })
  };
  lexical(path) == lexical(file)
}

/// npm's `userconfig`: the env var trimmed, with `${}` expanded and `~/` (or `~\` on Windows) or a relative path resolved, else `~/.npmrc`
fn npm_userconfig(env: &Env, cwd: &Path) -> Option<PathBuf> {
  env
    .get_ignore_case("NPM_CONFIG_USERCONFIG")
    .map(npmrc::js_trim)
    .filter(|value| !value.is_empty())
    .map(|value| {
      let value = npmrc::replace_env(value, env);
      let tilde = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\").filter(|_| env.os == "windows"));
      match (tilde, env.home()) {
        (Some(rest), Some(home)) => Path::new(home).join(rest),
        _ => cwd.join(&value),
      }
    })
    .or_else(|| env.home().map(|home| Path::new(home).join(".npmrc")))
}

/// The file's source and text, or `None` when it does not exist
fn read_rc(io: &impl DiskIo, path: &Path) -> Result<Option<(String, String)>, LoadError> {
  io.read_bytes(path)
    .transpose()
    .map(|bytes| bytes.map(|bytes| (path.display().to_string(), String::from_utf8_lossy(&bytes).into_owned())))
    .map_err(|source| LoadError::Read {
      path: path.to_path_buf(),
      source,
    })
}

/// Url keeps userinfo percent-encoded; decode it as reqwest does, which drops any part that is not UTF-8
fn basic(url: &Url) -> Option<Auth> {
  let decode = |text: &str| percent_decode_str(text).decode_utf8().ok().map(String::from);
  decode(url.username())
    .map(|username| (username, url.password().and_then(decode)))
    .filter(|(username, password)| !username.is_empty() || password.is_some())
    .map(|(username, password)| {
      let password = password.unwrap_or_default();
      Auth::Basic(STANDARD.encode(format!("{username}:{password}")))
    })
}

/// Yarn's `npmRegistries` keys for a registry, in lookup order: its url without one trailing slash, then that without its protocol
fn registry_keys(registry: &Url) -> impl Iterator<Item = &str> {
  let registry_key = trim_slash(registry.as_str());
  let without_protocol = registry_key.strip_prefix(registry.scheme()).and_then(|rest| rest.strip_prefix(':'));
  std::iter::once(registry_key).chain(without_protocol)
}

/// Yarn's registry keys drop one trailing slash
fn trim_slash(text: &str) -> &str {
  text.strip_suffix('/').unwrap_or(text)
}

/// Appended as path text, never with `Url::join`, which would let a name replace the host or leave the registry path
/// a scope's `/` is sent as `%2f`, as npm does
fn package_url(registry: &Url, name: &str) -> Url {
  let mut url = registry.clone();
  let base = trim_slash(registry.path());
  url.set_path(&format!("{base}/{}", name.replace('/', "%2f")));
  url
}

/// npm's walk: drop the last path segment or a trailing slash until only `//` is left
fn parent_keys(key: &str) -> impl Iterator<Item = &str> {
  std::iter::successors(Some(key), |&key| {
    let parent = key.strip_suffix('/').unwrap_or_else(|| key.rfind('/').map_or("", |at| &key[..=at]));
    (parent.len() > 2).then_some(parent)
  })
}

/// npm's "valid for old packages" rules, which also rule out `.` and `..` path segments
fn is_safe_name(name: &str) -> bool {
  let url_friendly = |part: &str| !part.is_empty() && part.chars().all(|char| char.is_ascii_alphanumeric() || "-_.!~*'()".contains(char));
  let reserved = ["node_modules", "favicon.ico"]
    .iter()
    .any(|reserved| name.eq_ignore_ascii_case(reserved));
  let well_formed = match name.strip_prefix('@').and_then(|rest| rest.split_once('/')) {
    Some((scope, package)) => url_friendly(scope) && url_friendly(package) && !package.starts_with('.'),
    None => url_friendly(name),
  };
  !name.starts_with(['.', '_']) && !reserved && well_formed
}

/// `host[:port]`, so it never shows the url's userinfo, path or query
pub(crate) fn host_port(url: &Url) -> String {
  let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
  format!("{}{port}", url.host_str().unwrap_or_default())
}

fn is_localhost(url: &Url) -> bool {
  url
    .host_str()
    .is_some_and(|host| host == "localhost" || host == "[::1]" || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()))
}
