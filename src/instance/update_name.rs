//! Which package to ask the registry about for an instance.

use {
  crate::{
    dependency::UpdateName,
    group_selector::GroupSelector,
    instance::{Exemption, Instance},
    rcfile::update_group::UpdatePolicy,
    specifier::Specifier,
  },
  log::debug,
};

impl Instance {
  /// The exemption which leaves this instance out of updates, if any. A
  /// scoped override is offered updates only when an update group or
  /// `--dependencies` selected it by its key. A user of a config
  /// dependency's catalog is never offered any, as syncpack cannot write it.
  pub fn exemption_from_updates(&self, filters: Option<&GroupSelector>) -> Option<Exemption> {
    self.descriptor.exemption.filter(|exemption| match exemption {
      Exemption::Scoped => self.preferred_update_policy.is_none() && !filters.is_some_and(GroupSelector::has_dependency_filters),
      Exemption::ConfigDependencyCatalog => true,
      _ => false,
    })
  }

  /// Is it an alias of a package which is not the one its dependency is looked
  /// up as? The versions found are of another package, so are not offered to
  /// it. An `npm:@jsr/` alias is looked up by the name it gives.
  pub fn is_alias_of_another_package(&self) -> bool {
    matches!(
      &*self.descriptor.specifier,
      Specifier::Alias(alias) if !alias.name.starts_with("@jsr/") && *alias.name != *self.descriptor.name
    )
  }

  /// The package to look up in the registry, which for an alias is the aliased package
  pub fn get_update_url(&self) -> Option<UpdateName> {
    if !self.is_local_instance && !matches!(self.preferred_update_policy, Some(UpdatePolicy::Skip)) {
      let internal_name = &self.descriptor.internal_name;
      let actual_name = &self.descriptor.name;
      let raw = self.descriptor.specifier.get_raw();
      match &*self.descriptor.specifier {
        Specifier::Alias(alias) => {
          let aliased_name = &alias.name;
          if !aliased_name.is_empty() {
            if !self.is_alias_of_another_package() {
              Some(UpdateName {
                internal_name: internal_name.to_string(),
                package_name: aliased_name.clone(),
              })
            } else {
              debug!(
                "'{aliased_name}' in '{raw}' does not equal the instance name '{actual_name}', skipping update as this might create mismatches"
              );
              None
            }
          } else {
            None
          }
        }
        Specifier::Exact(_) | Specifier::Range(_) | Specifier::Major(_) | Specifier::Minor(_) | Specifier::Latest(_) => Some(UpdateName {
          internal_name: internal_name.to_string(),
          package_name: actual_name.to_string(),
        }),
        _ => None,
      }
    } else {
      None
    }
  }
}
