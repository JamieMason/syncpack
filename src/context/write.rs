//! Changes to the files of the project, each asked for in terms of the
//! instance it is for. The files change in memory: `Disk::write_dirty`
//! writes them.

use {
  super::Context,
  crate::{
    catalogs::insert_bun_catalog_definition,
    disk::{
      PackageManager, copy_expected_specifier_json, copy_expected_specifier_yaml, empty_yaml_file, insert_catalog_definition,
      remove_instance_json, remove_instance_yaml,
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
  PnpmWorkspace,
}

impl Context {
  /// Give this instance the specifier it should have, in the file it was
  /// read from.
  pub fn write_expected_specifier(&mut self, idx: InstanceIdx) {
    let instance = &self.instances[idx.0];
    match self.file_of(instance) {
      FileOf::PackageJson(file_idx) => copy_expected_specifier_json(&mut self.disk.package_json_files[file_idx], instance),
      FileOf::PnpmWorkspace => {
        if let Some(yaml) = self.disk.pnpm_workspace.as_mut() {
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
      FileOf::PnpmWorkspace => {
        if let Some(yaml) = self.disk.pnpm_workspace.as_mut() {
          remove_instance_yaml(yaml, instance);
        }
      }
    }
  }

  /// Define this instance's dependency as `specifier` in the catalog called
  /// `catalog_name`, which the package manager decides the file of: pnpm
  /// keeps catalogs in pnpm-workspace.yaml, which is created if the project
  /// has none, and Bun keeps them in the root package.json.
  pub fn define_in_catalog(&mut self, idx: InstanceIdx, catalog_name: &str, specifier: &Rc<Specifier>) {
    let dependency_name = &self.instances[idx.0].descriptor.name;
    match self.disk.package_manager {
      Some(PackageManager::Pnpm) => {
        let yaml = self
          .disk
          .pnpm_workspace
          .get_or_insert_with(|| empty_yaml_file(self.disk.cwd.join("pnpm-workspace.yaml")));
        insert_catalog_definition(yaml, catalog_name, dependency_name, specifier);
      }
      Some(PackageManager::Bun) => {
        if let Some(root_idx) = self.disk.package_json_root_idx {
          let root = &mut self.disk.package_json_files[root_idx];
          insert_bun_catalog_definition(root, catalog_name, dependency_name, specifier);
        }
      }
      _ => {}
    }
  }

  fn file_of(&self, instance: &Instance) -> FileOf {
    match &self.sources.all[instance.source_idx().0] {
      Source::Package { file_idx, .. } => FileOf::PackageJson(*file_idx),
      Source::PnpmYaml => FileOf::PnpmWorkspace,
    }
  }
}
