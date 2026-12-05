//! Which package manager a project uses.

use {super::DiskIo, std::path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageManager {
  Bun,
  Npm,
  Pnpm,
  /// We have looked but could not determine the package manager
  Unknown,
  Yarn,
}

impl PackageManager {
  /// The package manager of the project in `directory`, told by the lock
  /// file (or pnpm workspace file) it has there.
  pub(super) fn detect<T: DiskIo>(io: &T, directory: &Path) -> Self {
    let has = |file_name: &str| io.path_exists(&directory.join(file_name));
    if has("pnpm-lock.yaml") || has("pnpm-workspace.yaml") {
      Self::Pnpm
    } else if has("yarn.lock") {
      Self::Yarn
    } else if has("package-lock.json") {
      Self::Npm
    } else if has("bun.lock") || has("bun.lockb") {
      Self::Bun
    } else {
      Self::Unknown
    }
  }
}
