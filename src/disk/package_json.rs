//! Reading, editing and writing package.json files.

use {
  super::{DetectedFormatting, DiskIo, DiskIoError, File},
  crate::{dependency::Strategy, instance::Instance, json_pointer, parallel::par_map},
  serde_json::Value as JsonValue,
  std::path::{Path, PathBuf},
};

/// Fewest package.json files worth giving a thread of their own.
pub(super) const MIN_FILES_PER_THREAD: usize = 8;

/// What became of reading one package.json. Carried back from the reading
/// thread so the caller can log in a fixed order.
#[derive(Debug)]
pub enum PackageJsonRead {
  Parsed(File<serde_json::Value>),
  InvalidJson { path: PathBuf, error: serde_json::Error },
  ReadError(DiskIoError),
  Missing { path: PathBuf },
}

/// The package.json files found by a walk, and what became of reading them.
#[derive(Debug)]
pub struct FoundPackageJsons {
  /// Every file found, in the order `DiskIo::find_package_jsons` returns
  pub paths: Vec<PathBuf>,
  /// One outcome per path which was read, in the order of `paths`
  pub reads: Vec<PackageJsonRead>,
}

/// Read and parse every package.json named in `paths` other than `except`
/// on several threads, without logging. The results are in path order, so
/// files and log lines come out exactly as a sequential read would.
pub(super) fn read_package_jsons<T: DiskIo>(io: &T, paths: &[PathBuf], except: Option<&Path>) -> Vec<PackageJsonRead> {
  let paths: Vec<&PathBuf> = paths.iter().filter(|path| except != Some(path.as_path())).collect();
  par_map(&paths, MIN_FILES_PER_THREAD, |path| read_package_json(io, path))
}

/// Read and parse one package.json without logging.
pub(super) fn read_package_json<T: DiskIo>(io: &T, path: &Path) -> PackageJsonRead {
  match io.read_textfile(path) {
    Some(Ok(file)) => match parse_text_file(file) {
      Ok(parsed) => PackageJsonRead::Parsed(parsed),
      Err(error) => PackageJsonRead::InvalidJson {
        path: path.to_path_buf(),
        error,
      },
    },
    Some(Err(err)) => PackageJsonRead::ReadError(err),
    None => PackageJsonRead::Missing { path: path.to_path_buf() },
  }
}

pub(super) fn log_invalid_json(filepath: &Path, err: &serde_json::Error) {
  log::error!("Invalid JSON at {}: {err}", filepath.to_str().unwrap_or("unknown"));
}

/// Parse the JSON of a text file which has been read, without logging. The
/// formatting detected when it was read is kept, not detected again.
pub(super) fn parse_text_file<V: serde::de::DeserializeOwned>(file: File<String>) -> Result<File<V>, serde_json::Error> {
  serde_json::from_str::<V>(&file.contents).map(|contents| File {
    filepath: file.filepath,
    formatting: file.formatting,
    contents,
    dirty: false,
  })
}

/// Parse a package.json from a raw JSON string and a file path. Returns
/// `None` if the JSON is invalid; the error is logged.
#[cfg(test)]
pub fn parse_json_file(raw: String, filepath: PathBuf) -> Option<File<serde_json::Value>> {
  let file = File {
    formatting: super::detect_formatting(&raw),
    filepath,
    contents: raw,
    dirty: false,
  };
  let logged_path = file.filepath.clone();
  parse_text_file(file).inspect_err(|err| log_invalid_json(&logged_path, err)).ok()
}

/// Serialize a JSON Value back into pretty JSON as bytes.
pub(crate) fn get_pretty_json_bytes<V: serde::ser::Serialize>(file: &File<V>) -> Result<Vec<u8>, DiskIoError> {
  let buffer = Vec::new();
  let indent = &file.formatting.indent.replace("\\t", "\t");
  let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
  let mut serializer = serde_json::ser::Serializer::with_formatter(buffer, formatter);
  file.contents.serialize(&mut serializer).map_err(DiskIoError::JsonSerialize)?;
  // serde escapes LF/CR inside string values and emits valid UTF-8, so every \n below is a real line break and the lossy decode is
  // identity.
  let json = format!("{}\n", String::from_utf8_lossy(&serializer.into_inner()));
  Ok(normalise_newlines(&json, &file.formatting.newline).into_bytes())
}

