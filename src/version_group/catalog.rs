use {
  super::{Dependencies, DependencyCore, L1, L3, L4, L5},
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
  let arena = &ctx.instances;
  let distinct_catalog_count = ctx.distinct_catalog_names().len();
  for dep in dependencies.values() {
    debug!("visit catalog version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    // Precompute the missing-from-catalog merge result of each real package
    // name in the dep. Only used by the 0-catalogs (strategy can create a
    // default) and 1-catalog-without-dep branches.
    let missing_target_catalog_name: Option<CatalogName> = match distinct_catalog_count {
      0 if ctx.catalog_strategy.can_create_catalogs() => Some(CatalogName::Default),
      1 => ctx.distinct_catalog_names().first().map(|name| (*name).clone()),
      _ => None,
    };
    let missing_by_name: Option<HashMap<Name, Missing>> = missing_target_catalog_name
      .as_ref()
      .map(|catalog_name| missing_from_catalog_by_name(catalog_name, dep, arena, true));

    for instance in dep.visit_peers(arena, 2) {
      let defining_catalogs = ctx.catalogs_defining(&instance.descriptor.name);

      // Branch 1: catalog definition → IsCatalogDefinition (def's own spec).
      if instance.is_catalog_instance() {
        debug!("{L3}it is a catalog definition");
        debug!("{L4}mark as catalog definition");
        instance.mark_valid(ValidInstance::IsCatalogDefinition, &instance.descriptor.specifier);
        continue;
      }

      // Branch 2: local instance — Syncpack refuses to mark a package's own
      // /version property as a catalog reference.
      if instance.is_local_instance {
        debug!("{L3}it is the local instance of a package developed locally in this monorepo");
        debug!("{L4}refuse to catalog it");
        debug!("{L5}mark as suspect, user should change their config");
        instance.mark_suspect(SuspectInstance::RefuseToCatalogLocal);
        continue;
      }

      // Branch 3: instance uses the `catalog:` protocol.
      if let Some(referenced_name) = referenced_catalog(instance, ctx) {
        if defining_catalogs.contains(&referenced_name) {
          debug!("{L3}it uses the catalog: protocol referencing existing def '{referenced_name}'");
          let target = referenced_name.target_specifier();
          debug!("{L4}mark as IsCatalog (target {target:?})");
          instance.mark_valid(ValidInstance::IsCatalog, &target);
        } else {
          // catalog: consumer pointing at a missing def — covers "no such
          // catalog", "dep absent from referenced catalog", and "dep lives in
          // a different catalog".
          debug!("{L3}it references catalog '{referenced_name}' which has no matching def");
          debug!("{L4}mark as DependsOnMissingCatalogDefinition");
          instance.mark_suspect(SuspectInstance::DependsOnMissingCatalogDefinition);
        }
        continue;
      }

      // Branch 4: real specifier, dep defined in exactly one catalog.
      if let [target_catalog_name] = defining_catalogs {
        let target = target_catalog_name.target_specifier();
        debug!("{L3}dep is in exactly one catalog '{target_catalog_name}'");
        debug!("{L4}mark as NotUsingCatalog (target {target:?})");
        instance.mark_fixable(FixableInstance::NotUsingCatalog(target_catalog_name.clone()), &target);
        continue;
      }

      // Branch 5: dep is not defined in any catalog. Two routes reach this
      // point: 0 catalogs project-wide (PM=pnpm/bun → implicit default) OR
      // exactly 1 catalog exists and dep is absent from it.
      if let Some(missing) = missing_by_name.as_ref().and_then(|by_name| by_name.get(&instance.descriptor.name)) {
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
        continue;
      }

      // Branch 6: 2+ catalogs exist, dep defined in 0 or 2+ of them.
      // Reaching here means: not a def, not local, not a catalog: consumer,
      // not exactly 1 catalog def — i.e. ambiguous which catalog to point
      // the consumer at. Syncpack does not auto-pick.
      if distinct_catalog_count >= 2 {
        debug!("{L3}dep is defined in zero or 2+ of {distinct_catalog_count} catalogs — ambiguous");
        debug!("{L4}mark as NotUsingCatalogAndCatalogUnknown");
        instance.mark_unfixable(UnfixableInstance::NotUsingCatalogAndCatalogUnknown);
        continue;
      }

      // Branch 7: 0 catalogs configured AND the strategy cannot create a default → cannot
      // infer which file to auto-create on fix.
      if defining_catalogs.is_empty() && distinct_catalog_count == 0 {
        debug!(
          "{L3}0 catalogs configured + PM={:?} — cannot infer catalog file location",
          ctx.package_manager()
        );
        debug!("{L4}mark as CannotInferCatalogFile");
        instance.mark_unfixable(UnfixableInstance::CannotInferCatalogFile);
        continue;
      }

      debug!("{L5}fell through every catalog branch — stays Unknown (unexpected)");
    }
  }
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
