//! Everything syncpack prints to stderr goes through here.
//!
//! Three things are layered on the `log` crate and `env_logger`:
//!
//! - **Levels** (this file). `--log-levels` chooses any set of levels, not a threshold, so `init` installs a format which prints a record
//!   only if its level is in `LOG_LEVELS`, and `configure` fills that in once the command line has been read.
//! - **Report lines** (`report_lines`). The lines of a report are printed with `info_line!`. While a `Batch` is alive they are held back
//!   and written together, which is far quicker than a write for each.
//! - **Worker lines** (`worker_lines`). Only the main thread writes. What other threads log is kept, and printed in a fixed order when the
//!   main thread calls `print_worker_lines`, so that output never depends on which thread was quicker.
//!
//! Colours and links are removed by the logger when stderr is not a
//! terminal; `strips_ansi` says so, which lets callers not produce them.

use {
  crate::cli::{Cli, Subcommand},
  anstream::ColorChoice,
  colored::{Color, ColoredString, Colorize},
  log::{Level, LevelFilter},
  std::{
    fmt::Display,
    sync::{
      OnceLock,
      atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread::{self, ThreadId},
  },
};

#[cfg(test)]
#[path = "logger_test.rs"]
mod logger_test;
mod report_lines;
mod worker_lines;

pub(crate) use report_lines::info_line;
pub use {
  report_lines::{batch, print_info_line},
  worker_lines::{discard_worker_lines, print_worker_lines},
};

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
      // Report lines being held back come before anything logged after them
      let held_back = report_lines::take_pending();
      if !held_back.is_empty() {
        buf.write_all(held_back.as_bytes())?;
      }
      match line {
        Some(line) => writeln!(buf, "{line}"),
        None => write!(buf, ""),
      }
    })
    .init();
  let _ = MAIN_THREAD.set(thread::current().id());
  // A panic message goes straight to stderr, so print what is held back
  // first, keeping the lines which led up to the panic above it
  let default_hook = std::panic::take_hook();
  std::panic::set_hook(Box::new(move |info| {
    report_lines::flush_pending();
    default_hook(info);
  }));
}

/// The text of a log record as it is printed, without its line break.
#[cfg(not(test))]
fn format_line(record: &log::Record) -> Option<String> {
  let mask = LOG_LEVELS.load(Ordering::Relaxed);
  line_for(record.level(), record.target(), record.args(), mask, strips_ansi()).map(|line| line.to_string())
}

/// What a message logged at `level` becomes: marked and coloured by its
/// level, or `None` if its level is not in `mask`. No colour is added when
/// `strip` is set; the logger's writer removes any already in the message.
fn line_for(level: Level, target: &str, message: impl Display, mask: u8, strip: bool) -> Option<ColoredString> {
  // Lines from other threads, already filtered and formatted
  if target == worker_lines::TARGET {
    return Some(message.to_string().into());
  }
  if mask & level_filter_to_bit(&level.to_level_filter()) == 0 {
    return None;
  }
  let (line, colour) = match level {
    Level::Error => (format!("✗ {message}"), Some(Color::Red)),
    Level::Warn => (format!("! {message}"), Some(Color::Yellow)),
    Level::Debug => (format!("? {message}"), Some(Color::Cyan)),
    Level::Info | Level::Trace => (message.to_string(), None),
  };
  let line = ColoredString::from(line);
  Some(match colour {
    Some(colour) if !strip => line.color(colour),
    _ => line,
  })
}

/// Should syncpack leave out colours and links, because the logger would
/// remove them? `update` draws to the terminal itself and is left alone.
fn strips(subcommand: Subcommand, choice: ColorChoice) -> bool {
  !subcommand.draws_to_the_terminal() && choice == ColorChoice::Never
}

/// Set when the logger removes colours and links from what it prints.
static ANSI_IS_STRIPPED: AtomicBool = AtomicBool::new(false);

/// Would a colour or link in a log line be removed before it is printed?
/// If so there is no need to produce one.
pub fn strips_ansi() -> bool {
  ANSI_IS_STRIPPED.load(Ordering::Relaxed)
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
  // When stderr is not a terminal the logger strips colours and links from
  // every line, writing each piece between them separately. Not producing
  // them gives the same bytes in one write.
  #[cfg(not(test))]
  if strips(cli.subcommand, anstream::AutoStream::choice(&std::io::stderr())) {
    ANSI_IS_STRIPPED.store(true, Ordering::Relaxed);
    colored::control::set_override(false);
  }
  // Tell the `log` crate the most verbose level which is printed, so that
  // lines above it are skipped before their arguments are formatted. The
  // unit tests capture every level whatever the CLI asked for.
  #[cfg(not(test))]
  log::set_max_level(most_verbose_level(LOG_LEVELS.load(Ordering::Relaxed)));
}

/// The most verbose level set in a bitmask of levels
fn most_verbose_level(mask: u8) -> LevelFilter {
  [
    (TRACE_BIT, LevelFilter::Trace),
    (DEBUG_BIT, LevelFilter::Debug),
    (INFO_BIT, LevelFilter::Info),
    (WARN_BIT, LevelFilter::Warn),
    (ERROR_BIT, LevelFilter::Error),
  ]
  .into_iter()
  .find(|(bit, _)| mask & bit != 0)
  .map_or(LevelFilter::Off, |(_, level)| level)
}
