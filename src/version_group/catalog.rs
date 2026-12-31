use {
  super::{
    Dependencies, DependencyCore, L1, L3, L4, L5, alias_package_mismatch::odd_aliases, plainest,
    preferred_range::mark_unless_its_range_mismatches,
  },
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::CatalogStrategy,
    context::Context,
    instance::{FixableInstance, Instance, InstanceState, InvalidInstance, Name, SuspectInstance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
  },
  itertools::Itertools,
  log::debug,
  std::collections::HashSet,
  std::{collections::HashMap, rc::Rc},
};

/// What an instance of a dependency missing from a catalog should be, or why it cannot be fixed.
pub(super) type Missing = Result<(FixableInstance, Rc<Specifier>), UnfixableInstance>;

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let catalog_count = ctx.distinct_catalog_names().len();
  let catalog_to_add_missing_to = catalog_to_add_missing_to(ctx, catalog_count);
  for dep in dependencies.values() {
    debug!("visit catalog version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let missing_by_name = catalog_to_add_missing_to
      .as_ref()
      .map(|catalog_name| missing_from_catalog_by_name(catalog_name, dep, ctx, true));
    for instance in dep.visit_peers(&ctx.instances, 2) {
      visit_instance(instance, dep, ctx, catalog_count, missing_by_name.as_ref());
    }
  }
}

/// The catalog a dependency is added to when no catalog defines it: the
/// default one when there are no catalogs yet and the strategy can create
/// it, or the only catalog there is. With 2 or more, which one is ambiguous.
fn catalog_to_add_missing_to(ctx: &Context, catalog_count: usize) -> Option<CatalogName> {
  match catalog_count {
    0 if ctx.catalog_strategy.can_create_catalogs() => Some(CatalogName::Default),
    1 => ctx.distinct_catalog_names().first().map(|name| (*name).clone()),
    _ => None,
  }
}

/// Report each catalog definition which `fix` would give a specifier that the
/// package manager cannot install from a catalog.
pub(super) fn refuse_unreadable_definitions(dependencies: &Dependencies, ctx: &Context) {
  dependencies
    .values()
    .flat_map(|dep| &dep.instances)
    .map(|idx| &ctx.instances[idx.0])
    .filter(|instance| instance.is_catalog_instance() && would_be_given_what_no_catalog_can_hold(instance, ctx))
    .for_each(|instance| {
      debug!("{L4}mark '{}' as CatalogCannotHoldSpecifier", instance.id);
      instance.mark_unfixable(UnfixableInstance::CatalogCannotHoldSpecifier);
    });
}

fn would_be_given_what_no_catalog_can_hold(instance: &Instance, ctx: &Context) -> bool {
  matches!(*instance.state.borrow(), InstanceState::Invalid(InvalidInstance::Fixable(_)))
    && instance
      .expected_specifier
      .borrow()
      .as_ref()
      .is_some_and(|expected| !ctx.catalog_strategy.can_hold(expected))
}

/// What an instance of `name` should be, when `fix` is to add it to
/// `catalog_name` whichever group asked for that.
pub(super) fn added_to(catalog_name: &CatalogName, name: &Name, ctx: &Context) -> Option<Missing> {
  let asked = ctx.entries_to_add.get(&(catalog_name.clone(), name.clone()))?;
  Some(
    as_judged(catalog_name, name, Rc::clone(asked), ctx).and_then(|entry| missing_from_catalog(catalog_name, entry, ctx.catalog_strategy)),
  )
}

/// What the entry is to be when `asked` is wanted: the group which will judge
/// it may have asked for another, or refused it.
fn as_judged(catalog_name: &CatalogName, name: &Name, asked: Rc<Specifier>, ctx: &Context) -> Result<Rc<Specifier>, UnfixableInstance> {
  let verdict = ctx.entry_verdicts.get(&(catalog_name.clone(), name.clone()));
  verdict.cloned().unwrap_or(Ok(asked))
}

