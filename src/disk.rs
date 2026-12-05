//! The files of a project: finding, reading, editing and writing them.
//!
//! - `Disk` (this file) owns every file which syncpack can write.
//! - `io` is the only place which reaches outside the process: the `DiskIo` trait and the real file system behind it.
//! - `walk` finds the package.json files; `walk_scope` tells it which directories to leave alone.
//! - `package_json` and `yaml` read, edit and write the two kinds of file.
//! - `file` is a file held in memory, `nodejs` runs Node.js for JavaScript config files, `package_manager` tells which one a project uses
//!   and `error` is what can go wrong.

use {
  crate::{
    errors::{WriteError, WriteErrors},
    logger,
  },
  std::path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "disk_test.rs"]
mod disk_test;
mod error;
mod file;
mod io;
mod nodejs;
mod package_json;
mod package_manager;
mod walk;
mod walk_scope;
mod yaml;

pub use {error::*, file::*, io::*, package_json::*, package_manager::*, yaml::*};

/// The owner of all writable files in the workspace
#[derive(Debug)]
pub struct Disk {
  pub cwd: PathBuf,
  pub lerna_json: Option<File<serde_json::Value>>,
  /// Includes the root; `package_json_root_idx` points at it.
  pub package_json_files: Vec<File<serde_json::Value>>,
  pub package_json_root_idx: Option<usize>,
  pub package_manager: Option<PackageManager>,
  pub pnpm_workspace: Option<YamlFile>,
}

impl Disk {
  pub fn from_workspace<T: DiskIo>(io: &T, directory: &Path) -> Result<Self, DiskIoError> {
    let lerna_json = io.read_json_file(&directory.join("lerna.json"));
    let package_json_root_file = io.read_json_file(&directory.join("package.json"));
    let package_manager = Some(PackageManager::detect(io, directory));
    let pnpm_workspace = if let Some(PackageManager::Pnpm) = package_manager {
      io.read_yaml_file(&directory.join("pnpm-workspace.yaml")).transpose()?
    } else {
      None
    };

    let mut package_json_files = Vec::new();
    let mut package_json_root_idx = None;
    if let Some(Ok(root_file)) = package_json_root_file {
      package_json_root_idx = Some(package_json_files.len());
      package_json_files.push(root_file);
    }

    Ok(Self {
      cwd: directory.to_path_buf(),
      lerna_json: lerna_json.and_then(Result::ok),
      package_json_files,
      package_json_root_idx,
      package_manager,
      pnpm_workspace,
    })
  }

  /// Borrow the root package.json if one was loaded.
  pub fn package_json_root(&self) -> Option<&File<serde_json::Value>> {
    self.package_json_root_idx.and_then(|i| self.package_json_files.get(i))
  }

  /// Write every dirty package.json and the pnpm workspace yaml, if any.
  /// A failed write does not stop the others; `Err` lists every file which
  /// could not be written.
  pub fn write_dirty<D: DiskIo>(&mut self, io: &D, indent: Option<&str>) -> Result<(), WriteErrors> {
    let json_errors = self.package_json_files.iter_mut().filter_map(|file| {
      write_json_file(file, io, indent).err().map(|error| WriteError {
        path: file.filepath.clone(),
        error,
      })
    });
    let yaml_errors = self.pnpm_workspace.iter_mut().filter_map(|yaml| {
      write_yaml_file(yaml, io, indent).err().map(|error| WriteError {
        path: yaml.filepath.clone(),
        error,
      })
    });
    let errors: Vec<WriteError> = json_errors.chain(yaml_errors).collect();
    if errors.is_empty() { Ok(()) } else { Err(WriteErrors(errors)) }
  }

  /// Find the package.json files matching the source `patterns`, and read
  /// and parse each one other than the root's, which is already loaded.
  /// Pass the `reads` of the result to `add_package_files`, which logs any
  /// which could not be read.
  pub fn find_package_files<T: DiskIo>(&self, io: &T, patterns: &[String]) -> FoundPackageJsons {
    let root_filepath = self.package_json_root().map(|file| file.filepath.as_path());
    let found = io.find_and_read_package_jsons(&self.cwd, patterns, root_filepath);
    // What the threads which walked and read logged, in a fixed order
    logger::print_worker_lines();
    found
  }

  /// Read every package.json named in `paths`. Skips a path that equals the
  /// root's filepath so the root is not parsed twice. Successfully parsed
  /// files are appended to `package_json_files`. Failures are logged and
  /// skipped.
  #[cfg(test)]
  pub fn load_package_files<T: DiskIo>(&mut self, io: &T, paths: &[PathBuf]) {
    let reads = self.read_package_files(io, paths);
    self.add_package_files(reads);
  }

  /// The reading half of `load_package_files`: read and parse every
  /// package.json named in `paths` except the root's, without logging and
  /// without changing `self`. Pass the result to `add_package_files`.
  #[cfg(test)]
  pub fn read_package_files<T: DiskIo>(&self, io: &T, paths: &[PathBuf]) -> Vec<PackageJsonRead> {
    let root_filepath = self.package_json_root().map(|file| file.filepath.as_path());
    read_package_jsons(io, paths, root_filepath)
  }

  /// Append each parsed file and log each failure, in the order the files
  /// were found.
  pub fn add_package_files(&mut self, reads: Vec<PackageJsonRead>) {
    for read in reads {
      match read {
        PackageJsonRead::Parsed(file) => self.package_json_files.push(file),
        PackageJsonRead::InvalidJson { path, error } => log_invalid_json(&path, &error),
        PackageJsonRead::ReadError(err) => log::error!("{err}"),
        PackageJsonRead::Missing { path } => log::error!("package.json not readable at {}", path.to_str().unwrap_or("unknown")),
      }
    }
  }
}
