pub mod instance_state;
mod link;
mod name;
mod preferred_range;
pub mod severity;
mod update_name;

pub use {
  instance_state::{
    FixableInstance, InstanceState, InvalidInstance, SemverGroupAndVersionConflict, SuspectInstance, UnfixableInstance, ValidInstance,
  },
  name::Name,
  severity::Severity,
};

#[cfg(test)]
mod instance_state_test;
#[cfg(test)]
mod instance_test;
#[cfg(test)]
mod source_idx_test;

use {
  crate::{
    catalog_name::CatalogName, dependency::DependencyType, disk::root_form_of, rcfile::update_group::UpdatePolicy,
    semver_range::SemverRange, sources::SourceIdx, specifier::Specifier,
  },
  itertools::Itertools,
  std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    rc::Rc,
  },
};

/// Index into the Context.instances arena.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceIdx(pub usize);

/// Unique identifier for an instance, format: "{dep} in {location} of
/// {package}" Examples: "react in /dependencies of package-a"
///           "pnpm in /packageManager of package-b"
pub type InstanceId = String;

/// The unchanging descriptor data for an instance. Never mutated.
#[derive(Debug)]
pub struct InstanceDescriptor {
  /// Shared via `Rc` across descriptors built from the same dep type within
  /// one iteration pass.
  pub dependency_type: Rc<DependencyType>,
  /// When a dependency group is used, its alias_name (e.g. "@aws-sdk/**")
  /// goes here in place of the actual dependency name. Only used when
  /// allocating an `Instance` to a `Dependency`; the original `name` is
  /// otherwise preserved.
  pub internal_name: Name,
  /// Whether this dependency's NAME matches a local package name (e.g.
  /// package "foo" depends on "bar", and "bar" is also a local package).
  /// Distinct from `Instance::is_local_instance` (which means this instance
  /// IS a local package's own version declaration).
  pub is_local_dependency: bool,
  /// Set when this is an instance whose version no version group decides.
  pub override_exemption: Option<OverrideExemption>,
  /// The key as written in the file; used to find the entry on disk and in ids.
  pub key: Name,
  /// The name of the dependency: the target of a pnpm or npm override key, or else
  /// the key as written in the file. One `Rc` is shared by every instance of
  /// that name.
  pub name: Name,
  /// JSON pointer to the entry when it is nested deeper than a key of the
  /// dependency type's path, such as an npm override under a parent.
  pub write_pointer: Option<Name>,
  /// Index into `Sources::all` for the file this instance was read from. For
  /// catalog defs this points at the holding file (pnpm yaml or the Bun root
  /// pkg.json); for regular declarations it points at the consuming
  /// package.json.
  pub source_idx: SourceIdx,
  /// The original specifier, never mutated.
  pub specifier: Rc<Specifier>,
  /// Set when its paths were read from the workspace root, as pnpm reads a
  /// catalog or override in a pnpm file.
  pub in_root_terms: bool,
  /// A package.json's path as it would be written from the workspace root,
  /// when that differs, for comparing it with one read in root terms.
  pub from_root: Option<Box<str>>,
  /// Set when it was read from a config dependency, which pnpm installs from
  /// a registry and syncpack never writes.
  pub is_in_config_dependency: bool,
}

/// Why an instance is left out of the versions a version group keeps the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverrideExemption {
  /// A pnpm or npm override or a yarn resolution which applies only under a parent or to a range of the target
  Scoped,
  /// A pnpm override of `-`, which removes the dependency
  Removal,
  /// An override of `$name`, which refers to the version of a root dependency
  RootReference,
}

impl OverrideExemption {
  /// The state of an instance which is exempt for this reason.
  pub fn status(self) -> ValidInstance {
    match self {
      Self::Scoped => ValidInstance::IsScopedOverride,
      Self::Removal => ValidInstance::IsOverrideRemoval,
      Self::RootReference => ValidInstance::IsOverrideReference,
    }
  }
}

