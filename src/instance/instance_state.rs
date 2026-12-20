use {
  crate::{catalog_name::CatalogName, specifier::Specifier},
  std::{cmp::Ordering, rc::Rc},
};

/// Strip the Debug payload so `NotUsingCatalog(..)` renders as `NotUsingCatalog`.
fn trim_variant_name(debug: String) -> String {
  let cut = debug.find(['(', ' ', '{']).unwrap_or(debug.len());
  debug[..cut].to_string()
}

/// The state of a dependency instance after validation.
#[derive(Clone, Debug)]
pub enum InstanceState {
  /// Initial state before inspection. Should not appear after visit_packages().
  Unknown,
  /// Instance follows all rules correctly.
  Valid(ValidInstance),
  /// Instance breaks rules in some way.
  Invalid(InvalidInstance),
  /// Instance represents a user misconfiguration.
  Suspect(SuspectInstance),
}

impl InstanceState {
  #[cfg(test)]
  pub fn valid(state: ValidInstance) -> Self {
    InstanceState::Valid(state)
  }

  #[cfg(test)]
  pub fn suspect(state: SuspectInstance) -> Self {
    InstanceState::Suspect(state)
  }

  #[cfg(test)]
  pub fn fixable(state: FixableInstance) -> Self {
    InstanceState::Invalid(InvalidInstance::Fixable(state))
  }

  #[cfg(test)]
  pub fn conflict(state: SemverGroupAndVersionConflict) -> Self {
    InstanceState::Invalid(InvalidInstance::Conflict(state))
  }

  #[cfg(test)]
  pub fn unfixable(state: UnfixableInstance) -> Self {
    InstanceState::Invalid(InvalidInstance::Unfixable(state))
  }

  pub fn get_status_type(&self) -> &'static str {
    match self {
      InstanceState::Unknown => "Unknown",
      InstanceState::Valid(_) => "Valid",
      InstanceState::Invalid(variant) => match variant {
        InvalidInstance::Fixable(_) => "Fixable",
        InvalidInstance::Unfixable(_) => "Unfixable",
        InvalidInstance::Conflict(_) => "Conflict",
      },
      InstanceState::Suspect(_) => "Suspect",
    }
  }

  pub fn get_name(&self) -> String {
    match self {
      InstanceState::Unknown => "Unknown".to_string(),
      InstanceState::Valid(variant) => trim_variant_name(format!("{variant:?}")),
      InstanceState::Invalid(variant) => match variant {
        InvalidInstance::Fixable(variant) => trim_variant_name(format!("{variant:?}")),
        InvalidInstance::Conflict(variant) => trim_variant_name(format!("{variant:?}")),
        InvalidInstance::Unfixable(variant) => trim_variant_name(format!("{variant:?}")),
      },
      InstanceState::Suspect(variant) => trim_variant_name(format!("{variant:?}")),
    }
  }

  pub fn get_severity(&self) -> u8 {
    match self {
      InstanceState::Unknown => 0,
      InstanceState::Valid(_) => 1,
      InstanceState::Invalid(_) => 2,
      InstanceState::Suspect(_) => 3,
    }
  }

  pub fn is_valid(&self) -> bool {
    matches!(self, InstanceState::Valid(_))
  }

  #[cfg(test)]
  pub fn is_invalid(&self) -> bool {
    matches!(self, InstanceState::Invalid(_))
  }

  pub fn is_banned(&self) -> bool {
    matches!(self, InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::IsBanned)))
  }

  pub fn is_outdated(&self) -> bool {
    matches!(
      self,
      InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::DiffersToNpmRegistry))
    )
  }
}

impl PartialEq for InstanceState {
  fn eq(&self, other: &Self) -> bool {
    match (self, other) {
      (InstanceState::Unknown, InstanceState::Unknown) => true,
      (InstanceState::Valid(a), InstanceState::Valid(b)) => a == b,
      (InstanceState::Invalid(a), InstanceState::Invalid(b)) => a == b,
      (InstanceState::Suspect(a), InstanceState::Suspect(b)) => a == b,
      _ => false,
    }
  }
}

impl Eq for InstanceState {}

