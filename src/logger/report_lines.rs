//! The lines of a report, held back while a `Batch` is alive and written
//! together.

use {
  super::{INFO_BIT, LOG_LEVELS, strips_ansi},
  std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicUsize, Ordering},
  },
};

/// Info lines held back while a `Batch` is alive, each ending in a line break.
static PENDING: Mutex<String> = Mutex::new(String::new());

/// How many `Batch`es are alive.
static BATCHES: AtomicUsize = AtomicUsize::new(0);

/// Held back lines are printed once there is this much of them, so that
/// long output still appears as it is produced.
const MAX_PENDING_BYTES: usize = 64 * 1024;

/// While one of these is alive, lines printed with `info_line!` are held
/// back and written together, in one write to stderr in place of one per
/// line. See `batch`.
pub struct Batch(());

/// Start holding back the lines printed with `info_line!` until the `Batch`
/// returned is dropped. Printing thousands of lines one write at a time
/// takes longer than everything else syncpack does.
///
/// What ends up on stderr is byte for byte what unbatched lines produce, in
/// the same order relative to every other log line: anything else which is
/// logged while lines are held back writes them out first. Hold a `Batch`
/// only around code which does not write to stdout or stderr directly.
pub fn batch() -> Batch {
  BATCHES.fetch_add(1, Ordering::Relaxed);
  Batch(())
}

impl Drop for Batch {
  fn drop(&mut self) {
    if BATCHES.fetch_sub(1, Ordering::Relaxed) == 1 {
      flush_pending();
    }
  }
}

/// Print a line at info level, as `log::info!` does, unless a `Batch` is
/// alive, in which case hold it back to be printed with its neighbours.
/// Use through `info_line!`.
pub fn print_info_line(args: std::fmt::Arguments) {
  // The unit tests capture each line as a log record of its own
  if cfg!(test) || BATCHES.load(Ordering::Relaxed) == 0 {
    log::info!("{args}");
    return;
  }
  if LOG_LEVELS.load(Ordering::Relaxed) & INFO_BIT == 0 {
    return;
  }
  // Formatted before the lock is taken, in case formatting logs something
  let line = args.to_string();
  let is_full = {
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    pending.push_str(&line);
    pending.push('\n');
    pending.len() >= MAX_PENDING_BYTES
  };
  if is_full {
    flush_pending();
  }
}

/// Print a line at info level. Takes what `log::info!` takes. See
/// `logger::batch`.
macro_rules! info_line {
  ($($arg:tt)*) => {
    $crate::logger::print_info_line(format_args!($($arg)*))
  };
}
pub(crate) use info_line;

/// Take the lines being held back, leaving none.
pub(super) fn take_pending() -> String {
  std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Write out the lines being held back as one info record.
pub(super) fn flush_pending() {
  let held_back = take_pending();
  // When the logger removes colours and links (see `strips_ansi`) it reads
  // through every byte it is given to find them. None are produced then, so
  // unless something else in the lines needs removing they are already what
  // the logger would write, and are written as they are.
  if strips_ansi() && is_plain(&held_back) {
    use std::io::Write;
    let _ = std::io::stderr().lock().write_all(held_back.as_bytes());
    return;
  }
  // The logger adds the final line break back
  if let Some(lines) = held_back.strip_suffix('\n') {
    log::info!("{lines}");
  }
}

/// Would the logger write these lines exactly as they are when it removes
/// colours and links? True if they hold nothing but printable characters
/// and line breaks: no escape, which starts a colour or link, and no other
/// control character.
pub(super) fn is_plain(lines: &str) -> bool {
  let bytes = lines.as_bytes();
  bytes.iter().enumerate().all(|(i, byte)| match byte {
    b'\n' => true,
    // C0 control characters and DEL
    0..=0x1f | 0x7f => false,
    // the first byte of a C1 control character in UTF-8
    0xc2 => bytes.get(i + 1).is_none_or(|next| *next >= 0xa0),
    _ => true,
  })
}
