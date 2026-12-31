//! Version groups: the rules which say what version of a dependency each
//! instance of it should have.
//!
//! - `VersionGroup` (this file) is one group, made from the config file by `from_config`. Its `visit` applies its rule.
//! - `rule` is which rule a group has, and each rule has a module which applies it: `preferred_semver` (highest or lowest version, the
//!   default), `pinned`, `banned`, `ignored`, `same_range`, `same_minor`, `snapped_to`, `semver_range_only`, `catalog` and `catalog_defs`.
//! - `dependency_core` is a dependency within a group: its instances and what the rules worked out for it. `dependencies_by_position`
//!   gathers instances into them.
//! - `severity` is how seriously a group takes each state an instance can be in, and `registry_updates` chooses among the versions the
//!   registry has, for `update`.

use {
  crate::{
    cli::SortBy,
    context::Context,
    dependency::UpdateName,
    errors::UnsupportedConfigError,
    group_selector::GroupSelector,
    instance::{Instance, InstanceIdx, severity::SeverityMap},
    registry::updates::RegistryUpdates,
    sources::Sources,
  },
  itertools::Itertools,
  serde::Deserialize,
  serde_json::Value,
  std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
  },
};

mod alias_package_mismatch;
mod banned;
#[cfg(test)]
#[path = "version_group/bun_catalog_test.rs"]
mod bun_catalog_test;
mod catalog;
#[cfg(test)]
#[path = "version_group/catalog_addition_test.rs"]
mod catalog_addition_test;
mod catalog_defs;
#[cfg(test)]
#[path = "version_group/catalog_defs_test.rs"]
mod catalog_defs_test;
mod catalog_hold;
#[cfg(test)]
#[path = "version_group/catalog_test.rs"]
mod catalog_test;
mod consumers;
mod dependencies_by_position;
mod dependency_core;
mod duplicate_local_package;
mod ignored;
mod local_package;
mod minor_target;
mod missing_local_package;
mod pinned;
pub mod plainest;
mod preferred_range;
mod preferred_semver;
mod registry_updates;
mod rule;
mod same_minor;
mod same_range;
mod semver_range_only;
mod severity;
mod snapped_to;

pub use snapped_to::to_update_with;

/// When a version group has `preferVersion` set, this determines the direction
/// used to pick a winner among differing versions.
#[derive(Clone, Debug)]
pub enum PreferVersion {
  HighestSemver,
  LowestSemver,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnyVersionGroup {
  #[serde(default)]
  pub dependencies: Vec<String>,
  #[serde(default)]
  pub dependency_types: Vec<String>,
  #[serde(default)]
  pub label: String,
  #[serde(default)]
  pub packages: Vec<String>,
  #[serde(default)]
  pub specifier_types: Vec<String>,
  //
  pub is_banned: Option<bool>,
  pub is_ignored: Option<bool>,
  pub pin_version: Option<String>,
  pub policy: Option<String>,
  pub snap_to: Option<Vec<String>>,
  pub prefer_version: Option<String>,
  #[serde(default)]
  pub severity: SeverityMap,
  #[serde(flatten)]
  pub unknown_fields: HashMap<String, Value>,
}

#[cfg(test)]
pub(crate) use dependencies_by_position::add_instance_to_dependencies;
pub use {dependencies_by_position::DependenciesByPosition, dependency_core::DependencyCore, rule::Rule, severity::InstanceAction};
use {
  registry_updates::{highest_eligible_for, sort_updates_desc},
  severity::validate_severity,
};

/// The dependencies of a version group, by the name each is grouped under.
pub type Dependencies = BTreeMap<String, DependencyCore>;

pub(crate) const L1: &str = "  ";
pub(crate) const L2: &str = "    ";
pub(crate) const L3: &str = "      ";
pub(crate) const L4: &str = "        ";
pub(crate) const L5: &str = "          ";
pub(crate) const L6: &str = "            ";
pub(crate) const L7: &str = "              ";
pub(crate) const L8: &str = "                ";
pub(crate) const L9: &str = "                  ";
pub(crate) const L10: &str = "                    ";

/// The indent of a debug line `level` steps into a visit: `indent(3)` is
/// `L3`. For a line whose depth depends on where it is logged from.
pub(crate) fn indent(level: usize) -> &'static str {
  &L10[..level * 2]
}

