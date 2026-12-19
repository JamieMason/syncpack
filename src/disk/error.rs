//! What can go wrong reading and writing files and running Node.js.

use {crate::disk::PnpmWorkspaceError, thiserror::Error};

#[derive(Debug, Error)]
pub enum NodeJsError {
  #[error("Node.js v22.6.0 or higher is needed for a TypeScript config file, try a JavaScript or JSON config file")]
  CannotStripTypes,
  #[error("Failed to run Node.js:\n\n{0}")]
  ExecutionFailed(#[source] std::io::Error),
  #[error("Node.js stdout contains invalid UTF-8:\n\n{0}")]
  InvalidUtf8(#[from] std::string::FromUtf8Error),
  #[error("Executing Node.js failed with stderr:\n\n{0}")]
  ProcessFailed(String),
}

#[derive(Debug, Error)]
pub enum DiskIoError {
  #[error("Failed to read file:\n\n{0}")]
  FileRead(#[source] std::io::Error),
  #[error("Failed to write file:\n\n{0}")]
  FileWrite(#[source] std::io::Error),
  #[error("Failed to parse JSON:\n\n{0}")]
  JsonParse(#[source] serde_json::Error),
  #[error("Failed to serialise JSON:\n\n{0}")]
  JsonSerialize(#[source] serde_json::Error),
  #[error("Failed to parse YAML:\n\n{0}")]
  YamlParse(#[source] yaml_serde::Error),
  #[error("Failed to serialise YAML:\n\n{0}")]
  YamlSerialize(#[source] yaml_serde::Error),
  #[error("Failed to parse YAML for format-preserving write:\n\n{0}")]
  YamlPatchParse(#[source] yamlpath::QueryError),
  #[error("Failed to apply YAML patch:\n\n{0}")]
  YamlPatchApply(#[source] yamlpatch::Error),
  #[error("The edited YAML could not be read back; the file was left unchanged")]
  YamlNotReadBack,
  #[error("syncpack cannot edit this file as it uses ${{...}} placeholders in flow-style YAML; the file was left unchanged")]
  YamlPlaceholdersInFlowStyle,
  #[error("{problem}{at}")]
  YarnrcUnreadable { problem: String, at: String },
}

/// Why the files of a project could not be loaded
#[derive(Debug, Error)]
pub enum DiskLoadError {
  #[error(transparent)]
  Io(#[from] DiskIoError),
  #[error(transparent)]
  PnpmWorkspace(#[from] PnpmWorkspaceError),
}
