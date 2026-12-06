//! The `Context`: everything known about the project, which every command
//! is given.
//!
//! `Context::create` makes one in four steps. Reading the instances is
//! `Sources::read_instances`; the other three each have a module here:
//! `groups` (the groups of the config file), `memberships` (which groups
//! each instance belongs to) and `assemble` (creating the instances and
//! gathering them into their version groups).

use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::CatalogStrategy,
    cli::Cli,
    dependency::DependencyType,
    disk::{Disk, PackageManager},
    errors::SyncpackError,
    instance::Instance,
    rcfile::{Rcfile, from_disk::RcfileError},
    registry::config::{ConfigWarning, RegistryConfig},
    sources::{InstancesRead, Sources},
    version_group::VersionGroup,
  },
  std::{collections::HashMap, mem},
  thiserror::Error,
};

mod assemble;
#[cfg(test)]
#[path = "context_test.rs"]
mod context_test;
mod groups;
mod memberships;
mod write;

use {
  assemble::assemble_instances,
  groups::Groups,
  memberships::{GroupMembership, GroupedNames, find_memberships},
};

#[derive(Debug, Error)]
pub enum ContextError {
  #[error(transparent)]
  RcfileError(RcfileError),
}

#[derive(Debug)]
pub struct Config {
  pub cli: Cli,
  pub rcfile: Rcfile,
}

/// The central data structure that owns all project data.
#[derive(Debug)]
pub struct Context {
  pub catalog_strategy: CatalogStrategy,
  pub config: Config,
  /// Mutation goes through `ctx.disk.package_json_files[idx]` or
  /// `ctx.disk.pnpm_workspace`.
  pub disk: Disk,
  pub instances: Vec<Instance>,
  /// Read only for `update`; the default config otherwise.
  pub registry_config: RegistryConfig,
  /// Registry config lines which are read but never acted on.
  pub config_warnings: Vec<ConfigWarning>,
  /// Sole owner of every `Source` reference. Pnpm yaml is a unit-variant
  /// slot; the actual file lives on `disk.pnpm_workspace`.
  pub sources: Sources,
  pub version_groups: Vec<VersionGroup>,
}

impl Context {
  /// Collect every instance of every dependency in the sources and assign
  /// each to its groups. In four steps:
  ///
  /// 1. The groups are made from the config file (`Groups::from_config`).
  /// 2. Every instance is read from the sources (`Sources::read_instances`).
  /// 3. Each instance's groups are found (`find_memberships`).
  /// 4. The instances are created and gathered into the dependencies of their version groups (`assemble_instances`).
  pub fn create(mut config: Config, disk: Disk, sources: Sources, dep_types: Vec<DependencyType>) -> Result<Self, ContextError> {
    // Append catalog dep types BEFORE validation or version-group construction
    // — user-referenced catalog dep types (e.g. `pnpmCatalog:react18`) must
    // resolve here.
    config.rcfile.all_dependency_types.extend(dep_types);
    let mut groups = Groups::from_config(&mut config, &sources)?;

    let read = if config.cli.subcommand.reads_instances() {
      sources.read_instances(&disk, &config.rcfile.all_dependency_types)
    } else {
      InstancesRead::default()
    };

    let names = GroupedNames::new(&read.names, &groups.dependency);
    let memberships = find_memberships(&read, &names, &groups, config.cli.filters.as_ref(), &sources);
    let GroupedNames {
      labels, label_positions, ..
    } = names;
    let instances = assemble_instances(read, memberships, &labels, &label_positions, &mut groups);

    Ok(Self {
      catalog_strategy: CatalogStrategy::of(disk.package_manager),
      config,
      disk,
      instances,
      registry_config: RegistryConfig::default(),
      config_warnings: vec![],
      sources,
      version_groups: groups.version,
    })
  }

  /// Let go of the `Context` without freeing what it owns. For use when a
  /// command has finished and the process is about to exit: freeing every
  /// package.json, instance and group one allocation at a time takes
  /// milliseconds on a big monorepo, and the operating system reclaims the
  /// memory at exit regardless. Nothing a `Context` owns needs its
  /// destructor to run: files are written before a command returns.
  pub fn release(self) {
    mem::forget(self);
  }

  /// `release` the `Context` and return the error for a command which found
  /// issues.
  pub fn issues_found(self) -> SyncpackError {
    self.release();
    SyncpackError::IssuesFound
  }

  /// The package manager the project uses, if that could be told.
  pub fn package_manager(&self) -> Option<PackageManager> {
    self.disk.package_manager
  }

  /// Every catalog-def instance (one per catalog the dep appears in across
  /// pnpm and Bun), grouped by `descriptor.internal_name` in instance order.
  /// Keying by internal name lets a `DependencyCore` visit look up
  /// `dep.internal_name` even under `dependency_groups` aliasing, because the
  /// def and its consumers share the same alias label.
  pub fn catalog_defs_by_name(&self) -> HashMap<&str, Vec<&Instance>> {
    self
      .instances
      .iter()
      .filter(|i| i.is_catalog_instance())
      .fold(HashMap::new(), |mut defs_by_name, instance| {
        defs_by_name
          .entry(instance.descriptor.internal_name.as_str())
          .or_default()
          .push(instance);
        defs_by_name
      })
  }

  /// Distinct catalog names across the whole project (default + named).
  pub fn distinct_catalog_names(&self) -> Vec<&CatalogName> {
    let mut names: Vec<&CatalogName> = self.instances.iter().filter_map(|i| i.catalog_name()).collect();
    names.sort_unstable();
    names.dedup();
    names
  }
}
