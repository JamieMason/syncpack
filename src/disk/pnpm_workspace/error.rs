use {
  crate::{disk::DiskIoError, registry::release_age::exclude::escape_control_chars},
  std::{error::Error, fmt},
};

/// Why the `include` of pnpm-workspace.yaml, or a file it includes, cannot be
/// loaded. Never quotes the content of a file, which may hold a token, and
/// escapes control characters in every text it quotes.
#[derive(Debug)]
pub enum PnpmWorkspaceError {
  IndexNotAMapping,
  InvalidSource { spec: String },
  InvalidLocalPath { spec: String, reason: &'static str },
  InvalidDelegation { spec: String },
  InvalidSelector { spec: String, selector: String },
  RepeatedSelector { spec: String, selector: String },
  UnrestrictedPackage { name: String },
  ForbiddenPackageSetting { name: String, setting: String },
  UndeclaredConfigDependency { name: String },
  ConfigDependencyNotInstalled { name: String },
  ParseRoot { problem: String },
  ReadFragment { spec: String, source: DiskIoError },
  NotAFile { spec: String },
  ParseFragment { spec: String, problem: String },
  FragmentNotAMapping { spec: String },
  NestedInclude { spec: String },
  IncludesRoot { spec: String },
  DuplicateSource { spec: String, other: String },
  ReadPackage { name: String, source: DiskIoError },
  MissingPackageEntry { name: String },
  InvalidPackageEntry { name: String, entry: String, reason: &'static str },
  DuplicateSetting { setting: String, first: String, second: String },
  SettingNotDelegated { setting: String, spec: String },
  DefaultCatalogDefinedTwice { file: String },
}

impl PnpmWorkspaceError {
  /// The code pnpm fails with for the same problem
  pub fn code(&self) -> &'static str {
    match self {
      Self::ReadPackage { .. } | Self::MissingPackageEntry { .. } | Self::InvalidPackageEntry { .. } => {
        "ERR_PNPM_INVALID_CONFIG_DEPENDENCY_ENTRY"
      }
      Self::ConfigDependencyNotInstalled { .. } => "ERR_PNPM_CONFIG_DEPENDENCY_SETTINGS_UNAVAILABLE",
      Self::DuplicateSetting { .. } => "ERR_PNPM_DUPLICATE_SETTING",
      Self::SettingNotDelegated { .. } => "ERR_PNPM_SETTING_NOT_DELEGATED",
      Self::DefaultCatalogDefinedTwice { .. } => "ERR_PNPM_INVALID_CATALOGS_CONFIGURATION",
      _ => "ERR_PNPM_INVALID_WORKSPACE_INCLUDE",
    }
  }

  fn description(&self) -> String {
    match self {
      Self::IndexNotAMapping => r#""include" in pnpm-workspace.yaml must map each source to a list of settings or "*""#.to_string(),
      Self::InvalidSource { spec } => {
        format!(r#"The include source "{spec}" is neither a relative path starting with "./" or "../" nor a config dependency name"#)
      }
      Self::InvalidLocalPath { spec, reason } => format!(r#"The include source "{spec}" is not a valid file path: {reason}"#),
      Self::InvalidDelegation { spec } => format!(r#"The include source "{spec}" must be delegated a list of settings or "*""#),
      Self::InvalidSelector { spec, selector } => format!(
        r#""{selector}" in the settings delegated to "{spec}" is not a setting name; nested selectors are supported only as "catalogs.<name>""#
      ),
      Self::RepeatedSelector { spec, selector } => {
        format!(r#""{selector}" is listed more than once in the settings delegated to "{spec}""#)
      }
      Self::UnrestrictedPackage { name } => format!(r#"The config dependency "{name}" must be delegated a list of settings, not "*""#),
      Self::ForbiddenPackageSetting { name, setting } => format!(r#""{setting}" cannot be delegated to the config dependency "{name}""#),
      Self::UndeclaredConfigDependency { name } => format!(r#"The include source "{name}" is not declared in configDependencies"#),
      Self::ConfigDependencyNotInstalled { name } => format!(
        r#"The settings of the config dependency "{name}" cannot be loaded because it is not installed in node_modules/.pnpm-config/{name}; run pnpm install"#
      ),
      Self::ParseRoot { problem } => format!("Failed to parse pnpm-workspace.yaml: {problem}"),
      Self::ReadFragment { spec, .. } => format!(r#"Failed to read the included file "{spec}": "#),
      Self::NotAFile { spec } => format!(r#"The included path "{spec}" is not a file"#),
      Self::ParseFragment { spec, problem } => format!(r#"Failed to parse the included file "{spec}": {problem}"#),
      Self::FragmentNotAMapping { spec } => format!(r#"The included file "{spec}" must contain a mapping of settings"#),
      Self::NestedInclude { spec } => {
        format!(r#"The included file "{spec}" defines "include"; only pnpm-workspace.yaml can include files"#)
      }
      Self::IncludesRoot { spec } => format!(r#"The include source "{spec}" is pnpm-workspace.yaml itself"#),
      Self::DuplicateSource { spec, other } => format!(r#"The include sources "{other}" and "{spec}" name the same file"#),
      Self::ReadPackage { name, .. } => format!(r#"Failed to read the config dependency "{name}": "#),
      Self::MissingPackageEntry { name } => {
        format!(r#"The config dependency "{name}" is included in pnpm-workspace.yaml but its package.json does not declare "pnpm.config""#)
      }
      Self::InvalidPackageEntry { name, entry, reason } => {
        format!(r#"The config entry {entry:?} of the config dependency "{name}" is invalid: {reason}"#)
      }
      Self::DuplicateSetting { setting, first, second } => {
        format!(r#"{setting:?} is {first} but is also {second}; each setting can have one owner only"#)
      }
      Self::SettingNotDelegated { setting, spec } => format!(r#"{setting:?} is defined in {spec}, which is not delegated that setting"#),
      Self::DefaultCatalogDefinedTwice { file } => {
        format!("{file} defines the default catalog twice, as `catalog` and `catalogs.default`; use one or the other")
      }
    }
  }

  fn io_source(&self) -> Option<&DiskIoError> {
    match self {
      Self::ReadFragment { source, .. } | Self::ReadPackage { source, .. } => Some(source),
      _ => None,
    }
  }
}

impl fmt::Display for PnpmWorkspaceError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}: {}", self.code(), escape_control_chars(&self.description()))?;
    // the OS text of an io error is laid out with deliberate line breaks
    self.io_source().map_or(Ok(()), |source| write!(f, "{source}"))
  }
}

impl Error for PnpmWorkspaceError {}
