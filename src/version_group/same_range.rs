use {
  super::{
    Dependencies, L1, L3, L4, Rule,
    catalog::{entries_held_elsewhere, mark_reference, referenced_catalog, referenced_catalogs},
    dependency_core::every_specifier_is_identical,
    preferred_range::mark_unless_its_range_mismatches,
  },
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance, Instance, UnfixableInstance, ValidInstance},
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

#[cfg(test)]
#[path = "same_range_test.rs"]
mod same_range_test;

/// What a catalog entry which `update` raises must go on satisfying: the other
/// specifiers of each `sameRange` group in which something reads the entry.
pub(super) fn held_against(entry: &Instance, ctx: &Context) -> Vec<Rc<Specifier>> {
  let Some(catalog_name) = entry.catalog_name() else {
    return vec![];
  };
  let reads_the_entry = |instance: &Instance| referenced_catalog(instance, ctx).as_ref() == Some(catalog_name);
  ctx
    .version_groups
    .iter()
    .filter(|group| matches!(group.rule(), Rule::SameRange))
    .filter_map(|group| group.dependencies().get(entry.descriptor.internal_name.as_str()))
    .filter(|dep| dep.peers(&ctx.instances).any(reads_the_entry))
    .flat_map(|dep| dep.peers(&ctx.instances))
    .filter(|other| !other.is_catalog_instance() && referenced_catalog(other, ctx).is_none())
    .map(|other| Rc::clone(&other.descriptor.specifier))
    .collect()
}

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit same range version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let in_use = referenced_catalogs(dep, ctx);
    let peers: Vec<&Instance> = dep.peers(arena).filter(|instance| is_compared(instance, &in_use, ctx)).collect();
    // What its `catalog:` instances read is compared too, whichever group
    // judges it, though this one never changes it.
    let fixed: Vec<Rc<Specifier>> = entries_held_elsewhere(&in_use, dep, arena)
      .map(Instance::specifier_once_written)
      .collect();
    let written: Vec<Rc<Specifier>> = peers
      .iter()
      .map(|instance| Rc::clone(&instance.descriptor.specifier))
      .chain(fixed.iter().cloned())
      .collect();
    let followers = able_to_follow_their_semver_group(&peers, &written, &fixed);
    for instance in dep.visit_peers(arena, 2) {
      if let Some(catalog_name) = referenced_catalog(instance, ctx) {
        mark_reference(instance, &catalog_name, ctx);
        continue;
      }
      if !is_compared(instance, &in_use, ctx) {
        mark_unless_its_range_mismatches(instance, ValidInstance::IsCatalogDefinition, 2);
        continue;
      }
      // Where a catalog is in use, its definition is what the others are
      // checked against, and is never itself at fault for differing from them.
      let is_definition_in_use = instance.is_catalog_instance() && !in_use.is_empty();
      if !instance.already_satisfies_all(&written) {
        debug!("{L3}its specifier does not satisfy all other instances in the group");
        if is_definition_in_use {
          instance.mark_valid(ValidInstance::IsCatalogDefinition, &instance.descriptor.specifier);
        } else {
          mark_unsatisfied(instance, &peers, &fixed);
        }
        continue;
      }
      debug!("{L3}its specifier satisfies all other instances in the group");
      match with_the_range_asked_of(instance) {
        Some(corrected) if can_take(instance, &corrected, &peers, &fixed, &followers) => {
          debug!("{L4}its specifier mismatches its semver group");
          instance.mark_fixable_or(
            FixableInstance::SemverRangeMismatch,
            UnfixableInstance::SemverRangeMismatchInConfigDependency,
            &corrected,
          );
        }
        _ if is_definition_in_use => {
          debug!("{L4}it is a catalog definition");
          instance.mark_valid(ValidInstance::IsCatalogDefinition, &instance.descriptor.specifier);
        }
        Some(_) => {
          debug!("{L4}following its semver group would stop it satisfying the others");
          instance.mark_valid(ValidInstance::SatisfiesSameRangeOverSemverRange, &instance.descriptor.specifier);
        }
        None => {
          debug!("{L4}it has no semver group range to add");
          instance.mark_valid(ValidInstance::SatisfiesSameRangeGroup, &instance.descriptor.specifier);
        }
      }
    }
  }
}

