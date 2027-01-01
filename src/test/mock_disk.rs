use {
  crate::disk::{DiskIo, DiskIoError, File, NodeJsError, YamlFile, detect_formatting, parse_yaml_file_strict},
  std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
  },
};

#[cfg(test)]
#[path = "mock_disk_test.rs"]
mod mock_disk_test;

/// A path written with `/` as the disk reports it, with the platform's
/// separator.
pub fn native_path(path: &str) -> PathBuf {
  Path::new(path).components().collect()
}

/// In-memory filesystem for testing.
///
/// Captures writes so tests can assert on serialised output. Reads
/// pull from the mock files map. `Send + Sync`, so it can sit behind the
/// `Arc` a `CachedRegistryClient` takes.
#[derive(Debug)]
pub struct MockDiskIo {
  root: PathBuf,
  files: HashMap<PathBuf, String>,
  /// Files whose contents are not necessarily UTF-8
  byte_files: HashMap<PathBuf, Vec<u8>>,
  unwritable_files: Vec<PathBuf>,
  unreadable_files: Vec<PathBuf>,
  /// Link path to the path it points at, both absolute
  symlinks: HashMap<PathBuf, PathBuf>,
  writes: Mutex<HashMap<PathBuf, Vec<u8>>>,
}

impl MockDiskIo {
  pub fn new() -> Self {
    Self {
      root: std::env::current_dir().unwrap(),
      files: HashMap::new(),
      byte_files: HashMap::new(),
      unwritable_files: Vec::new(),
      unreadable_files: Vec::new(),
      symlinks: HashMap::new(),
      writes: Mutex::new(HashMap::new()),
    }
  }

  pub fn root(&self) -> &Path {
    &self.root
  }

  /// Add a file to the mock filesystem. `relative_path` is relative to root.
  pub fn add_file(&mut self, relative_path: &str, contents: String) {
    let abs_path = self.root.join(native_path(relative_path));
    self.files.insert(abs_path, contents);
  }

  /// Add a file whose bytes may not be UTF-8, served by `read_bytes`.
  /// `relative_path` is relative to root.
  pub fn add_bytes(&mut self, relative_path: &str, contents: &[u8]) {
    let abs_path = self.root.join(native_path(relative_path));
    self.byte_files.insert(abs_path, contents.to_vec());
  }

  /// Make every write to `relative_path` fail with a permission error.
  pub fn fail_write_at(&mut self, relative_path: &str) {
    self.unwritable_files.push(self.root.join(native_path(relative_path)));
  }

  /// Make every `read_textfile` and `read_bytes` of `relative_path` fail with a
  /// permission error, as if the file exists but cannot be read.
  pub fn fail_read_at(&mut self, relative_path: &str) {
    self.unreadable_files.push(self.root.join(native_path(relative_path)));
  }

  /// Make `relative_link` a symbolic link to `relative_target`, both relative
  /// to root. A link to a directory also redirects every path below it.
  /// `resolve` follows it.
  pub fn add_symlink(&mut self, relative_link: &str, relative_target: &str) {
    self.symlinks.insert(
      self.root.join(native_path(relative_link)),
      self.root.join(native_path(relative_target)),
    );
  }

  /// The path with `.` and `..` segments folded away and every symbolic link
  /// followed, as `fs::canonicalize` returns it for a path which exists.
  pub fn resolve(&self, path: &Path) -> PathBuf {
    let mut resolved = Self::fold_dots(path);
    // A loop of links ends here rather than hanging
    for _ in 0..40 {
      let link = self.symlinks.iter().find(|(link, _)| resolved.starts_with(link));
      let Some((link, target)) = link else { break };
      let rest = resolved.strip_prefix(link).expect("starts_with checked").to_path_buf();
      resolved = Self::fold_dots(&target.join(rest));
    }
    resolved
  }

  fn fold_dots(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut folded = PathBuf::new();
    for component in path.components() {
      match component {
        Component::CurDir => {}
        Component::ParentDir => {
          folded.pop();
        }
        other => folded.push(other),
      }
    }
    folded
  }

  pub fn add_json<V: serde::Serialize>(&mut self, relative_path: &str, value: &V) {
    let raw = serde_json::to_string_pretty(value).unwrap();
    self.add_file(relative_path, raw);
  }

  /// Every file written becomes a file to read, as on a real disk.
  pub fn keep_writes(&mut self) {
    let writes = std::mem::take(&mut *self.writes.lock().expect("writes lock"));
    for (path, bytes) in writes {
      self.files.insert(path, String::from_utf8_lossy(&bytes).into_owned());
    }
  }

  /// Inspect captured write bytes for a path. `None` if nothing was
  /// written there.
  pub fn written_bytes(&self, path: &Path) -> Option<Vec<u8>> {
    self.writes.lock().expect("writes lock").get(path).cloned()
  }

  /// Inspect captured write text for a path (UTF-8). `None` if nothing
  /// was written.
  pub fn written_text(&self, path: &Path) -> Option<String> {
    self
      .writes
      .lock()
      .expect("writes lock")
      .get(path)
      .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
  }

  /// Whether anything has been written since the disk was built or since `commit_writes`
  pub fn has_writes(&self) -> bool {
    !self.writes.lock().expect("writes lock").is_empty()
  }

  /// Make what was written the contents of the files, so that the next
  /// command reads what the last one wrote
  pub fn commit_writes(&mut self) {
    let written = std::mem::take(&mut *self.writes.lock().expect("writes lock"));
    for (path, bytes) in written {
      let path = self.resolve(&path);
      match String::from_utf8(bytes) {
        Ok(text) => {
          self.files.insert(path, text);
        }
        Err(error) => {
          self.byte_files.insert(path, error.into_bytes());
        }
      }
    }
  }

