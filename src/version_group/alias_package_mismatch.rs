//! One dependency name can install two packages, as when `npm:bar@1.0.0` is
//! listed as `foo` beside `foo` itself. The versions of one say nothing about
//! the other, so an alias which installs a different package from its name
//! takes no part in choosing a version.

use {
  super::{Dependencies, DependencyCore, Rule, catalog, missing_local_package::workspace_package_of, preferred_semver},
  crate::{
    context::Context,
    instance::{Instance, UnfixableInstance},
    specifier::Specifier,
  },
  log::debug,
};

#[cfg(test)]
#[path = "alias_package_mismatch_test.rs"]
mod alias_package_mismatch_test;

/// Mark every such instance, which leaves it out of its dependency's `peers`.
pub(super) fn mark(dependencies: &Dependencies, rule: &Rule, ctx: &Context) {
  for dep in dependencies.values() {
    let mismatched: Vec<&Instance> = odd_aliases(dep, ctx)
      .into_iter()
      .filter(|instance| is_versioned_by_syncpack(instance, rule, dep, ctx))
      .collect();
    for instance in mismatched {
      debug!("'{}' installs a different package from others of its name", instance.id);
      instance.mark_unfixable(UnfixableInstance::AliasPackageMismatch);
    }
  }
}

/// The aliases which install a different package from their name, while
/// another instance of that name installs something else.
pub(super) fn odd_aliases<'a>(dep: &'a DependencyCore, ctx: &'a Context) -> Vec<&'a Instance> {
  let naming_a_package: Vec<&Instance> = dep
    .peers(&ctx.instances)
    .filter(|instance| says_what_it_installs(instance))
    .collect();
  naming_a_package
    .iter()
    .copied()
    .filter(|instance| replaces_what_others_install(instance, &naming_a_package))
    .collect()
}

/// Does syncpack choose the version here? Not where whoever wrote the config
/// named one, as with a pin, a snap target or a catalog which defines it, or
/// will once `fix` has added it.
fn is_versioned_by_syncpack(instance: &Instance, rule: &Rule, dep: &DependencyCore, ctx: &Context) -> bool {
  match rule {
    Rule::PreferredSemver { prefer_highest } => !preferred_semver::follows_a_catalog(&instance.descriptor.name, dep, ctx, *prefer_highest),
    Rule::SameMinor { .. } | Rule::SameRange => true,
    // A local package decides instead of the snap target.
    Rule::SnappedTo { .. } => dep.local_instance.borrow().is_some(),
    Rule::Catalog => {
      let name = &instance.descriptor.name;
      ctx.catalogs_defining(name).is_empty() && !catalog::will_define(name, dep, ctx)
    }
    Rule::Banned | Rule::CatalogDefs | Rule::Ignored | Rule::Pinned { .. } | Rule::SemverRangeOnly => false,
  }
}

fn says_what_it_installs(instance: &Instance) -> bool {
  match &*instance.descriptor.specifier {
    // One with a version is compared as the package of its name, and `fix`
    // may write it over the registry versions which would have said so.
    Specifier::Git(git) => git.node_version.is_some() || git.allows_any_version(),
    Specifier::Catalog(_) | Specifier::File(_) | Specifier::Link(_) | Specifier::Unsupported(_) | Specifier::Url(_) => false,
    _ => true,
  }
}

/// Is it an alias of another package than its name, while another instance of
/// that name installs something else?
fn replaces_what_others_install(instance: &Instance, others: &[&Instance]) -> bool {
  let name: &str = &instance.descriptor.name;
  let installed = package_it_installs(instance);
  installed != name
    && others
      .iter()
      .any(|other| *other.descriptor.name == *name && package_it_installs(other) != installed)
}

/// The package its `npm:` alias or `workspace:` specifier names, or else the
/// dependency's own.
pub(super) fn package_it_installs(instance: &Instance) -> &str {
  let asked_for = match &*instance.descriptor.specifier {
    Specifier::Alias(alias) => Some(alias.name.as_str()),
    _ => workspace_package_of(instance),
  };
  asked_for.unwrap_or(&instance.descriptor.name)
}
