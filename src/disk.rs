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
    parallel::par_map_on,
  },
  serde_json::Value as JsonValue,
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
mod pnpm_workspace;
mod walk;
mod walk_scope;
mod yaml;

pub use {
  error::*,
  file::*,
  io::*,
  package_json::*,
  package_manager::*,
  pnpm_workspace::{
    PnpmFileId, PnpmWorkspace, PnpmWorkspaceError, reads_in_root_terms,
    rebase::{names_one_place, path_as_written_in, rebase_override_specifier},
    root_form_of,
  },
  yaml::*,
};

/// The owner of all writable files in the workspace
#[derive(Debug)]
pub struct Disk {
  pub cwd: PathBuf,
  pub lerna_json: Option<File<serde_json::Value>>,
  /// Includes the root; `package_json_root_idx` points at it.
  pub package_json_files: Vec<File<serde_json::Value>>,
  pub package_json_root_idx: Option<usize>,
  pub package_manager: Option<PackageManager>,
  pub pnpm_workspace: Option<PnpmWorkspace>,
  pub yarn_flavour: Option<YarnFlavour>,
  /// Only the root `.yarnrc.yml` of a Yarn project, not those of parent or home directories.
  pub yarnrc: Option<YamlFile>,
}

impl Disk {
  pub fn from_workspace<T: DiskIo>(io: &T, directory: &Path) -> Result<Self, DiskLoadError> {
    let lerna_json = io.read_json_file(&directory.join("lerna.json"));
    let package_json_root_file = io.read_json_file(&directory.join("package.json"));
    let root_contents = package_json_root_file
      .as_ref()
      .and_then(|read| read.as_ref().ok())
      .map(|file| &file.contents);
    let package_manager = Some(PackageManager::detect(io, directory, root_contents));
    let pnpm_workspace = if let Some(PackageManager::Pnpm) = package_manager {
      read_pnpm_workspace(io, directory)?
    } else {
      None
    };
    let yarn_flavour = (package_manager == Some(PackageManager::Yarn)).then(|| YarnFlavour::detect(io, directory, root_contents));
    let yarnrc = if let Some(PackageManager::Yarn) = package_manager {
      read_yarnrc(io, directory)?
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
      yarn_flavour,
      yarnrc,
    })
  }

  /// Borrow the root package.json if one was loaded.
  pub fn package_json_root(&self) -> Option<&File<serde_json::Value>> {
    self.package_json_root_idx.and_then(|i| self.package_json_files.get(i))
  }

  /// Write every dirty yaml file, then every dirty package.json. A failed
  /// package.json write does not stop the others; `Err` lists every file
  /// which could not be written. A yaml file which cannot be rendered or
  /// written stops every package.json write, as they may point at its
  /// catalogs.
  pub fn write_dirty<D: DiskIo>(&mut self, io: &D, indent: Option<&str>) -> Result<(), WriteErrors> {
    let pnpm_files = self.pnpm_workspace.iter_mut().flat_map(|workspace| workspace.writable_files_mut());
    let rendered = render_dirty_yaml_files(pnpm_files.chain(self.yarnrc.as_mut())).map_err(|error| WriteErrors(vec![error]))?;
    let yaml_errors = Self::write_dirty_yaml_files(rendered, io, indent);
    if !yaml_errors.is_empty() {
      return Err(WriteErrors(yaml_errors));
    }
    let errors = Self::write_dirty_package_jsons(&mut self.package_json_files, io, indent);
    if errors.is_empty() { Ok(()) } else { Err(WriteErrors(errors)) }
  }

  /// Write every dirty package.json and return the files which could not be
  /// written, in file order.
  ///
  /// Serialising and writing one package.json has nothing to do with any
  /// other, so the dirty ones are written on several threads.
  fn write_dirty_package_jsons<D: DiskIo>(package_json_files: &mut [File<JsonValue>], io: &D, indent: Option<&str>) -> Vec<WriteError> {
    let dirty_files: Vec<&File<JsonValue>> = package_json_files.iter().filter(|file| file.dirty).collect();
    let results = par_map_on(WRITE_THREADS, &dirty_files, MIN_FILES_PER_THREAD, |file| {
      send_json_file(file, io, indent)
    });
    let mut errors: Vec<WriteError> = Vec::new();
    for (file, result) in package_json_files.iter_mut().filter(|file| file.dirty).zip(results) {
      match result {
        Ok(()) => file.dirty = false,
        Err(error) => errors.push(WriteError {
          path: file.filepath.clone(),
          error,
        }),
      }
    }
    errors
  }

  /// Write each rendered yaml file and return the files which could not be written.
  fn write_dirty_yaml_files<D: DiskIo>(rendered: Vec<(&mut YamlFile, Vec<u8>)>, io: &D, indent: Option<&str>) -> Vec<WriteError> {
    rendered
      .into_iter()
      .filter_map(|(yaml, bytes)| {
        write_rendered_yaml_file(yaml, io, indent, &bytes).err().map(|error| WriteError {
          path: yaml.filepath.clone(),
          error,
        })
      })
      .collect()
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

/// pnpm-workspace.yaml and every file its `include` names, if there is one
fn read_pnpm_workspace<T: DiskIo>(io: &T, directory: &Path) -> Result<Option<PnpmWorkspace>, DiskLoadError> {
  io.read_pnpm_yaml_file(&directory.join("pnpm-workspace.yaml"))
    .transpose()?
    .map(|root| PnpmWorkspace::load(io, root))
    .transpose()
    .map_err(DiskLoadError::from)
}

/// The root `.yarnrc.yml`, if there is one, once its catalogs are known to be
/// readable.
fn read_yarnrc<T: DiskIo>(io: &T, directory: &Path) -> Result<Option<YamlFile>, DiskIoError> {
  io.read_yaml_file(&directory.join(".yarnrc.yml"))
    .transpose()
    .map_err(yarnrc_unreadable)
    .and_then(|yarnrc| yarnrc.map(|file| yarn_catalogs_view(&file).map(|_| file)).transpose())
}

/// Names the file but never quotes it, as yaml errors quote keys and values
/// and the file may hold a token.
fn yarnrc_unreadable(error: DiskIoError) -> DiskIoError {
  match error {
    DiskIoError::YamlParse(error) => DiskIoError::YarnrcUnreadable {
      problem: ".yarnrc.yml is not valid YAML".to_string(),
      at: location(&error),
    },
    DiskIoError::FileRead(error) if error.kind() == std::io::ErrorKind::InvalidData => DiskIoError::YarnrcUnreadable {
      problem: ".yarnrc.yml is not valid UTF-8".to_string(),
      at: String::new(),
    },
    DiskIoError::FileRead(error) => DiskIoError::YarnrcUnreadable {
      problem: format!(".yarnrc.yml could not be read: {error}"),
      at: String::new(),
    },
    other => other,
  }
}

fn render_dirty_yaml_files<'a>(yaml_files: impl Iterator<Item = &'a mut YamlFile>) -> Result<Vec<(&'a mut YamlFile, Vec<u8>)>, WriteError> {
  yaml_files
    .filter(|yaml| yaml.dirty)
    .map(|yaml| {
      render_yaml_bytes(yaml)
        .map_err(|error| WriteError {
          path: yaml.filepath.clone(),
          error,
        })
        .map(|bytes| (yaml, bytes))
    })
    .collect()
}

/// Threads used to write files. Writing is held back by the file system:
/// measured on 1,320 files, 4 threads were 22% faster than 1 and 11% faster
/// than 8.
const WRITE_THREADS: usize = 4;
