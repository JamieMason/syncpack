use {
  super::{Dependencies, DependencyCore, L1, L3, L4},
  crate::{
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

pub(super) fn visit(dependencies: &Dependencies, ctx: &Context) {
  let arena = &ctx.instances;
  for dep in dependencies.values() {
    debug!("visit same range version group");
    debug!("{L1}visit dependency '{}'", dep.internal_name);
    let peers: Vec<&Instance> = dep.peers(arena).collect();
    let written: Vec<Rc<Specifier>> = peers.iter().map(|instance| Rc::clone(&instance.descriptor.specifier)).collect();
    let followers = able_to_follow_their_semver_group(&peers, &written);
    for instance in dep.visit_peers(arena, 2) {
      if !instance.already_satisfies_all(&written) {
        debug!("{L3}its specifier does not satisfy all other instances in the group");
        mark_unsatisfied(instance, dep, arena);
        continue;
      }
      debug!("{L3}its specifier satisfies all other instances in the group");
      match with_the_range_asked_of(instance) {
        Some(corrected) if can_take(instance, &corrected, &peers, &followers) => {
          debug!("{L4}its specifier mismatches its semver group");
          instance.mark_fixable_or(
            FixableInstance::SemverRangeMismatch,
            UnfixableInstance::SemverRangeMismatchInConfigDependency,
            &corrected,
          );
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

/// With no version among them, specifiers which are not ranges can only be
/// told to be the same as each other or not.
fn mark_unsatisfied(instance: &Instance, dep: &DependencyCore, arena: &[Instance]) {
  let has_a_version_or_range = dep.any_has_semver(arena) || dep.uses_catalog_protocol(arena) || dep.any_has_complex_range(arena);
  if has_a_version_or_range {
    instance.mark_unfixable(UnfixableInstance::SameRangeMismatch);
  } else if dep.every_specifier_is_already_identical(arena) {
    instance.mark_valid(ValidInstance::IsNonSemverButIdentical, &instance.descriptor.specifier);
  } else {
    instance.mark_unfixable(UnfixableInstance::NonSemverMismatch);
  }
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
fn can_take(instance: &Instance, corrected: &Rc<Specifier>, peers: &[&Instance], followers: &[&String]) -> bool {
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
    .collect();
  corrected.satisfies_all(&others_afterwards)
}

/// The ids of the instances which can all take the range their semver groups
/// ask for, and leave every specifier in the group satisfying every other.
/// Which they are does not depend on the order they are read in.
fn able_to_follow_their_semver_group<'a>(peers: &[&'a Instance], written: &[Rc<Specifier>]) -> Vec<&'a String> {
  // An instance which does not satisfy the rest, or which cannot be written,
  // is left as it is.
  let asked: Vec<Option<Rc<Specifier>>> = peers
    .iter()
    .map(|instance| with_the_range_asked_of(instance).filter(|_| instance.can_be_written() && instance.already_satisfies_all(written)))
    .collect();
  let mut following: Vec<bool> = asked.iter().map(Option::is_some).collect();
  loop {
    let still_following = those_satisfying_the_rest(peers, &asked, &following);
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
fn those_satisfying_the_rest(peers: &[&Instance], asked: &[Option<Rc<Specifier>>], following: &[bool]) -> Vec<bool> {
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
        .collect();
      following[idx] && asked[idx].as_ref().is_some_and(|corrected| corrected.satisfies_all(&others))
    })
    .collect()
}
