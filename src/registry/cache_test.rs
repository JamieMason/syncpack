use {
  crate::{
    dependency::UpdateUrl,
    env::Env,
    registry::{
      cache::{CACHE_TTL_SECS, Cache, CacheEntry, CacheState, cache_filepath, default_cache_filepath},
      cached_client::CachedRegistryClient,
      client::{AllPackageVersions, RegistryClient},
      config::Auth,
    },
    test::{
      mock_disk::MockDiskIo,
      registry_client::{MockRegistryClient, RequestLog},
    },
  },
  reqwest::Url,
  serde_json::json,
  std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
  },
};

fn pkg(name: &str, versions: &[&str]) -> Arc<AllPackageVersions> {
  Arc::new(AllPackageVersions {
    name: name.to_string(),
    versions: versions.iter().map(|s| s.to_string()).collect(),
    times: HashMap::new(),
  })
}

fn unix_now() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn cache_path(disk: &MockDiskIo) -> PathBuf {
  disk.root().join("cache").join("cache.json")
}

#[test]
fn load_with_no_existing_file_returns_empty() {
  let disk = MockDiskIo::new();
  let cache = Cache::load(&disk, cache_path(&disk));
  assert!(cache.lookup("https://registry.npmjs.org/react").is_none());
}

#[test]
fn store_then_lookup_returns_cached() {
  let disk = MockDiskIo::new();
  let cache = Cache::load(&disk, cache_path(&disk));

  cache.store("https://registry.npmjs.org/react", pkg("react", &["18.0.0"]));

  let hit = cache.lookup("https://registry.npmjs.org/react").expect("should hit");
  assert_eq!(hit.versions, vec!["18.0.0"]);
}

#[test]
fn distinct_urls_do_not_collide() {
  let disk = MockDiskIo::new();
  let cache = Cache::load(&disk, cache_path(&disk));

  cache.store("https://registry.npmjs.org/react", pkg("react", &["18.0.0"]));
  cache.store("https://registry.npmjs.org/vue", pkg("vue", &["3.0.0"]));

  assert_eq!(cache.lookup("https://registry.npmjs.org/react").unwrap().versions, vec!["18.0.0"]);
  assert_eq!(cache.lookup("https://registry.npmjs.org/vue").unwrap().versions, vec!["3.0.0"]);
}

#[test]
fn save_writes_cache_to_disk() {
  let disk = MockDiskIo::new();
  let path = cache_path(&disk);
  let cache = Cache::load(&disk, path.clone());

  cache.store("https://registry.npmjs.org/react", pkg("react", &["18.0.0"]));
  cache.save(&disk);

  let written = disk.written_bytes(&path).expect("cache file written");
  let parsed: CacheState = serde_json::from_slice(&written).expect("valid JSON");
  assert!(parsed.entries.contains_key("https://registry.npmjs.org/react"));
}

#[test]
fn save_without_store_writes_nothing() {
  let disk = MockDiskIo::new();
  let path = cache_path(&disk);
  let cache = Cache::load(&disk, path.clone());

  cache.save(&disk);

  assert!(disk.written_bytes(&path).is_none());
}

#[test]
fn load_uses_existing_cache_file() {
  let mut disk = MockDiskIo::new();
  let mut state = CacheState::default();
  state.entries.insert(
    "https://registry.npmjs.org/react".to_string(),
    CacheEntry {
      cached_at: unix_now(),
      data: pkg("react", &["18.0.0"]),
    },
  );
  disk.add_file("tmp/syncpack-test/cache.json", serde_json::to_string(&state).unwrap());
  let abs_path = disk.root().join("tmp/syncpack-test/cache.json");

  let cache = Cache::load(&disk, abs_path);

  let hit = cache.lookup("https://registry.npmjs.org/react").expect("should hit");
  assert_eq!(hit.versions, vec!["18.0.0"]);
}

#[test]
fn expired_entry_is_evicted_on_lookup() {
  let mut disk = MockDiskIo::new();
  let mut state = CacheState::default();
  state.entries.insert(
    "https://registry.npmjs.org/react".to_string(),
    CacheEntry {
      cached_at: unix_now().saturating_sub(CACHE_TTL_SECS + 60),
      data: pkg("react", &["0.0.1"]),
    },
  );
  disk.add_file("tmp/syncpack-test/cache.json", serde_json::to_string(&state).unwrap());
  let abs_path = disk.root().join("tmp/syncpack-test/cache.json");

  let cache = Cache::load(&disk, abs_path);

  assert!(cache.lookup("https://registry.npmjs.org/react").is_none());
}

