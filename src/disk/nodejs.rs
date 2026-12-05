//! Runs Node.js, which evaluates a JavaScript or TypeScript config file.

use {
  super::NodeJsError,
  std::{path::Path, process::Command},
};

/// Run `node` with `args` in `current_dir` and return what it prints.
pub(super) fn run(current_dir: &Path, args: &[&str]) -> Result<String, NodeJsError> {
  Command::new("node")
    .args(args)
    .current_dir(current_dir)
    .output()
    .map_err(NodeJsError::ExecutionFailed)
    .and_then(|output| {
      if output.status.success() {
        String::from_utf8(output.stdout).map_err(NodeJsError::InvalidUtf8)
      } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if stderr.contains("experimental-strip-types") {
          Err(NodeJsError::CannotStripTypes)
        } else {
          Err(NodeJsError::ProcessFailed(stderr))
        }
      }
    })
}
