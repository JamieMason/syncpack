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
    cli::{Cli, Subcommand},
    dependency::DependencyType,
    disk::{Disk, PackageManager},
    errors::SyncpackError,
    instance::Instance,
    rcfile::{Rcfile, from_disk::RcfileError},
    registry::config::{ConfigWarning, RegistryConfig},
    sources::{InstancesRead, Sources},
    version_group::VersionGroup,
  },
  std::mem,
  thiserror::Error,
};

mod assemble;
#[cfg(test)]
#[path = "context_test.rs"]
mod context_test;
mod groups;
mod memberships;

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

    // Single uniform iteration. Each dep type's `source` field gates which
    // source kinds it's invoked against. Catalog vs non-catalog branching
    // reads `dependency_type.is_catalog_definition` at use sites. Descriptors
    // are owned and consumed directly; package_name is looked up at each use
    // site via `sources.all[idx].name()` (no String clone per descriptor).
    let read = if needs_instances(&config.cli.subcommand) {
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

  /// Detected package manager (lives on Disk; accessor preserves call-site
  /// ergonomics through the field migration).
  pub fn package_manager(&self) -> Option<PackageManager> {
    self.disk.package_manager
  }

  /// All catalog-def instances for this internal dep name (one per catalog the
  /// dep appears in across pnpm and Bun). Keys by `descriptor.internal_name`
  /// so callers inside a `DependencyCore` visit can pass `dep.internal_name`
  /// directly — this works under `dependency_groups` aliasing because the
  /// def and its consumers share the same alias label.
  pub fn catalog_defs_for<'a>(&'a self, internal_name: &'a str) -> impl Iterator<Item = &'a Instance> + 'a {
    self
      .instances
      .iter()
      .filter(move |i| i.is_catalog_instance() && *i.descriptor.internal_name == *internal_name)
  }

  /// Distinct catalog names across the whole project (`"default"` + named).
  pub fn distinct_catalog_names(&self) -> Vec<&str> {
    let mut names: Vec<&str> = self.instances.iter().filter_map(|i| i.catalog_name()).collect();
    names.sort_unstable();
    names.dedup();
    names
  }
}

/// Does this command look at the dependencies in package.json files?
/// `format` only looks at how the files are written, so for it no instance
/// is read, matched against the groups or added to one. The config file is
/// checked in full all the same.
fn needs_instances(subcommand: &Subcommand) -> bool {
  !matches!(subcommand, Subcommand::Format)
}
