use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    disk::PnpmWorkspace,
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, SuspectInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
    version_group::{
      DependencyCore,
      catalog::referenced_catalog,
      indent,
      preferred_range::{Wanted, its_specifier_with_preferred_range, mark_by_preferred_range},
      preferred_semver::{consumers, mark_catalog_user, reference_to, referenced_catalogs},
    },
  },
  log::debug,
  std::rc::Rc,
};

/// What the read-only entries of a dependency want its other instances to be
pub(super) enum ReadOnlyTarget {
  /// Every entry which can be a target has this specifier
  Specifier(Rc<Specifier>),
  /// The entries which can be a target do not match each other
  Mismatch,
}

const THE_READ_ONLY_ENTRY: Wanted = Wanted {
  name: "the read-only entry",
  satisfied: ValidInstance::SatisfiesReadOnly,
  expected_when_satisfied: its_specifier_with_preferred_range,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithReadOnly,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithReadOnly,
};

/// What the read-only entries of `dep` want, `None` when none can be a target
pub(super) fn target_of(dep: &DependencyCore, arena: &[Instance]) -> Option<ReadOnlyTarget> {
  let mut specifiers = dep
    .peers(arena)
    .filter(|instance| can_be_target(instance))
    .map(|instance| &instance.descriptor.specifier);
  specifiers.next().map(|first| {
    if specifiers.all(|other| other.get_raw() == first.get_raw()) {
      ReadOnlyTarget::Specifier(Rc::clone(first))
    } else {
      ReadOnlyTarget::Mismatch
    }
  })
}

/// A path is relative to the config dependency, so it cannot be copied into a package
fn can_be_target(instance: &Instance) -> bool {
  instance.is_read_only && !matches!(&*instance.descriptor.specifier, Specifier::Link(_) | Specifier::File(_))
}

/// Each of the `peers` of `dep` which syncpack can change, each read-only
/// entry and each `catalog:` user of a read-only entry marked on the way
/// past. Debug lines start `level` steps in.
pub(super) fn editable_peers<'a>(dep: &'a DependencyCore, ctx: &'a Context, level: usize) -> impl Iterator<Item = &'a Instance> {
  let local_specifier = dep.get_local_specifier(&ctx.instances);
  dep.visit_peers(&ctx.instances, level).filter(move |instance| {
    if instance.is_read_only {
      mark_entry_valid(instance, level + 1);
      return false;
    }
    let is_stale = local_specifier
      .as_ref()
      .is_some_and(|local_specifier| marked_as_stale(instance, dep, ctx, local_specifier));
    !is_stale && !marked_as_user_of_entry(instance, dep, ctx)
  })
}

/// Mark a `catalog:` instance which uses a read-only entry, returning
/// whether it was marked
fn marked_as_user_of_entry(instance: &Instance, dep: &DependencyCore, ctx: &Context) -> bool {
  entry_used_by(instance, dep, ctx)
    .and_then(Instance::catalog_name)
    .map(|catalog_name| mark_catalog_user(instance, ctx, catalog_name))
    .is_some()
}

/// The specifiers the instances of `dep` which are not read-only entries
/// are compared by
pub(super) fn specifiers_in_use(dep: &DependencyCore, ctx: &Context) -> Vec<Rc<Specifier>> {
  dep
    .peers(&ctx.instances)
    .filter(|instance| !instance.is_read_only)
    .map(|instance| specifier_in_use(instance, dep, ctx))
    .collect()
}

/// The specifier `instance` is compared by: that of the read-only entry it
/// uses, if it uses one, or else its own
fn specifier_in_use(instance: &Instance, dep: &DependencyCore, ctx: &Context) -> Rc<Specifier> {
  entry_used_by(instance, dep, ctx)
    .map_or(&instance.descriptor.specifier, |entry| &entry.descriptor.specifier)
    .clone()
}

/// Mark an instance which differs to the read-only entry `target`: it is
/// pointed at the read-only catalog the `catalog:` instances of `dep` use,
/// if that catalog defines it, left as it is when they use several
/// catalogs, or else fixed to a copy of `target`
pub(super) fn mark_differs(instance: &Instance, dep: &DependencyCore, ctx: &Context, target: &Rc<Specifier>, level: usize) {
  match &referenced_catalogs(dep, ctx)[..] {
    [catalog_name] if is_read_only(ctx, catalog_name) && ctx.catalogs_defining(&instance.descriptor.name).contains(catalog_name) => {
      debug!("{}it differs to the read-only catalog its peers use", indent(level));
      instance.mark_fixable(FixableInstance::DiffersToCatalog, &reference_to(catalog_name, dep, &ctx.instances));
    }
    [_, _, ..] => mark_catalogs_disagree(instance, level),
    _ => {
      debug!("{}it differs to the read-only entry", indent(level));
      instance.mark_fixable(FixableInstance::DiffersToReadOnly, target);
    }
  }
}