/// Is this one of the specifiers which must satisfy each other? A `catalog:`
/// reference stands for its definition, so where a catalog is in use it is the
/// definitions in use which are compared, beside the other instances.
fn is_compared(instance: &Instance, in_use: &[CatalogName], ctx: &Context) -> bool {
  if referenced_catalog(instance, ctx).is_some() {
    return false;
  }
  in_use.is_empty() || instance.catalog_name().is_none_or(|catalog_name| in_use.contains(catalog_name))
}

/// With no version among them, specifiers which are not ranges can only be
/// told to be the same as each other or not.
fn mark_unsatisfied(instance: &Instance, compared: &[&Instance], fixed: &[Rc<Specifier>]) {
  let written = &instance.descriptor.specifier;
  if compared.iter().any(|other| has_a_version_or_range(&other.descriptor.specifier))
    || fixed.iter().any(|other| has_a_version_or_range(other))
  {
    instance.mark_unfixable(UnfixableInstance::SameRangeMismatch);
  } else if every_specifier_is_identical(compared) && fixed.iter().all(|other| other.get_raw() == written.get_raw()) {
    instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
  } else {
    instance.mark_unfixable(UnfixableInstance::NonSemverMismatch);
  }
}

fn has_a_version_or_range(specifier: &Specifier) -> bool {
  specifier.get_node_version().is_some() || matches!(specifier, Specifier::ComplexSemver(_))
}

/// What an instance would be written as to follow its semver group, when that
/// would change it.
fn with_the_range_asked_of(instance: &Instance) -> Option<Rc<Specifier>> {
  let mismatches = instance.must_match_preferred_semver_range() && !instance.matches_preferred_semver_range();
  mismatches.then(|| instance.get_specifier_with_preferred_semver_range()).flatten()
}

/// Would the group still be satisfied with `instance` written as `corrected`?
/// One which cannot be written follows nothing, but is told apart from one
/// whose range would be wrong for the others.
fn can_take(instance: &Instance, corrected: &Rc<Specifier>, peers: &[&Instance], fixed: &[Rc<Specifier>], followers: &[&String]) -> bool {
  if instance.can_be_written() {
    return followers.contains(&&instance.id);
  }
  let others_afterwards: Vec<Rc<Specifier>> = peers
    .iter()
    .filter(|other| other.id != instance.id)
    .map(|other| {
      with_the_range_asked_of(other)
        .filter(|_| followers.contains(&&other.id))
        .unwrap_or_else(|| Rc::clone(&other.descriptor.specifier))
    })
    .chain(fixed.iter().cloned())
    .collect();
  corrected.satisfies_all(&others_afterwards)
}

/// The ids of the instances which can all take the range their semver groups
/// ask for, and leave every specifier in the group satisfying every other.
/// Which they are does not depend on the order they are read in.
fn able_to_follow_their_semver_group<'a>(peers: &[&'a Instance], written: &[Rc<Specifier>], fixed: &[Rc<Specifier>]) -> Vec<&'a String> {
  // An instance which does not satisfy the rest, or which cannot be written,
  // is left as it is.
  let asked: Vec<Option<Rc<Specifier>>> = peers
    .iter()
    .map(|instance| with_the_range_asked_of(instance).filter(|_| instance.can_be_written() && instance.already_satisfies_all(written)))
    .collect();
  let mut following: Vec<bool> = asked.iter().map(Option::is_some).collect();
  loop {
    let still_following = those_satisfying_the_rest(peers, &asked, &following, fixed);
    if still_following == following {
      break;
    }
    following = still_following;
  }
  peers
    .iter()
    .zip(following)
    .filter_map(|(instance, follows)| follows.then_some(&instance.id))
    .collect()
}

/// Which of those `following` would satisfy every other instance, once all of
/// them had been rewritten.
fn those_satisfying_the_rest(
  peers: &[&Instance],
  asked: &[Option<Rc<Specifier>>],
  following: &[bool],
  fixed: &[Rc<Specifier>],
) -> Vec<bool> {
  let afterwards: Vec<Rc<Specifier>> = (0..peers.len())
    .map(|idx| match &asked[idx] {
      Some(corrected) if following[idx] => Rc::clone(corrected),
      _ => Rc::clone(&peers[idx].descriptor.specifier),
    })
    .collect();
  (0..peers.len())
    .map(|idx| {
      let others: Vec<Rc<Specifier>> = (0..peers.len())
        .filter(|other| *other != idx)
        .map(|other| Rc::clone(&afterwards[other]))
        .chain(fixed.iter().cloned())
        .collect();
      following[idx] && asked[idx].as_ref().is_some_and(|corrected| corrected.satisfies_all(&others))
    })
    .collect()
}