impl PartialOrd for InstanceState {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

impl Ord for InstanceState {
  fn cmp(&self, other: &Self) -> Ordering {
    self.get_severity().cmp(&other.get_severity())
  }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ValidInstance {
  /// - ✓ Instance uses the catalog: protocol
  /// - ✓ The catalog it references defines the instance's dependency
  /// - ! In a catalog version group: the policy requires the catalog: protocol
  /// - ! In a highest/lowest semver group: the catalog: protocol wins over semver
  IsCatalog,
  /// - ✓ Instance is a catalog definition in pnpm-workspace.yaml or root package.json
  /// - ✓ Zero or more siblings use the catalog: protocol for this dependency
  IsCatalogDefinition,
  /// - ✓ Instance is configured to be ignored by Syncpack
  IsIgnored,
  /// - ✓ Instance is a pnpm override scoped to a parent or a range
  IsScopedOverride,
  /// - ✓ Instance removes a dependency from a pnpm override (`"-"`)
  IsOverrideRemoval,
  /// - ✓ Instance refers to a root dependency from an override (`$name`)
  IsOverrideReference,
  /// - ✓ Instance is a local package and its version is valid
  IsLocalAndValid,
  /// - ✓ Instance is identical to the version of its locally-developed package
  /// - ✓ Instance matches its semver group
  IsIdenticalToLocal,
  /// - ✓ Instance matches the version of its locally-developed package
  /// - ✓ Instance matches its semver group
  /// - ! Considered a loose match we should highlight
  SatisfiesLocal,
  /// - ✓ Instance is identical to highest/lowest semver in its group
  /// - ✓ Instance matches its semver group
  IsHighestOrLowestSemver,
  /// - ✓ Instance has same semver number as highest/lowest semver in its group
  /// - ✓ Instance matches its semver group
  /// - ✓ Range preferred by semver group satisfies the highest/lowest semver
  /// - ! Considered a loose match we should highlight
  SatisfiesHighestOrLowestSemver,
  /// - ! No Instances are simple semver
  /// - ✓ Instance is identical to every other instance in its version group
  IsNonSemverButIdentical,
  /// - ✓ Instance is identical to its pinned version group
  /// - ✓ Instance matches its semver group
  IsIdenticalToPin,
  /// - ✓ Instance's range satisfies all other ranges in its same range group
  /// - ✓ Instance matches its semver group
  SatisfiesSameRangeGroup,
  /// - ✓ Instance is in a SemverRangeOnly version group
  /// - ✓ Instance matches its semver group (or no range is enforced)
  /// - ! Cross-instance versions are not reconciled in this group
  MatchesSemverGroup,
  /// - ✓ Instance matches its same minor group
  /// - ✓ Instance matches its semver group
  SatisfiesSameMinorGroup,
  /// - ✓ Instance is identical to a matching snapTo instance
  /// - ✓ Instance matches its semver group
  IsIdenticalToSnapTarget,
  /// - ✓ Instance has same semver number as matching snapTo instance
  /// - ✓ Instance matches its semver group
  /// - ✓ Range preferred by semver group satisfies the matching snapTo instance
  /// - ! Considered a loose match we should highlight
  SatisfiesSnapTarget,
  /// - ✓ Instance is an entry of a catalog owned by a config dependency
  /// - ! Syncpack never changes it, so it is valid as it is
  IsReadOnlyAndValid,
  /// - ✓ Instance is identical to the read-only entry of its group
  /// - ✓ Instance matches its semver group
  IsIdenticalToReadOnly,
  /// - ✓ Instance has the same version number as the read-only entry of its group
  /// - ✓ Instance matches its semver group
  /// - ✓ Range preferred by semver group satisfies the read-only entry
  /// - ! Considered a loose match we should highlight
  SatisfiesReadOnly,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum InvalidInstance {
  Fixable(FixableInstance),
  Unfixable(UnfixableInstance),
  Conflict(SemverGroupAndVersionConflict),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum FixableInstance {
  /// - ✘ Instance is in a banned version group
  IsBanned,
  /// - ✓ Instance is in a highest/lowest semver group
  /// - ✓ One or more other instances use the catalog: protocol
  /// - ✓ Every catalog: instance in the group references the same catalog
  /// - ✓ That catalog defines the instance's dependency
  /// - ✘ Instance does not use the catalog: protocol
  /// - ! catalog: protocol wins
  DiffersToCatalog,
  /// - ✓ Instance is in a catalog version group
  /// - ✓ Instance's dependency is defined in exactly one catalog
  /// - ✘ Instance does not use the catalog: protocol
  /// - ! Fix: replace specifier with `catalog:` or `catalog:{name}`
  /// - Carries the target catalog name.
  NotUsingCatalog(CatalogName),
  /// In a catalog version group:
  /// - ✓ Project has 0 or 1 catalogs
  /// - ✓ With 0 catalogs: the package manager can create catalogs
  /// - ✘ Instance's dependency is not defined in any catalog
  /// - ✘ Instance does not use the catalog: protocol
  /// - ! The winner is the specifier every other instance shares, or else the highest semver
  ///
  /// In a highest/lowest semver group:
  /// - ✓ One or more other instances use the catalog: protocol
  /// - ✓ Every catalog: instance in the group references the same catalog
  /// - ✓ The package manager can create catalogs
  /// - ✘ The referenced catalog does not define the dependency
  /// - ✘ Instance does not use the catalog: protocol
  /// - ! The winner is the specifier every other instance shares, or else the highest semver, or the lowest in a lowestSemver group
  ///
  /// - ! Fix: add the winner to the catalog and replace the specifier with a reference to it
  /// - `catalog_name` carries the target catalog
  /// - `winning_specifier` carries the winner
  MissingFromCatalog {
    catalog_name: CatalogName,
    winning_specifier: Rc<Specifier>,
  },
  /// - ✘ Instance mismatches the version of its locally-developed package
  /// - ! Fix: replace the specifier with the local version, in the range of its semver group if it has one
  DiffersToLocal,
  /// - ✓ A catalog owned by a config dependency defines this dependency in its group
  /// - ✘ Instance mismatches that read-only entry
  /// - ! Fix: replace the specifier with the read-only entry's, in the range of its semver group if it has one
  DiffersToReadOnly,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ A catalog owned by a config dependency defines this dependency in its group
  /// - ✘ Instance's MAJOR.MINOR mismatches that read-only entry
  /// - ! Fix: update to the read-only entry's version, or copy it as written when it has none
  /// - ! Range selection (in priority order):
  ///     1. If instance has a semver group with a safe preferred range → use preferred range
  ///     2. If instance has no semver group and on-disk range is safe → preserve on-disk range
  ///     3. Otherwise → force ~ (sameMinor policy wins over unsafe ranges)
  DiffersToReadOnlyMinor,
  /// - ✘ Instance mismatches highest/lowest semver in its group
  DiffersToHighestOrLowestSemver,
  /// - ✘ Instance is older than highest semver published to the registry
  DiffersToNpmRegistry,
  /// - ✘ Instance mismatches the matching snapTo instance
  DiffersToSnapTarget,
  /// - ✘ Instance mismatches its pinned version group
  DiffersToPin,
  /// - ✓ Instance has same semver number as highest/lowest semver in its group
  /// - ✘ Instance mismatches its semver group
  /// - ✓ Range preferred by semver group satisfies the highest/lowest semver
  /// - ✓ Fixing the semver range satisfy both groups
  SemverRangeMismatch,
  /// - ✓ Instance has same semver number as its pinned version group
  /// - ✓ Instance matches its semver group
  /// - ! The semver group requires a range which is different to the pinned version
  /// - ! Pinned version wins
  PinOverridesSemverRange,
  /// - ✓ Instance has same semver number as its pinned version group
  /// - ✘ Instance mismatches its semver group
  /// - ! The semver group requires a range which is different to the pinned version
  /// - ! Pinned version wins
  PinOverridesSemverRangeMismatch,
  /// - ✓ Instance has same major.minor as all other instances in its group
  /// - ✓ Instance matches its semver group
  /// - ! The semver group requires a range which would break same minor policy
  /// - ! Same minor policy wins
  SameMinorOverridesSemverRange,
  /// - ✓ Instance has same major.minor as all other instances in its group
  /// - ✘ Instance mismatches its semver group
  /// - ! The semver group requires a range which would break same minor policy
  /// - ! Same minor policy wins
  SameMinorOverridesSemverRangeMismatch,
  /// - ✓ Instance is in a sameMinor version group with preferVersion set
  /// - ✓ All instances share the same MAJOR version
  /// - ✘ Instance's MAJOR.MINOR is not the highest (or lowest) MAJOR.MINOR in the group
  /// - ! Fix: update to the preferred MAJOR.MINOR target
  /// - ! Range selection (in priority order):
  ///     1. If instance has a semver group with a safe preferred range → use preferred range
  ///     2. If instance has no semver group and on-disk range is safe → preserve on-disk range
  ///     3. Otherwise → force ~ (sameMinor policy wins over unsafe ranges)
  DiffersToHighestOrLowestSemverMinor,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum UnfixableInstance {
  /// - ✘ Instance depends on a local package whose package.json version is not exact semver
  /// - ? We can't know what the version should be
  DependsOnInvalidLocalPackage,
  /// - ✘ Instance mismatches others in its group
  /// - ✘ One or more Instances are not simple semver
  /// - ? We can't know what's right or what isn't
  NonSemverMismatch,
  /// - ✘ Instance mismatches its same range group
  /// - ✘ Instance's range doesn't satisfy all other ranges in its same range group
  /// - ? Instance has no semver group
  /// - ? We can't know what range the user wants and have to ask them
  SameRangeMismatch,
  /// - ✘ Instance mismatches its same minor group
  /// - ? Instance has no semver group
  /// - ? We can't know what range the user wants and have to ask them
  SameMinorMismatch,
  /// - ✘ Instance is in a sameMinor version group
  /// - ✘ One or more other instances have a different MAJOR version
  /// - ? Crossing a major version boundary is unsafe
  /// - ? We cannot know which MAJOR the user wants and have to ask them
  SameMinorHasMajorMismatch,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ A catalog owned by a config dependency defines this dependency in its group
  /// - ✘ That read-only entry allows versions of more than one MAJOR.MINOR
  /// - ? Syncpack cannot change it: the config dependency must narrow its range
  SameMinorBlockedByReadOnly,
  /// - ✓ Catalogs owned by two or more config dependencies define this dependency in its group
  /// - ✘ Those read-only entries disagree by the rule of the version group: their text differs, their ranges do not all overlap
  ///   (sameRange), or they are not all on one MAJOR.MINOR (sameMinor)
  /// - ? Syncpack cannot change them and cannot know which one the user wants
  ReadOnlyMismatch,
  /// - ✓ Instance is an entry of a catalog owned by a config dependency
  /// - ✘ It mismatches the version of the locally-developed package of the same name
  /// - ? Syncpack cannot change it: publish a new version of the config dependency
  ReadOnlyDiffersToLocal,
  /// - ✓ Instance is in a catalog version group
  /// - ✓ The catalog the dependency should be added to is owned by a config dependency
  /// - ✘ That catalog does not define the dependency
  /// - ? Syncpack cannot write to a config dependency
  MissingFromReadOnlyCatalog,
  /// - ✓ Instance is in a catalog version group
  /// - ✓ It should use `catalog:<name>`, the only catalog which defines it
  /// - ✘ That catalog's entry is owned by a config dependency and differs to the local package's version
  /// - ? Syncpack cannot change it, so it won't move the instance onto it until the config dependency is republished
  NotUsingCatalogBlockedByStaleEntry,
  /// In a catalog version group:
  /// - ✓ Project has 0 or 1 catalogs
  /// - ✓ With 0 catalogs: the package manager can create catalogs
  /// - ✘ Instance's dependency is not defined in any catalog
  /// - ✘ Instance does not use the catalog: protocol
  ///
  /// In a highest/lowest semver group:
  /// - ✓ One or more other instances use the catalog: protocol
  /// - ✓ Every catalog: instance in the group references the same catalog
  /// - ✓ The package manager can create catalogs
  /// - ✘ The referenced catalog does not define the dependency
  /// - ✘ Instance does not use the catalog: protocol
  ///
  /// - ✘ The specifiers of the instances which would define it differ
  /// - ✘ At least one of those specifiers is not semver
  /// - ? Syncpack cannot pick which specifier to enshrine in the catalog
  /// - Carries the target catalog name.
  MissingFromCatalogAndNonSemverMismatch(CatalogName),
  /// - ✓ Instance is in a catalog version group
  /// - ✓ Two or more catalogs exist in the project
  /// - ✓ Instance's dependency is defined in zero OR two-or-more of those catalogs
  /// - ✘ Instance does not use the catalog: protocol
  /// - ? Syncpack cannot determine which catalog the dependency belongs to
  NotUsingCatalogAndCatalogUnknown,
  /// - ✓ Instance is in a highest/lowest semver group
  /// - ✓ The catalog: instances in the group reference two or more different catalogs
  /// - ✘ Instance does not use the catalog: protocol
  /// - ? Syncpack cannot determine which catalog the instance should use
  DiffersToCatalogAndCatalogsDisagree,
  /// In a catalog version group:
  /// - ✓ Project has 0 catalogs
  /// - ✘ Instance does not use the catalog: protocol
  ///
  /// In a highest/lowest semver group:
  /// - ✓ One or more other instances use the catalog: protocol
  /// - ✓ Every catalog: instance in the group references the same catalog
  /// - ✘ The referenced catalog does not define the dependency
  /// - ✘ Instance does not use the catalog: protocol
  ///
  /// - ✘ The package manager cannot create catalogs: npm, Yarn before 4.10, Bun without a root package.json, or unknown
  /// - ? Cannot infer which file to define the catalog in
  CannotInferCatalogFile,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum SemverGroupAndVersionConflict {
  /// - ✓ Instance has same semver number as highest/lowest semver in its group
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the highest/lowest semver
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithHighestOrLowestSemver,
  /// - ✓ Instance has same semver number as highest/lowest semver in its group
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the highest/lowest semver
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithHighestOrLowestSemver,
  /// - ✓ Instance has same semver number as the matching snapTo instance
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the matching snapTo instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithSnapTarget,
  /// - ✓ Instance has same semver number as the matching snapTo instance
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the matching snapTo instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithSnapTarget,
  /// - ✓ Instance has same semver number as local instance in its group
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the local instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithLocal,
  /// - ✓ Instance has same semver number as local instance
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the local instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithLocal,
  /// - ✓ Instance has same semver number as the read-only entry of its group
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the read-only entry
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithReadOnly,
  /// - ✓ Instance has same semver number as the read-only entry of its group
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the read-only entry
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithReadOnly,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum SuspectInstance {
  /// - ✘ Local Instance is in a banned version group
  /// - ✘ Misconfiguration: Syncpack refuses to change local dependency specifiers
  RefuseToBanLocal,
  /// - ✘ Local Instance mismatches its pinned version group
  /// - ✘ Misconfiguration: Syncpack refuses to change local dependency specifiers
  RefuseToPinLocal,
  /// - ✘ Local Instance is in a snapped to version group
  /// - ✘ An Instance of this dependency was found in the snapped to package
  /// - ✘ Misconfiguration: Syncpack refuses to change local dependency specifiers
  RefuseToSnapLocal,
  /// - ! Local Instance has no version property
  /// - ! Not an error on its own unless an instance of it mismatches
  InvalidLocalVersion,
  /// - ✓ Instance is in a snapped to version group
  /// - ✘ An instance of the same dependency was not found in any of the snapped to packages
  /// - ! This is a misconfiguration resulting in this instance being orphaned
  DependsOnMissingSnapTarget,
  /// - ✓ Instance uses the catalog: protocol (bare `catalog:` or `catalog:name`)
  /// - ✓ Instance is in a catalog version group, OR in a highest/lowest semver group
  /// - ✘ The referenced catalog does not exist OR the dep name is not defined in it
  DependsOnMissingCatalogDefinition,
  /// - ✓ Instance is in a catalog version group
  /// - ✓ Instance is a local instance (its own package.json `/version` property)
  /// - ✘ Local instances cannot use the catalog: protocol
  /// - ! Reconfigure version groups to exclude local instances from the catalog group
  RefuseToCatalogLocal,
  /// - ✘ Read-only Instance is in a banned version group
  /// - ✘ Misconfiguration: Syncpack cannot change an entry of a catalog owned by a config dependency
  RefuseToBanReadOnly,
  /// - ✘ Read-only Instance mismatches its pinned version group
  /// - ✘ Misconfiguration: Syncpack cannot change an entry of a catalog owned by a config dependency
  RefuseToPinReadOnly,
  /// - ✘ Read-only Instance mismatches the matching snapTo instance
  /// - ✘ Misconfiguration: Syncpack cannot change an entry of a catalog owned by a config dependency
  RefuseToSnapReadOnly,
  /// - ✓ Instance uses, or should use, a catalog owned by a config dependency
  /// - ✘ That config dependency is not installed, so its catalog is unknown
  /// - ! Run pnpm install
  DependsOnUninstalledCatalog,
  /// - ✓ Instance uses the catalog: protocol
  /// - ✓ The catalog is owned by a config dependency
  /// - ✘ Its entry mismatches the version of the locally-developed package of the same name
  /// - ! Publish a new version of the config dependency
  DependsOnStaleReadOnlyEntry,
}