/// Is `instance` written as the read-only entry `target` is, with no
/// semver group asking for another range?
pub(super) fn is_identical_to_entry(instance: &Instance, target: &Rc<Specifier>) -> bool {
  instance.already_equals(target) && !instance.must_match_preferred_semver_range_which_differs_to(target)
}

fn is_read_only(ctx: &Context, catalog_name: &CatalogName) -> bool {
  workspace(ctx).is_some_and(|workspace| workspace.read_only_catalog_owner(catalog_name).is_some())
}

/// Each of the `peers` of `dep` which is neither a catalog user, a catalog
/// definition nor a read-only entry, each of those marked on the way past.
/// Debug lines start `level` steps in.
pub(super) fn direct_peers<'a>(dep: &'a DependencyCore, ctx: &'a Context, level: usize) -> impl Iterator<Item = &'a Instance> {
  consumers(dep, &ctx.instances, level).filter(move |instance| {
    referenced_catalog(instance, ctx)
      .map(|catalog_name| mark_catalog_user(instance, ctx, &catalog_name))
      .is_none()
  })
}

/// Mark an instance of a dependency whose read-only entries agree on
/// `target`. Debug lines start `level` steps in.
pub(super) fn match_to_entry(instance: &Instance, dep: &DependencyCore, ctx: &Context, target: &Rc<Specifier>, level: usize) {
  // A specifier with no comparable version, such as `*`, can equal the entry without sharing its version number
  let has_its_version = instance.already_equals(target) || instance.descriptor.specifier.has_same_version_number_as(target);
  if is_identical_to_entry(instance, target) {
    debug!("{}it is identical to the read-only entry", indent(level));
    instance.mark_valid(ValidInstance::IsIdenticalToReadOnly, target);
  } else if has_its_version && instance.must_match_preferred_semver_range_which_differs_to(target) {
    debug!("{}its semver group prefers a different range to the read-only entry", indent(level));
    mark_by_preferred_range(instance, target, &THE_READ_ONLY_ENTRY, level + 1);
  } else {
    mark_differs(instance, dep, ctx, target, level);
  }
}

/// Mark a read-only entry, which syncpack never changes, as valid. Debug
/// lines start `level` steps in.
pub(super) fn mark_entry_valid(instance: &Instance, level: usize) {
  debug!("{}it is a read-only entry; mark as IsReadOnlyAndValid", indent(level));
  instance.mark_valid(ValidInstance::IsReadOnlyAndValid, &instance.descriptor.specifier);
}

/// Mark a read-only entry which a version group wants to be `target`: valid
/// when it already is, or else `refusal` as only the user's config can
/// change. Debug lines start `level` steps in.
pub(super) fn valid_only_if_equal(instance: &Instance, target: &Rc<Specifier>, refusal: SuspectInstance, level: usize) {
  if instance.already_equals(target) {
    debug!("{}it is a read-only entry identical to the target", indent(level));
    instance.mark_valid(ValidInstance::IsReadOnlyAndValid, target);
  } else {
    debug!(
      "{}it is a read-only entry; refuse to change it, user should change their config",
      indent(level)
    );
    instance.mark_suspect(refusal);
  }
}

/// Mark an instance of a dependency whose read-only entries do not match
/// each other, so there is nothing it can be fixed to
pub(super) fn mark_mismatch(instance: &Instance, level: usize) {
  debug!("{}read-only entries mismatch; mark as ReadOnlyMismatch", indent(level));
  instance.mark_unfixable(UnfixableInstance::ReadOnlyMismatch);
}

/// Mark each read-only entry of `dep` whose version is not that of the
/// local package, which only a new version of its config dependency can fix
pub(super) fn mark_entries_which_differ_to_local(dep: &DependencyCore, arena: &[Instance], local_specifier: &Rc<Specifier>) {
  dep
    .peers(arena)
    .filter(|instance| instance.is_read_only && differs_to_local(instance, local_specifier))
    .for_each(|entry| {
      debug!(
        "read-only entry '{}' differs to the local package; mark as ReadOnlyDiffersToLocal",
        entry.id
      );
      entry.mark_unfixable(UnfixableInstance::ReadOnlyDiffersToLocal);
    });
}

fn differs_to_local(entry: &Instance, local_specifier: &Rc<Specifier>) -> bool {
  !entry.descriptor.specifier.has_same_version_number_as(local_specifier)
}