#[cfg(test)]
#[path = "version_group/config_dependency_test.rs"]
mod config_dependency_test;

#[cfg(test)]
#[path = "version_group/dependencies_by_position_test.rs"]
mod dependencies_by_position_test;

#[cfg(test)]
#[path = "version_group/npm_overrides_test.rs"]
mod npm_overrides_test;
#[cfg(test)]
#[path = "version_group/pnpm_overrides_test.rs"]
mod pnpm_overrides_test;
#[cfg(test)]
#[path = "version_group/properties_test.rs"]
mod properties_test;
#[cfg(test)]
#[path = "version_group/sorted_instances_test.rs"]
mod sorted_instances_test;
#[cfg(test)]
#[path = "version_group/yarn_resolutions_test.rs"]
mod yarn_resolutions_test;

/// A group of the config file: the instances its selector claims, gathered
/// into dependencies, and the rule which says what version each should have.
#[derive(Debug)]
pub struct VersionGroup {
  selector: GroupSelector,
  dependencies: Dependencies,
  severity: SeverityMap,
  rule: Rule,
}

impl VersionGroup {
  /// A group with no dependencies yet, which takes every state as
  /// seriously as its rule does by default.
  fn new(selector: GroupSelector, rule: Rule) -> Self {
    Self {
      selector,
      dependencies: BTreeMap::new(),
      severity: SeverityMap::new(),
      rule,
    }
  }

  pub fn selector(&self) -> &GroupSelector {
    &self.selector
  }

  pub fn dependencies(&self) -> &Dependencies {
    &self.dependencies
  }

  /// Add an instance of a dependency to a group which may not have it yet.
  pub fn add_instance(&mut self, idx: InstanceIdx, instance: &Instance) {
    let name = instance.descriptor.internal_name.to_string();
    self
      .dependencies
      .entry(name.clone())
      .or_insert_with(|| DependencyCore::new(name))
      .add_instance(idx, instance);
  }

  /// Take out the instances at `first` and after, and any dependency left with
  /// none.
  pub fn forget_instances_from(&mut self, first: usize) {
    for dep in self.dependencies.values_mut() {
      dep.instances.retain(|idx| idx.0 < first);
    }
    self.dependencies.retain(|_, dep| !dep.instances.is_empty());
  }

  pub fn rule(&self) -> &Rule {
    &self.rule
  }

  pub fn judges_a_catalog_entry(&self, arena: &[Instance]) -> bool {
    self
      .dependencies
      .values()
      .flat_map(|dep| &dep.instances)
      .any(|idx| arena[idx.0].is_catalog_instance())
  }

  /// Give a group which has no dependencies yet all of its dependencies at
  /// once, each holding its instances: the result of calling `add_instance`
  /// for every one of those instances in the same order.
  pub fn add_dependencies(&mut self, dependencies: Vec<DependencyCore>) {
    debug_assert!(self.dependencies.is_empty(), "instances were already added one at a time");
    self.dependencies.extend(
      dependencies
        .into_iter()
        .map(|dependency| (dependency.internal_name.clone(), dependency)),
    );
  }

