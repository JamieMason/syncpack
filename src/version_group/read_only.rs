use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    disk::PnpmWorkspace,
    instance::{FixableInstance, Instance, Name, SemverGroupAndVersionConflict, SuspectInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
    version_group::{
      DependencyCore,
      catalog::referenced_catalog,
      indent,
      preferred_range::{Wanted, its_specifier_with_preferred_range, mark_by_preferred_range, mark_differs_by_preferred_range},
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

pub(super) const THE_READ_ONLY_ENTRY: Wanted = Wanted {
  name: "the read-only entry",
  satisfied: ValidInstance::SatisfiesReadOnly,
  expected_when_satisfied: its_specifier_with_preferred_range,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithReadOnly,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithReadOnly,
};

/// The read-only entries of a dependency, by a version group's rule of
/// which entries agree
pub(super) enum ReadOnlyEntries {
  /// Each distinct specifier of the entries which can be a target, every
  /// one agreeing with every other
  Agree(Vec<Rc<Specifier>>),
  /// Two of the entries which can be a target do not agree
  Mismatch,
}

/// What the read-only entries of `dep` want, `None` when none can be a target
pub(super) fn target_of(dep: &DependencyCore, arena: &[Instance]) -> Option<ReadOnlyTarget> {
  entries_among(dep, arena, |_| true, is_same_text).map(|entries| match entries {
    // `is_same_text` dedupes to one specifier per text, so an `Agree` holds exactly one
    ReadOnlyEntries::Agree(specifiers) => ReadOnlyTarget::Specifier(Rc::clone(&specifiers[0])),
    ReadOnlyEntries::Mismatch => ReadOnlyTarget::Mismatch,
  })
}

/// Are `a` and `b` written the same?
pub(super) fn is_same_text(a: &Specifier, b: &Specifier) -> bool {
  a.get_raw() == b.get_raw()
}

/// Whether the read-only entries of `dep` whose specifier `counts` each
/// `agree` with the others, `None` when none can be a target
pub(super) fn entries_among(
  dep: &DependencyCore,
  arena: &[Instance],
  counts: impl Fn(&Specifier) -> bool,
  agree: impl Fn(&Specifier, &Specifier) -> bool,
) -> Option<ReadOnlyEntries> {
  let distinct = dep
    .peers(arena)
    .filter(|instance| can_be_target(instance) && counts(&instance.descriptor.specifier))
    .map(|instance| &instance.descriptor.specifier)
    .fold(Vec::<Rc<Specifier>>::new(), |mut distinct, specifier| {
      if !distinct.iter().any(|seen| is_same_text(seen, specifier)) {
        distinct.push(Rc::clone(specifier));
      }
      distinct
    });
  if distinct.is_empty() {
    return None;
  }
  let every_pair_agrees = distinct
    .iter()
    .enumerate()
    .all(|(index, a)| distinct[index + 1..].iter().all(|b| agree(a, b)));
  Some(if every_pair_agrees {
    ReadOnlyEntries::Agree(distinct)
  } else {
    ReadOnlyEntries::Mismatch
  })
}

/// The read-only entry of `dep` its `catalog:` instances use, when they
/// all reference one catalog which has one
pub(super) fn entry_of_the_catalog_in_use(dep: &DependencyCore, ctx: &Context) -> Option<Rc<Specifier>> {
  match &referenced_catalogs(dep, ctx)[..] {
    [catalog_name] => dep
      .peers(&ctx.instances)
      .find(|entry| can_be_target(entry) && entry.catalog_name() == Some(catalog_name))
      .map(|entry| Rc::clone(&entry.descriptor.specifier)),
    _ => None,
  }
}

/// A path is relative to the config dependency, so it cannot be copied into a package
fn can_be_target(instance: &Instance) -> bool {
  instance.is_read_only && !matches!(&*instance.descriptor.specifier, Specifier::Link(_) | Specifier::File(_))
}

/// Each of the `peers` of `dep` which syncpack can change, each read-only
/// entry and each `catalog:` user of a read-only entry marked on the way
/// past. Debug lines start `level` steps in.
pub(super) fn editable_peers<'a>(dep: &'a DependencyCore, ctx: &'a Context, level: usize) -> impl Iterator<Item = &'a Instance> {
  editable_peers_among(dep, ctx, level, |_| true)
}

/// `editable_peers`, a `catalog:` user of a read-only entry whose specifier
/// does not `count` never marked as stale
pub(super) fn editable_peers_among<'a>(
  dep: &'a DependencyCore,
  ctx: &'a Context,
  level: usize,
  counts: impl Fn(&Specifier) -> bool + 'a,
) -> impl Iterator<Item = &'a Instance> {
  let local_specifier = dep.get_local_specifier(&ctx.instances);
  dep.visit_peers(&ctx.instances, level).filter(move |instance| {
    if instance.is_read_only {
      mark_entry_valid(instance, level + 1);
      return false;
    }
    let is_stale = local_specifier
      .as_ref()
      .is_some_and(|local_specifier| uses_entry_which(instance, dep, ctx, &counts) && marked_as_stale(instance, dep, ctx, local_specifier));
    !is_stale && !marked_as_user_of_entry(instance, dep, ctx)
  })
}

