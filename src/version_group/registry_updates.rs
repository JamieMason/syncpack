//! Choosing among the versions of a dependency which the registry has.

use {
  super::{preferred_range::excludes_its_own_version, snapped_to::Follower},
  crate::{
    instance::Instance,
    rcfile::update_group::UpdatePolicy,
    specifier::{Specifier, semver_range::SemverRange, update_target::UpdateTarget},
  },
  std::rc::Rc,
};

/// Sort registry updates DESC by node version. Pre-computed once per
/// dependency so per-instance lookups can early-exit on first match.
pub(super) fn sort_updates_desc(updates: &[Rc<Specifier>]) -> Vec<Rc<Specifier>> {
  let mut v: Vec<Rc<Specifier>> = updates.to_vec();
  v.sort_by_key(|u| std::cmp::Reverse(u.get_node_version()));
  v
}

/// Find the highest eligible registry update for `installed` from a
/// pre-sorted DESC list. Returns `None` when no update is eligible.
pub(super) fn highest_eligible_for<'a>(
  sorted_desc: &'a [Rc<Specifier>],
  installed: &Rc<Specifier>,
  target: &UpdateTarget,
) -> Option<&'a Rc<Specifier>> {
  sorted_desc
    .iter()
    .find(|u| u.is_eligible_update_for(installed, target) && installed.has_same_release_channel_as(u))
}

/// Is the instance on `version` already, or may `update` put it there? Not
/// when the range it would be written with rules that version out.
pub(super) fn can_be_on(instance: &Instance, version: &Rc<Specifier>, cli_target: UpdateTarget) -> bool {
  let written = &instance.descriptor.specifier;
  if range_to_update_with(instance).as_ref().is_some_and(excludes_its_own_version) {
    return false;
  }
  if written.has_same_version_number_as(version) {
    return true;
  }
  if instance.is_alias_of_another_package() {
    return false;
  }
  let target = match &instance.preferred_update_policy {
    Some(UpdatePolicy::Skip) => return false,
    Some(UpdatePolicy::UpTo(most_allowed)) => cli_target.stricter(*most_allowed),
    None => cli_target,
  };
  highest_eligible_for(std::slice::from_ref(version), written, &target).is_some()
}

/// How the instance is written once it is on `version`.
pub(super) fn written_on(instance: &Instance, version: &Rc<Specifier>) -> Option<Rc<Specifier>> {
  let written = &instance.descriptor.specifier;
  if written.has_same_version_number_as(version) {
    return Some(Rc::clone(written));
  }
  let number = version.get_node_version()?;
  let range = range_to_update_with(instance).unwrap_or(SemverRange::Exact);
  written.with_node_version(&number)?.with_range(&range)
}

/// Its semver group's range, or else the one it has.
fn range_to_update_with(instance: &Instance) -> Option<SemverRange> {
  instance
    .preferred_semver_range
    .clone()
    .or_else(|| instance.descriptor.specifier.get_semver_range())
}

/// Can every one of `followers` go to `version` too, and be on the same
/// version as what it snaps to is written as there? That is `outcomes`, beside
/// each of `targets`.
pub(super) fn can_all_follow(
  followers: &[Follower],
  version: &Rc<Specifier>,
  targets: &[&Instance],
  outcomes: &[Rc<Specifier>],
  cli_target: UpdateTarget,
) -> bool {
  followers.iter().all(|follower| {
    follower.outcome(targets, outcomes).is_some_and(|moved| {
      let is_written = follower.instance().can_be_written() || moved.get_raw() == follower.instance().descriptor.specifier.get_raw();
      is_written
        && can_be_on(follower.instance(), version, cli_target)
        && written_on(follower.instance(), version).is_some_and(|written| written.has_same_version_number_as(moved))
    })
  })
}
