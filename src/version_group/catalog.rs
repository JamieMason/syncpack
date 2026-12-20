use {
  super::{
    Dependencies, DependencyCore, L1, L3, L4, L5,
    read_only::{self, Unwritable},
  },
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance, Instance, Name, SuspectInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
  },
  itertools::Itertools,
  log::debug,
  std::{collections::HashMap, rc::Rc},
};

/// What an instance of a dependency missing from a catalog should be, or why it cannot be fixed.
pub(super) type Missing = Result<(FixableInstance, Rc<Specifier>), UnfixableInstance>;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let catalog_names = known_catalog_names(ctx);
  let catalog_count = catalog_names.len();
  let add_missing_to = catalog_to_add_missing_to(ctx, &catalog_names);
  let unwritable = add_missing_to
    .as_ref()
    .and_then(|catalog_name| read_only::unwritable(ctx, catalog_name));
  for dep in dependencies.values() {
    debug!("visit catalog version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let missing_by_name = add_missing_to
      .as_ref()
      .map(|catalog_name| missing_from_catalog_by_name(catalog_name, dep, &ctx.instances, true));
    let valid_local_specifier = dep
      .get_local_specifier(&ctx.instances)
      .filter(|_| !dep.has_local_instance_with_invalid_specifier(&ctx.instances));
    for instance in dep.visit_peers(&ctx.instances, 2) {
      if valid_local_specifier
        .as_ref()
        .is_some_and(|local_specifier| read_only::marked_as_stale(instance, dep, ctx, local_specifier))
      {
        continue;
      }
      visit_instance(
        instance,
        dep,
        ctx,
        valid_local_specifier.as_ref(),
        catalog_count,
        missing_by_name.as_ref(),
        unwritable,
      );
    }
    if let Some(local_specifier) = &valid_local_specifier {
      read_only::mark_entries_which_differ_to_local(dep, &ctx.instances, local_specifier);
    }
  }
}

/// The catalogs which were read, and those of config dependencies which are
/// not installed, known only by name
fn known_catalog_names(ctx: &Context) -> Vec<CatalogName> {
  let mut catalog_names: Vec<CatalogName> = ctx.distinct_catalog_names().into_iter().cloned().collect();
  catalog_names.extend(read_only::uninstalled_catalogs(ctx));
  catalog_names.sort_unstable();
  catalog_names.dedup();
  catalog_names
}

/// The catalog a dependency is added to when no catalog defines it: the
/// default one when there are no catalogs yet and the strategy can create
/// it, or the only catalog there is. With 2 or more, which one is ambiguous.
fn catalog_to_add_missing_to(ctx: &Context, catalog_names: &[CatalogName]) -> Option<CatalogName> {
  match catalog_names {
    [] if ctx.catalog_strategy.can_create_catalogs() => Some(CatalogName::Default),
    [only_catalog] => Some(only_catalog.clone()),
    _ => None,
  }
}

fn visit_instance(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  valid_local_specifier: Option<&Rc<Specifier>>,
  catalog_count: usize,
  missing_by_name: Option<&HashMap<Name, Missing>>,
  unwritable: Option<Unwritable>,
) {
  if instance.is_catalog_instance() && instance.is_read_only {
    return read_only::mark_entry_valid(instance, 3);
  }
  let defining_catalogs = ctx.catalogs_defining(&instance.descriptor.name);
  if instance.is_catalog_instance() {
    return mark_catalog_definition(instance);
  }
  if instance.is_local_instance {
    return refuse_to_catalog_local(instance);
  }
  if let Some(referenced_name) = referenced_catalog(instance, ctx) {
    return visit_catalog_reference(instance, ctx, &referenced_name, defining_catalogs);
  }
  if let [only_catalog] = defining_catalogs {
    if valid_local_specifier.is_some_and(|local_specifier| read_only::entry_is_stale(instance, dep, ctx, only_catalog, local_specifier)) {
      return read_only::mark_blocked_by_stale_entry(instance, only_catalog);
    }
    return point_at_only_catalog(instance, only_catalog);
  }
  if let Some(missing) = missing_by_name.and_then(|by_name| by_name.get(&instance.descriptor.name)) {
    return match unwritable {
      Some(reason) => read_only::mark_unwritable(instance, reason, 3),
      None => mark_missing_from_catalog(instance, missing),
    };
  }
  if catalog_count >= 2 {
    return mark_catalog_unknown(instance, catalog_count);
  }
  if defining_catalogs.is_empty() && catalog_count == 0 {
    return mark_cannot_infer_catalog_file(instance, ctx);
  }
  debug!("{L5}fell through every catalog branch — stays Unknown (unexpected)");
}

