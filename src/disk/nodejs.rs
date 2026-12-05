//! Runs Node.js, which evaluates a JavaScript or TypeScript config file.

use {
  super::NodeJsError,
  std::{
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Command, Stdio},
    thread,
  },
};

/// How a line begins in which the script made by `get_javascript_contents`
/// prints a config file it has loaded: `JSON.stringify` of an object whose
/// first key is `_tag` and has the value `Ok`.
const OK_PREFIX: &[u8] = br#"{"_tag":"Ok","#;

/// Run `node` with `args` in `current_dir` and return what it prints.
///
/// Node.js takes a millisecond or more to shut down once a script has
/// finished. The script which loads a config file prints the config as one
/// line, so when a successful result (see `OK_PREFIX`) is the first line
/// Node.js prints, it is returned straight away and the process is stopped
/// rather than waited for. Whatever Node.js would have gone on to do is then
/// not done, and how it would have exited is not known. In every other case
/// the process is left to exit and all of its output is used.
pub(super) fn run(current_dir: &Path, args: &[&str]) -> Result<String, NodeJsError> {
  let mut child = Command::new("node")
    .args(args)
    .current_dir(current_dir)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(NodeJsError::ExecutionFailed)?;
  let mut stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
  let mut stderr = child.stderr.take().expect("stderr is piped");
  // Read on another thread, so that Node.js is never left waiting for room
  // to write to one stream while the other is being read
  let stderr_reader = thread::spawn(move || {
    let mut bytes = Vec::new();
    stderr.read_to_end(&mut bytes).map(|_| bytes)
  });

  let mut output = Vec::new();
  let first_line = stdout.read_until(b'\n', &mut output);
  if first_line.is_ok() && output.starts_with(OK_PREFIX) && output.ends_with(b"\n") {
    let _ = child.kill();
    // Nothing waits for the process to be gone, or for the rest of stderr
    thread::spawn(move || child.wait());
    return String::from_utf8(output).map_err(NodeJsError::InvalidUtf8);
  }

  first_line
    .and_then(|_| stdout.read_to_end(&mut output))
    .map_err(NodeJsError::ExecutionFailed)?;
  let status = child.wait().map_err(NodeJsError::ExecutionFailed)?;
  let stderr = stderr_reader
    .join()
    .expect("the thread reading stderr does not panic")
    .map_err(NodeJsError::ExecutionFailed)?;
  if status.success() {
    String::from_utf8(output).map_err(NodeJsError::InvalidUtf8)
  } else {
    let stderr = String::from_utf8_lossy(&stderr).to_string();
    if stderr.contains("experimental-strip-types") {
      Err(NodeJsError::CannotStripTypes)
    } else {
      Err(NodeJsError::ProcessFailed(stderr))
    }
  }
}