/// Does this `catalog:` instance use a read-only entry whose specifier `counts`?
fn uses_entry_which(instance: &Instance, dep: &DependencyCore, ctx: &Context, counts: impl Fn(&Specifier) -> bool) -> bool {
  entry_used_by(instance, dep, ctx).is_some_and(|entry| counts(&entry.descriptor.specifier))
}

/// Mark a `catalog:` instance which uses a read-only entry whose specifier
/// does not `count`, returning whether it was marked
pub(super) fn marked_as_user_of_entry_left_out(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  counts: impl Fn(&Specifier) -> bool,
) -> bool {
  uses_entry_which(instance, dep, ctx, |specifier| !counts(specifier)) && marked_as_user_of_entry(instance, dep, ctx)
}

/// Mark a `catalog:` instance which uses a read-only entry, returning
/// whether it was marked
pub(super) fn marked_as_user_of_entry(instance: &Instance, dep: &DependencyCore, ctx: &Context) -> bool {
  entry_used_by(instance, dep, ctx)
    .and_then(Instance::catalog_name)
    .map(|catalog_name| mark_catalog_user(instance, ctx, catalog_name))
    .is_some()
}

/// The specifiers the instances of `dep` which are not read-only entries
/// are compared by
pub(super) fn specifiers_in_use(dep: &DependencyCore, ctx: &Context) -> Vec<Rc<Specifier>> {
  specifiers_in_use_among(dep, ctx, |_| true)
}

/// The specifiers the instances of `dep` which are not read-only entries
/// are compared by, leaving out each `catalog:` user of a read-only entry
/// whose specifier does not `count`
pub(super) fn specifiers_in_use_among(dep: &DependencyCore, ctx: &Context, counts: impl Fn(&Specifier) -> bool) -> Vec<Rc<Specifier>> {
  dep
    .peers(&ctx.instances)
    .filter(|instance| !instance.is_read_only)
    .filter_map(|instance| match entry_used_by(instance, dep, ctx) {
      Some(entry) => counts(&entry.descriptor.specifier).then(|| Rc::clone(&entry.descriptor.specifier)),
      None => Some(Rc::clone(&instance.descriptor.specifier)),
    })
    .collect()
}

/// How a version group marks an instance which is to be fixed to the
/// read-only entry `target`. Debug lines start `level` steps in.
pub(super) type MarkCopyOfEntry = fn(instance: &Instance, target: &Rc<Specifier>, level: usize);

/// Mark an instance which differs to the read-only entry `target`: it is
/// pointed at the read-only catalog the `catalog:` instances of `dep` use,
/// if that catalog defines it, left as it is when they use several
/// catalogs, or else marked by `mark_copy`
pub(super) fn mark_differs(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  target: &Rc<Specifier>,
  mark_copy: MarkCopyOfEntry,
  level: usize,
) {
  mark_differs_among(instance, dep, ctx, target, mark_copy, |_| true, level);
}

/// `mark_differs`, leaving out each catalog whose read-only entry's
/// specifier does not `count`
pub(super) fn mark_differs_among(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  target: &Rc<Specifier>,
  mark_copy: MarkCopyOfEntry,
  counts: impl Fn(&Specifier) -> bool,
  level: usize,
) {
  match &referenced_catalogs_among(dep, ctx, counts)[..] {
    [catalog_name] if is_read_only(ctx, catalog_name) && ctx.catalogs_defining(&instance.descriptor.name).contains(catalog_name) => {
      debug!("{}it differs to the read-only catalog its peers use", indent(level));
      instance.mark_fixable(FixableInstance::DiffersToCatalog, &reference_to(catalog_name, dep, &ctx.instances));
    }
    [_, _, ..] => mark_catalogs_disagree(instance, level),
    _ => mark_copy(instance, target, level),
  }
}

/// Mark an instance to be fixed to `target` written in the range its
/// semver group prefers
pub(super) fn mark_copy_of_entry(instance: &Instance, target: &Rc<Specifier>, level: usize) {
  mark_differs_by_preferred_range(instance, target, FixableInstance::DiffersToReadOnly, &THE_READ_ONLY_ENTRY, level);
}

/// Is `instance` written as the read-only entry `target` is, with no
/// semver group asking for another range it could be written in?
pub(super) fn is_identical_to_entry(instance: &Instance, target: &Rc<Specifier>) -> bool {
  let its_group_can_range_it = instance.get_specifier_with_preferred_semver_range().is_some();
  instance.already_equals(target) && !(its_group_can_range_it && instance.must_match_preferred_semver_range_which_differs_to(target))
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
    mark_differs(instance, dep, ctx, target, mark_copy_of_entry, level);
  }
}

