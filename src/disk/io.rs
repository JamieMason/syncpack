//! Everything which reaches outside the process: the `DiskIo` trait, so that
//! tests can stand in for the file system, and `LiveDiskIo`, the real one.

use {
  super::{
    DiskIoError, File, FoundPackageJsons, NodeJsError, YamlFile, detect_formatting, get_pretty_json_bytes, nodejs, parse_pnpm_yaml_file,
    parse_text_file, parse_yaml_file_strict, read_package_jsons, walk,
  },
  std::{
    fs,
    path::{Path, PathBuf},
  },
};

/// Allow DI of the disk IO layer. `Sync` so that files can be read from
/// several threads at once.
pub trait DiskIo: Sync {
  /// Execute a NodeJS command and return the stdout
  fn exec_node_command(&self, current_dir: &Path, args: &[&str]) -> Result<String, NodeJsError>;
  /// Check if a file exists on disk
  fn path_exists(&self, filepath: &Path) -> bool;
  /// Check if a path is a file, following symbolic links
  fn is_file(&self, filepath: &Path) -> bool;
  /// The absolute path with every symbolic link followed, which must exist
  fn canonicalize(&self, filepath: &Path) -> std::io::Result<PathBuf>;
  /// Read a JSON file from disk
  fn read_json_file<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>>;
  /// Read a file from disk as raw bytes. Used by callers (e.g. the
  /// registry cache) that don't need formatting detection or the
  /// `File<V>` envelope. `None` when the file does not exist.
  fn read_bytes(&self, filepath: &Path) -> Option<Result<Vec<u8>, DiskIoError>>;
  /// Read a file from disk to a string
  fn read_textfile(&self, filepath: &Path) -> Option<Result<File<String>, DiskIoError>>;
  /// Read a YAML file from disk strictly, as Yarn reads `.yarnrc.yml`
  fn read_yaml_file(&self, filepath: &Path) -> Option<Result<YamlFile, DiskIoError>>;
  /// Read a YAML file from disk as pnpm reads its config files
  fn read_pnpm_yaml_file(&self, filepath: &Path) -> Option<Result<YamlFile, DiskIoError>> {
    self
      .read_textfile(filepath)
      .map(|res| res.and_then(|file| parse_pnpm_yaml_file(file.contents, file.filepath)))
  }
  /// Read a YAML file as a typed value. Used for read-only typed
  /// configs (e.g. `.syncpackrc.yaml`). Distinct from `read_yaml_file`
  /// which carries the raw text + patch queue used for format-preserving
  /// writes — typed reads do not need that machinery.
  fn read_yaml_typed<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>>;
  /// Write raw bytes to disk, creating any missing parent directories.
  /// Used by callers that don't need the `File<V>` envelope.
  fn write_bytes(&self, filepath: &Path, bytes: &[u8]) -> Result<(), DiskIoError>;
  /// Write a JSON file to disk
  fn write_json_file<V: serde::ser::Serialize>(&self, file: &File<V>) -> Result<(), DiskIoError>;
  /// Find every `package.json` under `root` that matches `patterns`,
  /// honouring `.gitignore` and skipping `node_modules`/`.git`. Patterns
  /// use Override semantics: bare globs include, `!`-prefixed globs
  /// exclude. `*` matches a single path segment; `**` spans separators.
  fn find_package_jsons(&self, root: &Path, patterns: &[String]) -> Vec<PathBuf>;
  /// The directories directly inside `dir` which have something in them,
  /// leaving out hidden, ignored and `node_modules` directories. None by
  /// default, for implementations which have no directories.
  fn find_child_dirs(&self, _dir: &Path) -> Vec<PathBuf> {
    Vec::new()
  }
  /// `find_package_jsons`, then read and parse each file found other than
  /// `except`. A file which cannot be read or parsed is not logged: its
  /// outcome is returned for the caller to log.
  ///
  /// By default the files are found and then read. An implementation may
  /// read files while it is still finding others, so long as what it
  /// returns is the same.
  fn find_and_read_package_jsons(&self, root: &Path, patterns: &[String], except: Option<&Path>) -> FoundPackageJsons
  where
    Self: Sized,
  {
    let paths = self.find_package_jsons(root, patterns);
    let reads = read_package_jsons(self, &paths, except);
    FoundPackageJsons { paths, reads }
  }
}