/// The same, when `fix` is to add `name` to exactly one catalog.
fn added_to_one_catalog(name: &Name, ctx: &Context) -> Option<Missing> {
  let mut getting_it = ctx.entries_to_add.keys().filter(|(_, added)| added == name);
  match (getting_it.next(), getting_it.next()) {
    (Some((catalog_name, _)), None) => added_to(catalog_name, name, ctx),
    _ => None,
  }
}

/// Will `fix` add `name` to a catalog? It can when there is one to add it to
/// and a version to add.
pub(super) fn will_define(name: &str, dep: &DependencyCore, ctx: &Context) -> bool {
  catalog_to_add_missing_to(ctx, ctx.distinct_catalog_names().len())
    .is_some_and(|catalog_name| has_a_version_to_add(name, &catalog_name, dep, ctx, true))
}

/// Is there a version of `name` for `fix` to add to `catalog_name`? It takes a
/// catalog syncpack can write and an instance it can write to carry it.
pub(super) fn has_a_version_to_add(
  name: &str,
  catalog_name: &CatalogName,
  dep: &DependencyCore,
  ctx: &Context,
  prefer_highest: bool,
) -> bool {
  let has_an_instance_to_carry_it = || {
    others_by_name(dep, ctx)
      .into_iter()
      .any(|(its_name, others)| *its_name == *name && others.iter().any(|instance| instance.can_be_written()))
  };
  config_dependency_owning(catalog_name, ctx).is_none()
    && has_an_instance_to_carry_it()
    && missing_from_catalog_by_name(catalog_name, dep, ctx, prefer_highest)
      .iter()
      .any(|(defined, missing)| **defined == *name && missing.is_ok())
}

fn visit_instance(
  instance: &Instance,
  dep: &DependencyCore,
  ctx: &Context,
  catalog_count: usize,
  missing_by_name: Option<&HashMap<Name, Missing>>,
) {
  let defining_catalogs = ctx.catalogs_defining(&instance.descriptor.name);
  if instance.is_catalog_instance() {
    return mark_catalog_definition(instance);
  }
  if instance.is_local_instance {
    return refuse_to_catalog_local(instance);
  }
  if let Some(referenced_name) = referenced_catalog(instance, ctx) {
    return visit_catalog_reference(instance, &referenced_name, defining_catalogs);
  }
  if let [only_catalog] = defining_catalogs {
    return point_at_only_catalog(instance, only_catalog);
  }
  if let Some(missing) = missing_by_name.and_then(|by_name| by_name.get(&instance.descriptor.name)) {
    return mark_missing_from_catalog(instance, missing, dep, ctx);
  }
  if let Some(missing) = added_to_one_catalog(&instance.descriptor.name, ctx).filter(|_| defining_catalogs.is_empty()) {
    return mark_missing_from_catalog(instance, &missing, dep, ctx);
  }
  if catalog_count >= 2 {
    return mark_catalog_unknown(instance, dep, ctx, catalog_count);
  }
  if defining_catalogs.is_empty() && catalog_count == 0 {
    return mark_cannot_infer_catalog_file(instance, ctx);
  }
  debug!("{L5}fell through every catalog branch — stays Unknown (unexpected)");
}

