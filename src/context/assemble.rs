//! Creates the instances and gathers them into the dependencies of their
//! version groups.

use {
  super::{GroupMembership, Groups},
  crate::{
    catalog_name::CatalogName,
    instance::{Instance, InstanceIdx, Name},
    sources::InstancesRead,
    version_group::DependenciesByPosition,
  },
  std::collections::HashMap,
};

/// Create the instances, one at a time in the order they were read, and
/// give each version group its dependencies. The name an instance is
/// grouped under is known by its position among all names, which finds its
/// dependency directly. Also returns the catalogs which define each
/// dependency, including the definitions the CLI filters exclude.
pub(super) fn assemble_instances(
  read: InstancesRead,
  memberships: Vec<Option<GroupMembership>>,
  labels: &[Name],
  label_positions: &[usize],
  groups: &mut Groups,
) -> (Vec<Instance>, HashMap<String, Vec<CatalogName>>) {
  let mut instances: Vec<Instance> = Vec::with_capacity(read.descriptors.len());
  let mut catalogs_by_dependency: HashMap<String, Vec<CatalogName>> = HashMap::new();
  let mut dependencies: Vec<DependenciesByPosition> = groups.version.iter().map(|_| DependenciesByPosition::new()).collect();
  let read_instances = read
    .descriptors
    .into_iter()
    .zip(memberships)
    .zip(read.name_positions)
    .zip(read.is_read_only);
  for (((mut descriptor, membership), mut name_position), is_read_only) in read_instances {
    if let Some(catalog_name) = &descriptor.dependency_type.catalog {
      catalogs_by_dependency
        .entry(descriptor.name.to_string())
        .or_default()
        .push(catalog_name.clone());
    }
    // Excluded by the CLI filters
    let Some(membership) = membership else { continue };
    if let Some(i) = membership.dependency_group {
      descriptor.internal_name = labels[i].clone();
      name_position = label_positions[i];
    }

    let preferred_semver_range = membership.semver_group.and_then(|i| groups.semver[i].range.clone());
    let preferred_update_policy = membership.update_group.map(|i| groups.update[i].policy.clone());

    let instance = Instance::with_id(
      descriptor,
      membership.id,
      is_read_only,
      preferred_semver_range,
      preferred_update_policy,
    );
    let idx = InstanceIdx(instances.len());
    instances.push(instance);

    if let Some(i) = membership.version_group {
      dependencies[i].add_instance(name_position, idx, &instances[idx.0]);
    }
  }
  for (version_group, dependencies) in groups.version.iter_mut().zip(dependencies) {
    version_group.add_dependencies(dependencies.into_dependencies());
  }
  (instances, catalogs_by_dependency)
}
