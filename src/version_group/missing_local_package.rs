//! A `workspace:` specifier which names a package nobody develops here cannot
//! be installed, so it takes no part in choosing a version.

use {
  super::Dependencies,
  crate::{
    context::Context,
    instance::{Instance, UnfixableInstance},
    specifier::Specifier,
  },
  log::debug,
};

#[cfg(test)]
#[path = "missing_local_package_test.rs"]
mod missing_local_package_test;

/// Mark every such instance, which leaves it out of its dependency's `peers`.
pub(super) fn mark(dependencies: &Dependencies, ctx: &Context) {
  for dep in dependencies.values() {
    let missing: Vec<&Instance> = dep
      .peers(&ctx.instances)
      .filter(|instance| depends_on_a_missing_package(instance, ctx))
      .collect();
    for instance in missing {
      debug!("'{}' uses workspace: for a package which is not developed here", instance.id);
      instance.mark_unfixable(UnfixableInstance::DependsOnMissingLocalPackage);
    }
  }
}

fn depends_on_a_missing_package(instance: &Instance, ctx: &Context) -> bool {
  !instance.is_catalog_instance() && workspace_package_of(instance).is_some_and(|name| ctx.sources.find_package(name).is_none())
}

/// The package its `workspace:` specifier asks for: the one it names, as in
/// `workspace:bar@*`, or else the dependency. A path names none.
pub(super) fn workspace_package_of(instance: &Instance) -> Option<&str> {
  let Specifier::WorkspaceProtocol(workspace) = &*instance.descriptor.specifier else {
    return None;
  };
  let asked_for = workspace.version_str.as_str();
  if asked_for.starts_with('.') || asked_for.starts_with('/') {
    return None;
  }
  match asked_for.rfind('@') {
    Some(at) if at > 0 => Some(&asked_for[..at]),
    _ => Some(&instance.descriptor.name),
  }
}