/// A catalog definition is what `catalog:` points at, so a rule which asks for
/// `catalog:` has nothing to ask of it.
pub(super) fn mark_catalog_definition(instance: &Instance) {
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
fn visit_catalog_reference(instance: &Instance, referenced_name: &CatalogName, defining_catalogs: &[CatalogName]) {
  if defining_catalogs.contains(referenced_name) {
    debug!("{L3}it uses the catalog: protocol referencing existing def '{referenced_name}'");
    let target = referenced_name.target_specifier();
    debug!("{L4}mark as IsCatalog (target {target:?})");
    instance.mark_valid(ValidInstance::IsCatalog, &target);
  } else {
    debug!("{L3}it references catalog '{referenced_name}' which has no matching def");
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
  instance.mark_fixable_or(
    FixableInstance::NotUsingCatalog(catalog_name.clone()),
    UnfixableInstance::NotUsingCatalogInConfigDependency,
    &target,
  );
}

/// A dependency no catalog defines, when there is one catalog it can be
/// added to: either there are no catalogs and the strategy can create the
/// default one, or there is exactly one catalog and it lacks the dependency.
fn mark_missing_from_catalog(instance: &Instance, missing: &Missing, dep: &DependencyCore, ctx: &Context) {
  match missing {
    Ok((fixable, expected)) => {
      debug!("{L3}dep is missing from its catalog");
      debug!("{L4}mark as {fixable:?} (expected {expected:?})");
      let when_added = UnfixableInstance::NotUsingCatalogInConfigDependency;
      mark_to_be_added(instance, fixable, expected, when_added, dep, ctx, true);
    }
    Err(unfixable) => {
      debug!("{L3}dep is missing from its catalog and cannot be added to it");
      debug!("{L4}mark as {unfixable:?}");
      instance.mark_unfixable(unfixable.clone());
    }
  }
}

/// Mark an instance which is to use a catalog once `fix` has added its
/// dependency to it. `when_added` is the state of one which `fix` cannot write,
/// where it adds the dependency for another instance.
pub(super) fn mark_to_be_added(
  instance: &Instance,
  fixable: &FixableInstance,
  expected: &Rc<Specifier>,
  when_added: UnfixableInstance,
  dep: &DependencyCore,
  ctx: &Context,
  prefer_highest: bool,
) {
  let FixableInstance::MissingFromCatalog {
    catalog_name,
    winning_specifier,
  } = fixable
  else {
    unreachable!("only a missing definition is added to a catalog, not {fixable:?}");
  };
  let needs = Rc::clone(winning_specifier);
  let blocked = if !instance.can_be_written() {
    if added_to(catalog_name, &instance.descriptor.name, ctx).is_some()
      || has_a_version_to_add(&instance.descriptor.name, catalog_name, dep, ctx, prefer_highest)
    {
      when_added
    } else {
      UnfixableInstance::MissingFromCatalogInConfigDependency { needs }
    }
  } else if let Some(owner) = config_dependency_owning(catalog_name, ctx) {
    UnfixableInstance::MissingFromConfigDependencyCatalog { owner, needs }
  } else {
    instance.mark_fixable(fixable.clone(), expected);
    return;
  };
  instance.mark_unfixable_expecting(blocked, expected);
}

fn config_dependency_owning(catalog_name: &CatalogName, ctx: &Context) -> Option<String> {
  let workspace = ctx.disk.pnpm_workspace.as_ref()?;
  workspace.config_dependency_owning_catalog(catalog_name).map(str::to_string)
}

/// With 2 or more catalogs, a dependency defined in none or several of them
/// could be pointed at any of them. Syncpack does not pick one, but shows the
/// highest version which those defining it give.
fn mark_catalog_unknown(instance: &Instance, dep: &DependencyCore, ctx: &Context, catalog_count: usize) {
  debug!("{L3}dep is defined in zero or 2+ of {catalog_count} catalogs — ambiguous");
  debug!("{L4}mark as NotUsingCatalogAndCatalogUnknown");
  let name = &instance.descriptor.name;
  let entries = entries_in_catalogs(ctx.catalogs_defining(name), dep, &ctx.instances).filter(|entry| entry.descriptor.name == *name);
  let state = UnfixableInstance::NotUsingCatalogAndCatalogUnknown;
  match version_in_catalogs(entries, true) {
    Some(version) => instance.mark_unfixable_expecting(state, &version),
    None => instance.mark_unfixable(state),
  };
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

/// Each catalog which an instance of `dep` uses, once.
pub(super) fn referenced_catalogs(dep: &DependencyCore, ctx: &Context) -> Vec<CatalogName> {
  let mut catalog_names: Vec<CatalogName> = dep
    .peers(&ctx.instances)
    .filter_map(|instance| referenced_catalog(instance, ctx))
    .collect();
  catalog_names.sort_unstable();
  catalog_names.dedup();
  catalog_names
}

/// How to reference `catalog_name`, which every `catalog:` instance of `dep`
/// resolves to: as they all write it, or else in its canonical form.
pub(super) fn reference_to(catalog_name: &CatalogName, dep: &DependencyCore, arena: &[Instance]) -> Rc<Specifier> {
  let references: Vec<&Rc<Specifier>> = dep
    .peers(arena)
    .map(|instance| &instance.descriptor.specifier)
    .filter(|specifier| specifier.is_catalog())
    .collect();
  match references.split_first() {
    Some((first, rest)) if rest.iter().all(|other| other.get_raw() == first.get_raw()) => Rc::clone(first),
    _ => catalog_name.target_specifier(),
  }
}

/// Mark each entry of these dependencies which nothing will read once `fix`
/// has run, which leaves it out of its dependency's `peers`.
pub(super) fn leave_out_unread_entries(dependencies: &Dependencies, ctx: &Context) {
  let read = entries_read_once_written(ctx);
  for dep in dependencies.values() {
    for &idx in &dep.instances {
      let entry = &ctx.instances[idx.0];
      if let Some(catalog_name) = entry.catalog_name() {
        let is_unread = !read.contains(&(catalog_name.clone(), entry.descriptor.name.clone()));
        entry.is_unread_definition.set(is_unread);
        if is_unread {
          debug!("{L3}nothing reads '{}'", entry.id);
          mark_unless_its_range_mismatches(entry, ValidInstance::IsCatalogDefinition, 3);
        }
      }
    }
  }
}

/// Every entry which some instance, or one `fix` is about to add, reads.
fn entries_read_once_written(ctx: &Context) -> HashSet<(CatalogName, Name)> {
  ctx
    .instances
    .iter()
    .filter(|instance| !instance.is_catalog_instance() && !instance.will_be_removed())
    .filter_map(|instance| match &*instance.specifier_once_written() {
      Specifier::Catalog(catalog) => Some((
        ctx.catalog_strategy.resolve(catalog.name.as_deref()),
        instance.descriptor.name.clone(),
      )),
      _ => None,
    })
    .chain(ctx.entries_to_add.keys().cloned())
    .collect()
}

/// The entries of `catalog_names` which another group judges.
pub(super) fn entries_held_elsewhere<'a>(
  catalog_names: &[CatalogName],
  dep: &'a DependencyCore,
  arena: &'a [Instance],
) -> impl Iterator<Item = &'a Instance> {
  let is_held_here = move |entry: &Instance| dep.instances.iter().any(|idx| std::ptr::eq(&arena[idx.0], entry));
  entries_in_catalogs(catalog_names, dep, arena).filter(move |entry| !is_held_here(entry))
}

/// The highest, or lowest, version which catalog `entries` give.
pub(super) fn version_in_catalogs<'a>(entries: impl Iterator<Item = &'a Instance>, prefer_highest: bool) -> Option<Rc<Specifier>> {
  let versions = entries
    .map(Instance::specifier_once_written)
    .filter(|specifier| specifier.get_node_version().is_some())
    .collect::<Vec<_>>();
  match prefer_highest {
    true => plainest::highest(versions),
    false => plainest::lowest(versions),
  }
}

