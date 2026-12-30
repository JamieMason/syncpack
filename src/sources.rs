use {
  crate::{
    disk::{Disk, package_name},
    source::Source,
  },
  std::{
    collections::HashSet,
    path::{Path, PathBuf},
  },
};

mod read_instances;
#[cfg(test)]
#[path = "sources_test.rs"]
mod sources_test;

pub use read_instances::{InstancesRead, ShadowedCustomType};

/// Index into the `Sources.all` arena.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceIdx(pub usize);

/// Owned arena of every `Source` (package.json, pnpm yaml and yarnrc) in the project.
///
/// `Source::Package` carries an index into `disk.package_json_files`;
/// reads/writes route through the Disk. `user_source_indices` lists the slots
/// in `all` whose backing file matches a user `source` pattern; iteration
/// uses this to filter non-catalog dep types in pass 2 (catalog dep types in
/// pass 1 always iterate the canonical source regardless of user pattern
/// membership).
#[derive(Debug)]
pub struct Sources {
  pub all: Vec<Source>,
  /// Slots in `all` whose file matches a user-configured `source` pattern.
  /// Pass 2 of `iter_instances` filters by membership in this list. Yaml is
  /// always iterable when present (pnpm catalogs are not user-pattern
  /// controlled).
  pub user_source_indices: Vec<usize>,
  /// Slot in `all` holding the `Source::PnpmYaml` of the parse-time
  /// pnpm-workspace.yaml; the files it includes follow it. `None` if no yaml
  /// exists at parse time. Auto-created yaml at fix-time is invisible to
  /// sources — it lives only on Disk.
  pub pnpm_yaml_source_idx: Option<usize>,
  /// Slot in `all` holding `Source::YarnRc`, as `pnpm_yaml_source_idx` does
  /// for the pnpm yaml.
  pub yarnrc_source_idx: Option<usize>,
}

impl Sources {
  pub fn new() -> Self {
    Self {
      all: vec![],
      user_source_indices: vec![],
      pnpm_yaml_source_idx: None,
      yarnrc_source_idx: None,
    }
  }

  /// Build the sources arena by mirroring `disk.package_json_files` 1:1.
  /// Each file becomes one `Source::Package { file_idx, name,
  /// formatting_mismatches: [] }`. `user_source_indices` is computed by
  /// matching each file's `filepath` against the user-pattern-filtered
  /// `file_paths`. Appends a `Source::PnpmYaml` for each pnpm file which was
  /// read, then `Source::YarnRc`, when `disk.pnpm_workspace` and
  /// `disk.yarnrc` are `Some`.
  pub fn from_disk(disk: &Disk, file_paths: &[PathBuf]) -> Self {
    let mut all: Vec<Source> = Vec::with_capacity(disk.package_json_files.len() + 2);
    let mut user_source_indices: Vec<usize> = Vec::new();
    // A set, so that matching every file against every path is not quadratic
    let file_paths: HashSet<&Path> = file_paths.iter().map(PathBuf::as_path).collect();
    for (file_idx, file) in disk.package_json_files.iter().enumerate() {
      let name = package_name(file).to_string();
      all.push(Source::Package {
        file_idx,
        name,
        formatting_mismatches: vec![],
      });
      if file_paths.contains(file.filepath.as_path()) {
        user_source_indices.push(file_idx);
      }
    }
    let mut pnpm_yaml_source_idx = None;
    if let Some(workspace) = &disk.pnpm_workspace {
      pnpm_yaml_source_idx = Some(all.len());
      all.extend(workspace.file_names().map(|(file, name)| Source::PnpmYaml { file, name }));
    }
    let mut yarnrc_source_idx = None;
    if disk.yarnrc.is_some() {
      yarnrc_source_idx = Some(all.len());
      all.push(Source::YarnRc);
    }
    Self {
      all,
      user_source_indices,
      pnpm_yaml_source_idx,
      yarnrc_source_idx,
    }
  }

  /// Iterate the package.json sources only. Yaml files are excluded.
  /// Used by `format`, `find_package`, name lookups.
  pub fn packages_iter(&self) -> impl Iterator<Item = (SourceIdx, &Source)> {
    self.all.iter().enumerate().filter_map(|(i, s)| match s {
      Source::Package { .. } => Some((SourceIdx(i), s)),
      Source::PnpmYaml { .. } | Source::YarnRc => None,
    })
  }

  /// Look up a package.json source by its package name.
  pub fn find_package(&self, name: &str) -> Option<SourceIdx> {
    self.packages_iter().find(|(_, s)| s.name() == name).map(|(idx, _)| idx)
  }
}

impl Default for Sources {
  fn default() -> Self {
    Self::new()
  }
}