/// A cache loaded from a file holding one entry for react, written `age` seconds ago
fn cache_with_entry_aged(age: u64) -> (MockDiskIo, PathBuf, Cache) {
  let mut disk = MockDiskIo::new();
  let mut state = CacheState::default();
  state.entries.insert(
    "https://registry.npmjs.org/react".to_string(),
    CacheEntry {
      cached_at: unix_now().saturating_sub(age),
      data: pkg("react", &["18.0.0"]),
    },
  );
  disk.add_file("tmp/syncpack-test/cache.json", serde_json::to_string(&state).unwrap());
  let abs_path = disk.root().join("tmp/syncpack-test/cache.json");
  let cache = Cache::load(&disk, abs_path.clone());
  (disk, abs_path, cache)
}

#[test]
fn an_entry_is_served_for_thirty_minutes() {
  let (_, _, cache) = cache_with_entry_aged(29 * 60);

  assert!(cache.lookup("https://registry.npmjs.org/react").is_some());
}

#[test]
fn an_entry_as_old_as_the_ttl_has_expired() {
  let (_, _, cache) = cache_with_entry_aged(CACHE_TTL_SECS);

  assert!(cache.lookup("https://registry.npmjs.org/react").is_none());
}

#[test]
fn save_prunes_an_entry_as_old_as_the_ttl() {
  let (disk, abs_path, cache) = cache_with_entry_aged(CACHE_TTL_SECS);
  cache.store("https://registry.npmjs.org/vue", pkg("vue", &["3.0.0"]));
  cache.save(&disk);

  let written = disk.written_bytes(&abs_path).expect("cache file written");
  let parsed: CacheState = serde_json::from_slice(&written).expect("valid JSON");
  assert!(!parsed.entries.contains_key("https://registry.npmjs.org/react"));
}

#[test]
fn save_prunes_expired_entries() {
  let mut disk = MockDiskIo::new();
  let mut state = CacheState::default();
  state.entries.insert(
    "https://registry.npmjs.org/stale".to_string(),
    CacheEntry {
      cached_at: unix_now().saturating_sub(CACHE_TTL_SECS + 60),
      data: pkg("stale", &["0.0.1"]),
    },
  );
  let path_str = "tmp/syncpack-test/cache.json";
  disk.add_file(path_str, serde_json::to_string(&state).unwrap());
  let abs_path = disk.root().join(path_str);

  let cache = Cache::load(&disk, abs_path.clone());
  cache.store("https://registry.npmjs.org/fresh", pkg("fresh", &["1.0.0"]));
  cache.save(&disk);

  let written = disk.written_bytes(&abs_path).expect("cache file written");
  let parsed: CacheState = serde_json::from_slice(&written).expect("valid JSON");
  assert!(parsed.entries.contains_key("https://registry.npmjs.org/fresh"));
  assert!(!parsed.entries.contains_key("https://registry.npmjs.org/stale"));
}

#[test]
fn cache_filepath_prefers_xdg_cache_home() {
  let path = cache_filepath(Some("/xdg"), Some("/home/u"));
  assert_eq!(path, Some(PathBuf::from("/xdg/syncpack/cache.json")));
}

#[test]
fn cache_filepath_falls_back_to_home_dot_cache() {
  let path = cache_filepath(None, Some("/home/u"));
  assert_eq!(path, Some(PathBuf::from("/home/u/.cache/syncpack/cache.json")));
}

#[test]
fn cache_filepath_treats_empty_xdg_as_unset() {
  let path = cache_filepath(Some(""), Some("/home/u"));
  assert_eq!(path, Some(PathBuf::from("/home/u/.cache/syncpack/cache.json")));
}

#[test]
fn cache_filepath_is_none_when_xdg_and_home_are_empty() {
  assert_eq!(cache_filepath(Some(""), Some("")), None);
}

#[test]
fn cache_filepath_is_none_when_neither_is_set() {
  assert_eq!(cache_filepath(None, None), None);
}