/// A single occurrence of a dependency in the project.
#[derive(Debug)]
pub struct Instance {
  pub descriptor: InstanceDescriptor,
  /// `None` when syncpack cannot determine the expected specifier without
  /// user intervention.
  pub expected_specifier: RefCell<Option<Rc<Specifier>>>,
  pub id: InstanceId,
  pub is_local_instance: bool,
  /// Is this a catalog entry which nothing will read once `fix` has run?
  pub is_unread_definition: Cell<bool>,
  /// If this instance belongs to a `WithRange` semver group, the range used
  /// by Version Groups when determining the preferred version, so it tries
  /// to also satisfy any applicable semver group ranges.
  pub preferred_semver_range: Option<SemverRange>,
  /// If this instance matched an `updateGroups` entry, the policy applied
  /// when picking eligible registry updates (skip entirely or clamp the
  /// effective `UpdateTarget`). `None` when no group matched.
  pub preferred_update_policy: Option<UpdatePolicy>,
  /// Resolved by `VersionGroup::resolve_action` from the instance's `state`,
  /// the matching group's `severity` map and the rcfile's `strict` flag. Set
  /// as a side effect of `resolve_action`; remains `None` until the resolver
  /// has run. See `.plans/severity.md` §3.5.
  pub severity: RefCell<Option<Severity>>,
  /// Starts as `Unknown`, assigned during `visit_packages()`. `RefCell` so
  /// states can be assigned without `&mut Context`.
  pub state: RefCell<InstanceState>,
}

impl Instance {
  #[cfg(test)]
  pub fn new(
    descriptor: InstanceDescriptor,
    package_name: &str,
    preferred_semver_range: Option<SemverRange>,
    preferred_update_policy: Option<UpdatePolicy>,
  ) -> Instance {
    let id = Self::format_id(&descriptor.key, &descriptor.dependency_type.path, package_name);
    Self::with_id(descriptor, id, preferred_semver_range, preferred_update_policy)
  }

  /// The `InstanceId` of the dependency called `name`, found at
  /// `dependency_type_path` in the package called `package_name`.
  pub fn format_id(name: &str, dependency_type_path: &str, package_name: &str) -> InstanceId {
    format!("{name} in {dependency_type_path} of {package_name}")
  }

  /// `new`, for an `id` which `format_id` has already produced.
  pub fn with_id(
    descriptor: InstanceDescriptor,
    id: InstanceId,
    preferred_semver_range: Option<SemverRange>,
    preferred_update_policy: Option<UpdatePolicy>,
  ) -> Instance {
    let is_local_instance = descriptor.dependency_type.path == "/version";
    Instance {
      descriptor,
      expected_specifier: RefCell::new(None),
      id,
      is_local_instance,
      preferred_semver_range,
      preferred_update_policy,
      severity: RefCell::new(None),
      state: RefCell::new(InstanceState::Unknown),
      is_unread_definition: Cell::new(false),
    }
  }

  /// What `fix` or `update` will leave written here.
  pub fn specifier_once_written(&self) -> Rc<Specifier> {
    self
      .expected_specifier
      .borrow()
      .as_ref()
      .filter(|_| self.is_outdated() || self.will_be_fixed())
      .map_or_else(|| Rc::clone(&self.descriptor.specifier), Rc::clone)
  }

  /// Whether this instance was sourced from a catalog (pnpm or Bun) rather
  /// than a regular package.json dependency.
  pub fn is_catalog_instance(&self) -> bool {
    self.catalog_name().is_some()
  }

  /// Would writing `specifier` leave a catalog saying `catalog:`? A catalog is
  /// what `catalog:` refers to, so its own entries can't say it.
  pub fn is_a_definition_which_cannot_take(&self, specifier: &Rc<Specifier>) -> bool {
    self.is_catalog_instance() && specifier.is_catalog() && !self.already_equals(specifier)
  }

  /// Has it been found to use `workspace:` for a package not developed here?
  pub fn is_missing_its_local_package(&self) -> bool {
    matches!(
      *self.state.borrow(),
      InstanceState::Invalid(InvalidInstance::Unfixable(UnfixableInstance::DependsOnMissingLocalPackage))
    )
  }

  /// Does what it installs stand apart from the versions of the others, so
  /// that no version group compares it with them?
  pub fn is_left_out_of_comparisons(&self) -> bool {
    let is_a_mismatched_alias = matches!(
      *self.state.borrow(),
      InstanceState::Invalid(InvalidInstance::Unfixable(UnfixableInstance::AliasPackageMismatch))
    );
    let is_of_a_duplicated_name = matches!(
      *self.state.borrow(),
      InstanceState::Suspect(SuspectInstance::DuplicateLocalPackage)
        | InstanceState::Invalid(InvalidInstance::Unfixable(UnfixableInstance::DependsOnDuplicateLocalPackage))
    );
    self.is_missing_its_local_package() || is_a_mismatched_alias || is_of_a_duplicated_name || self.is_unread_definition.get()
  }

