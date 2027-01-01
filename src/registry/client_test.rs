use {
  crate::{
    dependency::UpdateUrl,
    registry::{
      client::{AllPackageVersions, LiveRegistryClient, PackageMeta, RegistryClient, RegistryError, TransportKind},
      config::Auth,
    },
  },
  reqwest::Url,
  serde_json::json,
  std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
  },
};

#[test]
fn filters_out_deprecated_versions() {
  let package_meta = PackageMeta {
    name: "@eslint/js".to_string(),
    versions: {
      let mut versions = BTreeMap::new();
      versions.insert("9.38.0".to_string(), json!({"version": "9.38.0"}));
      versions.insert(
        "10.0.0".to_string(),
        json!({"version": "10.0.0", "deprecated": "This version should not be used."}),
      );
      versions.insert("9.39.0".to_string(), json!({"version": "9.39.0"}));
      versions
    },
    time: BTreeMap::new(),
  };

  let versions: Vec<String> = package_meta
    .versions
    .into_iter()
    .filter(|(_, metadata)| metadata.get("deprecated").is_none())
    .map(|(version, _)| version)
    .collect();

  assert_eq!(versions.len(), 2);
  assert!(versions.contains(&"9.38.0".to_string()));
  assert!(versions.contains(&"9.39.0".to_string()));
  assert!(!versions.contains(&"10.0.0".to_string()));
}

#[test]
fn includes_all_versions_when_none_deprecated() {
  let package_meta = PackageMeta {
    name: "test-package".to_string(),
    versions: {
      let mut versions = BTreeMap::new();
      versions.insert("1.0.0".to_string(), json!({"version": "1.0.0"}));
      versions.insert("2.0.0".to_string(), json!({"version": "2.0.0"}));
      versions.insert("3.0.0".to_string(), json!({"version": "3.0.0"}));
      versions
    },
    time: BTreeMap::new(),
  };

  let versions: Vec<String> = package_meta
    .versions
    .into_iter()
    .filter(|(_, metadata)| metadata.get("deprecated").is_none())
    .map(|(version, _)| version)
    .collect();

  assert_eq!(versions.len(), 3);
  assert!(versions.contains(&"1.0.0".to_string()));
  assert!(versions.contains(&"2.0.0".to_string()));
  assert!(versions.contains(&"3.0.0".to_string()));
}

/// Accepts one connection, sends what the client asked for to the returned
/// channel, then replies with `response` and closes.
fn serve_once(listener: TcpListener, response: String) -> mpsc::Receiver<String> {
  let (sender, receiver) = mpsc::channel();
  thread::spawn(move || {
    let (mut stream, _) = listener.accept().expect("accept a connection");
    sender.send(read_request(&mut stream)).ok();
    stream.write_all(response.as_bytes()).ok();
  });
  receiver
}

/// What the client sent, up to the end of its headers
fn read_request(stream: &mut TcpStream) -> String {
  let mut request = Vec::new();
  let mut chunk = [0u8; 1024];
  while !request.windows(4).any(|window| window == b"\r\n\r\n") {
    match stream.read(&mut chunk) {
      Ok(0) | Err(_) => break,
      Ok(read) => request.extend_from_slice(&chunk[..read]),
    }
  }
  String::from_utf8_lossy(&request).into_owned()
}

/// Header names are matched without case, as hyper writes them in lowercase
fn header<'a>(request: &'a str, name: &str) -> Option<&'a str> {
  request.lines().skip(1).find_map(|line| {
    line
      .split_once(':')
      .filter(|(header_name, _)| header_name.eq_ignore_ascii_case(name))
      .map(|(_, value)| value.trim())
  })
}

