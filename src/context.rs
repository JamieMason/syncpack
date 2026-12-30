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
    config_warning::ConfigWarning,
    dependency::DependencyType,
    disk::{Disk, PackageManager},
    errors::SyncpackError,
    group_selector::GroupSelector,
    instance::{Instance, Name},
    rcfile::{Rcfile, from_disk::RcfileError, semver_group::SemverGroup},
    registry::config::RegistryConfig,
    sources::{InstancesRead, ShadowedCustomType, Sources},
    specifier::Specifier,
    version_group::VersionGroup,
    visit_packages::proposed_entries::EntryVerdict,
  },
  std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    mem,
    rc::Rc,
  },
  thiserror::Error,
};

mod absent_catalogs;
mod assemble;
#[cfg(test)]
#[path = "context_test.rs"]
mod context_test;
pub mod definitions_in_use;
mod groups;
mod memberships;
mod proposed_entry;
mod write;

pub use absent_catalogs::AbsentCatalog;
use {
  absent_catalogs::AbsentCatalogs,
  assemble::assemble_instances,
  definitions_in_use::Definition,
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
  /// The catalogs which define each dependency, by its real name, whatever
  /// the CLI filters.
  pub catalogs_by_dependency: HashMap<String, Vec<CatalogName>>,
  pub config: Config,
  /// Mutation goes through `ctx.disk.package_json_files[idx]` or
  /// `ctx.disk.pnpm_workspace`.
  pub disk: Disk,
  pub instances: Vec<Instance>,
  /// Read only for `update`; the default config otherwise.
  pub registry_config: RegistryConfig,
  /// Registry config lines which are read but never acted on.
  pub config_warnings: Vec<ConfigWarning>,
  /// Custom types which read entries that built-in types read already.
  pub shadowed_custom_types: BTreeSet<ShadowedCustomType>,
  /// Named catalogs the config names which the project does not have.
  pub absent_catalogs: BTreeSet<AbsentCatalog>,
  /// Sole owner of every `Source` reference. Pnpm yaml is a unit-variant
  /// slot; the actual file lives on `disk.pnpm_workspace`.
  pub sources: Sources,
  pub version_groups: Vec<VersionGroup>,
  /// Kept, with the semver groups, to place a catalog entry `fix` is to add.
  pub dependency_groups: Vec<GroupSelector>,
  pub semver_groups: Vec<SemverGroup>,
  /// What the groups made of catalog entries `fix` is to add, where that is
  /// not the version first asked for.
  pub entry_verdicts: HashMap<(CatalogName, Name), EntryVerdict>,
  /// The entries `fix` is to write, and the specifier of each, as the
  /// instances said when last judged
  pub entries_to_add: BTreeMap<(CatalogName, Name), Rc<Specifier>>,
  /// The catalog definitions which `catalog:` specifiers name, as written
  /// until `fix` is known to move one of them.
  pub definitions_in_use: HashSet<Definition>,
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
    DependencyType::mark_those_which_read_a_catalog(&mut config.rcfile.all_dependency_types, &dep_types);
    config.rcfile.all_dependency_types.extend(dep_types);
    let catalog_strategy = CatalogStrategy::of(&disk);
    let absent_catalogs = AbsentCatalogs::of(&config, catalog_strategy, &config.rcfile.all_dependency_types);
    let mut groups = Groups::from_config(&mut config, &sources, &absent_catalogs.every_type, catalog_strategy)?;

    let mut read = if config.cli.subcommand.reads_instances() {
      sources.read_instances(&disk, &config.rcfile.all_dependency_types)
    } else {
      InstancesRead::default()
    };

    let shadowed_custom_types = mem::take(&mut read.shadowed_custom_types);
    let names = GroupedNames::new(&read.names, &groups.dependency);
    let memberships = find_memberships(&read, &names, &groups, config.cli.filters.as_ref(), &sources);
    let GroupedNames {
      labels, label_positions, ..
    } = names;
    let (instances, catalogs_by_dependency) = assemble_instances(read, memberships, &labels, &label_positions, &mut groups);

    let mut ctx = Self {
      catalog_strategy,
      absent_catalogs: absent_catalogs.named,
      catalogs_by_dependency,
      config,
      disk,
      instances,
      registry_config: RegistryConfig::default(),
      config_warnings: vec![],
      shadowed_custom_types,
      sources,
      version_groups: groups.version,
      dependency_groups: groups.dependency,
      semver_groups: groups.semver,
      entry_verdicts: HashMap::new(),
      entries_to_add: BTreeMap::new(),
      definitions_in_use: HashSet::new(),
    };
    ctx.definitions_in_use = ctx.definitions_named_by(&ctx.catalogs_by_dependency, |instance| {
      Some(Rc::clone(&instance.descriptor.specifier))
    });
    Ok(ctx)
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

  /// The catalogs which define the dependency, including the definitions the
  /// CLI filters exclude. Looked up by real name, which a dependency group's
  /// alias does not replace.
  pub fn catalogs_defining(&self, name: &str) -> &[CatalogName] {
    self.catalogs_by_dependency.get(name).map_or(&[], Vec::as_slice)
  }

  /// Distinct catalog names across the whole project (default + named).
  pub fn distinct_catalog_names(&self) -> Vec<&CatalogName> {
    let mut names: Vec<&CatalogName> = self.catalogs_by_dependency.values().flatten().collect();
    names.sort_unstable();
    names.dedup();
    names
  }
}
