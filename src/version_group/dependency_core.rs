//! A dependency within one version group: its instances there, and what the
//! group's rules worked out for it as a whole.

use {
  super::{indent, preferred_range::mark_unless_its_range_mismatches},
  crate::{
    dependency::UpdateName,
    group_selector::GroupSelector,
    instance::{Instance, InstanceIdx, InstanceState},
    source::Source,
    specifier::Specifier,
  },
  log::debug,
  node_semver::Version,
  std::{cell::RefCell, cmp::Ordering, rc::Rc},
};

#[derive(Debug)]
pub struct DependencyCore {
  pub expected: RefCell<Option<Rc<Specifier>>>,
  pub has_alias: bool,
  pub instances: Vec<InstanceIdx>,
  pub local_instance: RefCell<Option<InstanceIdx>>,
  pub internal_name: String,
}

impl DependencyCore {
  pub(super) fn new(internal_name: String) -> Self {
    Self {
      expected: RefCell::new(None),
      has_alias: false,
      instances: vec![],
      local_instance: RefCell::new(None),
      internal_name,
    }
  }

  /// Add an instance of this dependency, in the order instances are found.
  pub(super) fn add_instance(&mut self, idx: InstanceIdx, instance: &Instance) {
    self.instances.push(idx);
    if instance.is_local_instance {
      *self.local_instance.borrow_mut() = Some(idx);
    }
    if *instance.descriptor.name != *self.internal_name {
      self.has_alias = true;
    }
  }

  pub fn has_local_dependency(&self, arena: &[Instance]) -> bool {
    self.instances.iter().any(|idx| arena[idx.0].descriptor.is_local_dependency)
  }

  pub fn get_update_url(&self, arena: &[Instance], filters: Option<&GroupSelector>) -> Option<UpdateName> {
    if self.has_local_dependency(arena) {
      let internal_name = &self.internal_name;
      debug!("'{internal_name}' includes a local package, skipping registry request");
      None
    } else if self.internal_name_is_supported() {
      self
        .instances
        .iter()
        .map(|idx| &arena[idx.0])
        .filter(|instance| instance.exemption_from_updates(filters).is_none())
        .find_map(Instance::get_update_url)
    } else {
      None
    }
  }

  pub fn get_state(&self, arena: &[Instance]) -> InstanceState {
    self
      .instances
      .iter()
      .fold(InstanceState::Unknown, |acc, idx| acc.max(arena[idx.0].state.borrow().clone()))
  }

  pub fn get_states(&self, arena: &[Instance]) -> Vec<InstanceState> {
    self.instances.iter().map(|idx| arena[idx.0].state.borrow().clone()).collect()
  }

  pub fn set_expected_specifier(&self, specifier: &Rc<Specifier>) -> &Self {
    *self.expected.borrow_mut() = Some(Rc::clone(specifier));
    self
  }

  pub fn get_local_specifier(&self, arena: &[Instance]) -> Option<Rc<Specifier>> {
    self
      .local_instance
      .borrow()
      .as_ref()
      .map(|idx| Rc::clone(&arena[idx.0].descriptor.specifier))
  }

  pub fn internal_name_is_supported(&self) -> bool {
    !self.internal_name.contains('>') && self.internal_name.rfind('@').unwrap_or(0) == 0
  }

  pub fn has_local_instance_with_invalid_specifier(&self, arena: &[Instance]) -> bool {
    self
      .get_local_specifier(arena)
      .is_some_and(|local| !matches!(&*local, Specifier::Exact(_)))
  }

  pub fn every_specifier_is_already_identical(&self, arena: &[Instance]) -> bool {
    self.every_raw_specifier_is_identical(arena) || self.every_specifier_names_the_same_path(arena)
  }