/// Mark a read-only entry, which syncpack never changes, as valid. Debug
/// lines start `level` steps in.
pub(super) fn mark_entry_valid(instance: &Instance, level: usize) {
  debug!("{}it is a read-only entry; mark as IsReadOnlyAndValid", indent(level));
  instance.mark_valid(ValidInstance::IsReadOnlyAndValid, &instance.descriptor.specifier);
}

/// Mark a read-only entry which a version group wants to be `target`: valid
/// when it already is, or else `refusal` with `target` expected, as only the
/// user's config can change it. Debug lines start `level` steps in.
pub(super) fn valid_only_if_equal(instance: &Instance, target: &Rc<Specifier>, refusal: SuspectInstance, level: usize) {
  if instance.already_equals(target) {
    debug!("{}it is a read-only entry identical to the target", indent(level));
    instance.mark_valid(ValidInstance::IsReadOnlyAndValid, target);
  } else {
    debug!(
      "{}it is a read-only entry; refuse to change it, user should change their config",
      indent(level)
    );
    instance.mark_suspect_with_expected(refusal, target);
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
  mark_entries_which_differ_to_local_among(dep, arena, local_specifier, |_| true);
}

/// `mark_entries_which_differ_to_local`, leaving out each entry whose
/// specifier does not `count`
pub(super) fn mark_entries_which_differ_to_local_among(
  dep: &DependencyCore,
  arena: &[Instance],
  local_specifier: &Rc<Specifier>,
  counts: impl Fn(&Specifier) -> bool,
) {
  dep
    .peers(arena)
    .filter(|instance| instance.is_read_only && counts(&instance.descriptor.specifier) && differs_to_local(instance, local_specifier))
    .for_each(|entry| {
      debug!(
        "read-only entry '{}' differs to the local package; mark as ReadOnlyDiffersToLocal",
        entry.id
      );
      entry.mark_unfixable_with_expected(UnfixableInstance::ReadOnlyDiffersToLocal, local_specifier);
    });
}

fn differs_to_local(entry: &Instance, local_specifier: &Rc<Specifier>) -> bool {
  !entry.descriptor.specifier.has_same_version_number_as(local_specifier)
}

/// The catalogs the `catalog:` instances of `dep` reference, leaving out
/// each whose read-only entry's specifier does not `count`
fn referenced_catalogs_among(dep: &DependencyCore, ctx: &Context, counts: impl Fn(&Specifier) -> bool) -> Vec<CatalogName> {
  let is_left_out = |catalog_name: &CatalogName| {
    dep
      .peers(&ctx.instances)
      .any(|entry| entry.is_read_only && entry.catalog_name() == Some(catalog_name) && !counts(&entry.descriptor.specifier))
  };
  referenced_catalogs(dep, ctx)
    .into_iter()
    .filter(|catalog_name| !is_left_out(catalog_name))
    .collect()
}

/// The read-only entry of `dep` used by this `catalog:` instance, if it uses one
fn entry_used_by<'a>(instance: &Instance, dep: &'a DependencyCore, ctx: &'a Context) -> Option<&'a Instance> {
  referenced_catalog(instance, ctx).and_then(|catalog_name| entry_in(dep, ctx, &instance.descriptor.name, &catalog_name))
}

/// The read-only entry for `name` in `catalog_name`, if it has one
fn entry_in<'a>(dep: &'a DependencyCore, ctx: &'a Context, name: &Name, catalog_name: &CatalogName) -> Option<&'a Instance> {
  dep
    .peers(&ctx.instances)
    .find(|entry| entry.is_read_only && entry.descriptor.name == *name && entry.catalog_name() == Some(catalog_name))
}

/// Does `catalog_name` have a read-only entry for this instance which
/// differs to the local package?
pub(super) fn entry_is_stale(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  catalog_name: &CatalogName,
  local_specifier: &Rc<Specifier>,
) -> bool {
  entry_in(dep, ctx, &instance.descriptor.name, catalog_name).is_some_and(|entry| differs_to_local(entry, local_specifier))
}

/// Mark an instance which should use `catalog_name`, whose read-only entry
/// differs to the local package, so moving onto it would make it stale
pub(super) fn mark_blocked_by_stale_entry(instance: &Instance, catalog_name: &CatalogName) {
  debug!("its catalog's read-only entry differs to the local package; mark as NotUsingCatalogBlockedByStaleEntry");
  instance.mark_unfixable_with_expected(
    UnfixableInstance::NotUsingCatalogBlockedByStaleEntry,
    &catalog_name.target_specifier(),
  );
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
  undecided_by_catalogs_among(dep, ctx, |_| true)
}

/// `undecided_by_catalogs`, leaving out each catalog whose read-only
/// entry's specifier does not `count`
pub(super) fn undecided_by_catalogs_among(dep: &DependencyCore, ctx: &Context, counts: impl Fn(&Specifier) -> bool) -> Option<Undecided> {
  if !dep.peers(&ctx.instances).any(|instance| instance.is_read_only) {
    return None;
  }
  match &referenced_catalogs_among(dep, ctx, counts)[..] {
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