#[tokio::test]
async fn a_redirect_to_another_port_does_not_carry_the_authorization_header() {
  let listener_a = TcpListener::bind("127.0.0.1:0").expect("bind listener a");
  let listener_b = TcpListener::bind("127.0.0.1:0").expect("bind listener b");
  let port_a = listener_a.local_addr().unwrap().port();
  let port_b = listener_b.local_addr().unwrap().port();
  let body = r#"{"name":"pkg","versions":{"1.0.0":{}}}"#;
  let seen_by_a = serve_once(
    listener_a,
    format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port_b}/pkg\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
  );
  let seen_by_b = serve_once(
    listener_b,
    format!(
      "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
      body.len()
    ),
  );
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());
  let update_url = UpdateUrl {
    internal_name: "pkg".to_string(),
    url: Url::parse(&format!("http://127.0.0.1:{port_a}/pkg")).unwrap(),
    auth: Some(Auth::Bearer("tok-redirect".to_string())),
  };

  let package = client.fetch(&update_url).await.expect("the redirect is followed");

  assert_eq!(package.versions, vec!["1.0.0"]);
  let request_a = seen_by_a.recv_timeout(Duration::from_secs(5)).expect("listener a saw the request");
  let request_b = seen_by_b
    .recv_timeout(Duration::from_secs(5))
    .expect("listener b saw the redirected request");
  assert_eq!(
    header(&request_a, "authorization"),
    Some("Bearer tok-redirect"),
    "listener a never saw the token, so this test proves nothing:\n{request_a}"
  );
  assert!(request_b.starts_with("GET /pkg "), "{request_b}");
  assert_eq!(
    header(&request_b, "authorization"),
    None,
    "the token followed the redirect:\n{request_b}"
  );
  assert!(!request_b.contains("tok-redirect"), "the token followed the redirect:\n{request_b}");
}

#[tokio::test]
async fn a_failure_after_a_redirect_names_the_url_which_was_asked() {
  let listener_a = TcpListener::bind("127.0.0.1:0").expect("bind listener a");
  let listener_b = TcpListener::bind("127.0.0.1:0").expect("bind listener b");
  let port_a = listener_a.local_addr().unwrap().port();
  let port_b = listener_b.local_addr().unwrap().port();
  let _seen_by_a = serve_once(
    listener_a,
    format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port_b}/pkg\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
  );
  let _seen_by_b = serve_once(listener_b, http_response("404 Not Found", "{}"));
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());

  let error = client
    .fetch(&update_url(port_a, None))
    .await
    .expect_err("the redirect target does not have it");

  assert!(
    matches!(
      &error,
      RegistryError::HttpError { url, status }
        if status.as_u16() == 404 && *url == format!("http://127.0.0.1:{port_a}/pkg")
    ),
    "{error:?}"
  );
}

#[tokio::test]
async fn a_chain_of_redirects_which_never_ends_is_a_redirect_failure() {
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
  let port = listener.local_addr().unwrap().port();
  // Detached: it blocks in `accept` until the test process exits
  thread::spawn(move || {
    for (next, stream) in listener.incoming().enumerate() {
      let mut stream = stream.expect("accept a connection");
      read_request(&mut stream);
      let response =
        format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/next-{next}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
      stream.write_all(response.as_bytes()).ok();
    }
  });
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());

  let error = client
    .fetch(&update_url(port, None))
    .await
    .expect_err("a redirect loop is an error");

  assert!(
    matches!(
      error,
      RegistryError::FetchError {
        kind: TransportKind::RedirectRefused,
        ..
      }
    ),
    "{error:?}"
  );
}

fn http_response(status: &str, body: &str) -> String {
  format!(
    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
    body.len()
  )
}

fn update_url(port: u16, auth: Option<Auth>) -> UpdateUrl {
  UpdateUrl {
    internal_name: "pkg".to_string(),
    url: Url::parse(&format!("http://127.0.0.1:{port}/pkg")).unwrap(),
    auth,
  }
}

/// Fetch `pkg` from a loopback server which answers one request with `response`
async fn fetch_answered_with(response: String) -> Result<Arc<AllPackageVersions>, RegistryError> {
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
  let port = listener.local_addr().unwrap().port();
  let _seen = serve_once(listener, response);
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());
  client.fetch(&update_url(port, None)).await
}

