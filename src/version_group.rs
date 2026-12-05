//! Version groups: the rules which say what version of a dependency each
//! instance of it should have.
//!
//! - `VersionGroup` (this file) is one group of any kind, made from the config file by `from_config`. Its `visit` applies the rules of its
//!   kind.
//! - Each kind of group has a module with its rules: `preferred_semver` (highest or lowest version, the default), `pinned`, `banned`,
//!   `ignored`, `same_range`, `same_minor`, `snapped_to`, `semver_range_only`, `catalog` and `catalog_defs`.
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
    instance::{Instance, severity::SeverityMap},
    registry::updates::RegistryUpdates,
    sources::Sources,
    specifier::Specifier,
  },
  itertools::Itertools,
  log::warn,
  serde::Deserialize,
  serde_json::Value,
  std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
  },
};

mod banned;
#[cfg(test)]
#[path = "version_group/bun_catalog_test.rs"]
mod bun_catalog_test;
mod catalog;
mod catalog_defs;
#[cfg(test)]
#[path = "version_group/catalog_defs_test.rs"]
mod catalog_defs_test;
#[cfg(test)]
#[path = "version_group/catalog_test.rs"]
mod catalog_test;
mod dependencies_by_position;
mod dependency_core;
mod ignored;
mod pinned;
mod preferred_range;
mod preferred_semver;
mod registry_updates;
mod same_minor;
mod same_range;
mod semver_range_only;
mod severity;
mod snapped_to;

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
pub use {
  banned::BannedGroup, catalog::CatalogGroup, catalog_defs::CatalogDefsGroup, dependencies_by_position::DependenciesByPosition,
  dependency_core::DependencyCore, ignored::IgnoredGroup, pinned::PinnedGroup, preferred_semver::PreferredSemverGroup,
  same_minor::SameMinorGroup, same_range::SameRangeGroup, semver_range_only::SemverRangeOnlyGroup, severity::InstanceAction,
  snapped_to::SnappedToGroup,
};
use {
  registry_updates::{highest_eligible_for, sort_updates_desc},
  severity::{
    BANNED_KEYS, CATALOG_KEYS, PINNED_KEYS, PREFERRED_SEMVER_KEYS, SAME_MINOR_KEYS, SAME_RANGE_KEYS, SEMVER_RANGE_ONLY_KEYS,
    SNAPPED_TO_KEYS, validate_severity,
  },
};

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
#[path = "version_group/dependencies_by_position_test.rs"]
mod dependencies_by_position_test;

#[cfg(test)]
#[path = "version_group/sorted_instances_test.rs"]
mod sorted_instances_test;

#[derive(Debug)]
pub enum VersionGroup {
  Banned(BannedGroup),
  /// User-opt-in `policy: "catalog"` group. Enforces that claimed instances
  /// either ARE catalog definitions or use the `catalog:` protocol.
  Catalog(CatalogGroup),
  /// Auto-injected catch-all that claims catalog definition instances. Sits
  /// one slot above the existing `PreferredSemver` catch-all so user-defined
  /// groups can still claim catalog defs first (first-match-wins).
  CatalogDefs(CatalogDefsGroup),
  Ignored(IgnoredGroup),
  Pinned(PinnedGroup),
  PreferredSemver(PreferredSemverGroup),
  SameMinor(SameMinorGroup),
  SameRange(SameRangeGroup),
  SemverRangeOnly(SemverRangeOnlyGroup),
  SnappedTo(SnappedToGroup),
}

impl VersionGroup {
  pub fn selector(&self) -> &GroupSelector {
    match self {
      Self::Banned(g) => &g.selector,
      Self::Catalog(g) => &g.selector,
      Self::CatalogDefs(g) => &g.selector,
      Self::Ignored(g) => &g.selector,
      Self::Pinned(g) => &g.selector,
      Self::PreferredSemver(g) => &g.selector,
      Self::SameMinor(g) => &g.selector,
      Self::SameRange(g) => &g.selector,
      Self::SemverRangeOnly(g) => &g.selector,
      Self::SnappedTo(g) => &g.selector,
    }
  }

