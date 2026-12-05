//! Everything syncpack prints to stderr goes through here.
//!
//! Two things are layered on the `log` crate and `env_logger`:
//!
//! - **Levels** (this file). `--log-levels` chooses any set of levels, not a threshold, so `init` installs a format which prints a record
//!   only if its level is in `LOG_LEVELS`, and `configure` fills that in once the command line has been read.
//! - **Worker lines** (`worker_lines`). Only the main thread writes. What other threads log is kept, and printed in a fixed order when the
//!   main thread calls `print_worker_lines`, so that output never depends on which thread was quicker.

use {
  crate::cli::Cli,
  log::LevelFilter,
  std::{
    sync::{
      OnceLock,
      atomic::{AtomicU8, Ordering},
    },
    thread::{self, ThreadId},
  },
};

mod worker_lines;

pub use worker_lines::{discard_worker_lines, print_worker_lines};

/// Bitmask flags for each log level
const ERROR_BIT: u8 = 1 << 0;
const WARN_BIT: u8 = 1 << 1;
const INFO_BIT: u8 = 1 << 2;
const DEBUG_BIT: u8 = 1 << 3;
const TRACE_BIT: u8 = 1 << 4;

/// Default: Info + Warn + Error
const DEFAULT_LEVELS: u8 = ERROR_BIT | WARN_BIT | INFO_BIT;

static LOG_LEVELS: AtomicU8 = AtomicU8::new(DEFAULT_LEVELS);

fn level_filter_to_bit(level: &LevelFilter) -> u8 {
  match level {
    LevelFilter::Error => ERROR_BIT,
    LevelFilter::Warn => WARN_BIT,
    LevelFilter::Info => INFO_BIT,
    LevelFilter::Debug => DEBUG_BIT,
    LevelFilter::Trace => TRACE_BIT,
    LevelFilter::Off => 0,
  }
}

fn levels_to_bitmask(levels: &[LevelFilter]) -> u8 {
  levels.iter().fold(0u8, |mask, l| mask | level_filter_to_bit(l))
}

#[cfg(test)]
pub fn init() {
  use env_logger::Builder;
  LOG_LEVELS.store(ERROR_BIT, Ordering::Relaxed);
  let _ = Builder::new().filter_level(LevelFilter::Error).try_init();
}

/// Initialise the logger with default levels. Call once at startup before
/// anything else. The format closure reads LOG_LEVELS on every log call.
#[cfg(not(test))]
pub fn init() {
  use {env_logger::Builder, std::io::Write};
  Builder::new()
    .filter_level(LevelFilter::Trace)
    .format(move |buf, record| {
      let line = format_line(record);
      // Only the main thread writes. What another thread logs is kept until
      // the main thread asks for it.
      if !is_main_thread() {
        worker_lines::keep(line);
        return Ok(());
      }
      match line {
        Some(line) => writeln!(buf, "{line}"),
        None => write!(buf, ""),
      }
    })
    .init();
  let _ = MAIN_THREAD.set(thread::current().id());
}

/// The text of a log record as it is printed, without its line break: its
/// message, marked and coloured by its level. `None` if its level is not
/// one of those being printed.
#[cfg(not(test))]
fn format_line(record: &log::Record) -> Option<String> {
  use {colored::Colorize, log::Level};
  let mask = LOG_LEVELS.load(Ordering::Relaxed);
  let level = record.level();
  if record.target() == worker_lines::TARGET {
    // Lines from other threads, already formatted
    Some(record.args().to_string())
  } else if level == Level::Error && mask & ERROR_BIT != 0 {
    Some(format!("✗ {}", record.args()).red().to_string())
  } else if level == Level::Warn && mask & WARN_BIT != 0 {
    Some(format!("! {}", record.args()).yellow().to_string())
  } else if level == Level::Info && mask & INFO_BIT != 0 {
    Some(record.args().to_string())
  } else if level == Level::Debug && mask & DEBUG_BIT != 0 {
    Some(format!("? {}", record.args()).cyan().to_string())
  } else if level == Level::Trace && mask & TRACE_BIT != 0 {
    Some(record.args().to_string())
  } else {
    None
  }
}

/// The thread which `init` was called on. Only it writes log lines.
static MAIN_THREAD: OnceLock<ThreadId> = OnceLock::new();

fn is_main_thread() -> bool {
  MAIN_THREAD.get() == Some(&thread::current().id())
}

/// Update log levels and ANSI settings after CLI parse succeeds.
pub fn configure(cli: &Cli) {
  if cli.log_levels.contains(&LevelFilter::Off) {
    LOG_LEVELS.store(0, Ordering::Relaxed);
  } else {
    LOG_LEVELS.store(levels_to_bitmask(&cli.log_levels), Ordering::Relaxed);
  }
  if cli.disable_ansi {
    colored::control::set_override(false);
  }
}
