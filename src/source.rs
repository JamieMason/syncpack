use {
  crate::{disk::PnpmFileId, errors::UnsupportedConfigError, instance::Severity, json_pointer},
  serde::{Deserialize, Serialize},
  serde_json::Value,
};

#[cfg(test)]
#[path = "source_test.rs"]
mod source_test;

/// Which kind of file a `DependencyType` reads from.
///
/// Embedded on `DependencyType` so iteration can pair sources × dep types.
/// Default for user `customTypes` is `PackageJson`. Auto-generated catalog
/// dep types set this explicitly (`pnpmCatalog*` → `PnpmWorkspace`,
/// `bunCatalog*` → `PackageJson`, `yarnCatalog*` → `YarnRc`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum SourceKind {
  PackageJson,
  PnpmWorkspace,
  /// Not accepted by `parse`, as only Yarn's catalogs are read from `.yarnrc.yml`
  YarnRc,
}

impl SourceKind {
  /// Parse the user-facing string form of a source.
  ///
  /// Accepts the PascalCase form used in `customTypes.<name>.source`.
  pub fn parse(raw: &str) -> Result<Self, UnsupportedConfigError> {
    match raw {
      "PackageJson" => Ok(SourceKind::PackageJson),
      "PnpmWorkspace" => Ok(SourceKind::PnpmWorkspace),
      other => Err(UnsupportedConfigError::InvalidSource { value: other.to_string() }),
    }
  }
}

/// A formatting mismatch detected against a `package.json`.
#[derive(Debug)]
pub struct FormatMismatch {
  /// The formatted value
  pub expected: Value,
  /// The path to the property that was linted
  pub property_path: String,
  /// The broken linting rule
  pub variant: FormatMismatchVariant,
  /// How `format --check` treats this mismatch. `format` fixes every
  /// mismatch, whatever its severity.
  pub severity: Severity,
  /// Is the property within an object which is removed with it? When it is,
  /// each object its removal leaves empty is removed too.
  pub is_within_removed_object: bool,
}

impl FormatMismatch {
  /// Change `contents` so that it no longer has this mismatch.
  pub fn apply_to(&self, contents: &mut Value) {
    match self.variant {
      FormatMismatchVariant::PropertyIsBannedByValueGroup | FormatMismatchVariant::PropertyIsNotInValueGroup
        if self.is_within_removed_object =>
      {
        json_pointer::remove_with_emptied_parents(contents, &self.property_path, "")
      }
      FormatMismatchVariant::PropertyIsBannedByValueGroup | FormatMismatchVariant::PropertyIsNotInValueGroup => {
        json_pointer::remove(contents, &self.property_path)
      }
      _ => json_pointer::set(contents, &self.property_path, self.expected.clone()),
    }
  }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum FormatMismatchVariant {
  /// - ✓ `rcFile.formatBugs` is enabled
  /// - ✘ The `bugs` property is not formatted
  BugsPropertyIsNotFormatted,
  /// - ✓ `rcFile.formatRepository` is enabled
  /// - ✘ The `repository` property is not formatted
  RepositoryPropertyIsNotFormatted,
  /// - ✓ `rcFile.sortAz` is enabled
  /// - ✘ This property is not sorted alphabetically
  PropertyIsNotSortedAz,
  /// - ✓ `rcFile.sortPackages` is enabled
  /// - ✘ This package.json's properties are not sorted
  PackagePropertiesAreNotSorted,
  /// - ✓ `rcFile.sortExports` is enabled
  /// - ✘ The `exports` property is not sorted
  ExportsPropertyIsNotSorted,
  /// - ✓ A `rcFile.valueGroups` group applies to this package
  /// - ✘ This property does not have the value the group gives it
  PropertyDiffersFromValueGroup,
  /// - ✓ A `rcFile.valueGroups` group applies to this package
  /// - ✘ This property exists, but the group gives it the value `null`
  PropertyIsBannedByValueGroup,
  /// - ✓ A `rcFile.valueGroups` group with `strategy: "replace"` applies to this package
  /// - ✘ This property is within an object the group gives, but is not one of the keys the group gives that object
  PropertyIsNotInValueGroup,
}

/// A file containing dependency declarations. Either a `package.json`
/// (`Package`), one of the files pnpm reads its workspace settings from
/// (`PnpmYaml` — yaml lives on `Disk.pnpm_workspace`) or the root `.yarnrc.yml`
/// (`YarnRc`, unit variant — yaml lives on `Disk.yarnrc`). `Package` is a struct
/// variant carrying an index into `disk.package_json_files`, the cached
/// package name, and any formatting mismatches detected by
/// `visit_formatting`.
#[derive(Debug)]
pub enum Source {
  Package {
    /// Index into `disk.package_json_files` for this package.
    file_idx: usize,
    /// Cached `name` property value.
    name: String,
    /// Mutated by `visit_formatting`.
    formatting_mismatches: Vec<FormatMismatch>,
  },
  PnpmYaml {
    /// Which of the pnpm files this is.
    file: PnpmFileId,
    /// The name the file is shown by.
    name: String,
  },
  YarnRc,
}

impl Source {
  /// A short label for this source. Returns the package's name for
  /// `Package`, or the yaml file's name for `PnpmYaml` and `YarnRc`.
  pub fn name(&self) -> &str {
    match self {
      Source::Package { name, .. } => name.as_str(),
      Source::PnpmYaml { name, .. } => name.as_str(),
      Source::YarnRc => ".yarnrc.yml",
    }
  }

  /// Is this a file syncpack reads but never writes: a config dependency,
  /// which pnpm installs from a registry
  pub fn is_read_only(&self) -> bool {
    matches!(
      self,
      Source::PnpmYaml {
        file: PnpmFileId::ConfigDep(_),
        ..
      }
    )
  }

  #[cfg(test)]
  pub fn kind(&self) -> SourceKind {
    match self {
      Source::Package { .. } => SourceKind::PackageJson,
      Source::PnpmYaml { .. } => SourceKind::PnpmWorkspace,
      Source::YarnRc => SourceKind::YarnRc,
    }
  }
}
