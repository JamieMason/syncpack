//! Which package to ask the registry about for an instance.

use {
  super::Instance,
  crate::{dependency::UpdateName, rcfile::update_group::UpdatePolicy, specifier::Specifier},
  log::debug,
};

impl Instance {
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
