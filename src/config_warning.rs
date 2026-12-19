/// A config line that is read but never acted on; never holds a value
#[derive(Debug)]
pub struct ConfigWarning {
  /// Path of the file, or name of the env var, the key came from
  pub source: String,
  pub key: String,
  pub message: String,
}
