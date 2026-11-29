use {
  crate::{
    dependency::UpdateUrl,
    registry::{
      client::{LiveRegistryClient, PackageMeta, RegistryClient},
      config::Auth,
    },
  },
  reqwest::Url,
  serde_json::json,
  std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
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
}
