//! The rule of a version group: which version of a dependency its instances
//! should have.

use {
  super::{
    AnyVersionGroup, PreferVersion,
    severity::{
      BANNED_KEYS, CATALOG_KEYS, PINNED_KEYS, PREFERRED_SEMVER_KEYS, SAME_MINOR_KEYS, SAME_RANGE_KEYS, SEMVER_RANGE_ONLY_KEYS,
      SNAPPED_TO_KEYS,
    },
  },
  crate::{
    errors::UnsupportedConfigError,
    sources::{SourceIdx, Sources},
    specifier::Specifier,
  },
  log::warn,
  std::rc::Rc,
};

#[derive(Debug)]
pub enum Rule {
  /// The dependency should not be used at all.
  Banned,
  /// User-opt-in `policy: "catalog"` group. Enforces that claimed instances
  /// either ARE catalog definitions or use the `catalog:` protocol.
  Catalog,
  /// Auto-injected catch-all that claims catalog definition instances. Sits
  /// one slot above the existing `PreferredSemver` catch-all so user-defined
  /// groups can still claim catalog defs first (first-match-wins).
  CatalogDefs,
  /// The instances are left alone.
  Ignored,
  /// Every instance should have this version.
  Pinned { pin_version: Rc<Specifier> },
  /// Every instance should have the highest semver version among them, or
  /// the lowest. The default.
  PreferredSemver { prefer_highest: bool },
  /// Every instance should have the same major and minor version, which is
  /// the highest or lowest among them when that is asked for.
  SameMinor { prefer_version: Option<PreferVersion> },
  /// The semver range of every instance should satisfy all of the others.
  SameRange,
  /// Versions may differ: only the semver group of an instance applies.
  SemverRangeOnly,
  /// Every instance should have the version used by one of these packages.
  SnappedTo { snap_to: Vec<SourceIdx> },
}

impl Rule {
  /// The rule which a group of the config file asks for. A group can name
  /// several: the first of `isBanned`, `isIgnored`, `pinVersion`, `policy`,
  /// `snapTo` and `preferVersion` wins, and a group which names none prefers
  /// the highest semver version.
  pub(super) fn from_config(group: &AnyVersionGroup, sources: &Sources) -> Result<Self, UnsupportedConfigError> {
    if group.is_banned == Some(true) {
      Ok(Self::Banned)
    } else if group.is_ignored == Some(true) {
      Ok(Self::Ignored)
    } else if let Some(pin_version) = &group.pin_version {
      Ok(Self::Pinned {
        pin_version: Specifier::new(pin_version),
      })
    } else if let Some(policy) = &group.policy {
      Self::from_policy(policy, group.prefer_version.as_deref())
    } else if let Some(package_names) = &group.snap_to {
      Ok(Self::SnappedTo {
        snap_to: find_packages(package_names, sources),
      })
    } else {
      Ok(Self::PreferredSemver {
        prefer_highest: group.prefer_version.as_deref() != Some("lowestSemver"),
      })
    }
  }

  fn from_policy(policy: &str, prefer_version: Option<&str>) -> Result<Self, UnsupportedConfigError> {
    match policy {
      "sameRange" => Ok(Self::SameRange),
      "sameMinor" => Ok(Self::SameMinor {
        prefer_version: prefer_version.map(|prefer_version| match prefer_version {
          "lowestSemver" => PreferVersion::LowestSemver,
          _ => PreferVersion::HighestSemver,
        }),
      }),
      "catalog" => Ok(Self::Catalog),
      "semverRangeOnly" => Ok(Self::SemverRangeOnly),
      _ => Err(UnsupportedConfigError::InvalidVersionGroupPolicy(policy.to_string())),
    }
  }

  /// The name of this rule, as reports and errors give it.
  pub fn label(&self) -> &'static str {
    match self {
      Self::Banned => "Banned",
      Self::Catalog => "Catalog",
      Self::CatalogDefs => "CatalogDefs",
      Self::Ignored => "Ignored",
      Self::Pinned { .. } => "Pinned",
      Self::PreferredSemver { prefer_highest: true } => "HighestSemver",
      Self::PreferredSemver { prefer_highest: false } => "LowestSemver",
      Self::SameMinor { .. } => "SameMinor",
      Self::SameRange => "SameRange",
      Self::SemverRangeOnly => "SemverRangeOnly",
      Self::SnappedTo { .. } => "SnappedTo",
    }
  }

  /// The status codes whose severity the config file may set for a group
  /// with this rule. `None` for a rule which takes no severity from the
  /// config file: an ignored group produces no statuses, so what it is given
  /// is accepted and discarded.
  pub(super) fn severity_keys(&self) -> Option<&'static [&'static str]> {
    match self {
      Self::Banned => Some(BANNED_KEYS),
      Self::Catalog => Some(CATALOG_KEYS),
      Self::CatalogDefs | Self::Ignored => None,
      Self::Pinned { .. } => Some(PINNED_KEYS),
      Self::PreferredSemver { .. } => Some(PREFERRED_SEMVER_KEYS),
      Self::SameMinor { .. } => Some(SAME_MINOR_KEYS),
      Self::SameRange => Some(SAME_RANGE_KEYS),
      Self::SemverRangeOnly => Some(SEMVER_RANGE_ONLY_KEYS),
      Self::SnappedTo { .. } => Some(SNAPPED_TO_KEYS),
    }
  }

  /// Are the versions of its instances compared to decide what each should be?
  pub fn compares_versions(&self) -> bool {
    matches!(
      self,
      Self::PreferredSemver { .. } | Self::SameMinor { .. } | Self::SameRange | Self::SnappedTo { .. }
    )
  }

  /// Is a catalog entry which nothing reads left out of what this rule
  /// compares? It says nothing about what the project installs.
  pub fn leaves_out_unread_entries(&self) -> bool {
    matches!(self, Self::PreferredSemver { .. } | Self::SameMinor { .. } | Self::SameRange)
  }

  /// Does `update` look for newer versions of the dependencies of a group
  /// with this rule?
  pub fn is_updatable(&self) -> bool {
    matches!(
      self,
      Self::PreferredSemver { prefer_highest: true } | Self::CatalogDefs | Self::SemverRangeOnly
    )
  }
}

/// The packages with these names, having warned of each name which no
/// package has.
fn find_packages(package_names: &[String], sources: &Sources) -> Vec<SourceIdx> {
  package_names
    .iter()
    .flat_map(|name| {
      sources.find_package(name).or_else(|| {
        warn!("Invalid Snapped To Version Group: No package.json file found with a name property of '{name}'");
        None
      })
    })
    .collect()
}
