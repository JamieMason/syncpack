//! Gathers the instances of a version group into its dependencies.

use {
  super::DependencyCore,
  crate::instance::{Instance, InstanceIdx},
};

/// Add one instance to the dependency of its name, which is looked for by
/// comparing names. What `DependenciesByPosition` must be equal to.
#[cfg(test)]
pub(crate) fn add_instance_to_dependencies(
  dependencies: &mut std::collections::BTreeMap<String, DependencyCore>,
  idx: InstanceIdx,
  instance: &Instance,
) {
  dependencies
    .entry(instance.descriptor.internal_name.to_string())
    .or_insert_with(|| DependencyCore::new(instance.descriptor.internal_name.to_string()))
    .add_instance(idx, instance);
}

/// Gathers the instances of one version group into its dependencies when
/// every instance comes with the position of its dependency's name in a list
/// of all names. `add_instance_to_dependencies` finds an instance's
/// dependency by comparing names down a map, for every instance; here it is
/// found by position, and the map is made once all instances are known.
pub struct DependenciesByPosition {
  dependencies: Vec<DependencyCore>,
  /// Where the dependency of the name at each position is in `dependencies`
  index_of_position: Vec<Option<usize>>,
}

impl DependenciesByPosition {
  pub fn new() -> Self {
    Self {
      dependencies: vec![],
      index_of_position: vec![],
    }
  }

  /// Add an instance whose `internal_name` is at `name_position`. Two
  /// instances must be given the same position if and only if their internal
  /// names are equal.
  pub fn add_instance(&mut self, name_position: usize, idx: InstanceIdx, instance: &Instance) {
    if self.index_of_position.len() <= name_position {
      self.index_of_position.resize(name_position + 1, None);
    }
    let index = match self.index_of_position[name_position] {
      Some(index) => index,
      None => {
        self
          .dependencies
          .push(DependencyCore::new(instance.descriptor.internal_name.to_string()));
        self.index_of_position[name_position] = Some(self.dependencies.len() - 1);
        self.dependencies.len() - 1
      }
    };
    self.dependencies[index].add_instance(idx, instance);
  }

  /// The dependencies, to give to `VersionGroup::add_dependencies`.
  pub fn into_dependencies(self) -> Vec<DependencyCore> {
    self.dependencies
  }
}
