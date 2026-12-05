//! Whether a `link:` specifier points at a package of this monorepo.

use {
  super::Instance,
  crate::{disk::Disk, source::Source, specifier::Specifier},
  std::path::{Path, PathBuf},
};

impl Instance {
  /// Check if a link: specifier resolves to the given local package's directory.
  ///
  /// Examples:
  /// - "link:../package-a" from /packages/package-b/package.json -> /packages/package-a
  /// - "link:../../elsewhere/package-a" from /packages/package-b/package.json -> /elsewhere/package-a
  ///
  /// pnpm catalog instances do not live in a package.json, so a `Link`
  /// specifier sourced from one cannot resolve to a local package — this
  /// returns `false` in that case.
  pub fn link_resolves_to_local_package(&self, local_instance: &Instance, sources: &[Source], disk: &Disk) -> bool {
    if let Specifier::Link(link) = &*self.descriptor.specifier {
      let self_idx = self.source_idx();
      let local_idx = local_instance.source_idx();
      let Source::Package {
        file_idx: consuming_idx, ..
      } = &sources[self_idx.0]
      else {
        return false;
      };
      let Source::Package { file_idx: local_idx, .. } = &sources[local_idx.0] else {
        return false;
      };
      let consuming_package_path = &disk.package_json_files[*consuming_idx].filepath;
      let consuming_package_dir = consuming_package_path.parent().unwrap_or_else(|| Path::new(""));
      let link_path = link.raw.strip_prefix("link:").unwrap_or(&link.raw);
      let resolved_link_path = consuming_package_dir.join(link_path);
      let local_package_path = &disk.package_json_files[*local_idx].filepath;
      let local_package_dir = local_package_path.parent().unwrap_or_else(|| Path::new(""));

      if let (Ok(resolved_canonical), Ok(local_canonical)) = (resolved_link_path.canonicalize(), local_package_dir.canonicalize()) {
        resolved_canonical == local_canonical
      } else {
        let normalized_resolved = Self::normalize_path(&resolved_link_path);
        let normalized_local = Self::normalize_path(local_package_dir);
        normalized_resolved == normalized_local
      }
    } else {
      false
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
