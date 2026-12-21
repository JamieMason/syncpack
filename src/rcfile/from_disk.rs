use {
  crate::{
    cli::Cli,
    disk::{DetectedFormatting, Disk, DiskIo, DiskIoError, File, NodeJsError, detect_formatting},
    errors::UnsupportedConfigErrors,
    rcfile::{
      RawRcfile, Rcfile,
      from_disk::javascript::{JsResult, get_javascript_contents},
    },
  },
  log::debug,
  std::{path::Path, time::Instant},
  thiserror::Error,
};

#[path = "javascript.rs"]
mod javascript;

#[cfg(test)]
#[path = "from_disk_test.rs"]
mod from_disk_test;

#[derive(Debug, Error)]
pub enum JsRcfileError {
  #[error(transparent)]
  DiskIoError(DiskIoError),
  #[error(
    "Node.js threw when trying to import() your config file:\n\n{}",
    thrown(import_error, require_error)
  )]
  ImportError { import_error: String, require_error: String },
  #[error("Config file failed validation:\n\n{0}")]
  InvalidConfig(#[from] serde_json::Error),
  #[error(transparent)]
  NodeJsError(NodeJsError),
}

/// What `import()` and `require()` threw, once only when they threw the same
/// error: their stack traces differ, so only their first lines are compared.
fn thrown(import_error: &str, require_error: &str) -> String {
  if import_error.lines().next() == require_error.lines().next() {
    import_error.to_string()
  } else {
    format!("{import_error}\n\n{require_error}")
  }
}

#[derive(Debug, Error)]
pub enum RcfileError {
  #[error("Could not load config from {config}:\n\n{error}")]
  InConfig { config: String, error: Box<RcfileError> },
  #[error("file not found")]
  ConfigFileNotFound,
  #[error(
    "not a config file: give the path of a .syncpackrc file, or of a file with an extension such as .json, .yaml, .yml, .js, .ts, .mjs or .cjs"
  )]
  NotAConfigFile,
  #[error(transparent)]
  DiskIoError(DiskIoError),
  #[error(transparent)]
  JsRcfileError(JsRcfileError),
  #[error(transparent)]
  UnsupportedConfig(UnsupportedConfigErrors),
}

/// Where a config was found, and what was read from there.
type Loaded = (String, Result<File<RawRcfile>, RcfileError>);

/// The files a config is looked for in when none is named on the CLI, in the
/// order they are tried.
const CANDIDATE_FILES: [&str; 12] = [
  ".syncpackrc",
  ".syncpackrc.json",
  ".syncpackrc.yaml",
  ".syncpackrc.yml",
  ".syncpackrc.js",
  ".syncpackrc.ts",
  ".syncpackrc.mjs",
  ".syncpackrc.cjs",
  "syncpack.config.js",
  "syncpack.config.ts",
  "syncpack.config.mjs",
  "syncpack.config.cjs",
];

impl Rcfile {
  pub fn from_disk<T: DiskIo>(disk: &Disk, io: &T, cli: &Cli) -> Result<File<Rcfile>, RcfileError> {
    let start = Instant::now();
    let finder = Finder { disk, io, cli };
    let rcfile = match finder.find() {
      Some((config, result)) => result.and_then(validate).map_err(|error| in_config(&config, error)),
      None => {
        debug!("No config file found, using defaults");
        Ok(default_rcfile(disk))
      }
    };
    debug!("Config discovery completed in {:?}", start.elapsed());
    rcfile
  }
}

/// Looks for the config in each place it can be, and reads the first found.
struct Finder<'a, T: DiskIo> {
  disk: &'a Disk,
  io: &'a T,
  cli: &'a Cli,
}

