use {
  crate::{
    errors::SyncpackError,
    test::{builder::TestBuilder, mock_disk::MockDiskIo, mock_tui::MockTui},
  },
  log::{Level, LevelFilter, Log, Metadata, Record},
  serde_json::json,
  std::{cell::RefCell, sync::Once},
};

thread_local! {
  /// `Some` only while `capture` runs on this thread, so tests on other threads never see each other's lines
  static LINES: RefCell<Option<Vec<(Level, String)>>> = const { RefCell::new(None) };
}

static INSTALL: Once = Once::new();

struct Capture;

impl Log for Capture {
  fn enabled(&self, _: &Metadata) -> bool {
    true
  }

  fn log(&self, record: &Record) {
    LINES.with(|lines| {
      if let Some(lines) = lines.borrow_mut().as_mut() {
        lines.push((record.level(), record.args().to_string()));
      }
    });
  }

  fn flush(&self) {}
}

/// Run `run` and return its result with every line it logged on this thread, in order. Only sync code can be
/// captured: work spawned onto other threads logs elsewhere.
pub fn capture<R>(run: impl FnOnce() -> R) -> (R, Vec<(Level, String)>) {
  INSTALL.call_once(|| {
    log::set_logger(&Capture).expect("no other logger is installed while unit tests run");
    log::set_max_level(LevelFilter::Trace);
  });
  LINES.with(|lines| *lines.borrow_mut() = Some(vec![]));
  let result = run();
  let lines = LINES.with(|lines| lines.borrow_mut().take()).unwrap_or_default();
  (result, lines)
}

/// Run the whole command `builder` describes and return how it ended, with every line it logged without colours
/// or links
pub async fn run_and_capture(builder: TestBuilder) -> (Result<(), SyncpackError>, Vec<(Level, String)>) {
  run_and_capture_with_links(builder.with_flag("--no-ansi")).await
}

/// Like `run_and_capture`, but the lines keep the links which `--no-ansi` leaves out
pub async fn run_and_capture_with_links(builder: TestBuilder) -> (Result<(), SyncpackError>, Vec<(Level, String)>) {
  let (ctx, registry_updates) = builder.try_run_with_updates().await.expect("the project loads");
  let disk = MockDiskIo::new();
  let (result, lines) = capture(|| crate::syncpack::run(ctx, registry_updates, &disk, &MockTui::select_all()).map(drop));
  let lines = lines.into_iter().map(|(level, line)| (level, without_colours(&line))).collect();
  (result, lines)
}

/// The text of each line, all of which must be at info level
pub fn printed(lines: Vec<(Level, String)>) -> Vec<String> {
  lines
    .into_iter()
    .map(|(level, line)| {
      assert_eq!(level, Level::Info, "{line}");
      line
    })
    .collect()
}

/// Remove colour codes: whether `colored` produces them is a process-wide
/// setting which other tests change while this one runs
pub fn without_colours(line: &str) -> String {
  let mut parts = line.split("\u{1b}[");
  let mut out = parts.next().unwrap_or_default().to_string();
  for part in parts {
    out.push_str(part.split_once('m').map_or("", |(_, text)| text));
  }
  out
}

/// A project whose reports have lines of each kind: its packages' dependencies have issues of each severity, and
/// their package.json files break a value group and are not sorted
pub fn project_with_issues() -> TestBuilder {
  TestBuilder::new()
    .with_manifest_at(
      "package.json",
      json!({ "name": "root", "version": "0.0.0", "private": true, "workspaces": ["packages/*"] }),
    )
    .with_config(json!({
      "dependencyGroups": [{ "aliasName": "aliased", "dependencies": ["alias-*"] }],
      "versionGroups": [
        { "label": "Warned", "dependencies": ["warned"], "severity": { "DiffersToHighestOrLowestSemver": "warn" } },
        { "label": "Pinned", "dependencies": ["pkg-a"], "pinVersion": "2.0.0", "severity": { "RefuseToPinLocal": "error" } }
      ],
      "valueGroups": [{ "values": { "license": "MIT", "scripts": { "prepublish": null } } }]
    }))
    .with_package(json!({
      "name": "pkg-a",
      "version": "1.0.0",
      "license": "ISC",
      "scripts": { "prepublish": "x" },
      "dependencies": { "foo": "1.0.0", "same": "1.0.0", "warned": "1.0.0", "alias-one": "1.0.0" }
    }))
    .with_package(json!({
      "name": "pkg-b",
      "version": "1.0.0",
      "dependencies": { "foo": "2.0.0", "same": "1.0.0", "warned": "2.0.0", "alias-two": "1.0.0" }
    }))
}
