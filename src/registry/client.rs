#[cfg(test)]
#[path = "client_test.rs"]
mod client_test;

use {
  crate::dependency::UpdateUrl,
  log::debug,
  reqwest::{
    Client, ClientBuilder, StatusCode,
    header::{ACCEPT, AUTHORIZATION},
  },
  serde::{Deserialize, Serialize},
  serde_json::Value,
  std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
    time::Duration,
  },
  thiserror::Error,
  tokio::sync::OnceCell,
};

#[derive(Error, Debug)]
pub enum RegistryError {
  #[error("Failed to fetch package '{url}': {source}")]
  FetchError {
    url: String,
    kind: TransportKind,
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
  },

  #[error("HTTP error for package '{url}': {status}")]
  HttpError { url: String, status: StatusCode },
}

/// Why a request got no status to act on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
  Connect,
  Timeout,
  RedirectRefused,
  /// A 200 whose body is not a package
  BadResponse,
  Other,
}

/// Registry responses such as https://registry.npmjs.org/colors
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PackageMeta {
  pub name: String,
  pub versions: BTreeMap<String, Value>,
  /// Per-version publish timestamps (ISO 8601). Also contains
  /// non-version keys `created` / `modified` which we ignore.
  #[serde(default)]
  pub time: BTreeMap<String, String>,
}

/// All available versions of a package from the npm registry
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AllPackageVersions {
  pub name: String,
  pub versions: Vec<String>,
  /// Map of version → ISO 8601 publish timestamp. May be empty if the
  /// registry response did not include `time`.
  #[serde(default)]
  pub times: HashMap<String, String>,
}

/// A trait defining the interface for a registry client
#[async_trait::async_trait]
pub trait RegistryClient: std::fmt::Debug + Send + Sync {
  /// Fetch every published version of `update_url`. Implementations are
  /// free to satisfy hits from a cache (see `CachedRegistryClient`).
  async fn fetch(&self, update_url: &UpdateUrl) -> Result<Arc<AllPackageVersions>, RegistryError>;
}

/// The real implementation of `RegistryClient` which makes network
/// requests against the npm registry. Pure HTTP — caching is layered on
/// via `CachedRegistryClient`. Sends only the auth it is given.
#[derive(Debug)]
pub struct LiveRegistryClient {
  /// Taken by the first request, so runs that never fetch skip loading the native cert store
  builder: Mutex<Option<ClientBuilder>>,
  client: OnceCell<Result<Client, Arc<reqwest::Error>>>,
}

#[async_trait::async_trait]
impl RegistryClient for LiveRegistryClient {
  async fn fetch(&self, update_url: &UpdateUrl) -> Result<Arc<AllPackageVersions>, RegistryError> {
    let client = self.client().await.as_ref().map_err(|err| RegistryError::FetchError {
      url: update_url.url.to_string(),
      kind: TransportKind::Other,
      source: Box::new(Arc::clone(err)),
    })?;
    let mut request = client.get(update_url.url.clone()).header(ACCEPT, "application/json");
    if let Some(auth) = &update_url.auth {
      let value = auth.header_value().map_err(|err| RegistryError::FetchError {
        url: update_url.url.to_string(),
        kind: TransportKind::Other,
        source: Box::new(err),
      })?;
      request = request.header(AUTHORIZATION, value);
    }
    debug!("GET {}", update_url.url);
    match request.send().await {
      Ok(res) => match res.status() {
        StatusCode::OK => match res.json::<PackageMeta>().await {
          Ok(package_meta) => {
            let versions: Vec<String> = package_meta
              .versions
              .into_iter()
              .filter(|(_, metadata)| {
                // Filter out deprecated versions by checking if "deprecated" field exists
                metadata.get("deprecated").is_none()
              })
              .map(|(version, _)| version)
              .collect();
            let times = package_meta
              .time
              .into_iter()
              .filter(|(k, _)| k != "created" && k != "modified")
              .collect();
            Ok(Arc::new(AllPackageVersions {
              name: package_meta.name,
              versions,
              times,
            }))
          }
          Err(err) => Err(RegistryError::FetchError {
            url: update_url.url.to_string(),
            kind: transport_kind(&err),
            source: Box::new(err),
          }),
        },
        status => Err(RegistryError::HttpError {
          url: update_url.url.to_string(),
          status,
        }),
      },
      Err(err) => Err(RegistryError::FetchError {
        url: update_url.url.to_string(),
        kind: transport_kind(&err),
        source: Box::new(err),
      }),
    }
  }
}

impl LiveRegistryClient {
  pub fn new() -> Self {
    Self::with_builder(Client::builder())
  }

  pub fn with_builder(builder: ClientBuilder) -> Self {
    LiveRegistryClient {
      builder: Mutex::new(Some(builder)),
      client: OnceCell::new(),
    }
  }

  async fn client(&self) -> &Result<Client, Arc<reqwest::Error>> {
    self
      .client
      .get_or_init(|| async {
        let builder = self
          .builder
          .lock()
          .ok()
          .and_then(|mut builder| builder.take())
          .unwrap_or_else(Client::builder);
        configure(builder)
          .build()
          // Every native cert being invalid fails the build; the bundled roots alone still reach public registries
          .or_else(|err| {
            debug!("Using bundled root certificates only, the system ones failed to load: {err:?}");
            configure(Client::builder()).tls_built_in_native_certs(false).build()
          })
          .map_err(Arc::new)
      })
      .await
  }
}

/// Settings every client built here must have, the fallback included
fn configure(builder: ClientBuilder) -> ClientBuilder {
  builder
    .connect_timeout(Duration::from_secs(5))
    // Per read, so a large packument that is still arriving is not cut off.
    .read_timeout(Duration::from_secs(30))
    // Overall cap, so a server sending a byte at a time cannot hang `update`.
    .timeout(Duration::from_secs(300))
}

/// A timeout is checked first, as one while connecting or reading the body is also a connect or body error
fn transport_kind(err: &reqwest::Error) -> TransportKind {
  match err {
    err if err.is_redirect() => TransportKind::RedirectRefused,
    err if err.is_timeout() => TransportKind::Timeout,
    err if err.is_connect() => TransportKind::Connect,
    err if err.is_body() || err.is_decode() => TransportKind::BadResponse,
    _ => TransportKind::Other,
  }
}
