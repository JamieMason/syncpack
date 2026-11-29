pub mod dependency_type;

pub use dependency_type::{DependencyType, Strategy};
use {crate::registry::config::Auth, reqwest::Url};

/// The package a dependency is looked up as in the registry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UpdateName {
  pub internal_name: String,
  /// e.g. `"react"`, or `"@jsr/std__fmt"` for an alias of it.
  pub package_name: String,
}

/// A registry request for package metadata.
pub struct UpdateUrl {
  pub internal_name: String,
  /// e.g. `"https://registry.npmjs.org/react"`.
  pub url: Url,
  pub auth: Option<Auth>,
}