  pub fn dependencies(&self) -> &BTreeMap<String, DependencyCore> {
    match self {
      Self::Banned(g) => &g.dependencies,
      Self::Catalog(g) => &g.dependencies,
      Self::CatalogDefs(g) => &g.dependencies,
      Self::Ignored(g) => &g.dependencies,
      Self::Pinned(g) => &g.dependencies,
      Self::PreferredSemver(g) => &g.dependencies,
      Self::SameMinor(g) => &g.dependencies,
      Self::SameRange(g) => &g.dependencies,
      Self::SemverRangeOnly(g) => &g.dependencies,
      Self::SnappedTo(g) => &g.dependencies,
    }
  }

  fn dependencies_mut(&mut self) -> &mut BTreeMap<String, DependencyCore> {
    match self {
      Self::Banned(g) => &mut g.dependencies,
      Self::Catalog(g) => &mut g.dependencies,
      Self::CatalogDefs(g) => &mut g.dependencies,
      Self::Ignored(g) => &mut g.dependencies,
      Self::Pinned(g) => &mut g.dependencies,
      Self::PreferredSemver(g) => &mut g.dependencies,
      Self::SameMinor(g) => &mut g.dependencies,
      Self::SameRange(g) => &mut g.dependencies,
      Self::SemverRangeOnly(g) => &mut g.dependencies,
      Self::SnappedTo(g) => &mut g.dependencies,
    }
  }

  /// Give a group which has no dependencies yet all of its dependencies at
  /// once, each holding its instances: the result of calling `add_instance`
  /// for every one of those instances in the same order.
  pub fn add_dependencies(&mut self, dependencies: Vec<DependencyCore>) {
    let own = self.dependencies_mut();
    debug_assert!(own.is_empty(), "instances were already added one at a time");
    own.extend(
      dependencies
        .into_iter()
        .map(|dependency| (dependency.internal_name.clone(), dependency)),
    );
  }

  pub fn visit(&self, ctx: &Context, registry_updates: &Option<RegistryUpdates>) {
    match self {
      Self::Banned(g) => g.visit(ctx, registry_updates),
      Self::Catalog(g) => g.visit(ctx, registry_updates),
      Self::CatalogDefs(g) => g.visit(ctx, registry_updates),
      Self::Ignored(g) => g.visit(ctx, registry_updates),
      Self::Pinned(g) => g.visit(ctx, registry_updates),
      Self::PreferredSemver(g) => g.visit(ctx, registry_updates),
      Self::SameMinor(g) => g.visit(ctx, registry_updates),
      Self::SameRange(g) => g.visit(ctx, registry_updates),
      Self::SemverRangeOnly(g) => g.visit(ctx, registry_updates),
      Self::SnappedTo(g) => g.visit(ctx, registry_updates),
    }
  }

  pub fn variant_label(&self) -> &str {
    match self {
      Self::Banned(_) => "Banned",
      Self::Catalog(_) => "Catalog",
      Self::CatalogDefs(_) => "CatalogDefs",
      Self::Ignored(_) => "Ignored",
      Self::Pinned(_) => "Pinned",
      Self::PreferredSemver(g) => {
        if g.prefer_highest {
          "HighestSemver"
        } else {
          "LowestSemver"
        }
      }
      Self::SameMinor(_) => "SameMinor",
      Self::SameRange(_) => "SameRange",
      Self::SemverRangeOnly(_) => "SemverRangeOnly",
      Self::SnappedTo(_) => "SnappedTo",
    }
  }

  pub fn is_ignored(&self) -> bool {
    matches!(self, Self::Ignored(_))
  }

  pub fn get_sorted_dependencies(&self, sort: &SortBy) -> impl Iterator<Item = &DependencyCore> {
    self.dependencies().values().sorted_by(|a, b| match sort {
      SortBy::Count => b.instances.len().cmp(&a.instances.len()),
      SortBy::Name => Ordering::Equal,
    })
  }

  pub fn get_update_urls(&self, arena: &[Instance]) -> Option<Vec<UpdateName>> {
    match self {
      Self::PreferredSemver(g) if g.prefer_highest => Some(g.dependencies.values().filter_map(|d| d.get_update_url(arena)).collect()),
      Self::CatalogDefs(g) => Some(g.dependencies.values().filter_map(|d| d.get_update_url(arena)).collect()),
      Self::SemverRangeOnly(g) => Some(g.dependencies.values().filter_map(|d| d.get_update_url(arena)).collect()),
      _ => None,
    }
  }