/// A catalog definition is valid as it is.
fn mark_catalog_definition(instance: &Instance) {
  debug!("{L3}it is a catalog definition");
  debug!("{L4}mark as catalog definition");
  instance.mark_valid(ValidInstance::IsCatalogDefinition, &instance.descriptor.specifier);
}

/// Syncpack refuses to mark a package's own /version property as a catalog
/// reference.
fn refuse_to_catalog_local(instance: &Instance) {
  debug!("{L3}it is the local instance of a package developed locally in this monorepo");
  debug!("{L4}refuse to catalog it");
  debug!("{L5}mark as suspect, user should change their config");
  instance.mark_suspect(SuspectInstance::RefuseToCatalogLocal);
}

/// An instance using the `catalog:` protocol is valid when the catalog it
/// references defines it. Otherwise it is suspect, which covers "no such
/// catalog", "dep absent from referenced catalog" and "dep lives in a
/// different catalog".
fn visit_catalog_reference(instance: &Instance, ctx: &Context, referenced_name: &CatalogName, defining_catalogs: &[CatalogName]) {
  if defining_catalogs.contains(referenced_name) {
    debug!("{L3}it uses the catalog: protocol referencing existing def '{referenced_name}'");
    let target = referenced_name.target_specifier();
    debug!("{L4}mark as IsCatalog (target {target:?})");
    instance.mark_valid(ValidInstance::IsCatalog, &target);
  } else {
    debug!("{L3}it references catalog '{referenced_name}' which has no matching def");
    mark_missing_definition(instance, ctx, referenced_name);
  }
}

/// A `catalog:` instance whose catalog does not define its dependency, or
/// whose catalog is unknown as its config dependency is not installed
pub(super) fn mark_missing_definition(instance: &Instance, ctx: &Context, catalog_name: &CatalogName) {
  if read_only::is_uninstalled(ctx, catalog_name) {
    debug!("{L4}mark as DependsOnUninstalledCatalog");
    instance.mark_suspect(SuspectInstance::DependsOnUninstalledCatalog);
  } else {
    debug!("{L4}mark as DependsOnMissingCatalogDefinition");
    instance.mark_suspect(SuspectInstance::DependsOnMissingCatalogDefinition);
  }
}

/// A real specifier for a dependency defined in exactly one catalog should
/// reference that catalog.
fn point_at_only_catalog(instance: &Instance, catalog_name: &CatalogName) {
  let target = catalog_name.target_specifier();
  debug!("{L3}dep is in exactly one catalog '{catalog_name}'");
  debug!("{L4}mark as NotUsingCatalog (target {target:?})");
  instance.mark_fixable(FixableInstance::NotUsingCatalog(catalog_name.clone()), &target);
}

/// A dependency no catalog defines, when there is one catalog it can be
/// added to: either there are no catalogs and the strategy can create the
/// default one, or there is exactly one catalog and it lacks the dependency.
fn mark_missing_from_catalog(instance: &Instance, missing: &Missing) {
  match missing {
    Ok((fixable, expected)) => {
      debug!("{L3}dep is missing from its catalog");
      debug!("{L4}mark as {fixable:?} (expected {expected:?})");
      instance.mark_fixable(fixable.clone(), expected);
    }
    Err(unfixable) => {
      debug!("{L3}dep is missing from its catalog but specifiers conflict");
      debug!("{L4}mark as {unfixable:?}");
      instance.mark_unfixable(unfixable.clone());
    }
  }
}

