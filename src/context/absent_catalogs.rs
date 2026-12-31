//! Dependency types the config names for catalogs the project does not have,
//! as after `fix` removes the last entry of a banned one. They are known names
//! which no instance has.

use {
  super::Config,
  crate::{catalog_strategy::CatalogStrategy, dependency::DependencyType},
  std::collections::BTreeSet,
};

/// A named catalog which the config names and the project lacks. The default
/// catalog is not one of these: naming it is like naming `pnpmOverrides`.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AbsentCatalog {
  pub name: String,
  pub named_on_cli: bool,
}

/// What the config file and the CLI filters name beyond `known`.
#[derive(Default)]
pub(super) struct AbsentCatalogs {
  /// `known`, with a type for each catalog named which the project lacks
  pub(super) every_type: Vec<DependencyType>,
  pub(super) named: BTreeSet<AbsentCatalog>,
}

impl AbsentCatalogs {
  pub(super) fn of(config: &Config, strategy: CatalogStrategy, known: &[DependencyType]) -> Self {
    let mut found = Self {
      every_type: known.to_vec(),
      named: BTreeSet::new(),
    };
    for (name, on_cli) in names_in_the_config_file(config).chain(names_on_the_cli(config)) {
      if known.iter().any(|dependency_type| dependency_type.name == name) {
        continue;
      }
      if let Some((dependency_type, is_named_catalog)) = strategy.dep_type_of_absent_catalog(name) {
        found.every_type.push(dependency_type);
        if is_named_catalog {
          found.named.insert(AbsentCatalog {
            name: name.to_string(),
            named_on_cli: on_cli,
          });
        }
      }
    }
    found
  }
}

fn names_in_the_config_file(config: &Config) -> impl Iterator<Item = (&str, bool)> {
  let rcfile = &config.rcfile;
  let selectors = rcfile
    .dependency_groups
    .iter()
    .chain(rcfile.semver_groups.iter().map(|group| &group.selector))
    .chain(rcfile.update_groups.iter().map(|group| &group.selector));
  let from_selectors = selectors.flat_map(|selector| selector.include_dependency_types.iter().chain(&selector.exclude_dependency_types));
  let from_version_groups = rcfile.version_groups.iter().flat_map(|group| &group.dependency_types);
  from_selectors
    .map(String::as_str)
    .chain(from_version_groups.map(|name| name.trim_start_matches('!')))
    .map(|name| (name, false))
}

fn names_on_the_cli(config: &Config) -> impl Iterator<Item = (&str, bool)> {
  config
    .cli
    .filters
    .iter()
    .flat_map(|selector| selector.include_dependency_types.iter().chain(&selector.exclude_dependency_types))
    .map(|name| (name.as_str(), true))
}
