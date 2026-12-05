//! What threads other than the main thread log, kept until the main thread
//! prints it.

use {
  super::is_main_thread,
  std::sync::{Mutex, PoisonError},
};

/// Lines logged by other threads which have not been printed yet.
static WORKER_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The target of the record which carries worker lines to the logger.
pub(super) const TARGET: &str = "syncpack::logger::worker_lines";

/// Print what other threads have logged since this was last called.
///
/// Work is done on several threads whatever the log levels are, so that
/// turning on debug logging shows the program doing what it normally does.
/// Threads finish in a different order on every run, so their lines cannot
/// be printed as they arrive without the output changing from run to run.
/// They are kept instead, and printed here in sorted order, when the main
/// thread has finished waiting for the threads it started. Call this at
/// that point. It does nothing when no thread has logged anything, which
/// at the default log levels is always.
pub fn print_worker_lines() {
  if !is_main_thread() {
    return;
  }
  let mut lines = take_worker_lines();
  if lines.is_empty() {
    return;
  }
  lines.sort_unstable();
  // Error is the one level which is never above the limit set in `configure`
  log::error!(target: TARGET, "{}", lines.join("\n"));
}

/// Forget what other threads have logged since `print_worker_lines` was last
/// called, for work whose result is thrown away and done again.
pub fn discard_worker_lines() {
  take_worker_lines();
}

fn take_worker_lines() -> Vec<String> {
  std::mem::take(&mut *WORKER_LINES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Keep a line logged by a thread other than the main one, if its level is
/// being printed.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn keep(line: Option<String>) {
  if let Some(line) = line {
    WORKER_LINES.lock().unwrap_or_else(PoisonError::into_inner).push(line);
  }
}