  pub fn get_catch_all() -> Self {
    Self::PreferredSemver(PreferredSemverGroup {
      selector: GroupSelector::new(vec![], vec![], "Default Version Group".into(), vec![], vec![]),
      dependencies: BTreeMap::new(),
      prefer_highest: true,
      severity: SeverityMap::new(),
    })
  }

  pub fn from_config(group: AnyVersionGroup, index: usize, sources: &Sources) -> Result<Self, UnsupportedConfigError> {
    let selector = GroupSelector::new(
      group.dependencies,
      group.dependency_types,
      group.label,
      group.packages,
      group.specifier_types,
    );

    if let Some(true) = group.is_banned {
      let severity = validate_severity(group.severity, "Banned", index, BANNED_KEYS)?;
      return Ok(Self::Banned(BannedGroup {
        selector,
        dependencies: BTreeMap::new(),
        severity,
      }));
    }
    if let Some(true) = group.is_ignored {
      // Ignored produces no statuses; severity is accepted and discarded.
      return Ok(Self::Ignored(IgnoredGroup {
        selector,
        dependencies: BTreeMap::new(),
        severity: SeverityMap::new(),
      }));
    }
    if let Some(pin_version) = &group.pin_version {
      let severity = validate_severity(group.severity, "Pinned", index, PINNED_KEYS)?;
      return Ok(Self::Pinned(PinnedGroup {
        selector,
        dependencies: BTreeMap::new(),
        pin_version: Specifier::new(pin_version),
        severity,
      }));
    }
    if let Some(policy) = &group.policy {
      if policy == "sameRange" {
        let severity = validate_severity(group.severity, "SameRange", index, SAME_RANGE_KEYS)?;
        return Ok(Self::SameRange(SameRangeGroup {
          selector,
          dependencies: BTreeMap::new(),
          severity,
        }));
      } else if policy == "sameMinor" {
        let severity = validate_severity(group.severity, "SameMinor", index, SAME_MINOR_KEYS)?;
        let prefer_version = group.prefer_version.as_ref().map(|pv| {
          if pv == "lowestSemver" {
            PreferVersion::LowestSemver
          } else {
            PreferVersion::HighestSemver
          }
        });
        return Ok(Self::SameMinor(SameMinorGroup {
          selector,
          dependencies: BTreeMap::new(),
          prefer_version,
          severity,
        }));
      } else if policy == "catalog" {
        let severity = validate_severity(group.severity, "Catalog", index, CATALOG_KEYS)?;
        return Ok(Self::Catalog(CatalogGroup {
          selector,
          dependencies: BTreeMap::new(),
          severity,
        }));
      } else if policy == "semverRangeOnly" {
        let severity = validate_severity(group.severity, "SemverRangeOnly", index, SEMVER_RANGE_ONLY_KEYS)?;
        return Ok(Self::SemverRangeOnly(SemverRangeOnlyGroup {
          selector,
          dependencies: BTreeMap::new(),
          severity,
        }));
      } else {
        return Err(UnsupportedConfigError::InvalidVersionGroupPolicy(policy.clone()));
      }
    }
    if let Some(snap_to) = &group.snap_to {
      let severity = validate_severity(group.severity, "SnappedTo", index, SNAPPED_TO_KEYS)?;
      return Ok(Self::SnappedTo(SnappedToGroup {
        selector,
        dependencies: BTreeMap::new(),
        snap_to: snap_to
          .iter()
          .flat_map(|name| {
            sources.find_package(name).or_else(|| {
              warn!("Invalid Snapped To Version Group: No package.json file found with a name property of '{name}'");
              None
            })
          })
          .collect(),
        severity,
      }));
    }
    if let Some(prefer_version) = &group.prefer_version {
      let prefer_highest = prefer_version != "lowestSemver";
      let group_type = if prefer_highest { "HighestSemver" } else { "LowestSemver" };
      let severity = validate_severity(group.severity, group_type, index, PREFERRED_SEMVER_KEYS)?;
      return Ok(Self::PreferredSemver(PreferredSemverGroup {
        selector,
        dependencies: BTreeMap::new(),
        prefer_highest,
        severity,
      }));
    }
    let severity = validate_severity(group.severity, "HighestSemver", index, PREFERRED_SEMVER_KEYS)?;
    Ok(Self::PreferredSemver(PreferredSemverGroup {
      selector,
      dependencies: BTreeMap::new(),
      prefer_highest: true,
      severity,
    }))
  }
}
