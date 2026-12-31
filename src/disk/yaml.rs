//! pnpm-workspace.yaml held in memory: reading it here, editing it in
//! `edit` and writing it in `write`.

use {
  super::{DetectedFormatting, DiskIoError, detect_formatting},
  crate::disk::yaml::placeholders::parse_with_placeholders_set_aside,
  serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
  },
  serde_json::{Map as JsonMap, Value as JsonValue},
  std::{fmt, marker::PhantomData, path::PathBuf},
  yaml_serde::{Mapping, Value as YamlValue},
};

mod edit;
mod map_section;
mod placeholders;
mod plain_keys;
mod shared;
mod write;

#[cfg(test)]
#[path = "yaml/plain_keys_test.rs"]
mod plain_keys_test;
#[cfg(test)]
#[path = "yaml/shared_test.rs"]
mod shared_test;

pub use {edit::*, map_section::*, write::*};

/// A YAML file held in memory alongside its raw text and a queue of
/// pending edit operations. The dual model lets reads (`json_view`,
/// catalog name scans, etc.) hit the parsed `yaml_serde::Value` while
/// writes replay `patches` against the original `raw` text via the
/// `yamlpatch` crate so comments / blank lines / indent are preserved.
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
  /// `true` when `raw` only parsed once its `${...}` placeholders were set
  /// aside, so they must be set aside again to patch it.
  pub placeholders_set_aside: bool,
}

/// Leaves out the text of the file, which may hold a token.
impl fmt::Debug for YamlFile {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("YamlFile")
      .field("filepath", &self.filepath)
      .field("dirty", &self.dirty)
      .finish_non_exhaustive()
  }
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
  match parse_pnpm_yaml_file(raw, filepath.clone()) {
    Ok(file) => Some(file),
    Err(err) => {
      log::error!("Invalid YAML at {}: {err}", filepath.to_str().unwrap_or("unknown"));
      None
    }
  }
}

/// Read yaml text strictly, as Yarn reads `.yarnrc.yml`. `Err` on invalid YAML.
pub(crate) fn parse_yaml_file_strict(raw: String, filepath: PathBuf) -> Result<YamlFile, DiskIoError> {
  parse_contents(&raw)
    .map_err(DiskIoError::YamlParse)
    .map(|contents| loaded_yaml_file(raw, filepath, contents, false))
}

/// Read yaml text as pnpm reads its config files. `Err` on invalid YAML.
pub(crate) fn parse_pnpm_yaml_file(raw: String, filepath: PathBuf) -> Result<YamlFile, DiskIoError> {
  parse_as_pnpm(&raw)
    .map_err(DiskIoError::YamlParse)
    .map(|(contents, placeholders_set_aside)| loaded_yaml_file(raw, filepath, contents, placeholders_set_aside))
}

fn loaded_yaml_file(raw: String, filepath: PathBuf, contents: YamlValue, placeholders_set_aside: bool) -> YamlFile {
  YamlFile {
    filepath,
    formatting: detect_formatting(&raw),
    contents,
    raw,
    patches: Vec::new(),
    dirty: false,
    placeholders_set_aside,
  }
}

/// Parse yaml text as syncpack reads it, ignoring a leading byte order mark.
/// Merge keys are applied, as the package managers apply them.
pub(in crate::disk) fn parse_contents(raw: &str) -> Result<YamlValue, yaml_serde::Error> {
  parse_as_written(raw).map(with_merge_keys_applied)
}

/// Parse yaml text with its merge keys left as entries.
fn parse_as_written(raw: &str) -> Result<YamlValue, yaml_serde::Error> {
  yaml_serde::from_str::<YamlValue>(without_byte_order_mark(raw).1)
}

/// A merge key which does not refer to a mapping is left as it is written, for
/// whoever reads the settings to report.
fn with_merge_keys_applied(written: YamlValue) -> YamlValue {
  let mut merged = written.clone();
  // One pass leaves the merge key of a merged mapping behind, so a chain of
  // them takes a pass for each link.
  loop {
    let before = merged.clone();
    if let Err(error) = merged.apply_merge() {
      log::debug!("merge keys were not applied: {error}");
      return written;
    }
    if merged == before {
      return merged;
    }
  }
}