#[test]
fn default_cache_filepath_follows_the_env_it_is_given_and_not_the_process() {
  let root = MockDiskIo::new().root().to_path_buf();
  let (xdg, home, profile) = (root.join("xdg"), root.join("home"), root.join("profile"));
  let text = |path: &Path| path.display().to_string();
  let in_dir = |dir: &Path| Some(dir.join("syncpack").join("cache.json"));
  let in_dot_cache = |dir: &Path| Some(dir.join(".cache").join("syncpack").join("cache.json"));
  let rows = [
    (
      "XDG_CACHE_HOME beats HOME",
      vec![("XDG_CACHE_HOME", text(&xdg)), ("HOME", text(&home))],
      in_dir(&xdg),
    ),
    (
      "empty XDG_CACHE_HOME is unset",
      vec![("XDG_CACHE_HOME", String::new()), ("HOME", text(&home))],
      in_dot_cache(&home),
    ),
    ("HOME", vec![("HOME", text(&home))], in_dot_cache(&home)),
    (
      "HOME beats USERPROFILE",
      vec![("HOME", text(&home)), ("USERPROFILE", text(&profile))],
      in_dot_cache(&home),
    ),
    (
      "USERPROFILE when HOME is unset",
      vec![("USERPROFILE", text(&profile))],
      in_dot_cache(&profile),
    ),
    (
      "USERPROFILE when HOME is empty",
      vec![("HOME", String::new()), ("USERPROFILE", text(&profile))],
      in_dot_cache(&profile),
    ),
    (
      "no cache when XDG_CACHE_HOME, HOME and USERPROFILE are all empty",
      vec![
        ("XDG_CACHE_HOME", String::new()),
        ("HOME", String::new()),
        ("USERPROFILE", String::new()),
      ],
      None,
    ),
    (
      "no cache when HOME and USERPROFILE are both empty",
      vec![("HOME", String::new()), ("USERPROFILE", String::new())],
      None,
    ),
    (
      "no cache when neither XDG_CACHE_HOME nor a home is set",
      vec![("SOMETHING_ELSE", "x".to_string())],
      None,
    ),
    ("no cache for an empty env, whatever this process has set", vec![], None),
  ];
  for (label, pairs, expected) in rows {
    assert_eq!(default_cache_filepath(&Env::from_pairs("linux", pairs)), expected, "{label}");
  }
}

fn update_url(auth: Option<Auth>) -> UpdateUrl {
  UpdateUrl {
    internal_name: "react".to_string(),
    url: Url::parse("https://corp.example/npm/react").unwrap(),
    auth,
  }
}

#[tokio::test]
async fn a_response_is_cached_under_the_bare_url_whatever_auth_it_was_fetched_with() {
  let disk = Arc::new(MockDiskIo::new());
  let path = cache_path(&disk);
  let requests = RequestLog::default();
  let mock = MockRegistryClient::from_json(json!({"react": ["18.0.0"]})).with_request_log(requests.clone());
  let client = CachedRegistryClient::new(mock, Arc::clone(&disk), path.clone());

  client
    .fetch(&update_url(Some(Auth::Bearer("tok-cache-secret".to_string()))))
    .await
    .expect("first fetch");
  client.fetch(&update_url(None)).await.expect("second fetch");

  assert_eq!(
    requests.sorted().len(),
    1,
    "the second fetch should be a hit on the first one's entry"
  );
  drop(client);
  let written = disk.written_text(&path).expect("the cache is saved when the client is dropped");
  let state: CacheState = serde_json::from_str(&written).expect("valid JSON");
  assert_eq!(state.entries.keys().collect::<Vec<_>>(), vec!["https://corp.example/npm/react"]);
  assert!(!written.contains("tok-cache-secret"), "{written}");
}

#[tokio::test]
async fn an_invalid_cache_file_is_loaded_as_empty_and_not_rewritten_when_nothing_is_fetched() {
  let mut disk = MockDiskIo::new();
  disk.add_file("cache/cache.json", "not valid json".to_string());
  let path = cache_path(&disk);
  let disk = Arc::new(disk);
  let mock = MockRegistryClient::from_json(json!({}));
  let client = CachedRegistryClient::new(mock, Arc::clone(&disk), path);

  client.fetch(&update_url(None)).await.expect_err("the registry does not have react");
  drop(client);

  assert!(!disk.has_writes());
}

#[tokio::test]
async fn a_fresh_entry_in_the_file_is_served_without_asking_the_registry_or_writing_the_file() {
  // with or without credentials, a request is answered from the cache
  let cases = [
    ("no auth", None),
    ("bearer auth", Some(Auth::Bearer("tok-cache-secret".to_string()))),
  ];
  for (label, auth) in cases {
    let (disk, path, _) = cache_with_entry_aged(0);
    let disk = Arc::new(disk);
    let requests = RequestLog::default();
    let mock = MockRegistryClient::from_json(json!({"react": ["19.0.0"]})).with_request_log(requests.clone());
    let client = CachedRegistryClient::new(mock, Arc::clone(&disk), path);
    let react = UpdateUrl {
      url: Url::parse("https://registry.npmjs.org/react").unwrap(),
      ..update_url(auth)
    };

    let package = client.fetch(&react).await.expect(label);
    drop(client);

    assert_eq!(package.versions, vec!["18.0.0"], "{label}");
    assert!(requests.sorted().is_empty(), "{label}: the registry was asked");
    assert!(!disk.has_writes(), "{label}: the cache file was written");
  }
}
