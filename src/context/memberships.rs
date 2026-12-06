//! Finds which groups each instance belongs to.

use {
  super::Groups,
  crate::{
    group_selector::{Candidate, GroupSelector, PreparedSelector},
    instance::{Instance, Name},
    parallel::par_map,
    sources::{InstancesRead, Sources},
  },
  std::collections::HashMap,
};

/// Every name an instance can be grouped under. The names of the
/// dependencies were numbered as they were read. A dependency group's label
/// is a name too: an instance in the group is matched and gathered under it.
/// It takes the place of a dependency of that name, or is added to the names.
pub(super) struct GroupedNames<'a> {
  /// The dependency names, then the labels which are not one of them
  pub(super) names: Vec<&'a str>,
  /// The label of each dependency group
  pub(super) labels: Vec<Name>,
  /// Where the label of each dependency group is in `names`
  pub(super) label_positions: Vec<usize>,
}

impl<'a> GroupedNames<'a> {
  pub(super) fn new(dependency_names: &'a [Name], dependency_groups: &'a [GroupSelector]) -> Self {
    let mut names: Vec<&str> = dependency_names.iter().map(Name::as_str).collect();
    let labels: Vec<Name> = dependency_groups.iter().map(|group| Name::from(group.label.as_str())).collect();
    let mut position_of_name: HashMap<&str, usize> = if labels.is_empty() {
      HashMap::new()
    } else {
      names.iter().enumerate().map(|(position, name)| (*name, position)).collect()
    };
    let label_positions = dependency_groups
      .iter()
      .map(|group| {
        *position_of_name.entry(group.label.as_str()).or_insert_with(|| {
          names.push(group.label.as_str());
          names.len() - 1
        })
      })
      .collect();
    Self {
      names,
      labels,
      label_positions,
    }
  }
}

/// The groups of each instance which was read, and its id; `None` for an
/// instance the CLI filters exclude. In the order the instances were read.
///
/// A monorepo has far fewer distinct dependency names and packages than
/// instances, so each group's patterns are matched against every name and
/// package once (`GroupSelector::prepare`), and each instance then looks
/// the answers up. Deciding the groups of an instance and formatting its id
/// depend only on that instance, so both are done on several threads.
pub(super) fn find_memberships(
  read: &InstancesRead,
  names: &GroupedNames,
  groups: &Groups,
  filters: Option<&GroupSelector>,
  sources: &Sources,
) -> Vec<Option<GroupMembership>> {
  let packages: Vec<&str> = sources.all.iter().map(|source| source.name()).collect();
  let candidates: Vec<NewInstance> = read
    .descriptors
    .iter()
    .zip(&read.name_positions)
    .map(|(descriptor, name_position)| NewInstance {
      candidate: Candidate::new(descriptor, packages[descriptor.source_idx.0]),
      key: &descriptor.key,
      name_position: *name_position,
      package_position: descriptor.source_idx.0,
      dependency_type_path: &descriptor.dependency_type.path,
    })
    .collect();
  let all_names = &names.names;
  let group_selectors = GroupSelectors {
    dependency_groups: groups.dependency.iter().map(|group| group.prepare(all_names, &packages)).collect(),
    label_positions: &names.label_positions,
    filters: filters.map(|filters| filters.prepare(all_names, &packages)),
    semver_groups: groups
      .semver
      .iter()
      .map(|group| group.selector.prepare(all_names, &packages))
      .collect(),
    update_groups: groups
      .update
      .iter()
      .map(|group| group.selector.prepare(all_names, &packages))
      .collect(),
    version_groups: groups
      .version
      .iter()
      .map(|group| group.selector().prepare(all_names, &packages))
      .collect(),
  };
  par_map(&candidates, MIN_INSTANCES_PER_THREAD, |new_instance| {
    group_selectors.find(new_instance).map(|membership| GroupMembership {
      id: Instance::format_id(
        new_instance.key,
        new_instance.dependency_type_path,
        new_instance.candidate.package_name,
      ),
      ..membership
    })
  })
}

/// Fewest instances worth giving a thread of their own when matching them
/// against groups.
pub(super) const MIN_INSTANCES_PER_THREAD: usize = 512;

/// The selector of every group an instance can belong to, each list in the
/// order the groups are tried, prepared for the names and packages of the
/// instances being matched.
pub(super) struct GroupSelectors<'a> {
  dependency_groups: Vec<PreparedSelector<'a>>,
  /// Where the label of each dependency group is among the names
  label_positions: &'a [usize],
  filters: Option<PreparedSelector<'a>>,
  semver_groups: Vec<PreparedSelector<'a>>,
  update_groups: Vec<PreparedSelector<'a>>,
  version_groups: Vec<PreparedSelector<'a>>,
}

/// The parts of an `InstanceDescriptor` needed to decide its groups and
/// format its id, as plain borrowed data which can be shared between threads.
pub(super) struct NewInstance<'a> {
  candidate: Candidate<'a>,
  key: &'a str,
  /// Where the dependency's name and its package are in the lists the
  /// selectors were prepared with
  name_position: usize,
  package_position: usize,
  dependency_type_path: &'a str,
}

/// The first group of each kind which an instance matches, as an index into
/// the list of groups of that kind.
pub(super) struct GroupMembership {
  /// The `InstanceId`, filled in after the groups are found
  pub(super) id: String,
  pub(super) dependency_group: Option<usize>,
  pub(super) semver_group: Option<usize>,
  pub(super) update_group: Option<usize>,
  pub(super) version_group: Option<usize>,
}

impl GroupSelectors<'_> {
  /// Find the groups an instance belongs to, or `None` if the CLI filters
  /// exclude it.
  fn find(&self, instance: &NewInstance) -> Option<GroupMembership> {
    let package = instance.package_position;
    let dependency_group = self
      .dependency_groups
      .iter()
      .position(|group| group.matches(&instance.candidate, instance.name_position, package));
    // Every other group matches against the dependency group's label in
    // place of the dependency's own name
    let (candidate, name) = match dependency_group {
      Some(i) => (instance.candidate.under_label(), self.label_positions[i]),
      None => (instance.candidate, instance.name_position),
    };
    let first_match = |selectors: &[PreparedSelector]| selectors.iter().position(|selector| selector.matches(&candidate, name, package));
    if self
      .filters
      .as_ref()
      .is_some_and(|filters| !filters.matches(&candidate, name, package))
    {
      return None;
    }
    Some(GroupMembership {
      id: String::new(),
      dependency_group,
      semver_group: first_match(&self.semver_groups),
      update_group: first_match(&self.update_groups),
      version_group: first_match(&self.version_groups),
    })
  }
}
