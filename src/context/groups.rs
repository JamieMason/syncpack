//! The groups of the config file, made ready for instances to be assigned
//! to them.

use {
  super::{Config, ContextError},
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::CatalogStrategy,
    dependency::DependencyType,
    errors::{UnsupportedConfigError, UnsupportedConfigErrors},
    group_selector::GroupSelector,
    rcfile::{Rcfile, from_disk::RcfileError, semver_group::SemverGroup, update_group::UpdateGroup, validate_raw_dep_types},
    sources::Sources,
    version_group::VersionGroup,
  },
  std::mem,
};

/// A config file which asks for something unsupported, as the error
/// `Context::create` returns.
pub(super) fn unsupported(err: UnsupportedConfigError) -> ContextError {
  ContextError::RcfileError(RcfileError::UnsupportedConfig(UnsupportedConfigErrors(vec![err])))
}

/// The groups of the config file, each list in the order its groups are
/// tried: an instance belongs to the first of each kind which it matches.
pub(super) struct Groups {
  pub(super) dependency: Vec<GroupSelector>,
  pub(super) semver: Vec<SemverGroup>,
  pub(super) update: Vec<UpdateGroup>,
  pub(super) version: Vec<VersionGroup>,
}

impl Groups {
  /// Take the groups out of the config file, having checked that they and
  /// the CLI filters name only dependency types which are `known`.
  pub(super) fn from_config(
    config: &mut Config,
    sources: &Sources,
    known: &[DependencyType],
    catalog_strategy: CatalogStrategy,
  ) -> Result<Self, ContextError> {
    // Validate every dep-type-filter selector against the post-discovery list.
    validate_post_discovery(&config.rcfile, known).map_err(unsupported)?;
    let dependency = mem::take(&mut config.rcfile.dependency_groups);
    let semver = mem::take(&mut config.rcfile.semver_groups);
    let update = mem::take(&mut config.rcfile.update_groups);
    let default_catalog_type = catalog_strategy
      .dep_type_of_catalog(&CatalogName::Default)
      .map(|dependency_type| dependency_type.name);
    // Auto-injects `CatalogDefs` where the project has or could have catalogs.
    // @TODO: Return every error
    let version = config
      .rcfile
      .get_version_groups(sources, default_catalog_type)
      .map_err(unsupported)?;
    if let Some(ref filters) = config.cli.filters {
      // @TODO: Return every error
      filters.validate_dependency_types(known).map_err(unsupported)?;
    }
    Ok(Self {
      dependency,
      semver,
      update,
      version,
    })
  }
}

/// Validate every dep-type-filter selector (`dependency_groups`,
/// `semver_groups`, raw `version_groups`) against the post-discovery list of
/// dependency types.
pub(super) fn validate_post_discovery(rcfile: &Rcfile, known: &[DependencyType]) -> Result<(), UnsupportedConfigError> {
  for selector in &rcfile.dependency_groups {
    selector.validate_dependency_types(known)?;
  }
  for group in &rcfile.semver_groups {
    group.selector.validate_dependency_types(known)?;
  }
  for group in &rcfile.update_groups {
    group.selector.validate_dependency_types(known)?;
  }
  for group in &rcfile.version_groups {
    validate_raw_dep_types(&group.dependency_types, known)?;
  }
  Ok(())
}
