//! Which package to ask the registry about for an instance.

use {
  crate::{
    dependency::UpdateName,
    group_selector::GroupSelector,
    instance::{Instance, OverrideExemption},
    rcfile::update_group::UpdatePolicy,
    specifier::Specifier,
  },
  log::debug,
};

impl Instance {
  /// A scoped override is offered updates only when an update group or `--dependencies` selected it by its key
  pub fn is_left_out_of_updates(&self, filters: Option<&GroupSelector>) -> bool {
    self.descriptor.override_exemption == Some(OverrideExemption::Scoped)
      && self.preferred_update_policy.is_none()
      && !filters.is_some_and(GroupSelector::has_dependency_filters)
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
            if aliased_name.starts_with("@jsr/") || **aliased_name == **actual_name {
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
