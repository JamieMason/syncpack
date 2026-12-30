//! Whether a `link:` or `file:` specifier points at a package of this monorepo.

use {
  super::Instance,
  crate::{disk::Disk, source::Source, specifier::Specifier},
  std::path::{Path, PathBuf},
};

impl Instance {
  /// Is it a `link:` or `file:` path to the directory of the local package?
  ///
  /// A path in a `package.json` is read from that file's directory, so
  /// `link:../package-a` from `/packages/package-b/package.json` is
  /// `/packages/package-a`. A path in a pnpm or Yarn settings file has been put
  /// in terms of the workspace root.
  pub fn path_resolves_to_local_package(&self, local_instance: &Instance, sources: &[Source], disk: &Disk) -> bool {
    let path = match &*self.descriptor.specifier {
      Specifier::Link(link) => link.raw.strip_prefix("link:").unwrap_or(&link.raw),
      Specifier::File(file) => file.raw.strip_prefix("file:").unwrap_or(&file.raw),
      _ => return false,
    };
    let Source::Package { file_idx: local_idx, .. } = &sources[local_instance.source_idx().0] else {
      return false;
    };
    let dir_of = |file_idx: usize| {
      let filepath = &disk.package_json_files[file_idx].filepath;
      filepath.parent().unwrap_or_else(|| Path::new(""))
    };
    let read_from = match &sources[self.source_idx().0] {
      Source::Package { file_idx, .. } => dir_of(*file_idx),
      Source::PnpmYaml { .. } | Source::YarnRc => &disk.cwd,
    };
    let resolved = read_from.join(path);
    let local_dir = dir_of(*local_idx);
    if let (Ok(resolved_canonical), Ok(local_canonical)) = (resolved.canonicalize(), local_dir.canonicalize()) {
      resolved_canonical == local_canonical
    } else {
      Self::normalize_path(&resolved) == Self::normalize_path(local_dir)
    }
  }

  /// Normalize a path by resolving . and .. components.
  /// Does not require the path to exist on the filesystem.
  fn normalize_path(path: &Path) -> PathBuf {
    let mut components = Vec::new();
    for component in path.components() {
      match component {
        std::path::Component::ParentDir => {
          components.pop();
        }
        std::path::Component::CurDir => {}
        _ => components.push(component),
      }
    }
    components.iter().collect()
  }
}