#[derive(Debug)]
pub struct LiveDiskIo {}

impl LiveDiskIo {
  pub fn new() -> Self {
    Self {}
  }
}

impl DiskIo for LiveDiskIo {
  fn find_child_dirs(&self, dir: &Path) -> Vec<PathBuf> {
    let children = |dir: &Path| {
      ignore::WalkBuilder::new(dir)
        .require_git(false)
        .max_depth(Some(1))
        .filter_entry(|entry| entry.file_name() != "node_modules")
        .sort_by_file_name(Ord::cmp)
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.depth() == 1)
        .map(ignore::DirEntry::into_path)
    };
    children(dir)
      .filter(|path| path.is_dir() && children(path).next().is_some())
      .collect()
  }

  fn exec_node_command(&self, current_dir: &Path, args: &[&str]) -> Result<String, NodeJsError> {
    nodejs::run(current_dir, args)
  }

  fn path_exists(&self, filepath: &Path) -> bool {
    filepath.exists()
  }

  fn is_file(&self, filepath: &Path) -> bool {
    filepath.is_file()
  }

  fn canonicalize(&self, filepath: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(filepath)
  }

  fn read_bytes(&self, filepath: &Path) -> Option<Result<Vec<u8>, DiskIoError>> {
    Some(filepath)
      .filter(|f| self.path_exists(f))
      .map(|filepath| fs::read(filepath).map_err(DiskIoError::FileRead))
  }

  fn read_textfile(&self, filepath: &Path) -> Option<Result<File<String>, DiskIoError>> {
    Some(filepath).filter(|f| self.path_exists(f)).map(|filepath| {
      fs::read_to_string(filepath).map_err(DiskIoError::FileRead).map(|raw| File {
        filepath: filepath.to_path_buf(),
        formatting: detect_formatting(&raw),
        contents: raw,
        dirty: false,
      })
    })
  }

  fn read_json_file<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>> {
    self
      .read_textfile(filepath)
      .map(|res| res.and_then(|file| parse_text_file(file).map_err(DiskIoError::JsonParse)))
  }

  fn read_yaml_file(&self, filepath: &Path) -> Option<Result<YamlFile, DiskIoError>> {
    self
      .read_textfile(filepath)
      .map(|res| res.and_then(|file| parse_yaml_file_strict(file.contents, file.filepath)))
  }

  fn read_yaml_typed<V: serde::de::DeserializeOwned>(&self, filepath: &Path) -> Option<Result<File<V>, DiskIoError>> {
    self.read_textfile(filepath).map(|res| {
      res.and_then(|file| {
        yaml_serde::from_str::<V>(&file.contents)
          .map_err(DiskIoError::YamlParse)
          .map(|parsed| File {
            filepath: file.filepath,
            formatting: detect_formatting(&file.contents),
            contents: parsed,
            dirty: false,
          })
      })
    })
  }

  fn write_bytes(&self, filepath: &Path, bytes: &[u8]) -> Result<(), DiskIoError> {
    ensure_parent_dir(filepath)?;
    fs::write(filepath, bytes).map_err(DiskIoError::FileWrite)
  }

  fn write_json_file<V: serde::ser::Serialize>(&self, file: &File<V>) -> Result<(), DiskIoError> {
    let pretty_bytes = get_pretty_json_bytes(file)?;
    ensure_parent_dir(&file.filepath)?;
    fs::write(&file.filepath, &pretty_bytes).map_err(DiskIoError::FileWrite)
  }

  fn find_package_jsons(&self, root: &Path, patterns: &[String]) -> Vec<PathBuf> {
    walk::find_package_jsons(root, patterns)
  }

  fn find_and_read_package_jsons(&self, root: &Path, patterns: &[String], except: Option<&Path>) -> FoundPackageJsons {
    walk::find_and_read_package_jsons(self, root, patterns, except)
  }
}

pub(super) fn ensure_parent_dir(filepath: &Path) -> Result<(), DiskIoError> {
  let Some(parent) = filepath.parent() else { return Ok(()) };
  if parent.as_os_str().is_empty() || parent.exists() {
    return Ok(());
  }
  fs::create_dir_all(parent).map_err(DiskIoError::FileWrite)
}