  /// Index into `Sources::all` for the file this instance reads from.
  pub fn source_idx(&self) -> SourceIdx {
    self.descriptor.source_idx
  }

  /// Catalog name for catalog instances; `None` for regular non-catalog
  /// instances.
  pub fn catalog_name(&self) -> Option<&CatalogName> {
    self.descriptor.dependency_type.catalog.as_ref()
  }

  /// Record what syncpack has determined the state of this instance is and what
  /// its expected specifier should be
  fn set_state(&self, state: InstanceState, expected_specifier: &Rc<Specifier>) -> &Self {
    *self.state.borrow_mut() = state;
    *self.expected_specifier.borrow_mut() = Some(Rc::clone(expected_specifier));
    self
  }

  /// Mark this instance as already having a valid specifier
  pub fn mark_valid(&self, state: ValidInstance, expected_specifier: &Rc<Specifier>) -> &Self {
    self.set_state(InstanceState::Valid(state), expected_specifier)
  }

  /// Mark this instance as having something which doesn't look quite right, but
  /// for the moment is not yet resulting in an issue
  pub fn mark_suspect(&self, state: SuspectInstance) -> &Self {
    let specifier = Rc::clone(&self.descriptor.specifier);
    self.set_state(InstanceState::Suspect(state), &specifier)
  }

  /// Like `mark_suspect` but records an expected specifier so a user can opt
  /// into routing the instance through the fix path via `severity: { ...: "fix" }`.
  /// Used by `RefuseToPinLocal`, which can rewrite a local
  /// package's `/version` to a target specifier.
  pub fn mark_suspect_with_expected(&self, state: SuspectInstance, expected_specifier: &Rc<Specifier>) -> &Self {
    self.set_state(InstanceState::Suspect(state), expected_specifier)
  }

  /// Mark this instance as having a mismatch which can be auto-fixed
  pub fn mark_fixable(&self, state: FixableInstance, expected_specifier: &Rc<Specifier>) -> &Self {
    debug_assert!(self.can_be_written(), "fix cannot write {}, which was to be {state:?}", self.id);
    self.set_state(InstanceState::Invalid(InvalidInstance::Fixable(state)), expected_specifier)
  }

  /// Mark this instance as a mismatch which can't be auto-fixed, its semver
  /// group and version group config are in conflict with one another, asking
  /// for mutually exclusive versions
  pub fn mark_conflict(&self, state: SemverGroupAndVersionConflict) -> &Self {
    let specifier = Rc::clone(&self.descriptor.specifier);
    self.set_state(InstanceState::Invalid(InvalidInstance::Conflict(state)), &specifier)
  }

  /// Can `fix` write this instance? It never writes a config dependency.
  pub fn can_be_written(&self) -> bool {
    !self.descriptor.is_in_config_dependency
  }

  /// Mark this instance to be moved to `expected_specifier`, or as `blocked`
  /// where `fix` cannot write it. Either way it expects the same specifier.
  pub fn mark_fixable_or(&self, state: FixableInstance, blocked: UnfixableInstance, expected_specifier: &Rc<Specifier>) -> &Self {
    if self.can_be_written() {
      self.mark_fixable(state, expected_specifier)
    } else {
      self.mark_unfixable_expecting(blocked, expected_specifier)
    }
  }

  /// As `mark_unfixable`, for one expected to have a specifier other than its
  /// own.
  pub fn mark_unfixable_expecting(&self, state: UnfixableInstance, expected_specifier: &Rc<Specifier>) -> &Self {
    self.set_state(InstanceState::Invalid(InvalidInstance::Unfixable(state)), expected_specifier)
  }

  /// As `mark_conflict`, for one expected to have a version other than its own.
  pub fn mark_conflict_with_expected(&self, state: SemverGroupAndVersionConflict, expected: &Rc<Specifier>) -> &Self {
    self.set_state(InstanceState::Invalid(InvalidInstance::Conflict(state)), expected)
  }

  /// Mark this instance as a mismatch which can't be auto-fixed without user
  /// input
  pub fn mark_unfixable(&self, state: UnfixableInstance) -> &Self {
    let specifier = Rc::clone(&self.descriptor.specifier);
    self.set_state(InstanceState::Invalid(InvalidInstance::Unfixable(state)), &specifier)
  }

  pub fn is_valid(&self) -> bool {
    self.state.borrow().is_valid()
  }