/// With 2 or more catalogs, a dependency defined in none or several of them
/// could be pointed at any of them. Syncpack does not pick one.
fn mark_catalog_unknown(instance: &Instance, catalog_count: usize) {
  debug!("{L3}dep is defined in zero or 2+ of {catalog_count} catalogs — ambiguous");
  debug!("{L4}mark as NotUsingCatalogAndCatalogUnknown");
  instance.mark_unfixable(UnfixableInstance::NotUsingCatalogAndCatalogUnknown);
}

/// With no catalogs and a strategy which cannot create one, there is no file
/// to add the catalog to on fix.
fn mark_cannot_infer_catalog_file(instance: &Instance, ctx: &Context) {
  debug!(
    "{L3}0 catalogs configured + PM={:?} — cannot infer catalog file location",
    ctx.package_manager()
  );
  debug!("{L4}mark as CannotInferCatalogFile");
  instance.mark_unfixable(UnfixableInstance::CannotInferCatalogFile);
}

/// The catalog a `catalog:` instance references, or `None` for any other instance.
pub(super) fn referenced_catalog(instance: &Instance, ctx: &Context) -> Option<CatalogName> {
  match &*instance.descriptor.specifier {
    Specifier::Catalog(catalog) => Some(ctx.catalog_strategy.resolve(catalog.name.as_deref())),
    _ => None,
  }
}

/// Per real package name, what its instances which are neither catalog
/// definitions nor use the `catalog:` protocol should be when `catalog_name`
/// lacks it, so an alias over several packages picks a winner for each.
pub(super) fn missing_from_catalog_by_name(
  catalog_name: &CatalogName,
  dep: &DependencyCore,
  arena: &[Instance],
  prefer_highest: bool,
) -> HashMap<Name, Missing> {
  specifiers_of_others_by_name(dep, arena)
    .into_iter()
    .map(|(name, specifiers)| (name, missing_from_catalog(catalog_name, &specifiers, prefer_highest)))
    .collect()
}

fn specifiers_of_others_by_name(dep: &DependencyCore, arena: &[Instance]) -> HashMap<Name, Vec<Rc<Specifier>>> {
  dep
    .peers(arena)
    .filter(|i| !i.is_catalog_instance())
    .filter(|i| !i.descriptor.specifier.is_catalog())
    .map(|i| (i.descriptor.name.clone(), Rc::clone(&i.descriptor.specifier)))
    .into_group_map()
}

/// What an instance of a dependency which `catalog_name` lacks should be:
/// referencing the catalog, once it defines the winner of `specifiers`, or
/// reported when there is no winner.
fn missing_from_catalog(catalog_name: &CatalogName, specifiers: &[Rc<Specifier>], prefer_highest: bool) -> Missing {
  pick_winning_specifier(specifiers, prefer_highest)
    .map(|winning_specifier| {
      let missing = FixableInstance::MissingFromCatalog {
        catalog_name: catalog_name.clone(),
        winning_specifier,
      };
      (missing, catalog_name.target_specifier())
    })
    .map_err(|()| UnfixableInstance::MissingFromCatalogAndNonSemverMismatch(catalog_name.clone()))
}

/// Resolve the specifier to enshrine in the catalog when the dep is missing.
/// - All `specifiers` agree on a single raw specifier (byte-identical) → `Ok(that specifier)`.
/// - All `specifiers` are simple semver → `Ok(highest semver)`, or the lowest unless `prefer_highest`.
/// - Otherwise (mixed semver/non-semver, or all-non-semver-but-different) → `Err(())` to signal `MissingFromCatalogAndNonSemverMismatch`.
fn pick_winning_specifier(specifiers: &[Rc<Specifier>], prefer_highest: bool) -> Result<Rc<Specifier>, ()> {
  let Some(first) = specifiers.first() else {
    // No consumers means no-one to mark as missing — caller skips this branch.
    // Return Err so the unfixable path is not taken either.
    return Err(());
  };
  if specifiers.iter().all(|s| s.get_raw() == first.get_raw()) {
    return Ok(Rc::clone(first));
  }
  if specifiers.iter().all(|s| s.get_node_version().is_some()) {
    let candidates = specifiers.iter();
    let preferred = if prefer_highest { candidates.max() } else { candidates.min() };
    return Ok(Rc::clone(preferred.expect("non-empty")));
  }
  Err(())
}