#[tokio::test]
async fn publish_times_are_kept_per_version_without_created_and_modified() {
  let body = r#"{"name":"pkg","versions":{"1.0.0":{}},"time":{"created":"2020-01-01T00:00:00.000Z","modified":"2021-01-01T00:00:00.000Z","1.0.0":"2020-06-01T00:00:00.000Z"}}"#;

  let package = fetch_answered_with(http_response("200 OK", body)).await.expect("a package");

  assert_eq!(package.times.keys().collect::<Vec<_>>(), vec!["1.0.0"]);
}

#[tokio::test]
async fn requests_are_sent_by_a_client_built_from_the_builder_it_is_given() {
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
  let port = listener.local_addr().unwrap().port();
  let seen = serve_once(listener, http_response("200 OK", r#"{"name":"pkg","versions":{}}"#));
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy().user_agent("syncpack-test-agent"));

  client.fetch(&update_url(port, None)).await.expect("a package");

  let request = seen.recv_timeout(Duration::from_secs(5)).expect("the server saw the request");
  assert_eq!(header(&request, "user-agent"), Some("syncpack-test-agent"), "{request}");
}

#[tokio::test]
async fn a_status_other_than_200_is_an_http_error_which_keeps_the_status() {
  let rows = [
    (401, "401 Unauthorized"),
    (403, "403 Forbidden"),
    (404, "404 Not Found"),
    (500, "500 Internal Server Error"),
    (503, "503 Service Unavailable"),
  ];
  for (code, line) in rows {
    let error = fetch_answered_with(http_response(line, "{}"))
      .await
      .expect_err("a status other than 200 is an error");

    assert!(
      matches!(&error, RegistryError::HttpError { status, .. } if status.as_u16() == code),
      "{code}: {error:?}"
    );
  }
}

#[tokio::test]
async fn a_200_whose_body_is_not_a_package_is_a_bad_response() {
  let truncated =
    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 500\r\nConnection: close\r\n\r\n{\"name\":\"pkg\"".to_string();
  let rows = [
    ("not json", http_response("200 OK", "<html>Sign in</html>")),
    ("json of another shape", http_response("200 OK", r#"{"name":1,"versions":[]}"#)),
    ("an empty body", http_response("200 OK", "")),
    ("a body cut short", truncated),
  ];
  for (label, response) in rows {
    let error = fetch_answered_with(response).await.expect_err(label);

    assert!(
      matches!(
        error,
        RegistryError::FetchError {
          kind: TransportKind::BadResponse,
          ..
        }
      ),
      "{label}: {error:?}"
    );
  }
}

#[tokio::test]
async fn a_refused_connection_is_a_connect_failure() {
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
  let port = listener.local_addr().unwrap().port();
  drop(listener);
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());

  let error = client.fetch(&update_url(port, None)).await.expect_err("nothing is listening");

  assert!(
    matches!(
      error,
      RegistryError::FetchError {
        kind: TransportKind::Connect,
        ..
      }
    ),
    "{error:?}"
  );
}

#[tokio::test]
async fn a_connection_closed_before_any_response_is_an_other_failure() {
  let error = fetch_answered_with(String::new()).await.expect_err("no response arrives");

  assert!(
    matches!(
      error,
      RegistryError::FetchError {
        kind: TransportKind::Other,
        ..
      }
    ),
    "{error:?}"
  );
}

#[tokio::test]
async fn a_token_which_cannot_be_a_header_value_is_an_other_failure_and_nothing_is_sent() {
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
  let port = listener.local_addr().unwrap().port();
  let client = LiveRegistryClient::with_builder(reqwest::Client::builder().no_proxy());
  let auth = Auth::Bearer("tok\nsecret-77c1".to_string());

  let error = client
    .fetch(&update_url(port, Some(auth)))
    .await
    .expect_err("the header cannot be built");

  assert!(
    matches!(
      error,
      RegistryError::FetchError {
        kind: TransportKind::Other,
        ..
      }
    ),
    "{error:?}"
  );
  let text = format!("{error:?} {error}");
  assert!(!text.contains("secret-77c1"), "the token was exposed: {text}");
  listener.set_nonblocking(true).expect("make accept non-blocking");
  assert!(listener.accept().is_err(), "a request was sent without its credentials");
}