/// Parse yaml text as pnpm reads it, and say whether its placeholders had to
/// be set aside.
fn parse_as_pnpm(raw: &str) -> Result<(YamlValue, bool), yaml_serde::Error> {
  parse_contents(raw).map(|contents| (contents, false)).or_else(|error| {
    parse_with_placeholders_set_aside(without_byte_order_mark(raw).1)
      .map(|contents| (with_merge_keys_applied(contents), true))
      .ok_or(error)
  })
}

const BYTE_ORDER_MARK: &str = "\u{feff}";

/// Split `text` into its byte order mark, if any, and the text after it.
pub(crate) fn without_byte_order_mark(text: &str) -> (&str, &str) {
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
    placeholders_set_aside: false,
  }
}

/// Eagerly convert the parsed yaml into an owned `serde_json::Value`. No
/// caching — every call allocates a fresh Value. Caller is expected to
/// materialise once per pass and reuse via `.as_ref()`.
pub fn json_view(file: &YamlFile) -> JsonValue {
  yaml_to_json(&file.contents)
}

/// The `catalog` and `catalogs` of a `.yarnrc.yml` as JSON, read as Yarn
/// reads them: every value is its text, so `18` is `"18"` and `1.10` is
/// `"1.10"`. Never quotes the file in an error, as it may hold a token.
pub fn yarn_catalogs_view(file: &YamlFile) -> Result<JsonValue, DiskIoError> {
  yaml_serde::from_str::<Option<YarnCatalogs>>(without_byte_order_mark(&file.raw).1)
    .map(|catalogs| {
      let YarnCatalogs { catalog, catalogs } = catalogs.unwrap_or_default();
      let mut view = JsonMap::new();
      if let Some(catalog) = catalog {
        view.insert("catalog".to_string(), catalog.into());
      }
      if let Some(catalogs) = catalogs {
        view.insert("catalogs".to_string(), catalogs.into());
      }
      JsonValue::Object(view)
    })
    .map_err(|error| DiskIoError::YarnrcUnreadable {
      problem: "The catalog and catalogs settings of .yarnrc.yml must map names to versions".to_string(),
      at: location(&error),
    })
}

/// Where in the file a yaml error is, if known, as ` at line 1, column 2`.
pub(in crate::disk) fn location(error: &yaml_serde::Error) -> String {
  error
    .location()
    .map(|at| format!(" at line {}, column {}", at.line(), at.column()))
    .unwrap_or_default()
}

#[derive(Default, Deserialize)]
struct YarnCatalogs {
  catalog: Option<TextMap<String>>,
  catalogs: Option<TextMap<Option<TextMap<String>>>>,
}

/// A mapping in file order, each value read as a `V` and held as JSON.
struct TextMap<V>(JsonMap<String, JsonValue>, PhantomData<V>);

impl<V> From<TextMap<V>> for JsonValue {
  fn from(map: TextMap<V>) -> Self {
    JsonValue::Object(map.0)
  }
}

impl<'de, V: Deserialize<'de> + Into<JsonValue>> Deserialize<'de> for TextMap<V> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    deserializer.deserialize_map(TextMapVisitor(PhantomData))
  }
}

struct TextMapVisitor<V>(PhantomData<V>);

impl<'de, V: Deserialize<'de> + Into<JsonValue>> Visitor<'de> for TextMapVisitor<V> {
  type Value = TextMap<V>;

  fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
    formatter.write_str("a map")
  }

  fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
    std::iter::from_fn(|| entries.next_entry::<String, V>().transpose())
      .map(|entry| entry.map(|(key, value)| (key, value.into())))
      .collect::<Result<JsonMap<_, _>, _>>()
      .map(|map| TextMap(map, PhantomData))
  }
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
