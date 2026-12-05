//! A file held in memory: its path, its contents, how it is formatted and
//! whether it has changed since it was read.

use {detect_indent::detect_indent, std::path::PathBuf};

#[derive(Debug)]
pub struct File<T> {
  pub filepath: PathBuf,
  pub formatting: DetectedFormatting,
  pub contents: T,
  /// `true` once `contents` has been mutated and not yet written to disk.
  pub dirty: bool,
}

#[cfg(test)]
impl<T> File<T> {
  pub fn is_dirty(&self) -> bool {
    self.dirty
  }

  pub fn mark_dirty(&mut self) {
    self.dirty = true;
  }
}

/// Indent and newline style detected from a package.json file
#[derive(Clone, Debug)]
pub struct DetectedFormatting {
  /// e.g. `"  "`, `"    "`, `"\t"`.
  pub indent: String,
  /// e.g. `"\n"`, `"\r\n"`.
  pub newline: String,
}

impl Default for DetectedFormatting {
  fn default() -> Self {
    Self {
      indent: "  ".to_string(),
      newline: "\n".to_string(),
    }
  }
}

/// Detect indent and newline style from a raw JSON string
pub fn detect_formatting(raw: &str) -> DetectedFormatting {
  let indent = detect_indent(raw).indent().to_string();
  let indent = if indent.is_empty() { "  ".to_string() } else { indent };
  // Strict plurality of CRLF, LF and CR; ties and empty input fall back to LF.
  let crlf = raw.matches("\r\n").count();
  let lf = raw.matches('\n').count() - crlf;
  let cr = raw.matches('\r').count() - crlf;
  let newline = if crlf > lf && crlf > cr {
    "\r\n"
  } else if cr > lf && cr > crlf {
    "\r"
  } else {
    "\n"
  }
  .to_string();
  DetectedFormatting { indent, newline }
}