/// The read-only entry of `dep` used by this `catalog:` instance, if it uses one
fn entry_used_by<'a>(instance: &Instance, dep: &'a DependencyCore, ctx: &'a Context) -> Option<&'a Instance> {
  referenced_catalog(instance, ctx).and_then(|catalog_name| {
    dep
      .peers(&ctx.instances)
      .find(|entry| entry.is_read_only && entry.descriptor.name == instance.descriptor.name && entry.catalog_name() == Some(&catalog_name))
  })
}

/// Mark a `catalog:` instance which uses a stale read-only entry, returning
/// whether it was marked
pub(super) fn marked_as_stale(instance: &Instance, dep: &DependencyCore, ctx: &Context, local_specifier: &Rc<Specifier>) -> bool {
  let is_stale = entry_used_by(instance, dep, ctx).is_some_and(|entry| differs_to_local(entry, local_specifier));
  if is_stale {
    debug!("it uses a read-only entry which differs to the local package; mark as DependsOnStaleReadOnlyEntry");
    instance.mark_suspect(SuspectInstance::DependsOnStaleReadOnlyEntry);
  }
  is_stale
}

/// Is `catalog_name` owned by a config dependency which is not installed?
pub(super) fn is_uninstalled(ctx: &Context, catalog_name: &CatalogName) -> bool {
  workspace(ctx).is_some_and(|workspace| workspace.catalog_is_unavailable(catalog_name).is_some())
}

/// Why the `catalog:` instances of `dep` leave its other instances no
/// version to match, as when the `catalog:` protocol decides
#[derive(Clone, Copy)]
pub(super) enum Undecided {
  /// They all reference one catalog whose config dependency is not installed
  Uninstalled,
  /// They reference several catalogs
  SeveralCatalogs,
}

/// Why the `catalog:` instances of `dep` leave its other instances no
/// version to match, if they do and `dep` has a read-only entry
pub(super) fn undecided_by_catalogs(dep: &DependencyCore, ctx: &Context) -> Option<Undecided> {
  if !dep.peers(&ctx.instances).any(|instance| instance.is_read_only) {
    return None;
  }
  match &referenced_catalogs(dep, ctx)[..] {
    [catalog_name] if is_uninstalled(ctx, catalog_name) => Some(Undecided::Uninstalled),
    [_, _, ..] => Some(Undecided::SeveralCatalogs),
    _ => None,
  }
}

/// Mark an instance which the `catalog:` instances of its dependency leave
/// no version to match. Debug lines start `level` steps in.
pub(super) fn mark_undecided(instance: &Instance, reason: Undecided, level: usize) {
  match reason {
    Undecided::Uninstalled => mark_unwritable(instance, Unwritable::Uninstalled, level),
    Undecided::SeveralCatalogs => mark_catalogs_disagree(instance, level),
  }
}

fn mark_catalogs_disagree(instance: &Instance, level: usize) {
  debug!("{}it differs to the several catalogs its peers use", indent(level));
  instance.mark_unfixable(UnfixableInstance::DiffersToCatalogAndCatalogsDisagree);
}

/// Why syncpack cannot add a dependency to a catalog which lacks it
#[derive(Clone, Copy)]
pub(super) enum Unwritable {
  /// The config dependency which owns the catalog is not installed
  Uninstalled,
  /// The catalog is owned by a config dependency
  ReadOnly,
}

/// Why syncpack cannot add a dependency to `catalog_name`, if it cannot
pub(super) fn unwritable(ctx: &Context, catalog_name: &CatalogName) -> Option<Unwritable> {
  if is_uninstalled(ctx, catalog_name) {
    Some(Unwritable::Uninstalled)
  } else if is_read_only(ctx, catalog_name) {
    Some(Unwritable::ReadOnly)
  } else {
    None
  }
}

/// Mark an instance whose dependency should be added to a catalog which
/// syncpack cannot write. Debug lines start `level` steps in.
pub(super) fn mark_unwritable(instance: &Instance, reason: Unwritable, level: usize) {
  match reason {
    Unwritable::Uninstalled => {
      debug!("{}its catalog belongs to a config dependency which is not installed", indent(level));
      instance.mark_suspect(SuspectInstance::DependsOnUninstalledCatalog);
    }
    Unwritable::ReadOnly => {
      debug!("{}its catalog belongs to a config dependency and lacks it", indent(level));
      instance.mark_unfixable(UnfixableInstance::MissingFromReadOnlyCatalog);
    }
  }
}

/// The catalogs of config dependencies which are not installed, which
/// syncpack knows only by name
pub(super) fn uninstalled_catalogs(ctx: &Context) -> Vec<CatalogName> {
  workspace(ctx).map_or(vec![], PnpmWorkspace::unavailable_catalogs)
}

fn workspace(ctx: &Context) -> Option<&PnpmWorkspace> {
  ctx.disk.pnpm_workspace.as_ref()
}
