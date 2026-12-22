//! Changes to the files of the project, each asked for in terms of the
//! instance it is for. The files change in memory: `Disk::write_dirty`
//! writes them.

use {
  super::Context,
  crate::{
    catalog_name::CatalogName,
    disk::{
      PnpmFileId, PnpmWorkspace, copy_expected_specifier_json, copy_expected_specifier_yaml, remove_instance_json, remove_instance_yaml,
      write_specifier_yaml,
    },
    instance::{Instance, InstanceIdx},
    source::Source,
    specifier::Specifier,
  },
  std::rc::Rc,
};

/// The file an instance was read from, which a change to it is made in.
enum FileOf {
  /// A package.json file, by its position in `Disk::package_json_files`.
  PackageJson(usize),
  PnpmWorkspace(PnpmFileId),
  YarnRc,
}

impl Context {
  /// Give this instance the specifier it should have, in the file it was
  /// read from.
  pub fn write_expected_specifier(&mut self, idx: InstanceIdx) {
    let instance = &self.instances[idx.0];
    match self.file_of(instance) {
      FileOf::PackageJson(file_idx) => copy_expected_specifier_json(&mut self.disk.package_json_files[file_idx], instance),
      FileOf::PnpmWorkspace(id) => {
        if let Some(workspace) = self.disk.pnpm_workspace.as_mut()
          && let Some(written) = expected_as_written(workspace, id, instance)
          && let Some(yaml) = workspace.file_mut(id)
        {
          write_specifier_yaml(yaml, instance, &written);
        }
      }
      FileOf::YarnRc => {
        if let Some(yaml) = self.disk.yarnrc.as_mut() {
          copy_expected_specifier_yaml(yaml, instance);
        }
      }
    }
  }

  /// Remove this instance from the file it was read from.
  pub fn remove_instance(&mut self, idx: InstanceIdx) {
    let instance = &self.instances[idx.0];
    match self.file_of(instance) {
      FileOf::PackageJson(file_idx) => remove_instance_json(&mut self.disk.package_json_files[file_idx], instance),
      FileOf::PnpmWorkspace(id) => {
        if let Some(yaml) = self.disk.pnpm_workspace.as_mut().and_then(|workspace| workspace.file_mut(id)) {
          remove_instance_yaml(yaml, instance);
        }
      }
      FileOf::YarnRc => {
        if let Some(yaml) = self.disk.yarnrc.as_mut() {
          remove_instance_yaml(yaml, instance);
        }
      }
    }
  }

  /// Define this instance's dependency as `specifier` in the catalog called
  /// `catalog_name`, in whichever file the package manager keeps it.
  pub fn define_in_catalog(&mut self, idx: InstanceIdx, catalog_name: &CatalogName, specifier: &Rc<Specifier>) -> bool {
    let dependency_name = &self.instances[idx.0].descriptor.name;
    self
      .catalog_strategy
      .define(&mut self.disk, catalog_name, dependency_name, specifier)
  }

  fn file_of(&self, instance: &Instance) -> FileOf {
    match &self.sources.all[instance.source_idx().0] {
      Source::Package { file_idx, .. } => FileOf::PackageJson(*file_idx),
      Source::PnpmYaml { file, .. } => FileOf::PnpmWorkspace(*file),
      Source::YarnRc => FileOf::YarnRc,
    }
  }
}

/// The expected specifier of an instance read from a pnpm file, written as
/// that file writes paths. `None` when there is none, or when the instance
/// already reads as it from the workspace root.
fn expected_as_written(workspace: &PnpmWorkspace, id: PnpmFileId, instance: &Instance) -> Option<Rc<Specifier>> {
  let section = instance.descriptor.dependency_type.section();
  instance
    .expected_specifier
    .borrow()
    .clone()
    .filter(|expected| !(instance.descriptor.in_root_terms && instance.already_equals(expected)))
    .map(|expected| Specifier::new(&workspace.specifier_as_written(id, &section, expected.get_raw())))
}
