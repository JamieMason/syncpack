//! A catalog entry which `fix` is about to write, as the groups will see it
//! once it is there.

use {
  super::Context,
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::CatalogStrategy,
    group_selector::{Candidate, GroupSelector},
    instance::{Instance, InstanceDescriptor, Name},
    source::Source,
    sources::SourceIdx,
    specifier::Specifier,
    version_group::{Rule, VersionGroup},
  },
  std::rc::Rc,
};

/// The entry, and the version group which will judge it.
pub struct ProposedEntry<'a> {
  pub instance: Instance,
  pub group: &'a VersionGroup,
}

impl Context {
  /// `name` defined as `specifier` in the catalog called `catalog_name`.
  /// `None` when the project's package manager keeps no catalogs. The CLI
  /// filters do not apply: the entry is written whatever they select.
  pub fn proposed_entry(&self, catalog_name: &CatalogName, name: &Name, specifier: &Rc<Specifier>) -> Option<ProposedEntry<'_>> {
    let dependency_type = Rc::new(self.catalog_strategy.dep_type_of_catalog(catalog_name)?);
    let (source_idx, file_name) = self.catalog_file();
    let is_local_dependency = self.sources.find_package(name.as_str()).is_some();
    let mut descriptor = InstanceDescriptor {
      dependency_type,
      internal_name: name.clone(),
      is_local_dependency,
      override_exemption: None,
      key: name.clone(),
      name: name.clone(),
      write_pointer: None,
      source_idx,
      specifier: Rc::clone(specifier),
      in_root_terms: false,
      from_root: None,
      is_in_config_dependency: false,
    };
    let selects = |selector: &GroupSelector, candidate: &Candidate, name: &str| {
      selector.prepare(&[name], &[candidate.package_name]).matches(candidate, 0, 0)
    };
    let as_read = Candidate::new(&descriptor, &file_name);
    let label = self
      .dependency_groups
      .iter()
      .find(|group| selects(group, &as_read, name.as_str()))
      .map(|group| Name::from(group.label.as_str()));
    // Every other group matches against the dependency group's label in place
    // of the dependency's own name
    let candidate = match &label {
      Some(_) => as_read.under_label(),
      None => as_read,
    };
    let grouped_as = label.clone().unwrap_or_else(|| name.clone());
    // It is a catalog entry, so what no group of the config file claims goes to
    // the catalog definitions group, never to the catch-all after it. That
    // group lists only the catalogs the project has, and this one may be new.
    let (_catch_all, others) = self.version_groups.split_last()?;
    let group = others
      .iter()
      .find(|group| matches!(group.rule(), Rule::CatalogDefs) || selects(group.selector(), &candidate, grouped_as.as_str()))?;
    let semver_range = self
      .semver_groups
      .iter()
      .find(|group| selects(&group.selector, &candidate, grouped_as.as_str()))
      .and_then(|group| group.range.clone());
    descriptor.internal_name = grouped_as;
    let id = Instance::format_id(&descriptor.key, &descriptor.dependency_type.path, &file_name);
    Some(ProposedEntry {
      instance: Instance::with_id(descriptor, id, semver_range, None),
      group,
    })
  }

  /// The file catalogs are kept in, as instances read from it name it.
  fn catalog_file(&self) -> (SourceIdx, String) {
    let (source_idx, file_name) = match self.catalog_strategy {
      CatalogStrategy::Bun => {
        let is_root =
          |source: &Source| matches!(source, Source::Package { file_idx, .. } if Some(*file_idx) == self.disk.package_json_root_idx);
        (self.sources.all.iter().position(is_root), "package.json")
      }
      CatalogStrategy::Yarn { .. } => (self.sources.yarnrc_source_idx, ".yarnrc.yml"),
      CatalogStrategy::Pnpm { .. } | CatalogStrategy::None => (self.sources.pnpm_yaml_source_idx, "pnpm-workspace.yaml"),
    };
    let name = source_idx.map_or(file_name, |idx| self.sources.all[idx].name());
    // A file `fix` is to create has no source yet
    (SourceIdx(source_idx.unwrap_or_default()), name.to_string())
  }
}