/// The entries which `catalog_names` give the dependency, whichever group
/// judges them. One which is to be removed gives it nothing.
pub(super) fn entries_in_catalogs<'a>(
  catalog_names: &[CatalogName],
  dep: &DependencyCore,
  arena: &'a [Instance],
) -> impl Iterator<Item = &'a Instance> {
  arena.iter().filter(move |instance| {
    instance.catalog_name().is_some_and(|name| catalog_names.contains(name))
      && instance.descriptor.internal_name == dep.internal_name
      && !instance.is_left_out_of_comparisons()
      && !instance.will_be_removed()
  })
}

/// Judge an instance which uses `catalog_name`, where the group leaves it to
/// the catalog to say which version that is.
pub(super) fn mark_reference(instance: &Instance, catalog_name: &CatalogName, ctx: &Context) {
  if ctx.catalogs_defining(&instance.descriptor.name).contains(catalog_name) {
    debug!("{L4}it uses the catalog: protocol and catalog '{catalog_name}' defines it");
    debug!("{L5}mark as valid");
    instance.mark_valid(ValidInstance::IsCatalog, &instance.descriptor.specifier);
  } else {
    debug!("{L4}it uses the catalog: protocol but catalog '{catalog_name}' does not define it");
    debug!("{L5}mark as suspect");
    instance.mark_suspect(SuspectInstance::DependsOnMissingCatalogDefinition);
  }
}