  /// Is this instance of a dependency used in the same way as `other`
  /// instance of it, so that a report says the same of both apart from
  /// which file each is in? Compares everything else a report shows: the
  /// name, kind of dependency, specifier, semver group, state, severity and
  /// expected specifier. Most instances of a dependency are alike, which
  /// lets what is printed for one be reused for the rest.
  pub fn is_used_like(&self, other: &Instance) -> bool {
    Rc::ptr_eq(&self.descriptor.specifier, &other.descriptor.specifier)
      && Rc::ptr_eq(&self.descriptor.dependency_type, &other.descriptor.dependency_type)
      && self.descriptor.key == other.descriptor.key
      && self.descriptor.name == other.descriptor.name
      && self.descriptor.internal_name == other.descriptor.internal_name
      && self.preferred_semver_range == other.preferred_semver_range
      && *self.severity.borrow() == *other.severity.borrow()
      && *self.state.borrow() == *other.state.borrow()
      && match (&*self.expected_specifier.borrow(), &*other.expected_specifier.borrow()) {
        (Some(a), Some(b)) => a.get_raw() == b.get_raw(),
        (None, None) => true,
        _ => false,
      }
  }

  pub fn is_banned(&self) -> bool {
    self.state.borrow().is_banned()
  }

  /// Will `fix` change this instance? Only known once its group has resolved
  /// its severity.
  pub fn will_be_fixed(&self) -> bool {
    matches!(*self.severity.borrow(), Some(Severity::Fix))
  }

  /// Will `fix` delete this instance?
  pub fn will_be_removed(&self) -> bool {
    self.will_be_fixed() && self.is_banned()
  }

  pub fn is_outdated(&self) -> bool {
    self.state.borrow().is_outdated()
  }

  pub fn has_missing_specifier(&self) -> bool {
    matches!(&*self.descriptor.specifier, Specifier::None)
  }

  /// Does this instance's actual specifier match the expected specifier? One
  /// read in root terms also matches a path which names the same place.
  pub fn already_equals(&self, expected: &Rc<Specifier>) -> bool {
    let actual = self.descriptor.specifier.get_raw();
    let sections = [self.descriptor.dependency_type.section()];
    actual == expected.get_raw()
      || (self.descriptor.in_root_terms && in_root_form(&sections, actual) == in_root_form(&sections, expected.get_raw()))
  }

  /// Do all of `instances` hold the same specifier? Paths are compared in root
  /// form only against an instance read in root terms, so it never makes two
  /// others which differ as written agree, and read as every section of those
  /// instances reads them.
  pub fn holds_same_specifier_as_all<'a>(instances: &[&'a Instance]) -> bool {
    let raw = |instance: &&'a Instance| instance.descriptor.specifier.get_raw();
    let (in_root_terms, as_written): (Vec<&&Instance>, Vec<&&Instance>) =
      instances.iter().partition(|instance| instance.descriptor.in_root_terms);
    let sections: Vec<String> = in_root_terms
      .iter()
      .map(|instance| instance.descriptor.dependency_type.section())
      .collect();
    if in_root_terms.is_empty() {
      return !instances.is_empty() && instances.iter().map(raw).all_equal();
    }
    let from_root = |instance: &&'a Instance| instance.descriptor.from_root.as_deref().unwrap_or_else(|| raw(instance));
    as_written.into_iter().map(raw).all_equal()
      && instances
        .iter()
        .map(|instance| in_root_form(&sections, from_root(instance)))
        .all_equal()
  }

  /// Would its semver group have it written another way? A pin or a target
  /// with no version number wins over that.
  pub fn goes_against_its_semver_group(&self) -> bool {
    self.must_match_preferred_semver_range()
      && !self.matches_preferred_semver_range()
      && self.get_specifier_with_preferred_semver_range().is_some()
  }

  /// Is it written exactly as `wanted`, which has no version number to
  /// compare it by, such as `*` or `alpha`?
  pub fn is_written_as_unnumbered(&self, wanted: &Rc<Specifier>) -> bool {
    self.already_equals(wanted) && !wanted.has_same_version_number_as(wanted)
  }

  /// Does this instance's specifier match every one of `specifiers`?
  pub fn already_satisfies_all(&self, specifiers: &[Rc<Specifier>]) -> bool {
    !matches!(&*self.descriptor.specifier, Specifier::None) && self.descriptor.specifier.satisfies_all(specifiers)
  }
}

/// `specifier` as pnpm writes a path from the workspace root, or as it is
fn in_root_form<'a>(sections: &[String], specifier: &'a str) -> Cow<'a, str> {
  root_form_of(sections, specifier).map_or(Cow::Borrowed(specifier), Cow::Owned)
}