  fn every_raw_specifier_is_identical(&self, arena: &[Instance]) -> bool {
    if let Some(first_actual) = self.peers(arena).next().map(|instance| &instance.descriptor.specifier) {
      self.peers(arena).all(|instance| {
        Rc::ptr_eq(&instance.descriptor.specifier, first_actual) || instance.descriptor.specifier.get_raw() == first_actual.get_raw()
      })
    } else {
      false
    }
  }

  /// Only an instance read in root terms can match another by path
  fn every_specifier_names_the_same_path(&self, arena: &[Instance]) -> bool {
    self.peers(arena).any(|instance| instance.descriptor.in_root_terms)
      && Instance::holds_same_specifier_as_all(&self.peers(arena).collect::<Vec<_>>())
  }

  /// Does any instance use the `catalog:` protocol?
  pub fn uses_catalog_protocol(&self, arena: &[Instance]) -> bool {
    self.peers(arena).any(|instance| instance.descriptor.specifier.is_catalog())
  }

  /// Does any instance have a specifier with a semver version in it?
  pub fn any_has_semver(&self, arena: &[Instance]) -> bool {
    self.peers(arena).any(|instance| semver_of(instance).is_some())
  }

  /// Does every instance have a semver version, all with the same major
  /// number? Semver ranges are not taken into account.
  pub fn all_share_major(&self, arena: &[Instance]) -> bool {
    self.all_versions_agree(arena, |a, b| a.major == b.major)
  }

  /// Does every instance have a semver version, all with the same major and
  /// minor numbers? Semver ranges are not taken into account.
  pub fn all_share_minor(&self, arena: &[Instance]) -> bool {
    self.all_versions_agree(arena, |a, b| a.major == b.major && a.minor == b.minor)
  }

  /// Does every instance have a semver version which `agrees` with that of
  /// the first? Not so for a dependency with no instances.
  fn all_versions_agree(&self, arena: &[Instance], agrees: impl Fn(&Version, &Version) -> bool) -> bool {
    let mut versions = self.peers(arena).map(semver_of);
    match versions.next() {
      Some(Some(first)) => versions.all(|version| version.is_some_and(|version| agrees(&first, &version))),
      _ => false,
    }
  }

  /// The instances whose versions are kept the same as each other's: all
  /// but the exempt ones, see `Exemption`.
  pub fn peers<'a>(&'a self, arena: &'a [Instance]) -> impl Iterator<Item = &'a Instance> {
    self
      .instances
      .iter()
      .map(move |idx| &arena[idx.0])
      .filter(|instance| instance.descriptor.exemption.is_none())
  }

  /// `peers`, each named in the debug log `level` steps in as it is reached.
  /// An exempt override is marked on the way past and left out: no version
  /// group decides its version.
  pub fn visit_peers<'a>(&'a self, arena: &'a [Instance], level: usize) -> impl Iterator<Item = &'a Instance> {
    self.visit_instances(arena, level).filter(move |instance| {
      if let Some(exemption) = instance.descriptor.exemption {
        debug!("{}it is exempt from version groups ({exemption:?})", indent(level + 1));
        mark_unless_its_range_mismatches(instance, exemption.status(), level + 2);
      }
      instance.descriptor.exemption.is_none()
    })
  }

  /// The instances in the order they were added, each named in the debug
  /// log `level` steps in as it is reached.
  pub fn visit_instances<'a>(&'a self, arena: &'a [Instance], level: usize) -> impl Iterator<Item = &'a Instance> {
    self.instances.iter().map(move |idx| {
      let instance = &arena[idx.0];
      debug!(
        "{}visit instance '{}' ({:?})",
        indent(level),
        instance.id,
        instance.descriptor.specifier
      );
      instance
    })
  }

