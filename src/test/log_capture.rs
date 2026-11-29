use {
  log::{Level, LevelFilter, Log, Metadata, Record},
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