/// Per real package name, what its instances which are neither catalog
/// definitions nor use the `catalog:` protocol should be when `catalog_name`
/// lacks it, so an alias over several packages picks a winner for each. An
/// `npm:` alias of another package than the rest has no say in it.
pub(super) fn missing_from_catalog_by_name(
  catalog_name: &CatalogName,
  dep: &DependencyCore,
  ctx: &Context,
  prefer_highest: bool,
) -> HashMap<Name, Missing> {
  others_by_name(dep, ctx)
    .into_iter()
    .map(|(name, others)| {
      // A catalog is kept at the workspace root, so paths are read from there.
      let specifiers: Vec<Rc<Specifier>> = others
        .iter()
        .map(|other| other.specifier_from_root(&ctx.sources.all, &ctx.disk))
        .collect();
      let missing = pick_winning_specifier(&specifiers, prefer_highest)
        .map_err(|()| UnfixableInstance::MissingFromCatalogAndNonSemverMismatch(catalog_name.clone()))
        .and_then(|winner| as_judged(catalog_name, &name, winner, ctx))
        .and_then(|entry| missing_from_catalog(catalog_name, entry, ctx.catalog_strategy));
      (name, missing)
    })
    .collect()
}

fn others_by_name<'a>(dep: &'a DependencyCore, ctx: &'a Context) -> HashMap<Name, Vec<&'a Instance>> {
  let odd = odd_aliases(dep, ctx);
  dep
    .peers(&ctx.instances)
    .filter(|i| !odd.iter().any(|alias| alias.id == i.id))
    .filter(|i| !i.is_catalog_instance())
    .filter(|i| !i.descriptor.specifier.is_catalog())
    .map(|i| (i.descriptor.name.clone(), i))
    .into_group_map()
}

/// What an instance of a dependency which `catalog_name` lacks should be:
/// referencing the catalog, once it defines it as `entry`, or reported when the
/// catalog cannot hold that.
fn missing_from_catalog(catalog_name: &CatalogName, entry: Rc<Specifier>, strategy: CatalogStrategy) -> Missing {
  if !strategy.can_hold(&entry) {
    return Err(UnfixableInstance::CatalogCannotHoldSpecifier);
  }
  let missing = FixableInstance::MissingFromCatalog {
    catalog_name: catalog_name.clone(),
    winning_specifier: entry,
  };
  Ok((missing, catalog_name.target_specifier()))
}

/// Resolve the specifier to enshrine in the catalog when the dep is missing.
/// - All `specifiers` are written the same → `Ok(the first)`.
/// - All `specifiers` are simple semver → `Ok(highest semver)`, or the lowest unless `prefer_highest`.
/// - Otherwise (mixed semver/non-semver, or all-non-semver-but-different) → `Err(())` to signal `MissingFromCatalogAndNonSemverMismatch`.
fn pick_winning_specifier(specifiers: &[Rc<Specifier>], prefer_highest: bool) -> Result<Rc<Specifier>, ()> {
  let Some(first) = specifiers.first() else {
    // No consumers means no-one to mark as missing — caller skips this branch.
    // Return Err so the unfixable path is not taken either.
    return Err(());
  };
  if specifiers.iter().all(|specifier| specifier.get_raw() == first.get_raw()) {
    return Ok(Rc::clone(first));
  }
  if specifiers.iter().all(|s| s.get_node_version().is_some()) {
    let candidates = specifiers.iter().map(Rc::clone);
    let preferred = if prefer_highest {
      plainest::highest(candidates)
    } else {
      plainest::lowest(candidates)
    };
    return Ok(preferred.expect("non-empty"));
  }
  Err(())
}