impl<T: DiskIo> Finder<'_, T> {
  fn find(&self) -> Option<Loaded> {
    self
      .named_on_cli()
      .or_else(|| self.in_candidate_files())
      .or_else(|| self.in_package_json())
  }

  fn named_on_cli(&self) -> Option<Loaded> {
    let config_path = self.cli.config_path.as_ref()?;
    debug!("Using config file from CLI option: {config_path:?}");
    if !self.io.path_exists(config_path) {
      return Some((self.name_of(config_path), Err(RcfileError::ConfigFileNotFound)));
    }
    self
      .read_any(config_path)
      .or_else(|| Some((self.name_of(config_path), Err(RcfileError::NotAConfigFile))))
  }

  fn in_candidate_files(&self) -> Option<Loaded> {
    CANDIDATE_FILES
      .iter()
      .find_map(|file_name| self.read_any(&self.disk.cwd.join(file_name)))
  }

  fn read_any(&self, filepath: &Path) -> Option<Loaded> {
    if filepath.file_name().is_some_and(|name| name == ".syncpackrc") {
      return self.read_json(filepath);
    }
    filepath.extension().and_then(|ext| ext.to_str()).and_then(|ext| match ext {
      "syncpackrc" | "json" => self.read_json(filepath),
      "yaml" | "yml" => self.read_yaml(filepath),
      "js" | "cjs" | "mjs" | "ts" | "cts" | "mts" => self.read_javascript(filepath),
      _ => self.read_json(filepath),
    })
  }

  fn read_json(&self, filepath: &Path) -> Option<Loaded> {
    self
      .io
      .read_json_file::<RawRcfile>(filepath)
      .map(|res| (self.name_of(filepath), res.map_err(RcfileError::DiskIoError)))
  }

  fn read_yaml(&self, filepath: &Path) -> Option<Loaded> {
    self
      .io
      .read_yaml_typed::<RawRcfile>(filepath)
      .map(|res| (self.name_of(filepath), res.map_err(RcfileError::DiskIoError)))
  }

  fn read_javascript(&self, filepath: &Path) -> Option<Loaded> {
    if !self.io.path_exists(filepath) {
      return None;
    }
    let result = run_javascript_config(self.io, &self.disk.cwd, filepath).map_err(RcfileError::JsRcfileError);
    Some((self.name_of(filepath), result))
  }

  fn in_package_json(&self) -> Option<Loaded> {
    let file = self.disk.package_json_root()?;
    let found = |property: &str, pointer: &str| {
      file.contents.pointer(pointer).map(|value| {
        debug!("Found .{property} property in package.json");
        (
          format!("the {property} property of {}", self.name_of(&file.filepath)),
          value.clone(),
        )
      })
    };
    let (name, value) = found("syncpack", "/syncpack").or_else(|| found("config.syncpack", "/config/syncpack"))?;
    let result = serde_json::from_value::<RawRcfile>(value)
      .map_err(DiskIoError::JsonParse)
      .map_err(RcfileError::DiskIoError)
      .map(|contents| File {
        filepath: file.filepath.clone(),
        formatting: file.formatting.clone(),
        contents,
        dirty: false,
      });
    Some((name, result))
  }

  fn name_of(&self, filepath: &Path) -> String {
    name_of(&self.disk.cwd, filepath)
  }
}

/// How a config file is named in messages: relative to the project.
pub fn name_of(cwd: &Path, filepath: &Path) -> String {
  filepath.strip_prefix(cwd).unwrap_or(filepath).to_string_lossy().to_string()
}

/// Load a JavaScript or TypeScript config by running it in Node.js and
/// reading back the JSON it prints.
fn run_javascript_config<T: DiskIo>(io: &T, cwd: &Path, filepath: &Path) -> Result<File<RawRcfile>, JsRcfileError> {
  let nodejs_script = get_javascript_contents(filepath);
  let is_typescript = filepath.to_string_lossy().ends_with("ts");
  let mut args = vec![];
  if is_typescript {
    args.push("--experimental-strip-types");
  }
  args.push("--eval");
  args.push(&nodejs_script);
  let stdout = io.exec_node_command(cwd, &args).map_err(JsRcfileError::NodeJsError)?;
  debug!("Raw output from {:?}: {}", filepath, stdout.trim());
  match parse_json::<JsResult>(&stdout)? {
    JsResult::Success { value } => parse_json::<RawRcfile>(&value).map(|contents| File {
      filepath: filepath.to_path_buf(),
      formatting: detect_formatting(&value),
      contents,
      dirty: false,
    }),
    JsResult::Error {
      import_error,
      require_error,
    } => Err(JsRcfileError::ImportError {
      import_error,
      require_error,
    }),
  }
}

fn parse_json<V: serde::de::DeserializeOwned>(text: &str) -> Result<V, JsRcfileError> {
  serde_json::from_str::<V>(text)
    .map_err(DiskIoError::JsonParse)
    .map_err(JsRcfileError::DiskIoError)
}

/// Reject unsupported config, then turn what was read into an `Rcfile`.
fn validate(file: File<RawRcfile>) -> Result<File<Rcfile>, RcfileError> {
  // @TODO: See if this can be done whenever serde deserializes a RawRcfile
  let raw_rcfile = file.contents;
  raw_rcfile
    .validate_unknown_fields()
    .map_err(|config_errors| RcfileError::UnsupportedConfig(UnsupportedConfigErrors(config_errors)))?;
  let rcfile =
    Rcfile::try_from(raw_rcfile).map_err(|config_error| RcfileError::UnsupportedConfig(UnsupportedConfigErrors(vec![config_error])))?;
  Ok(File {
    filepath: file.filepath,
    formatting: file.formatting,
    contents: rcfile,
    dirty: false,
  })
}

/// Name the config an error came from.
fn in_config(config: &str, error: RcfileError) -> RcfileError {
  RcfileError::InConfig {
    config: config.to_string(),
    error: Box::new(error),
  }
}

/// The config used when the project has none.
fn default_rcfile(disk: &Disk) -> File<Rcfile> {
  File {
    filepath: disk.cwd.join(".syncpackrc"),
    formatting: DetectedFormatting::default(),
    contents: Rcfile::default(),
    dirty: false,
  }
}
