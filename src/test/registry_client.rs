use {
  crate::{
    dependency::UpdateUrl,
    registry::{
      client::{AllPackageVersions, RegistryClient, RegistryError, TransportKind},
      config::Auth,
    },
  },
  reqwest::StatusCode,
  std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
  },
};

/// The url text and `Authorization` header text a request was sent with
pub type Request = (String, Option<String>);

/// Shared handle to the requests a `MockRegistryClient` received, so a test
/// can read them after the client has been moved into `syncpack`.
#[derive(Clone, Debug, Default)]
pub struct RequestLog(Arc<Mutex<Vec<Request>>>);

impl RequestLog {
  fn record(&self, request: Request) {
    self.0.lock().expect("request log lock").push(request);
  }

  /// Sorted, because the order requests go out in is not stable
  pub fn sorted(&self) -> Vec<Request> {
    let mut requests = self.0.lock().expect("request log lock").clone();
    requests.sort();
    requests
  }
}

/// How a `MockRegistryClient` fails a package it is told to fail
#[derive(Clone, Copy, Debug)]
pub enum MockFailure {
  /// The registry answers with this HTTP status
  Status(u16),
  /// The request fails before any status arrives
  Transport(TransportKind),
}

/// A mock implementation of RegistryClient for testing
#[derive(Debug)]
pub struct MockRegistryClient {
  // Maps package names to a list of versions
  pub package_data: BTreeMap<String, Vec<String>>,
  // Optional per-version publish timestamps keyed by package name
  pub package_times: BTreeMap<String, HashMap<String, String>>,
  // Failures keyed by internal name, which win over `package_data`
  failures: BTreeMap<String, MockFailure>,
  requests: RequestLog,
}

#[async_trait::async_trait]
impl RegistryClient for MockRegistryClient {
  /// Record the request, then return a dynamically constructed PackageMeta
  /// based on the internal name
  async fn fetch(&self, update_url: &UpdateUrl) -> Result<Arc<AllPackageVersions>, RegistryError> {
    let authorization = update_url.auth.as_ref().map(Auth::header_text);
    self.requests.record((update_url.url.to_string(), authorization));
    let url = update_url.url.to_string();
    if let Some(failure) = self.failures.get(&update_url.internal_name) {
      return Err(match *failure {
        MockFailure::Status(code) => RegistryError::HttpError {
          url,
          status: StatusCode::from_u16(code).expect("a valid HTTP status"),
        },
        MockFailure::Transport(kind) => RegistryError::FetchError {
          url,
          kind,
          source: "mock transport failure".into(),
        },
      });
    }
    self
      .package_data
      .get(&update_url.internal_name)
      .map(|versions| {
        Arc::new(AllPackageVersions {
          name: update_url.internal_name.to_string(),
          versions: versions.clone(),
          times: self.package_times.get(&update_url.internal_name).cloned().unwrap_or_default(),
        })
      })
      .ok_or_else(|| RegistryError::HttpError {
        url,
        status: StatusCode::NOT_FOUND,
      })
  }
}

impl MockRegistryClient {
  /// Create a new MockRegistryClient from a serde_json::Value
  ///
  /// ```
  /// MockRegistryClient::from_json(json!({
  ///   "foo": ["1.2.3", "4.5.6"],
  ///   "bar": ["4.5.6", "0.1.2"]
  /// }))
  /// ```
  pub fn from_json(json_data: serde_json::Value) -> Self {
    let mut package_data = BTreeMap::new();
    if let serde_json::Value::Object(versions_by_name) = json_data {
      for (package_name, versions) in versions_by_name {
        if let serde_json::Value::Array(version_values) = versions {
          let versions: Vec<String> = version_values.iter().filter_map(|v| v.as_str().map(String::from)).collect();
          package_data.insert(package_name, versions);
        }
      }
    }
    MockRegistryClient {
      package_data,
      package_times: BTreeMap::new(),
      failures: BTreeMap::new(),
      requests: RequestLog::default(),
    }
  }

  /// Attach publish timestamps for a package's versions. Used by tests
  /// that exercise the `minimumReleaseAge` filter.
  pub fn with_times(mut self, package: &str, times: HashMap<String, String>) -> Self {
    self.package_times.insert(package.to_string(), times);
    self
  }

  /// Fail requests for `internal_name` with `failure`, whatever else is known about it
  pub fn with_failure(mut self, internal_name: &str, failure: MockFailure) -> Self {
    self.failures.insert(internal_name.to_string(), failure);
    self
  }

  /// Record into `log` instead of a private log
  pub fn with_request_log(mut self, log: RequestLog) -> Self {
    self.requests = log;
    self
  }
}