  fn has_children(&self, dir: &Path) -> bool {
    self
      .files
      .keys()
      .chain(self.byte_files.keys())
      .any(|f| f.starts_with(dir) && f != dir)
  }

  fn record_write(&self, path: &Path, bytes: Vec<u8>) -> Result<(), DiskIoError> {
    if self.unwritable_files.iter().any(|unwritable| unwritable == path) {
      return Err(DiskIoError::FileWrite(std::io::ErrorKind::PermissionDenied.into()));
    }
    self.writes.lock().expect("writes lock").insert(path.to_path_buf(), bytes);
    Ok(())
  }
}

impl DiskIo for MockDiskIo {
  fn exec_node_command(&self, _current_dir: &Path, _args: &[&str]) -> Result<String, NodeJsError> {
    Err(NodeJsError::CannotStripTypes)
  }

  fn path_exists(&self, filepath: &Path) -> bool {
    let filepath = &self.resolve(filepath);
    self.files.contains_key(filepath) || self.byte_files.contains_key(filepath) || self.has_children(filepath)
  }

  fn is_file(&self, filepath: &Path) -> bool {
    let filepath = &self.resolve(filepath);
    self.files.contains_key(filepath) || self.byte_files.contains_key(filepath)
  }

  fn canonicalize(&self, filepath: &Path) -> std::io::Result<PathBuf> {
    self
      .path_exists(filepath)
      .then(|| self.resolve(filepath))
      .ok_or_else(|| std::io::ErrorKind::NotFound.into())
  }

  fn read_json_file<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>> {
    self.read_textfile(filepath).map(|res| {
      res.and_then(|file| {
        serde_json::from_str::<V>(&file.contents)
          .map_err(DiskIoError::JsonParse)
          .map(|contents| File {
            filepath: file.filepath,
            formatting: file.formatting,
            contents,
            dirty: false,
          })
      })
    })
  }

  fn read_bytes(&self, filepath: &Path) -> Option<Result<Vec<u8>, DiskIoError>> {
    let filepath = &self.resolve(filepath);
    if self.unreadable_files.iter().any(|unreadable| unreadable == filepath) {
      return Some(Err(DiskIoError::FileRead(std::io::ErrorKind::PermissionDenied.into())));
    }
    self
      .files
      .get(filepath)
      .map(|raw| raw.as_bytes().to_vec())
      .or_else(|| self.byte_files.get(filepath).cloned())
      .map(Ok)
  }

  fn read_textfile(&self, filepath: &Path) -> Option<Result<File<String>, DiskIoError>> {
    let requested = filepath;
    let filepath = &self.resolve(filepath);
    if self.unreadable_files.iter().any(|unreadable| unreadable == filepath) {
      return Some(Err(DiskIoError::FileRead(std::io::ErrorKind::PermissionDenied.into())));
    }
    if let Some(raw) = self.files.get(filepath) {
      return Some(Ok(File {
        filepath: requested.to_path_buf(),
        formatting: detect_formatting(raw),
        contents: raw.clone(),
        dirty: false,
      }));
    }
    // Like `fs::read_to_string`, bytes which are not UTF-8 are a read error.
    self.byte_files.get(filepath).map(|bytes| {
      String::from_utf8(bytes.clone())
        .map_err(|_| {
          DiskIoError::FileRead(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
          ))
        })
        .map(|raw| File {
          filepath: requested.to_path_buf(),
          formatting: detect_formatting(&raw),
          contents: raw,
          dirty: false,
        })
    })
  }

  fn read_yaml_file(&self, filepath: &Path) -> Option<Result<YamlFile, DiskIoError>> {
    self
      .read_textfile(filepath)
      .map(|res| res.and_then(|file| parse_yaml_file_strict(file.contents, file.filepath)))
  }

  fn read_yaml_typed<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>> {
    self.files.get(filepath).map(|raw| {
      yaml_serde::from_str::<V>(raw).map_err(DiskIoError::YamlParse).map(|contents| File {
        filepath: filepath.to_path_buf(),
        formatting: detect_formatting(raw),
        contents,
        dirty: false,
      })
    })
  }

  fn write_bytes(&self, filepath: &Path, bytes: &[u8]) -> Result<(), DiskIoError> {
    self.record_write(filepath, bytes.to_vec())
  }

  fn write_json_file<V: serde::ser::Serialize>(&self, file: &File<V>) -> Result<(), DiskIoError> {
    let bytes = crate::disk::get_pretty_json_bytes(file)?;
    self.record_write(&file.filepath, bytes)
  }

  fn find_child_dirs(&self, dir: &Path) -> Vec<PathBuf> {
    let children: std::collections::BTreeSet<PathBuf> = self
      .files
      .keys()
      .filter_map(|path| {
        let mut parts = path.strip_prefix(dir).ok()?.iter();
        let child = parts.next()?;
        parts.next().map(|_| dir.join(child))
      })
      .collect();
    children.into_iter().collect()
  }

  fn find_package_jsons(&self, root: &Path, patterns: &[String]) -> Vec<PathBuf> {
    let globs = crate::glob::GlobSet::for_paths(patterns);
    let mut found: Vec<PathBuf> = self
      .files
      .keys()
      .filter(|path| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".json")))
      .filter(|path| {
        let names = crate::glob::names_below(root, path).unwrap_or_default();
        !names.contains(&"node_modules") && globs.is_match(&names)
      })
      .cloned()
      .collect();
    // Stable order: the real walk follows the OS listing order, which a map cannot reproduce
    found.sort();
    found
  }
}