/// Rewrite every line break in `text` to `newline`. A no-op for LF files;
/// for a CRLF file existing `\r\n` lines are unchanged and bare `\n` lines
/// (e.g. yamlpatch-added lines) become `\r\n`.
pub(super) fn normalise_newlines(text: &str, newline: &str) -> String {
  match newline {
    "\n" => text.to_string(),
    _ => text.replace("\r\n", "\n").replace('\n', newline),
  }
}

/// Read the package's `name` property, falling back to `"NAME_IS_MISSING"`.
pub fn package_name(file: &File<JsonValue>) -> &str {
  file
    .contents
    .pointer("/name")
    .and_then(|name| name.as_str())
    .unwrap_or("NAME_IS_MISSING")
}

/// Does a property exist at the given JSON pointer?
#[cfg(test)]
pub fn has_prop(file: &File<JsonValue>, pointer: &str) -> bool {
  file.contents.pointer(pointer).is_some()
}

/// Deeply set a property in the parsed JSON. Marks the file dirty only when
/// the value actually changed (order-aware comparison).
pub fn set_prop(file: &mut File<JsonValue>, pointer: &str, next_value: JsonValue) {
  if pointer == "/" {
    if json_values_differ(&file.contents, &next_value) {
      file.contents = next_value;
      file.dirty = true;
    }
  } else if let Some(value) = file.contents.pointer_mut(pointer)
    && json_values_differ(value, &next_value)
  {
    *value = next_value;
    file.dirty = true;
  }
}

/// Set a key on a parent object. Uses direct Map access so keys may contain
/// `/` (eg. scoped npm packages like `@scope/name`). Marks dirty only when
/// the value actually changed.
pub fn set_nested_prop(file: &mut File<JsonValue>, parent_pointer: &str, key: &str, next_value: JsonValue) {
  if let Some(JsonValue::Object(obj)) = file.contents.pointer_mut(parent_pointer) {
    let is_changed = obj.get(key).is_none_or(|value| json_values_differ(value, &next_value));
    if is_changed {
      obj.insert(key.to_string(), next_value);
      file.dirty = true;
    }
  }
}

/// Remove a key from a parent object. Marks dirty only when the key existed.
pub fn remove_prop(file: &mut File<JsonValue>, parent_pointer: &str, key: &str) {
  if let Some(JsonValue::Object(obj)) = file.contents.pointer_mut(parent_pointer)
    && obj.shift_remove(key).is_some()
  {
    file.dirty = true;
  }
}

/// Remove the property at `pointer`, then each parent object which that
/// leaves empty, up to but not including the one at `kept`. Marks dirty only
/// when the property existed.
pub fn remove_prop_and_emptied_parents(file: &mut File<JsonValue>, pointer: &str, kept: &str) {
  if file.contents.pointer(pointer).is_some() {
    json_pointer::remove_with_emptied_parents(&mut file.contents, pointer, kept);
    file.dirty = true;
  }
}

/// Make sure every segment of `pointer` exists as a `Value::Object`. Walks
/// one segment at a time, creating empty objects en route. The empty-string
/// parent (`""`) resolves to the document root per RFC 6901.
pub fn ensure_object_path(file: &mut File<JsonValue>, pointer: &str) {
  let segments: Vec<&str> = pointer.split('/').filter(|s| !s.is_empty()).collect();
  let mut current = String::new();
  for segment in segments {
    let parent = current.clone();
    current.push('/');
    current.push_str(segment);
    if !matches!(file.contents.pointer(&current), Some(JsonValue::Object(_))) {
      set_nested_prop(file, &parent, segment, JsonValue::Object(Default::default()));
    }
  }
}

