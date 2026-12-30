//! What `fix` adds to a catalog: the version which the group judging that
//! catalog entry asks for, so that one `fix` leaves nothing to change.

use {
  super::{DependencyCore, Rule, same_minor, snapped_to},
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{Instance, Name, UnfixableInstance},
    specifier::Specifier,
  },
  std::rc::Rc,
};

/// What to define `name` as in `catalog_name`, where `winner` is the version
/// its users ask for, or why the catalog cannot be given it.
pub(super) fn entry_to_add(
  catalog_name: &CatalogName,
  name: &Name,
  winner: Rc<Specifier>,
  dep: &DependencyCore,
  ctx: &Context,
) -> Result<Rc<Specifier>, UnfixableInstance> {
  let Some(entry) = ctx.proposed_entry(catalog_name, name, &winner) else {
    return Ok(winner);
  };
  Ok(match entry.group.rule() {
    Rule::Banned => return Err(UnfixableInstance::MissingFromCatalogAndBannedFromCatalog(catalog_name.clone())),
    Rule::Catalog | Rule::Ignored => winner,
    // A catalog's own entry is never told to become `catalog:`
    Rule::Pinned { pin_version } if pin_version.is_catalog() => winner,
    Rule::Pinned { pin_version } => Rc::clone(pin_version),
    Rule::SnappedTo { snap_to } => snapped_to::version_for_new_entry(&entry.instance, snap_to, dep, ctx)
      .and_then(|target| ctx.proposed_entry(catalog_name, name, &target))
      .map_or(winner, |at_target| in_preferred_range(&at_target.instance)),
    Rule::SameMinor { .. } => same_minor::specifier_of_new_entry(&entry.instance),
    Rule::CatalogDefs | Rule::PreferredSemver { .. } | Rule::SemverRangeOnly | Rule::SameRange => in_preferred_range(&entry.instance),
  })
}

/// The entry's specifier with the range its semver group prefers, when it can
/// take it.
fn in_preferred_range(entry: &Instance) -> Rc<Specifier> {
  let preferred = (entry.must_match_preferred_semver_range() && !entry.matches_preferred_semver_range())
    .then(|| entry.get_specifier_with_preferred_semver_range())
    .flatten();
  preferred.unwrap_or_else(|| Rc::clone(&entry.descriptor.specifier))
}