  pub fn visit(&self, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
    let dependencies = &self.dependencies;
    if self.rule.leaves_out_unread_entries() && self.judges_a_catalog_entry(&ctx.instances) {
      catalog::leave_out_unread_entries(dependencies, ctx);
    }
    if self.rule.compares_versions() {
      missing_local_package::mark(dependencies, ctx);
    }
    alias_package_mismatch::mark(dependencies, &self.rule, ctx);
    // An alias of another package depends on neither of two packages so named,
    // so is told apart first.
    if self.rule.compares_versions() {
      duplicate_local_package::mark(dependencies, ctx);
    }
    match &self.rule {
      Rule::Banned => banned::visit(dependencies, ctx),
      Rule::Catalog => catalog::visit(dependencies, ctx),
      Rule::CatalogDefs => catalog_defs::visit(dependencies, ctx, registry_updates),
      Rule::Ignored => ignored::visit(dependencies, ctx),
      Rule::Pinned { pin_version } => pinned::visit(dependencies, pin_version, ctx),
      Rule::PreferredSemver { prefer_highest } => preferred_semver::visit(dependencies, *prefer_highest, ctx, registry_updates),
      Rule::SameMinor { prefer_version } => same_minor::visit(dependencies, prefer_version, ctx),
      Rule::SameRange => same_range::visit(dependencies, ctx),
      Rule::SemverRangeOnly => semver_range_only::visit(dependencies, ctx, registry_updates),
      Rule::SnappedTo { snap_to } => snapped_to::visit(dependencies, snap_to, ctx),
    }
    // A pin or a snap target can name anything for a definition too.
    catalog::refuse_unreadable_definitions(dependencies, ctx);
  }

  pub fn variant_label(&self) -> &str {
    self.rule.label()
  }

  pub fn is_ignored(&self) -> bool {
    matches!(self.rule, Rule::Ignored)
  }

  /// Does `update` look for newer versions of this group's dependencies?
  pub fn is_updatable(&self) -> bool {
    self.rule.is_updatable()
  }

  pub fn get_sorted_dependencies(&self, sort: &SortBy) -> impl Iterator<Item = &DependencyCore> {
    self.dependencies.values().sorted_by(|a, b| match sort {
      SortBy::Count => b.instances.len().cmp(&a.instances.len()),
      SortBy::Name => Ordering::Equal,
    })
  }

  pub fn get_update_urls(&self, arena: &[Instance], filters: Option<&GroupSelector>) -> Option<Vec<UpdateName>> {
    self.is_updatable().then(|| {
      self
        .dependencies
        .values()
        .filter_map(|d| d.get_update_url(arena, filters))
        .collect()
    })
  }

  /// The group for every instance which no other group claims.
  pub fn get_catch_all() -> Self {
    let selector = GroupSelector::new(vec![], vec![], "Default Version Group".into(), vec![], vec![]).admitting_scoped_overrides();
    Self::new(selector, Rule::PreferredSemver { prefer_highest: true })
  }

  /// The group for the catalog definitions which no other group claims,
  /// which are the instances of these dependency types.
  pub fn for_catalog_definitions(catalog_dependency_types: Vec<String>) -> Self {
    let selector = GroupSelector::new(vec![], catalog_dependency_types, "Catalog Definitions".into(), vec![], vec![]);
    Self::new(selector, Rule::CatalogDefs)
  }

  /// Is this the group syncpack adds for catalog entries, with none to judge?
  /// The config file never asked for it, so there is nothing to show.
  pub fn is_empty_catalog_definitions(&self) -> bool {
    matches!(self.rule, Rule::CatalogDefs) && self.dependencies.is_empty()
  }

  /// The group which the config file describes at `versionGroups[index]`.
  pub fn from_config(group: AnyVersionGroup, index: usize, sources: &Sources) -> Result<Self, UnsupportedConfigError> {
    let rule = Rule::from_config(&group, sources)?;
    let severity = match rule.severity_keys() {
      Some(permitted_keys) => validate_severity(group.severity, rule.label(), index, permitted_keys)?,
      None => SeverityMap::new(),
    };
    let selector = GroupSelector::new(
      group.dependencies,
      group.dependency_types,
      group.label,
      group.packages,
      group.specifier_types,
    );
    Ok(Self {
      severity,
      ..Self::new(selector, rule)
    })
  }
}