/// Apply an instance's `expected_specifier` to the package.json. Dispatches
/// over the dependency type's `Strategy`. Marks the file dirty only when the
/// stored value actually changed.
pub fn copy_expected_specifier_json(file: &mut File<JsonValue>, instance: &Instance) {
  let path_to_prop_str = &instance.descriptor.dependency_type.path.as_str();
  let raw_specifier = instance.expected_specifier.borrow().as_ref().unwrap().get_raw().to_string();
  match instance.descriptor.dependency_type.strategy {
    Strategy::NameAndVersionProps => {
      set_prop(file, path_to_prop_str, JsonValue::String(raw_specifier));
    }
    Strategy::NamedVersionString => {
      let full_value = format!("{}@{}", instance.descriptor.key, raw_specifier);
      set_prop(file, path_to_prop_str, JsonValue::String(full_value));
    }
    Strategy::UnnamedVersionString => {
      set_prop(file, path_to_prop_str, JsonValue::String(raw_specifier));
    }
    Strategy::VersionsByName => match &instance.descriptor.write_pointer {
      Some(pointer) => set_prop(file, pointer, JsonValue::String(raw_specifier)),
      None => set_nested_prop(file, path_to_prop_str, &instance.descriptor.key, JsonValue::String(raw_specifier)),
    },
  };
}

/// Remove an instance from the package.json: the property itself when the
/// dependency type holds one version, or the instance's name from the object
/// of versions by name.
pub fn remove_instance_json(file: &mut File<JsonValue>, instance: &Instance) {
  let path = &instance.descriptor.dependency_type.path;
  match instance.descriptor.dependency_type.strategy {
    Strategy::NameAndVersionProps | Strategy::NamedVersionString | Strategy::UnnamedVersionString => {
      if let Some((parent_pointer, prop_name)) = path.rsplit_once('/') {
        remove_prop(file, parent_pointer, prop_name);
      }
    }
    Strategy::VersionsByName => match &instance.descriptor.write_pointer {
      Some(pointer) => remove_prop_and_emptied_parents(file, pointer, path),
      None => remove_prop(file, path, &instance.descriptor.key),
    },
  }
}

/// Persist a JSON file when dirty. Returns `Ok(true)` on actual write,
/// `Ok(false)` when no-op. Resets `dirty = false` post-write.
#[cfg(test)]
pub fn write_json_file<D: DiskIo>(file: &mut File<JsonValue>, io: &D, indent_override: Option<&str>) -> Result<bool, DiskIoError> {
  if !file.dirty {
    return Ok(false);
  }
  send_json_file(file, io, indent_override)?;
  file.dirty = false;
  Ok(true)
}

/// Serialise a JSON file and write it, whether or not it is dirty and
/// without changing it, so that many can be written at once. The caller
/// resets `dirty` when this succeeds.
pub(super) fn send_json_file<D: DiskIo>(file: &File<JsonValue>, io: &D, indent_override: Option<&str>) -> Result<(), DiskIoError> {
  let effective_formatting = match indent_override {
    Some(indent) => DetectedFormatting {
      indent: indent.to_string(),
      newline: file.formatting.newline.clone(),
    },
    None => file.formatting.clone(),
  };
  let snapshot = File {
    filepath: file.filepath.clone(),
    formatting: effective_formatting,
    contents: &file.contents,
    dirty: false,
  };
  io.write_json_file(&snapshot)
}

/// Order-aware comparison of two JSON values. Unlike `JsonValue::eq`, this
/// treats objects with different key order as different, matching
/// serialisation behaviour.
pub(super) fn json_values_differ(a: &JsonValue, b: &JsonValue) -> bool {
  match (a, b) {
    (JsonValue::Object(a), JsonValue::Object(b)) => {
      a.len() != b.len()
        || a
          .iter()
          .zip(b.iter())
          .any(|((k1, v1), (k2, v2))| k1 != k2 || json_values_differ(v1, v2))
    }
    (JsonValue::Array(a), JsonValue::Array(b)) => a.len() != b.len() || a.iter().zip(b.iter()).any(|(a, b)| json_values_differ(a, b)),
    _ => a != b,
  }
}
