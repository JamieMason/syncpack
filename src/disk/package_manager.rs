//! Which package manager a project uses.

use {crate::disk::DiskIo, serde_json::Value, std::path::Path};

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
  /// The package manager of the project in `directory`: the one its root
  /// package.json names in `packageManager`, else the one told by the lock
  /// file (or pnpm workspace file) it has there.
  pub(super) fn detect<T: DiskIo>(io: &T, directory: &Path, root_package_json: Option<&Value>) -> Self {
    root_package_json
      .and_then(Self::declared_in)
      .unwrap_or_else(|| Self::from_lock_files(io, directory))
  }

  /// The package manager named by `packageManager`, such as `"pnpm@9.1.0+sha512.abc"`
  fn declared_in(root_package_json: &Value) -> Option<Self> {
    let declared = root_package_json.get("packageManager")?.as_str()?;
    match declared.split('@').next()? {
      "bun" => Some(Self::Bun),
      "npm" => Some(Self::Npm),
      "pnpm" => Some(Self::Pnpm),
      "yarn" => Some(Self::Yarn),
      _ => None,
    }
  }

  fn from_lock_files<T: DiskIo>(io: &T, directory: &Path) -> Self {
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

/// Classic is Yarn 1, Berry is Yarn 2+
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum YarnFlavour {
  Classic,
  Berry,
}

impl YarnFlavour {
  /// Berry when the project has a `.yarnrc.yml`, or `packageManager` or `yarn.lock` shows Yarn 2+
  pub fn detect<T: DiskIo>(io: &T, directory: &Path, root_package_json: Option<&Value>) -> Self {
    if io.path_exists(&directory.join(".yarnrc.yml"))
      || root_package_json.is_some_and(Self::declared_berry)
      || Self::lockfile_is_berry(io, directory)
    {
      Self::Berry
    } else {
      Self::Classic
    }
  }

  /// Whether `packageManager` names `yarn@2` or later
  fn declared_berry(root_package_json: &Value) -> bool {
    pinned_yarn_version(root_package_json)
      .and_then(|version| version.split(|c: char| !c.is_ascii_digit()).next())
      .and_then(|major| major.parse::<u64>().ok())
      .is_some_and(|major| major >= 2)
  }

  /// Whether the first key of `yarn.lock` is `__metadata`, which Berry writes and classic does not
  fn lockfile_is_berry<T: DiskIo>(io: &T, directory: &Path) -> bool {
    io.read_bytes(&directory.join("yarn.lock"))
      .and_then(Result::ok)
      .is_some_and(|lockfile| {
        lockfile
          .strip_prefix("\u{feff}".as_bytes())
          .unwrap_or(&lockfile)
          .split(|byte| *byte == b'\n')
          .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
          .find(|line| !line.is_empty() && !line.starts_with(b"#"))
          .is_some_and(|line| line.starts_with(b"__metadata:"))
      })
  }
}

/// What follows `yarn@` in the `packageManager` field of a package.json, such
/// as `4.10.0+sha512.…`.
pub fn pinned_yarn_version(package_json: &Value) -> Option<&str> {
  package_json.get("packageManager")?.as_str()?.strip_prefix("yarn@")
}

/// What follows `pnpm@` there, such as `11.26.0+sha512.…`.
pub fn pinned_pnpm_version(package_json: &Value) -> Option<&str> {
  package_json.get("packageManager")?.as_str()?.strip_prefix("pnpm@")
}
