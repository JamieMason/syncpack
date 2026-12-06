//! pnpm-workspace.yaml held in memory: reading it here, editing it in
//! `edit` and writing it in `write`.

use {
  super::{DetectedFormatting, DiskIoError, detect_formatting},
  serde_json::Value as JsonValue,
  std::path::PathBuf,
  yaml_serde::{Mapping, Value as YamlValue},
};

mod edit;
mod write;

pub use {edit::*, write::*};

/// A YAML file held in memory alongside its raw text and a queue of
/// pending edit operations. The dual model lets reads (`json_view`,
/// catalog name scans, etc.) hit the parsed `yaml_serde::Value` while
/// writes replay `patches` against the original `raw` text via the
/// `yamlpatch` crate so comments / blank lines / indent are preserved.
#[derive(Debug)]
pub struct YamlFile {
  pub filepath: PathBuf,
  pub formatting: DetectedFormatting,
  pub contents: yaml_serde::Value,
  /// Original on-disk text. Empty for auto-created files.
  pub raw: String,
  /// Edit operations recorded since load (or since last write).
  pub patches: Vec<PendingYamlOp>,
  /// `true` once `contents` has been mutated and not yet written to disk.
  pub dirty: bool,
}

#[cfg(test)]
impl YamlFile {
  pub fn is_dirty(&self) -> bool {
    self.dirty
  }
}

/// A single recorded edit. `segments` is the route to the target
/// expressed as owned strings — `yamlpath::Route`s are built lazily at
/// write time.
#[derive(Debug, Clone)]
pub enum PendingYamlOp {
  /// Replace the value at `segments`.
  Replace { segments: Vec<String>, value: yaml_serde::Value },
  /// Add `key: value` at the mapping referenced by `segments`. Empty
  /// `segments` targets the document root.
  Add {
    segments: Vec<String>,
    key: String,
    value: yaml_serde::Value,
  },
  /// Remove the entry at `segments`.
  Remove { segments: Vec<String> },
}

/// Parse a `pnpm-workspace.yaml` from a raw string. Returns `None` if
/// the yaml fails to parse; the error is logged. The original `raw`
/// text is stored on the returned `YamlFile` so writes can preserve
/// formatting via `yamlpatch`.
#[cfg(test)]
pub fn parse_yaml_file(raw: String, filepath: PathBuf) -> Option<YamlFile> {
  match parse_yaml_file_strict(raw, filepath.clone()) {
    Ok(file) => Some(file),
    Err(err) => {
      log::error!("Invalid YAML at {}: {err}", filepath.to_str().unwrap_or("unknown"));
      None
    }
  }
}

/// Strict parse: returns `Err` on invalid YAML. Used by `LiveDiskIo`
/// where the I/O layer already wraps errors.
pub(crate) fn parse_yaml_file_strict(raw: String, filepath: PathBuf) -> Result<YamlFile, DiskIoError> {
  parse_contents(&raw).map_err(DiskIoError::YamlParse).map(|contents| YamlFile {
    filepath,
    formatting: detect_formatting(&raw),
    contents,
    raw,
    patches: Vec::new(),
    dirty: false,
  })
}

/// Parse yaml text as syncpack reads it, ignoring a leading byte order mark.
pub(in crate::disk) fn parse_contents(raw: &str) -> Result<YamlValue, yaml_serde::Error> {
  yaml_serde::from_str::<YamlValue>(without_byte_order_mark(raw).1)
}

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// Split `text` into its byte order mark, if any, and the text after it.
pub(in crate::disk) fn without_byte_order_mark(text: &str) -> (&str, &str) {
  text
    .strip_prefix(BYTE_ORDER_MARK)
    .map_or(("", text), |body| (BYTE_ORDER_MARK, body))
}

/// Construct an empty `pnpm-workspace.yaml` shell. Used by the fix-time
/// auto-create path when `policy: "catalog"` enforces a catalog but no
/// yaml exists. `dirty` defaults to `false`; the caller flips it on
/// first insert. `raw` is empty so writes go through the fresh-serialize
/// path (nothing to preserve).
pub fn empty_yaml_file(filepath: PathBuf) -> YamlFile {
  YamlFile {
    filepath,
    formatting: detect_formatting(""),
    contents: YamlValue::Mapping(Mapping::new()),
    raw: String::new(),
    patches: Vec::new(),
    dirty: false,
  }
}

/// Eagerly convert the parsed yaml into an owned `serde_json::Value`. No
/// caching — every call allocates a fresh Value. Caller is expected to
/// materialise once per pass and reuse via `.as_ref()`.
pub fn json_view(file: &YamlFile) -> JsonValue {
  yaml_to_json(&file.contents)
}

/// Convert a `yaml_serde::Value` into a `serde_json::Value` for JSON pointer
/// access. Hand-rolled to avoid any reliance on the yaml crate's `Serialize`
/// quirks. Yaml mappings with non-string keys produce `null` for that entry.
pub(crate) fn yaml_to_json(yaml: &YamlValue) -> JsonValue {
  match yaml {
    YamlValue::Null => JsonValue::Null,
    YamlValue::Bool(b) => JsonValue::Bool(*b),
    YamlValue::Number(n) => {
      if let Some(i) = n.as_i64() {
        JsonValue::Number(i.into())
      } else if let Some(u) = n.as_u64() {
        JsonValue::Number(u.into())
      } else if let Some(f) = n.as_f64() {
        serde_json::Number::from_f64(f).map(JsonValue::Number).unwrap_or(JsonValue::Null)
      } else {
        JsonValue::Null
      }
    }
    YamlValue::String(s) => JsonValue::String(s.clone()),
    YamlValue::Sequence(seq) => JsonValue::Array(seq.iter().map(yaml_to_json).collect()),
    YamlValue::Mapping(map) => {
      let mut out = serde_json::Map::with_capacity(map.len());
      for (k, v) in map {
        let key = match k {
          YamlValue::String(s) => s.clone(),
          YamlValue::Bool(b) => b.to_string(),
          YamlValue::Number(n) => n.to_string(),
          _ => continue,
        };
        out.insert(key, yaml_to_json(v));
      }
      JsonValue::Object(out)
    }
    YamlValue::Tagged(tagged) => yaml_to_json(&tagged.value),
  }
}
