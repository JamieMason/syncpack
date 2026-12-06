use {
  crate::{
    cli::Cli,
    disk::{DetectedFormatting, Disk, DiskIo, DiskIoError, File, NodeJsError, detect_formatting, json_view},
    errors::UnsupportedConfigErrors,
    rcfile::{
      DEFAULT_MINIMUM_RELEASE_AGE, RawRcfile, Rcfile,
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

impl Rcfile {
  pub fn from_disk<T: DiskIo>(disk: &Disk, io: &T, cli: &Cli) -> Result<File<Rcfile>, RcfileError> {
    let start = Instant::now();

    let name_of = |filepath: &Path| filepath.strip_prefix(&disk.cwd).unwrap_or(filepath).to_string_lossy().to_string();

    let from_json_path = |filepath: &Path| -> Option<Loaded> {
      io.read_json_file::<RawRcfile>(filepath)
        .map(|res| (name_of(filepath), res.map_err(RcfileError::DiskIoError)))
    };

    let from_yaml_path = |filepath: &Path| -> Option<Loaded> {
      io.read_yaml_typed::<RawRcfile>(filepath)
        .map(|res| (name_of(filepath), res.map_err(RcfileError::DiskIoError)))
    };

    let from_javascript_path = |filepath: &Path| -> Option<Loaded> {
      Some(filepath).filter(|filepath| io.path_exists(filepath)).map(|filepath| {
        let nodejs_script = get_javascript_contents(filepath);
        let is_typescript = filepath.to_string_lossy().ends_with("ts");
        let mut args = vec![];

        if is_typescript {
          args.push("--experimental-strip-types");
        }

        args.push("--eval");
        args.push(&nodejs_script);

        let result = io
          .exec_node_command(&disk.cwd, &args)
          .map_err(JsRcfileError::NodeJsError)
          .inspect(|stdout| {
            debug!("Raw output from {:?}: {}", filepath, stdout.trim());
          })
          .and_then(|stdout| {
            serde_json::from_str::<JsResult>(&stdout)
              .map_err(DiskIoError::JsonParse)
              .map_err(JsRcfileError::DiskIoError)
          })
          .and_then(|js_result| match js_result {
            JsResult::Success { value } => serde_json::from_str::<RawRcfile>(&value)
              .map_err(DiskIoError::JsonParse)
              .map_err(JsRcfileError::DiskIoError)
              .map(|contents| File {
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
          })
          .map_err(RcfileError::JsRcfileError);
        (name_of(filepath), result)
      })
    };

    let from_any_path = |filepath: &Path| -> Option<Loaded> {
      if filepath.file_name().is_some_and(|name| name == ".syncpackrc") {
        return from_json_path(filepath);
      }
      filepath.extension().and_then(|ext| ext.to_str()).and_then(|ext| match ext {
        "syncpackrc" | "json" => from_json_path(filepath),
        "yaml" | "yml" => from_yaml_path(filepath),
        "js" | "cjs" | "mjs" | "ts" | "cts" | "mts" => from_javascript_path(filepath),
        _ => from_json_path(filepath),
      })
    };

    let from_cli_option = || -> Option<Loaded> {
      cli.config_path.as_ref().and_then(|config_path| {
        debug!("Using config file from CLI option: {config_path:?}");
        if !io.path_exists(config_path) {
          return Some((name_of(config_path), Err(RcfileError::ConfigFileNotFound)));
        }
        from_any_path(config_path).or_else(|| Some((name_of(config_path), Err(RcfileError::NotAConfigFile))))
      })
    };

    let from_package_json_config_property = || -> Option<Loaded> {
      disk.package_json_root().and_then(|file| {
        let found = |property: &str, pointer: &str| {
          file.contents.pointer(pointer).map(|value| {
            debug!("Found .{property} property in package.json");
            (format!("the {property} property of {}", name_of(&file.filepath)), value.clone())
          })
        };
        found("syncpack", "/syncpack")
          .or_else(|| found("config.syncpack", "/config/syncpack"))
          .map(|(name, value)| {
            let result = serde_json::from_value::<RawRcfile>(value)
              .map_err(DiskIoError::JsonParse)
              .map_err(RcfileError::DiskIoError)
              .map(|contents| File {
                filepath: file.filepath.clone(),
                formatting: file.formatting.clone(),
                contents,
                dirty: false,
              });
            (name, result)
          })
      })
    };

    let raw_rcfile = from_cli_option()
      .or_else(|| from_json_path(&disk.cwd.join(".syncpackrc")))
      .or_else(|| from_json_path(&disk.cwd.join(".syncpackrc.json")))
      .or_else(|| from_yaml_path(&disk.cwd.join(".syncpackrc.yaml")))
      .or_else(|| from_yaml_path(&disk.cwd.join(".syncpackrc.yml")))
      .or_else(|| from_javascript_path(&disk.cwd.join(".syncpackrc.js")))
      .or_else(|| from_javascript_path(&disk.cwd.join(".syncpackrc.ts")))
      .or_else(|| from_javascript_path(&disk.cwd.join(".syncpackrc.mjs")))
      .or_else(|| from_javascript_path(&disk.cwd.join(".syncpackrc.cjs")))
      .or_else(|| from_javascript_path(&disk.cwd.join("syncpack.config.js")))
      .or_else(|| from_javascript_path(&disk.cwd.join("syncpack.config.ts")))
      .or_else(|| from_javascript_path(&disk.cwd.join("syncpack.config.mjs")))
      .or_else(|| from_javascript_path(&disk.cwd.join("syncpack.config.cjs")))
      .or_else(from_package_json_config_property);

    if let Some((config, result)) = raw_rcfile {
      let in_config = |error: RcfileError| RcfileError::InConfig {
        config: config.clone(),
        error: Box::new(error),
      };
      let rcfile = result.map_err(in_config).and_then(|file| {
        // @TODO: See if this can be done whenever serde deserializes a RawRcfile
        let raw_rcfile = file.contents;
        raw_rcfile
          .validate_unknown_fields()
          .map_err(|config_errors| in_config(RcfileError::UnsupportedConfig(UnsupportedConfigErrors(config_errors))))?;
        let rcfile_minimum_release_age = raw_rcfile.minimum_release_age;
        let mut rcfile = Rcfile::try_from(raw_rcfile)
          .map_err(|config_error| in_config(RcfileError::UnsupportedConfig(UnsupportedConfigErrors(vec![config_error]))))?;
        rcfile.minimum_release_age = resolve_minimum_release_age(rcfile_minimum_release_age, disk);
        Ok(File {
          filepath: file.filepath,
          formatting: file.formatting,
          contents: rcfile,
          dirty: false,
        })
      });
      debug!("Config discovery completed in {:?}", start.elapsed());
      return rcfile;
    }

    debug!("No config file found, using defaults");
    let rcfile = Rcfile {
      minimum_release_age: resolve_minimum_release_age(None, disk),
      ..Rcfile::default()
    };
    debug!("Config discovery completed in {:?}", start.elapsed());
    Ok(File {
      filepath: disk.cwd.join(".syncpackrc"),
      formatting: DetectedFormatting::default(),
      contents: rcfile,
      dirty: false,
    })
  }
}

/// Resolve the effective `minimumReleaseAge` (in minutes). Precedence:
/// 1. value from the rcfile (any user-set value, including `0`)
/// 2. value from `pnpm-workspace.yaml`
/// 3. `DEFAULT_MINIMUM_RELEASE_AGE` (1 day)
pub(crate) fn resolve_minimum_release_age(rcfile_value: Option<u64>, disk: &Disk) -> u64 {
  if let Some(value) = rcfile_value {
    return value;
  }
  if let Some(yaml) = &disk.pnpm_workspace {
    let json = json_view(yaml);
    if let Some(value) = json.get("minimumReleaseAge").and_then(|v| v.as_u64()) {
      debug!("Using minimumReleaseAge={value} from pnpm-workspace.yaml");
      return value;
    }
  }
  DEFAULT_MINIMUM_RELEASE_AGE
}
