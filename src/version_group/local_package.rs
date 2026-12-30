//! What becomes of the instances of a dependency which is a package developed
//! in this monorepo: its own version decides what they should be.

use {
  super::{
    DependencyCore, L2, L4, L5, L6, L7, L8, L9,
    consumers::consumers,
    preferred_range::{
      Wanted, allows_any_version_of_another_package, follows_any_version, its_specifier_with_preferred_range, mark_by_preferred_range,
      mark_to_be_moved,
    },
  },
  crate::{
    context::Context,
    instance::{FixableInstance, Instance, SemverGroupAndVersionConflict, SuspectInstance, UnfixableInstance, ValidInstance},
    semver_range::SemverRange,
    specifier::Specifier,
  },
  log::debug,
  std::rc::Rc,
};

const THE_LOCAL_VERSION: Wanted = Wanted {
  name: "the local version",
  satisfied: ValidInstance::SatisfiesLocal,
  expected_when_satisfied: its_specifier_with_preferred_range,
  match_conflicts: SemverGroupAndVersionConflict::MatchConflictsWithLocal,
  mismatch_conflicts: SemverGroupAndVersionConflict::MismatchConflictsWithLocal,
  is_the_local_version: true,
};

pub(super) fn visit_invalid(dep: &DependencyCore, arena: &[Instance]) {
  debug!("{L2}it has an invalid local instance");
  for instance in dep.visit_peers(arena, 3) {
    if instance.is_local_instance {
      debug!("{L4}it is the invalid local instance");
      debug!("{L5}mark as suspect");
      instance.mark_suspect(SuspectInstance::InvalidLocalVersion);
    } else {
      debug!("{L4}it depends on an unknowable version of an invalid local instance");
      debug!("{L5}mark as error");
      instance.mark_unfixable(UnfixableInstance::DependsOnInvalidLocalPackage);
    }
  }
}

pub(super) fn visit(dep: &DependencyCore, ctx: &Context, local_specifier: &Rc<Specifier>) {
  debug!("{L2}it is a package developed locally in this monorepo");
  dep.set_expected_specifier(local_specifier);
  for instance in consumers(dep, &ctx.instances, 3) {
    match_to_local_package(instance, dep, ctx, local_specifier);
  }
}

fn match_to_local_package(instance: &Instance, dep: &DependencyCore, ctx: &Context, local_specifier: &Rc<Specifier>) {
  if instance.is_local_instance {
    debug!("{L4}it is the valid local instance");
    instance.mark_valid(ValidInstance::IsLocalAndValid, local_specifier);
    return;
  }
  debug!("{L4}it depends on the local instance");
  if is_a_path(&instance.descriptor.specifier) {
    debug!("{L5}it is using a path specifier");
    let local_instance = *dep.local_instance.borrow();
    if let Some(local_idx) = local_instance {
      match_path_to_local_package(instance, &ctx.instances[local_idx.0], ctx, local_specifier);
      return;
    }
  }
  if instance.descriptor.specifier.is_workspace_protocol() {
    debug!("{L5}it is using the workspace protocol");
    if !ctx.config.rcfile.strict {
      debug!("{L6}strict mode is off");
      debug!("{L7}mark as satisfying local");
      instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
      return;
    }
    debug!("{L6}strict mode is on");
  } else {
    debug!("{L5}it is not using the workspace protocol");
  }
  if follows_any_version(instance, local_specifier) {
    debug!("{L5}it allows any version, as its semver group prefers");
    debug!("{L6}mark as satisfying local");
    instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
    return;
  }
  debug!("{L5}its version number (without a range):");
  let is_to_be_moved = !instance.descriptor.specifier.has_same_version_number_as(local_specifier)
    || allows_any_version_of_another_package(instance, local_specifier);
  if is_to_be_moved {
    debug!("{L6}differs to the local instance");
    debug!("{L7}mark as error");
    mark_to_be_moved(
      instance,
      FixableInstance::DiffersToLocal,
      UnfixableInstance::DiffersToLocalInConfigDependency,
      local_specifier,
      &THE_LOCAL_VERSION,
    );
    return;
  }
  debug!("{L6}is the same as the local instance");
  if instance.must_match_preferred_semver_range_which_is_not(&SemverRange::Exact) {
    debug!(
      "{L7}it is in a semver group which prefers a different semver range to the local instance ({:?})",
      instance.preferred_semver_range.as_ref().unwrap()
    );
    mark_by_preferred_range(instance, local_specifier, &THE_LOCAL_VERSION, 8);
    return;
  }
  debug!("{L7}it is not in a semver group which prefers a different semver range to the local instance");
  if instance.already_equals(local_specifier) {
    debug!("{L8}its semver range matches the local instance");
    debug!("{L9}mark as valid");
    instance.mark_valid(ValidInstance::IsIdenticalToLocal, local_specifier);
  } else {
    debug!("{L8}its semver range differs to the local instance");
    debug!("{L9}mark as error");
    instance.mark_fixable_or(
      FixableInstance::DiffersToLocal,
      UnfixableInstance::DiffersToLocalInConfigDependency,
      local_specifier,
    );
  }
}

/// Is it written with no version of its own, so that whatever version the
/// local package has is what gets installed?
pub(super) fn is_installed_as_written(instance: &Instance, dep: &DependencyCore, ctx: &Context) -> bool {
  let specifier = &instance.descriptor.specifier;
  let is_unversioned_workspace = specifier.is_workspace_protocol() && specifier.get_node_version().is_none();
  let links_to_it = || {
    let local_instance = *dep.local_instance.borrow();
    local_instance.is_some_and(|idx| instance.path_resolves_to_local_package(&ctx.instances[idx.0], &ctx.sources.all, &ctx.disk))
  };
  is_unversioned_workspace || links_to_it()
}

fn is_a_path(specifier: &Specifier) -> bool {
  matches!(specifier, Specifier::Link(_) | Specifier::File(_))
}

/// A path to the directory of the local package is as good as its version,
/// and a path to anywhere else is not.
fn match_path_to_local_package(instance: &Instance, local_instance: &Instance, ctx: &Context, local_specifier: &Rc<Specifier>) {
  if instance.path_resolves_to_local_package(local_instance, &ctx.sources.all, &ctx.disk) {
    debug!("{L6}path resolves to local package directory");
    debug!("{L7}mark as satisfying local");
    instance.mark_valid(ValidInstance::SatisfiesLocal, &instance.descriptor.specifier);
  } else {
    debug!("{L6}path resolves to somewhere else");
    debug!("{L7}mark as differs to local");
    mark_to_be_moved(
      instance,
      FixableInstance::DiffersToLocal,
      UnfixableInstance::DiffersToLocalInConfigDependency,
      local_specifier,
      &THE_LOCAL_VERSION,
    );
  }
}
