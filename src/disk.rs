//! The files of a project: finding, reading, editing and writing them.
//!
//! - `Disk` (this file) owns every file which syncpack can write.
//! - `io` is the only place which reaches outside the process: the `DiskIo` trait and the real file system behind it.
//! - `walk` finds the package.json files.
//! - `package_json` and `yaml` read, edit and write the two kinds of file.
//! - `file` is a file held in memory, `nodejs` runs Node.js for JavaScript config files, `package_manager` tells which one a project uses
//!   and `error` is what can go wrong.

use {
  crate::errors::{WriteError, WriteErrors},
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

  /// Read every package.json named in `paths`. Skips a path that equals the
  /// root's filepath so the root is not parsed twice. Successfully parsed
  /// files are appended to `package_json_files`. Failures are logged and
  /// skipped.
  pub fn load_package_files<T: DiskIo>(&mut self, io: &T, paths: &[PathBuf]) {
    let root_filepath = self.package_json_root().map(|f| f.filepath.clone());
    for path in paths {
      if root_filepath.as_ref() == Some(path) {
        continue;
      }
      match io.read_textfile(path) {
        Some(Ok(file)) => {
          if let Some(parsed) = parse_json_file(file.contents, file.filepath) {
            self.package_json_files.push(parsed);
          }
        }
        Some(Err(err)) => {
          log::error!("{err}");
        }
        None => {
          log::error!("package.json not readable at {}", path.to_str().unwrap_or("unknown"));
        }
      }
    }
  }
}