  pub fn get_instances<'a>(&'a self, arena: &'a [Instance]) -> impl Iterator<Item = (InstanceIdx, &'a Instance)> {
    self.instances.iter().map(move |idx| (*idx, &arena[idx.0]))
  }

  /// The instances in the order they are reported in if `sorted`, which
  /// costs a sort, or else in the order they were added. For a caller which
  /// only prints instances some of the time and otherwise just needs to
  /// visit each one.
  pub fn get_instances_sorted_if<'a>(
    &'a self,
    sorted: bool,
    instances: &'a [Instance],
    sources: &'a [Source],
  ) -> std::vec::IntoIter<(InstanceIdx, &'a Instance)> {
    if sorted {
      self.get_sorted_instances(instances, sources)
    } else {
      self.get_instances(instances).collect::<Vec<_>>().into_iter()
    }
  }

  pub fn get_sorted_instances<'a>(
    &'a self,
    instances: &'a [Instance],
    sources: &'a [Source],
  ) -> std::vec::IntoIter<(InstanceIdx, &'a Instance)> {
    // What the order depends on is looked up once for each instance, not
    // once for each of the many comparisons an instance takes part in.
    struct Keyed<'a> {
      is_valid: bool,
      has_missing_specifier: bool,
      source_name: &'a str,
      idx: InstanceIdx,
      instance: &'a Instance,
    }
    let mut keyed: Vec<Keyed<'a>> = self
      .get_instances(instances)
      .map(|(idx, instance)| Keyed {
        is_valid: instance.is_valid(),
        has_missing_specifier: instance.has_missing_specifier(),
        source_name: sources[instance.source_idx().0].name(),
        idx,
        instance,
      })
      .collect();
    keyed.sort_by(|a, b| {
      if a.is_valid && !b.is_valid {
        return Ordering::Less;
      }
      if b.is_valid && !a.is_valid {
        return Ordering::Greater;
      }
      if a.has_missing_specifier {
        return Ordering::Greater;
      }
      if b.has_missing_specifier {
        return Ordering::Less;
      }
      let a_specifier = &a.instance.descriptor.specifier;
      let b_specifier = &b.instance.descriptor.specifier;
      // Instances written the same way share one specifier: it is equal to
      // itself, which saves comparing its version and range.
      let specifier_order = if Rc::ptr_eq(a_specifier, b_specifier) {
        Ordering::Equal
      } else {
        b_specifier.cmp(a_specifier)
      };
      if matches!(specifier_order, Ordering::Equal) {
        a.source_name.cmp(b.source_name)
      } else {
        specifier_order
      }
    });
    keyed
      .into_iter()
      .map(|keyed| (keyed.idx, keyed.instance))
      .collect::<Vec<_>>()
      .into_iter()
  }
}

/// The semver version in the specifier of an instance, if it has one.
fn semver_of(instance: &Instance) -> Option<Rc<Version>> {
  instance.descriptor.specifier.get_node_version()
}

#[cfg(test)]
mod dependency_core_test {
  use super::DependencyCore;

  #[test]
  fn internal_name_is_supported() {
    let scenarios = vec![
      (true, "@fluid-private/changelog-generator-wrapper"),
      (true, "@fluid-tools/markdown-magic"),
      (true, "@types/events_pkg"),
      (true, "@types/node"),
      (true, "get-tsconfig"),
      (true, "node-fetch"),
      (true, "nodegit"),
      (true, "qs"),
      (true, "sharp"),
      (true, "socket.io-client"),
      (true, "socket.io-parser"),
      (false, "@fluentui/react-positioning>@floating-ui/dom"),
      (false, "@types/node@<18"),
      (false, "good-fences>nodegit"),
      (false, "json5@<1.0.2"),
      (false, "json5@>=2.0.0 <2.2.2"),
      (false, "oclif>@aws-sdk/client-cloudfront"),
      (false, "oclif>@aws-sdk/client-s3"),
      (false, "simplemde>codemirror"),
      (false, "simplemde>marked"),
    ];
    for (expected, name) in scenarios {
      let dep = DependencyCore::new(name.to_string());
      assert_eq!(expected, dep.internal_name_is_supported(), "failed for {name}");
    }
  }
}
