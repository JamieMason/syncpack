//! Where the relative paths in specifiers lead.

use {
  super::Instance,
  crate::{
    disk::{Disk, PackageManager, names_one_place, path_as_written_in, rebase_override_specifier},
    source::Source,
    specifier::Specifier,
  },
  std::{
    path::{Path, PathBuf},
    rc::Rc,
  },
};

impl Instance {
  /// The directory a relative path held here is read from.
  ///
  /// A path in a `package.json` is read from that file's directory, so
  /// `link:../package-a` from `/packages/package-b/package.json` is
  /// `/packages/package-a`. A path in a pnpm or Yarn settings file has been put
  /// in terms of the workspace root.
  fn dir_paths_are_read_from<'a>(&self, sources: &[Source], disk: &'a Disk) -> &'a Path {
    match &sources[self.source_idx().0] {
      Source::Package { file_idx, .. } => dir_of(*file_idx, disk),
      Source::PnpmYaml { .. } | Source::YarnRc => &disk.cwd,
    }
  }

  /// `specifier`, which `writer` holds, as it would be written here, so that a
  /// relative path in it still names the same place.
  pub fn as_written_here(&self, specifier: &Rc<Specifier>, writer: &Instance, sources: &[Source], disk: &Disk) -> Rc<Specifier> {
    let written_in = writer.dir_paths_are_read_from(sources, disk);
    let read_from = self.dir_paths_are_read_from(sources, disk);
    if is_a_link_by_name(specifier, disk) || names_one_place(specifier.get_raw(), written_in, read_from) {
      return Rc::clone(specifier);
    }
    rebase_override_specifier(specifier.get_raw(), written_in, read_from)
      .map_or_else(|| Rc::clone(specifier), |moved| Specifier::new(&moved))
  }

  /// The specifier held here as the workspace root would write it, so that
  /// paths which name one place read the same.
  pub fn specifier_from_root(&self, sources: &[Source], disk: &Disk) -> Rc<Specifier> {
    let specifier = &self.descriptor.specifier;
    if is_a_link_by_name(specifier, disk) {
      return Rc::clone(specifier);
    }
    path_as_written_in(specifier.get_raw(), self.dir_paths_are_read_from(sources, disk), &disk.cwd)
      .map_or_else(|| Rc::clone(specifier), |moved| Specifier::new(&moved))
  }

  /// Is it a `link:` or `file:` path to the directory of the local package?
  pub fn path_resolves_to_local_package(&self, local_instance: &Instance, sources: &[Source], disk: &Disk) -> bool {
    let path = match &*self.descriptor.specifier {
      Specifier::Link(link) => link.raw.strip_prefix("link:").unwrap_or(&link.raw),
      Specifier::File(file) => file.raw.strip_prefix("file:").unwrap_or(&file.raw),
      _ => return false,
    };
    let Source::Package { file_idx: local_idx, .. } = &sources[local_instance.source_idx().0] else {
      return false;
    };
    let resolved = self.dir_paths_are_read_from(sources, disk).join(path);
    let local_dir = dir_of(*local_idx, disk);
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

fn dir_of(file_idx: usize, disk: &Disk) -> &Path {
  let filepath = &disk.package_json_files[file_idx].filepath;
  filepath.parent().unwrap_or_else(|| Path::new(""))
}

/// Bun reads `link:` as the name a package was registered under with
/// `bun link`, not as a path.
fn is_a_link_by_name(specifier: &Specifier, disk: &Disk) -> bool {
  disk.package_manager == Some(PackageManager::Bun) && specifier.get_raw().starts_with("link:")
}
