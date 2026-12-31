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

  /// Would `fix` or `update` change it, were it not in a config dependency?
  pub fn is_blocked_by_config_dependency(&self) -> bool {
    matches!(
      self,
      InstanceState::Invalid(InvalidInstance::Unfixable(
        UnfixableInstance::IsBannedInConfigDependency
          | UnfixableInstance::DiffersToPinInConfigDependency
          | UnfixableInstance::DiffersToSnapTargetInConfigDependency
          | UnfixableInstance::SemverRangeMismatchInConfigDependency
          | UnfixableInstance::BreaksSameMinorInConfigDependency
          | UnfixableInstance::DiffersToLocalMinorInConfigDependency
          | UnfixableInstance::DiffersToLocalInConfigDependency
          | UnfixableInstance::DiffersToNpmRegistryInConfigDependency
          | UnfixableInstance::DiffersToHighestOrLowestSemverInConfigDependency
          | UnfixableInstance::DiffersToCatalogInConfigDependency
          | UnfixableInstance::NotUsingCatalogInConfigDependency
          | UnfixableInstance::MissingFromCatalogInConfigDependency { .. }
      ))
    )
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
  /// - ✓ Instance is written differently from the version of its locally-developed package
  /// - ✓ It still gets that version
  /// - ! Considered a loose match we should highlight
  SatisfiesLocal,
  /// - ✓ Instance is identical to highest/lowest semver in its group
  /// - ✓ No semver group asks for a range which could be written on it
  IsHighestOrLowestSemver,
  /// - ✓ Instance is written differently from the highest/lowest semver in its group, as its semver group asks
  /// - ✓ It still allows that version
  /// - ! Considered a loose match we should highlight
  SatisfiesHighestOrLowestSemver,
  /// - ! No Instances are simple semver
  /// - ✓ Instance is identical to every other instance in its version group
  IsNonSemverButIdentical,
  /// - ✓ Instance is identical to its pinned version group
  /// - ✓ No semver group asks for a different range which could be written on it
  IsIdenticalToPin,
  /// - ✓ Instance is identical to the pinned version
  /// - ! Its semver group asks for a different range
  /// - ! Pinned version wins
  IsIdenticalToPinOverSemverRange,
  /// - ✓ Instance is in a highestSemver or lowestSemver version group
  /// - ✓ Instance is identical to the highest or lowest version
  /// - ! Its semver group asks for `*`
  /// - ✘ Another instance cannot take that version
  /// - ! The version group wins, or nothing would have the version
  IsHighestOrLowestSemverOverSemverRange,
  /// - ✓ Instance's range satisfies all other ranges in its same range group
  /// - ✓ Instance matches its semver group
  SatisfiesSameRangeGroup,
  /// - ✓ Instance satisfies every other instance in its group
  /// - ! Following its semver group would stop that
  /// - ! Same range policy wins
  SatisfiesSameRangeOverSemverRange,
  /// - ✓ Instance is in a SemverRangeOnly version group
  /// - ✓ Instance matches its semver group (or no range is enforced)
  /// - ! Cross-instance versions are not reconciled in this group
  MatchesSemverGroup,
  /// - ✓ Instance matches its same minor group
  /// - ✓ Instance matches its semver group
  SatisfiesSameMinorGroup,
  /// - ✓ Instance matches its same minor group
  /// - ✓ Instance's range is exact or ~
  /// - ! Its semver group asks for a range which would break same minor policy
  /// - ! Same minor policy wins
  SatisfiesSameMinorOverSemverRange,
  /// - ✓ Instance is identical to a matching snapTo instance
  /// - ✓ No semver group asks for a range which could be written on it
  IsIdenticalToSnapTarget,
  /// - ✓ Instance is in a snapped to version group
  /// - ✓ Instance is identical to its snap target, a `workspace:` specifier
  ///   with no version
  /// - ! Its semver group asks for a different range, and the target wins
  IsIdenticalToSnapTargetOverSemverRange,
  /// - ✓ Instance is written differently from the matching snapTo instance, as its semver group asks
  /// - ✓ It still allows that version
  /// - ! Considered a loose match we should highlight
  SatisfiesSnapTarget,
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
  /// - ✘ Instance specifier is not the local version in the form its semver group and strict mode require
  /// - ! Fix: replace the specifier with the local version, in the range of its semver group if it has one
  /// - ! A range that would not satisfy the local version gives MatchConflictsWithLocal or MismatchConflictsWithLocal instead
  DiffersToLocal,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ The dependency is a package developed in this monorepo
  /// - ✘ Instance's MAJOR.MINOR is not that of the local package
  /// - ! Fix: write its version, with a range which cannot leave its minor
  DiffersToLocalMinor,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ Other instances use `catalog:`, all referencing one catalog, which defines the dependency
  /// - ✘ Instance's MAJOR.MINOR is not that of the catalog's entry
  /// - ! Fix: write `catalog:`
  DiffersToCatalogMinor,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ Other instances use `catalog:`, and no catalog they reference defines this one's dependency
  /// - ✘ Instance's MAJOR.MINOR is not that of the catalog entries for its dependency group
  /// - ! Fix: write their version, with a range which cannot leave its minor
  DiffersToCatalogMinorAndMissingFromCatalog,
  /// - ✘ Instance mismatches highest/lowest semver in its group
  DiffersToHighestOrLowestSemver,
  /// - ✘ Instance is older than highest semver published to the registry
  DiffersToNpmRegistry,
  /// - ✘ Instance mismatches the matching snapTo instance
  DiffersToSnapTarget,
  /// - ✘ Instance mismatches its pinned version group
  DiffersToPin,
  /// - ✘ Instance does not have the range its semver group asks for
  /// - ✓ Its version group has no other fault to find with it
  /// - ✓ Fix: write that range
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
  /// - ✘ Instance's range, such as ^, would allow another minor to be installed
  /// - ✓ It has no semver group, or matches one which asks for that range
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
  /// - ✓ Instance is in a sameMinor version group
  /// - ✘ Instance names no minor, such as `^1` or `*`
  /// - ✓ Other instances name a minor, and they agree or preferVersion chooses
  /// - ! Fix: write that version, with a range which cannot leave its minor
  SameMinorMissingMinorNumber,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum UnfixableInstance {
  /// - ✘ Instance depends on a local package whose package.json version is not exact semver
  /// - ? We can't know what the version should be
  DependsOnInvalidLocalPackage,
  /// - ✓ Instance is in a highestSemver, lowestSemver, sameRange, sameMinor or snapped to version group
  /// - ✘ Instance uses `workspace:` for a package which is not developed in this monorepo
  /// - ? It cannot be installed, so we have to ask what was meant
  DependsOnMissingLocalPackage,
  /// - ✓ Instance is in a version group where the local package's version
  ///   decides
  /// - ✘ Two packages in this monorepo share the name it depends on
  /// - ? There is no one local version to follow
  DependsOnDuplicateLocalPackage,
  /// - ✓ Instance is in a version group where syncpack chooses the version
  /// - ✘ Instance's alias installs a different package from others of its name
  /// - ? Their versions cannot be compared, so we have to ask what was meant
  AliasPackageMismatch,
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
  /// - ✓ Instance is in a sameMinor version group
  /// - ✘ Instance names no minor, such as `^1` or `*`
  /// - ? No instance gives one to write, so we have to ask which is wanted
  SameMinorNeedsMinorNumber,
  /// - ✘ Instance is in a sameMinor version group
  /// - ✘ One or more other instances have a different MAJOR version
  /// - ? Crossing a major version boundary is unsafe
  /// - ? We cannot know which MAJOR the user wants and have to ask them
  SameMinorHasMajorMismatch,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ One or more other instances have a semver version
  /// - ✘ Instance has no version number to compare a MINOR against
  /// - ? We can't know which version it gets and have to ask
  SameMinorNonSemverMismatch,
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
  /// - ✓ Instance is in a snapTo version group
  /// - ✘ The target uses a `catalog:` specifier
  /// - ✘ The catalog it names lacks the dependency, and nothing adds it
  /// - ! Nothing is written
  DiffersToSnapTargetAndMissingFromCatalog,
  /// - ✓ Instance is to use a catalog which lacks its dependency
  /// - ✘ The version group of that catalog entry bans the dependency
  /// - ? Syncpack cannot add what the catalog is not to have
  /// - Carries the target catalog name.
  MissingFromCatalogAndBannedFromCatalog(CatalogName),
  /// - ✓ Instance's dependency is missing from the catalog it is to use
  /// - ✘ The entry `fix` would add would not satisfy the version group which
  ///   judges it, and `fix` could not correct that
  /// - ! Nothing is added
  MissingFromCatalogAndMismatchesInCatalog(CatalogName),
  /// - ✓ Instance's dependency is missing from the catalog it is to use
  /// - ✘ The snapTo group which judges that catalog entry finds it in no
  ///   target
  /// - ! Nothing is added
  MissingFromCatalogAndMissingSnapTarget(CatalogName),
  /// - ✓ Instance's dependency is missing from the catalog it is to use
  /// - ✘ The snapTo group which judges that catalog entry has a target listing
  ///   different versions which could each be meant
  /// - ! Nothing is added
  MissingFromCatalogAndAmbiguousSnapTarget(CatalogName),
  /// - ✓ Instance is in a catalog version group
  /// - ✓ Two or more catalogs exist in the project
  /// - ✓ Instance's dependency is defined in zero OR two-or-more of those catalogs
  /// - ✘ Instance does not use the catalog: protocol
  /// - ? Syncpack cannot determine which catalog the dependency belongs to
  NotUsingCatalogAndCatalogUnknown,
  /// - ✓ Project uses pnpm
  /// - ✓ `fix` would write a `workspace:`, `file:` or `link:` specifier into a
  ///   catalog
  /// - ✘ The pnpm named by `packageManager` reads that protocol in a catalog
  /// - ? pnpm would refuse to install, so nothing is changed
  CatalogCannotHoldSpecifier,
  /// - ✓ Instance is in a highest/lowest semver group
  /// - ✓ The catalog: instances in the group reference two or more different catalogs
  /// - ✘ Instance does not use the catalog: protocol
  /// - ? Syncpack cannot determine which catalog the instance should use
  DiffersToCatalogAndCatalogsDisagree,
  /// - ✓ Instance is in a sameMinor version group
  /// - ✓ Other instances use `catalog:`, referencing two or more catalogs
  /// - ✘ Instance's MAJOR.MINOR is not that which the catalogs give
  /// - ? Syncpack cannot determine which catalog the instance should use
  DiffersToCatalogMinorAndCatalogsDisagree,
  /// - ✓ Instance uses `catalog:` in a sameMinor version group
  /// - ✓ The group does not hold the catalog's entry
  /// - ✘ The catalogs which the group uses give different MAJOR.MINOR versions
  SameMinorCatalogsDisagree,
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
  /// - ✓ Instance is in a version group pinned to a `catalog:` specifier
  /// - ✘ The catalog it names does not define the dependency
  /// - ✘ No instance has a version to define it as
  /// - ! Writing the pin would leave it naming nothing
  DiffersToPinAndMissingFromCatalog,
  /// - ✓ Instance is in a catalog version group, or other instances in its highest or lowest semver group use `catalog:`
  /// - ✘ The catalog it would use lacks the dependency
  /// - ✘ That catalog is defined in a config dependency, so syncpack cannot add it
  MissingFromConfigDependencyCatalog {
    /// The config dependency which owns the catalog
    owner: String,
    /// The specifier the catalog needs
    needs: Rc<Specifier>,
  },
  /// - ✓ Instance is in a config dependency, in a banned version group
  /// - ✘ syncpack cannot remove it
  IsBannedInConfigDependency,
  /// - ✓ Instance is in a banned version group
  /// - ✓ Instance is a catalog's own definition of a dependency
  /// - ✘ A `catalog:` specifier names it, and `fix` will leave that in place
  /// - ! Removing it would leave the specifier naming nothing
  IsBannedCatalogDefinitionInUse,
  /// - ✓ Instance is in a config dependency, in a pinned version group
  /// - ✘ It is not the pinned specifier, and syncpack cannot write it
  DiffersToPinInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a snapped to version group
  /// - ✘ It is not the target's version, and syncpack cannot write it
  DiffersToSnapTargetInConfigDependency,
  /// - ✓ Instance is in a config dependency and has the version its group asks for
  /// - ✘ Its semver group asks for another range, and syncpack cannot write it
  SemverRangeMismatchInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a sameMinor version group
  /// - ✘ It is not written as the group needs, and syncpack cannot write it
  BreaksSameMinorInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a sameMinor version group
  /// - ✘ It is not on the local package's minor, and syncpack cannot write it
  DiffersToLocalMinorInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a sameMinor version group
  /// - ✘ It is not on the minor of the catalog in use, and syncpack cannot write it
  DiffersToCatalogMinorInConfigDependency,
  /// - ✓ Instance is in a config dependency
  /// - ✘ Its local package's version decides it, and syncpack cannot write it
  DiffersToLocalInConfigDependency,
  /// - ✓ Instance is in a config dependency and `update` checks it
  /// - ✘ The registry has a newer version, and syncpack cannot write it
  DiffersToNpmRegistryInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a highestSemver or lowestSemver group
  /// - ✘ It is not the version the group picks, and syncpack cannot write it
  DiffersToHighestOrLowestSemverInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a highestSemver or lowestSemver group
  /// - ✘ Others use `catalog:`, so it must too, and syncpack cannot write it
  DiffersToCatalogInConfigDependency,
  /// - ✓ Instance is in a config dependency, in a catalog version group
  /// - ✘ A catalog defines it, or will once `fix` has added it, and syncpack
  ///   cannot write this instance to use it
  NotUsingCatalogInConfigDependency,
  /// - ✓ Instance is in a config dependency and must use `catalog:`
  /// - ✘ No catalog defines it, and `fix` adds nothing
  MissingFromCatalogInConfigDependency {
    /// The specifier the catalog needs
    needs: Rc<Specifier>,
  },
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum SemverGroupAndVersionConflict {
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the highest/lowest semver
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithHighestOrLowestSemver,
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the highest/lowest semver
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithHighestOrLowestSemver,
  /// - ✓ Instance matches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the matching snapTo instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MatchConflictsWithSnapTarget,
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range preferred by semver group will not satisfy the matching snapTo instance
  /// - ? We can't know whether the incompatible range matters or not and have to ask
  MismatchConflictsWithSnapTarget,
  /// - ✓ Instance matches its semver group
  /// - ✘ Range of its semver group, applied to the local version, would not satisfy the local version (such as `<` or `>`)
  /// - ? Syncpack cannot follow both, so it asks and writes nothing
  MatchConflictsWithLocal,
  /// - ✘ Instance mismatches its semver group
  /// - ✘ Range of its semver group, applied to the local version, would not satisfy the local version (such as `<` or `>`)
  /// - ? Syncpack cannot follow both, so it asks and writes nothing
  MismatchConflictsWithLocal,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum SuspectInstance {
  /// - ✘ Local Instance is in a banned version group
  /// - ✘ Misconfiguration: Syncpack refuses to change local dependency specifiers
  RefuseToBanLocal,
  /// - ✘ Local Instance mismatches its pinned version group
  /// - ✘ Misconfiguration: Syncpack refuses to change local dependency specifiers
  RefuseToPinLocal,
  /// - ! Local Instance has no version property
  /// - ! Not an error on its own unless an instance of it mismatches
  InvalidLocalVersion,
  /// - ✓ Instance is the version of a package developed in this monorepo
  /// - ✘ Another package in this monorepo has the same name
  DuplicateLocalPackage,
  /// - ✓ Instance is in a snapped to version group
  /// - ✘ An instance of the same dependency was not found in any of the snapped to packages
  /// - ! This is a misconfiguration resulting in this instance being orphaned
  DependsOnMissingSnapTarget,
  /// - ✓ Instance is in a snapped to version group
  /// - ✘ The entries of the snapped to package which could be meant for it,
  ///   narrowed by name and then dependency type, have different versions
  /// - ! Syncpack cannot tell which of them is meant
  DependsOnAmbiguousSnapTarget,
  /// - ✓ Instance uses the catalog: protocol (bare `catalog:` or `catalog:name`)
  /// - ✓ Instance is in a catalog version group, OR in a highest/lowest semver group
  /// - ✘ The referenced catalog does not exist OR the dep name is not defined in it
  DependsOnMissingCatalogDefinition,
  /// - ✓ Instance is in a catalog version group
  /// - ✓ Instance is a local instance (its own package.json `/version` property)
  /// - ✘ Local instances cannot use the catalog: protocol
  /// - ! Reconfigure version groups to exclude local instances from the catalog group
  RefuseToCatalogLocal,
}
