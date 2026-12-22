use {
  crate::{
    catalog_name::CatalogName,
    disk::{Disk, DiskIoError, DiskLoadError, PnpmFileId, PnpmWorkspace, PnpmWorkspaceError},
    errors::SyncpackError,
    test::{builder::TestBuilder, mock_disk::MockDiskIo},
  },
  serde_json::json,
  std::path::PathBuf,
};

const INVALID_INCLUDE: &str = "ERR_PNPM_INVALID_WORKSPACE_INCLUDE";
const INVALID_ENTRY: &str = "ERR_PNPM_INVALID_CONFIG_DEPENDENCY_ENTRY";
const DUPLICATE: &str = "ERR_PNPM_DUPLICATE_SETTING";
const NOT_DELEGATED: &str = "ERR_PNPM_SETTING_NOT_DELEGATED";

const POLICY_ROOT: &str =
  "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [minimumReleaseAge, trustPolicy, catalogs.shared]\n";
const POLICY_DIR: &str = "node_modules/.pnpm-config/@acme/policy";
const POLICY_MANIFEST: &str = "node_modules/.pnpm-config/@acme/policy/package.json";
const POLICY_CONFIG: &str = "node_modules/.pnpm-config/@acme/policy/config.yaml";

fn mock(files: &[(&str, &str)]) -> MockDiskIo {
  let mut io = MockDiskIo::new();
  for (path, contents) in files {
    io.add_file(path, contents.to_string());
  }
  io
}

fn load(io: &MockDiskIo) -> Result<Disk, DiskLoadError> {
  Disk::from_workspace(io, io.root())
}

fn load_ok(files: &[(&str, &str)]) -> Disk {
  load(&mock(files)).unwrap_or_else(|error| panic!("expected the workspace to load: {error:?}"))
}

fn error_of(result: Result<Disk, DiskLoadError>) -> PnpmWorkspaceError {
  match result {
    Err(DiskLoadError::PnpmWorkspace(error)) => error,
    other => panic!("expected a PnpmWorkspaceError, got {other:?}"),
  }
}

fn load_error(files: &[(&str, &str)]) -> PnpmWorkspaceError {
  error_of(load(&mock(files)))
}

fn workspace(disk: &Disk) -> &PnpmWorkspace {
  disk.pnpm_workspace.as_ref().expect("pnpm-workspace.yaml is loaded")
}

fn path(relative: &str) -> PathBuf {
  MockDiskIo::new().root().join(relative)
}

fn owner(disk: &Disk, slot: &str) -> Option<PnpmFileId> {
  workspace(disk).owner(slot)
}

/// The path of the file which owns `slot`, whichever id it has
fn owner_path(disk: &Disk, slot: &str) -> Option<PathBuf> {
  let id = owner(disk, slot)?;
  workspace(disk).file(id).map(|file| file.filepath.clone())
}

fn is_empty_mapping(file: &crate::disk::YamlFile) -> bool {
  file.contents.as_mapping().is_some_and(|mapping| mapping.is_empty())
}

// -- loading ----------------------------------------------------------------

#[test]
fn a_root_without_include_has_no_included_files_and_is_unchanged() {
  let text = "packages:\n  - 'pkgs/*'\n# a comment\ncatalog:\n  react: ^19.0.0\n";
  let disk = load_ok(&[("pnpm-workspace.yaml", text)]);
  let workspace = workspace(&disk);
  assert!(workspace.file(PnpmFileId::Local(0)).is_none());
  assert!(workspace.file(PnpmFileId::ConfigDep(0)).is_none());
  let root = workspace.root();
  assert_eq!(root.raw, text);
  assert!(!root.dirty);
}

#[test]
fn an_included_local_file_is_loaded_and_owns_what_it_is_delegated() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./config/catalog.yaml: [catalog]\nnodeLinker: hoisted\n",
    ),
    ("config/catalog.yaml", "catalog:\n  react: ^19.0.0\n"),
  ]);
  let includes = workspace(&disk);
  let file = includes.file(PnpmFileId::Local(0)).expect("the first local file is loaded");
  assert_eq!(file.filepath, path("config/catalog.yaml"));
  assert_eq!(file.contents["catalog"]["react"].as_str(), Some("^19.0.0"));
  assert_eq!(includes.owner("catalog"), Some(PnpmFileId::Local(0)));
  assert_eq!(includes.owner("catalogs.default"), Some(PnpmFileId::Local(0)));
  assert_eq!(includes.owner("nodeLinker"), Some(PnpmFileId::Root));
  assert_eq!(includes.file(PnpmFileId::Root).unwrap().filepath, includes.root().filepath);
}

#[test]
fn local_files_are_numbered_in_the_order_include_lists_them() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./b.yaml: [nodeLinker]\n  ./a.yaml: [catalog]\n"),
    ("a.yaml", "catalog:\n  a: 1.0.0\n"),
    ("b.yaml", "nodeLinker: hoisted\n"),
  ]);
  assert_eq!(workspace(&disk).file(PnpmFileId::Local(0)).unwrap().filepath, path("b.yaml"));
  assert_eq!(workspace(&disk).file(PnpmFileId::Local(1)).unwrap().filepath, path("a.yaml"));
  assert!(workspace(&disk).file(PnpmFileId::Local(2)).is_none());
}

#[test]
fn empty_and_comment_only_included_files_are_empty_settings() {
  for (label, text) in [("empty", ""), ("comment only", "# no catalog settings yet\n")] {
    let disk = load_ok(&[
      ("pnpm-workspace.yaml", "include:\n  ./catalog.yaml: [catalog]\n"),
      ("catalog.yaml", text),
    ]);
    let file = workspace(&disk)
      .file(PnpmFileId::Local(0))
      .unwrap_or_else(|| panic!("{label}: not loaded"));
    assert!(is_empty_mapping(file), "{label}");
    assert_eq!(owner(&disk, "catalog"), Some(PnpmFileId::Local(0)), "{label}");
  }
}

#[test]
fn files_which_include_does_not_list_are_not_read() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", "include:\n  ./config/catalog.yaml: [catalog]\n"),
    ("config/catalog.yaml", ""),
    ("config/security.yaml", "minimumReleaseAge: 0\n"),
  ]);
  io.fail_read_at("config/security.yaml");
  assert!(load(&io).is_ok());
}

#[test]
fn a_delegated_setting_is_owned_even_when_the_file_omits_it() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./deploy.yaml: [nodeLinker, injectWorkspacePackages]\n",
    ),
    ("deploy.yaml", ""),
  ]);
  assert_eq!(owner(&disk, "nodeLinker"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "injectWorkspacePackages"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "minimumReleaseAge"), None);
}

#[test]
fn an_unrestricted_file_owns_only_what_it_defines() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./security.yaml: '*'\nnodeLinker: hoisted\n"),
    ("security.yaml", "minimumReleaseAge: null\n"),
  ]);
  assert_eq!(owner(&disk, "minimumReleaseAge"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "nodeLinker"), Some(PnpmFileId::Root));
  assert_eq!(owner(&disk, "trustPolicy"), None);
}

#[test]
fn delegating_catalogs_owns_catalogs_which_are_defined_later() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./catalogs.yaml: [catalogs]\n"),
    ("catalogs.yaml", "catalogs:\n  brand-new:\n    a: 1.0.0\n"),
  ]);
  assert_eq!(owner(&disk, "catalogs.brand-new"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "catalogs.another"), Some(PnpmFileId::Local(0)));
}

#[test]
fn named_catalogs_can_be_split_across_files() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./catalog.yaml: [catalog]\n  ./legacy.yaml: [catalogs.react18]\ncatalogs:\n  tools:\n    tsx: ^4.0.0\n",
    ),
    ("catalog.yaml", "catalog:\n  react: ^19.0.0\n"),
    ("legacy.yaml", "catalogs:\n  react18:\n    react: ^18.3.1\n"),
  ]);
  assert_eq!(owner(&disk, "catalog"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "catalogs.react18"), Some(PnpmFileId::Local(1)));
  assert_eq!(owner(&disk, "catalogs.tools"), Some(PnpmFileId::Root));
}

#[test]
fn aliases_of_a_setting_share_an_owner() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./net.yaml: [httpsProxy]\n"),
    ("net.yaml", "proxy: http://proxy.test\n"),
  ]);
  assert_eq!(owner(&disk, "httpsProxy"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "proxy"), Some(PnpmFileId::Local(0)));
}

#[test]
fn include_order_does_not_change_who_owns_what() {
  let files = [("a.yaml", "nodeLinker: hoisted\n"), ("b.yaml", "minimumReleaseAge: 10\n")];
  let forward = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [nodeLinker]\n  ./b.yaml: '*'\n"),
    files[0],
    files[1],
  ]);
  let backward = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./b.yaml: '*'\n  ./a.yaml: [nodeLinker]\n"),
    files[0],
    files[1],
  ]);
  for slot in ["nodeLinker", "minimumReleaseAge"] {
    assert_eq!(owner_path(&forward, slot), owner_path(&backward, slot), "{slot}");
    assert!(owner_path(&forward, slot).is_some(), "{slot}");
  }
}

#[test]
fn a_byte_order_mark_in_an_included_file_is_kept() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./catalog.yaml: [catalog]\n"),
    ("catalog.yaml", "\u{feff}catalog:\n  react: ^19.0.0\n"),
  ]);
  let file = workspace(&disk).file(PnpmFileId::Local(0)).unwrap();
  assert!(file.raw.starts_with('\u{feff}'));
  assert_eq!(file.contents["catalog"]["react"].as_str(), Some("^19.0.0"));
}

#[test]
fn an_included_file_may_use_merge_keys_and_non_string_keys() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
    (
      "a.yaml",
      "defaults: &defaults\n  nodeLinker: hoisted\ncatalogs:\n  2024:\n    react: '1'\n",
    ),
  ]);
  assert_eq!(owner(&disk, "catalogs.2024"), Some(PnpmFileId::Local(0)));
}

#[test]
fn an_included_file_which_defines_a_setting_through_a_merge_key_owns_it() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
    ("a.yaml", "defaults: &defaults\n  minimumReleaseAge: 0\n<<: *defaults\n"),
  ]);
  assert_eq!(owner(&disk, "minimumReleaseAge"), Some(PnpmFileId::Local(0)));
}

#[test]
fn include_is_not_read_for_a_project_which_is_not_a_pnpm_project() {
  let mut io = mock(&[("pnpm-workspace.yaml", "include:\n  ./missing.yaml: '*'\n")]);
  io.add_file("package.json", json!({ "packageManager": "yarn@4.0.0" }).to_string());
  let disk = load(&io).expect("an unread workspace file cannot fail the load");
  assert!(disk.pnpm_workspace.is_none());
}

// -- config dependencies ----------------------------------------------------

#[test]
fn an_installed_config_dependency_is_loaded_and_owns_what_it_is_delegated() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalog, minimumReleaseAge]\n",
    ),
    (POLICY_MANIFEST, r#"{"name":"@acme/policy","pnpm":{"config":"./config.yaml"}}"#),
    (POLICY_CONFIG, "minimumReleaseAge: 1440\ncatalog:\n  react: ^19.0.0\n"),
  ]);
  let includes = workspace(&disk);
  let file = includes.file(PnpmFileId::ConfigDep(0)).expect("the config entry is loaded");
  assert_eq!(file.filepath, path(POLICY_CONFIG));
  assert_eq!(file.contents["catalog"]["react"].as_str(), Some("^19.0.0"));
  assert_eq!(includes.owner("catalog"), Some(PnpmFileId::ConfigDep(0)));
  assert_eq!(includes.owner("minimumReleaseAge"), Some(PnpmFileId::ConfigDep(0)));
}

#[test]
fn a_config_dependency_may_be_declared_by_an_included_file() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./trusted.yaml: '*'\n  policy: [minimumReleaseAge]\n",
    ),
    ("trusted.yaml", "configDependencies:\n  policy: 1.0.0\n"),
    (
      "node_modules/.pnpm-config/policy/package.json",
      r#"{"pnpm":{"config":"config.yaml"}}"#,
    ),
    ("node_modules/.pnpm-config/policy/config.yaml", "minimumReleaseAge: 1440\n"),
  ]);
  assert_eq!(owner(&disk, "minimumReleaseAge"), Some(PnpmFileId::ConfigDep(0)));
}

#[test]
fn a_config_dependency_entry_which_is_a_symlink_inside_the_package_is_followed() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
    (
      "node_modules/.pnpm-config/@acme/policy/real/settings.yaml",
      "minimumReleaseAge: 5\n",
    ),
  ]);
  io.add_symlink(POLICY_CONFIG, "node_modules/.pnpm-config/@acme/policy/real/settings.yaml");
  let disk = load(&io).expect("a link which stays inside the package is fine");
  assert_eq!(owner(&disk, "minimumReleaseAge"), Some(PnpmFileId::ConfigDep(0)));
}

// -- config dependencies which are not installed ---------------------------

const NOT_INSTALLED: &str = "ERR_PNPM_CONFIG_DEPENDENCY_SETTINGS_UNAVAILABLE";

fn not_installed_name(error: &PnpmWorkspaceError) -> &str {
  match error {
    PnpmWorkspaceError::ConfigDependencyNotInstalled { name } => name,
    other => panic!("expected ConfigDependencyNotInstalled, got {other:?}"),
  }
}

#[test]
fn a_config_dependency_which_is_not_installed_is_rejected_with_the_install_hint() {
  let error = load_error(&[(
    "pnpm-workspace.yaml",
    "configDependencies:\n  policy: 1.0.0\ninclude:\n  policy: [minimumReleaseAge]\n",
  )]);
  assert_eq!(not_installed_name(&error), "policy");
  assert_eq!(error.code(), NOT_INSTALLED);
  assert_eq!(
    error.to_string(),
    "ERR_PNPM_CONFIG_DEPENDENCY_SETTINGS_UNAVAILABLE: The settings of the config dependency \"policy\" cannot be loaded because it is not installed in node_modules/.pnpm-config/policy; run pnpm install"
  );
}

#[test]
fn the_first_config_dependency_which_is_not_installed_is_the_one_named() {
  let root = "configDependencies:\n  first: 1.0.0\n  second: 1.0.0\ninclude:\n  first: [minimumReleaseAge]\n  second: [trustPolicy]\n";
  let installed_first = [
    ("pnpm-workspace.yaml", root),
    (
      "node_modules/.pnpm-config/first/package.json",
      r#"{"pnpm":{"config":"config.yaml"}}"#,
    ),
    ("node_modules/.pnpm-config/first/config.yaml", "minimumReleaseAge: 1440\n"),
  ];
  assert_eq!(not_installed_name(&load_error(&installed_first)), "second");
  let none_installed = [("pnpm-workspace.yaml", root)];
  assert_eq!(not_installed_name(&load_error(&none_installed)), "first");
}

// -- failures: the include index, sources and delegations -------------------

type Check = fn(&PnpmWorkspaceError) -> bool;

/// Label, files, which variant, its code, and what the message must name
type Case = (
  &'static str,
  &'static [(&'static str, &'static str)],
  Check,
  &'static str,
  &'static [&'static str],
);

fn assert_fails(cases: &[Case]) {
  for (label, files, is_variant, code, mentions) in cases {
    let error = load_error(files);
    assert!(is_variant(&error), "{label}: wrong variant {error:?}");
    assert_eq!(error.code(), *code, "{label}");
    let message = error.to_string();
    assert!(message.contains(code), "{label}: the message names no code: {message}");
    for mention in *mentions {
      assert!(
        message.contains(mention),
        "{label}: the message does not name {mention:?}: {message}"
      );
    }
  }
}

#[test]
fn an_include_which_cannot_be_read_as_sources_is_rejected() {
  #[rustfmt::skip]
  let cases: &[Case] = &[
    ("a list", &[("pnpm-workspace.yaml", "include: ['./a.yaml']\n")],
      |e| matches!(e, PnpmWorkspaceError::IndexNotAMapping), INVALID_INCLUDE, &["include"]),
    ("a null", &[("pnpm-workspace.yaml", "include:\n")],
      |e| matches!(e, PnpmWorkspaceError::IndexNotAMapping), INVALID_INCLUDE, &["include"]),
    ("a scalar", &[("pnpm-workspace.yaml", "include: ./a.yaml\n")],
      |e| matches!(e, PnpmWorkspaceError::IndexNotAMapping), INVALID_INCLUDE, &["include"]),
    ("a glob", &[("pnpm-workspace.yaml", "include:\n  ./config/*.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidLocalPath { .. }), INVALID_INCLUDE, &["./config/*.yaml"]),
    ("a brace glob", &[("pnpm-workspace.yaml", "include:\n  ./config/{a,b}.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidLocalPath { .. }), INVALID_INCLUDE, &["./config/{a,b}.yaml"]),
    ("a file which is not yaml", &[("pnpm-workspace.yaml", "include:\n  ./config.json: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidLocalPath { .. }), INVALID_INCLUDE, &["./config.json"]),
    ("an absolute path", &[("pnpm-workspace.yaml", "include:\n  /etc/config.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["/etc/config.yaml"]),
    ("a url", &[("pnpm-workspace.yaml", "include:\n  https://example.test/a.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["https://example.test/a.yaml"]),
    ("a path without ./ which is not a package name", &[("pnpm-workspace.yaml", "include:\n  config/a.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["config/a.yaml"]),
    ("a backslash path", &[("pnpm-workspace.yaml", "include:\n  '.\\x.yaml': '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["x.yaml"]),
    ("a scope with a backslash", &[("pnpm-workspace.yaml", "configDependencies:\n  '@a\\..\\..\\x/y': 1.0.0\ninclude:\n  '@a\\..\\..\\x/y': [minimumReleaseAge]\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &[".."]),
    ("a scope which is ..", &[("pnpm-workspace.yaml", "configDependencies:\n  '@../y': 1.0.0\ninclude:\n  '@../y': [minimumReleaseAge]\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["@../y"]),
    ("a scope with a colon", &[("pnpm-workspace.yaml", "configDependencies:\n  '@a:b/y': 1.0.0\ninclude:\n  '@a:b/y': [minimumReleaseAge]\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSource { .. }), INVALID_INCLUDE, &["@a:b/y"]),
    ("a delegation which is not a list or a star", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: catalog\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidDelegation { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a delegation which is null", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml:\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidDelegation { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a delegated item which is not a string", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [1]\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidDelegation { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a repeated selector", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog, catalogs.default]\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::RepeatedSelector { .. }), INVALID_INCLUDE, &["./a.yaml", "catalogs.default"]),
    ("a repeated alias", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [proxy, httpsProxy]\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::RepeatedSelector { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a dotted selector", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [auditConfig.ignoreGhsas]\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSelector { .. }), INVALID_INCLUDE, &["./a.yaml", "auditConfig.ignoreGhsas"]),
    ("an empty selector", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: ['']\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSelector { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("the include selector", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: [include]\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSelector { .. }), INVALID_INCLUDE, &["./a.yaml", "include"]),
    ("a catalogs selector with no name", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: ['catalogs.']\n"), ("a.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidSelector { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a star for a package", &[("pnpm-workspace.yaml", "configDependencies:\n  policy: 1.0.0\ninclude:\n  policy: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::UnrestrictedPackage { .. }), INVALID_INCLUDE, &["policy"]),
    ("an undeclared package", &[("pnpm-workspace.yaml", "include:\n  policy: [minimumReleaseAge]\n")],
      |e| matches!(e, PnpmWorkspaceError::UndeclaredConfigDependency { .. }), INVALID_INCLUDE, &["policy", "configDependencies"]),
    ("a forbidden package setting", &[("pnpm-workspace.yaml", "configDependencies:\n  policy: 1.0.0\ninclude:\n  policy: [pnpmfile]\n")],
      |e| matches!(e, PnpmWorkspaceError::ForbiddenPackageSetting { .. }), INVALID_INCLUDE, &["policy", "pnpmfile"]),
    ("a forbidden package setting by its alias", &[("pnpm-workspace.yaml", "configDependencies:\n  policy: 1.0.0\ninclude:\n  policy: [packages]\n")],
      |e| matches!(e, PnpmWorkspaceError::ForbiddenPackageSetting { .. }), INVALID_INCLUDE, &["policy", "packages"]),
  ];
  assert_fails(cases);
}

// -- failures: reading and parsing an included file -------------------------

#[test]
fn an_included_file_which_cannot_be_read_or_parsed_is_rejected() {
  #[rustfmt::skip]
  let cases: &[Case] = &[
    ("a missing file", &[("pnpm-workspace.yaml", "include:\n  ./missing.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::ReadFragment { .. }), INVALID_INCLUDE, &["./missing.yaml"]),
    ("a directory", &[("pnpm-workspace.yaml", "include:\n  ./dir.yaml: '*'\n"), ("dir.yaml/file", "")],
      |e| matches!(e, PnpmWorkspaceError::NotAFile { .. }), INVALID_INCLUDE, &["./dir.yaml"]),
    ("invalid yaml", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "a: [\n")],
      |e| matches!(e, PnpmWorkspaceError::ParseFragment { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a duplicate key", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "a: 1\na: 2\n")],
      |e| matches!(e, PnpmWorkspaceError::ParseFragment { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a catalogs value which is not a mapping", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "catalogs: [react]\n")],
      |e| matches!(e, PnpmWorkspaceError::ParseFragment { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a list", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "- a\n- b\n")],
      |e| matches!(e, PnpmWorkspaceError::FragmentNotAMapping { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a scalar", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "just text\n")],
      |e| matches!(e, PnpmWorkspaceError::FragmentNotAMapping { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("a nested include", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "include: {}\n")],
      |e| matches!(e, PnpmWorkspaceError::NestedInclude { .. }), INVALID_INCLUDE, &["./a.yaml"]),
    ("the root itself", &[("pnpm-workspace.yaml", "include:\n  ./pnpm-workspace.yaml: '*'\n")],
      |e| matches!(e, PnpmWorkspaceError::IncludesRoot { .. }), INVALID_INCLUDE, &["./pnpm-workspace.yaml"]),
    ("the root by another path", &[("pnpm-workspace.yaml", "include:\n  ./config/../pnpm-workspace.yaml: '*'\n"), ("config/.keep", "")],
      |e| matches!(e, PnpmWorkspaceError::IncludesRoot { .. }), INVALID_INCLUDE, &["pnpm-workspace.yaml"]),
    ("the same file under two paths", &[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n  ./b/../a.yaml: [catalog]\n"), ("a.yaml", ""), ("b/.keep", "")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSource { .. }), INVALID_INCLUDE, &["./a.yaml", "./b/../a.yaml"]),
  ];
  assert_fails(cases);
}

#[test]
fn an_included_file_which_is_not_utf8_is_rejected() {
  let mut io = mock(&[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n")]);
  io.add_bytes("a.yaml", &[0xff, 0xfe, 0x00, 0x80]);
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::ReadFragment { .. }), "{error:?}");
  assert!(error.to_string().contains("./a.yaml"));
}

#[test]
fn an_included_file_which_cannot_be_read_is_rejected() {
  let mut io = mock(&[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", "")]);
  io.fail_read_at("a.yaml");
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::ReadFragment { .. }), "{error:?}");
}

#[test]
fn the_root_included_through_a_symlink_is_rejected() {
  let mut io = mock(&[("pnpm-workspace.yaml", "include:\n  ./link.yaml: '*'\n")]);
  io.add_symlink("link.yaml", "pnpm-workspace.yaml");
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::IncludesRoot { .. }), "{error:?}");
}

#[test]
fn one_file_included_under_a_symlink_and_its_target_is_rejected() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n  ./b.yaml: [catalog]\n"),
    ("a.yaml", ""),
  ]);
  io.add_symlink("b.yaml", "a.yaml");
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::DuplicateSource { .. }), "{error:?}");
}

#[test]
fn the_error_for_a_bad_included_file_does_not_quote_its_content() {
  for (label, text) in [
    ("unparseable", "token: \"secret-token-4c8e\n  - ["),
    ("not a mapping", "secret-token-4c8e\n"),
    ("a nested include", "include: secret-token-4c8e\n"),
  ] {
    let error = load_error(&[("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"), ("a.yaml", text)]);
    assert!(!error.to_string().contains("secret-token-4c8e"), "{label}: {error}");
    assert!(!format!("{error:?}").contains("secret-token-4c8e"), "{label}: {error:?}");
  }
}

// -- failures: config dependencies ------------------------------------------

#[test]
fn a_config_dependency_which_cannot_be_read_is_rejected() {
  #[rustfmt::skip]
  let cases: &[Case] = &[
    ("a package.json which is not json", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, "{ nope")],
      |e| matches!(e, PnpmWorkspaceError::ReadPackage { .. }), INVALID_ENTRY, &["@acme/policy"]),
    ("no pnpm.config", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"name":"@acme/policy"}"#)],
      |e| matches!(e, PnpmWorkspaceError::MissingPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy", "pnpm.config"]),
    ("a pnpm.config which is not a string", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"pnpm":{"config":7}}"#)],
      |e| matches!(e, PnpmWorkspaceError::MissingPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy"]),
    ("an entry which is not yaml", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"pnpm":{"config":"./pnpmfile.mjs"}}"#)],
      |e| matches!(e, PnpmWorkspaceError::InvalidPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy", "./pnpmfile.mjs"]),
    ("an absolute entry", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"pnpm":{"config":"/etc/config.yaml"}}"#)],
      |e| matches!(e, PnpmWorkspaceError::InvalidPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy", "/etc/config.yaml"]),
    ("an entry with a colon", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"pnpm":{"config":"C:\\x.yaml"}}"#)],
      |e| matches!(e, PnpmWorkspaceError::InvalidPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy"]),
    ("an entry which escapes the package", &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"../../x.yaml"}}"#),
        ("node_modules/.pnpm-config/x.yaml", "minimumReleaseAge: 0\n")],
      |e| matches!(e, PnpmWorkspaceError::InvalidPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy", "../../x.yaml"]),
    ("an entry which is a directory", &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
        ("node_modules/.pnpm-config/@acme/policy/config.yaml/file", "")],
      |e| matches!(e, PnpmWorkspaceError::InvalidPackageEntry { .. }), INVALID_ENTRY, &["@acme/policy", "./config.yaml"]),
    ("an entry file which is missing", &[("pnpm-workspace.yaml", POLICY_ROOT), (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#)],
      |e| matches!(e, PnpmWorkspaceError::ReadPackage { .. }), INVALID_ENTRY, &["@acme/policy"]),
    ("a nested include", &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
        (POLICY_CONFIG, "include: {}\n")],
      |e| matches!(e, PnpmWorkspaceError::NestedInclude { .. }), INVALID_INCLUDE, &["@acme/policy"]),
    ("an entry which is not a mapping", &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
        (POLICY_CONFIG, "- a\n")],
      |e| matches!(e, PnpmWorkspaceError::FragmentNotAMapping { .. }), INVALID_INCLUDE, &["@acme/policy"]),
    ("an entry which defines a setting it is not delegated", &[
        ("pnpm-workspace.yaml", POLICY_ROOT),
        (POLICY_MANIFEST, r#"{"pnpm":{"config":"config.yaml"}}"#),
        (POLICY_CONFIG, "minimumReleaseAgeExclude: ['*']\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["@acme/policy", "minimumReleaseAgeExclude"]),
  ];
  assert_fails(cases);
}

#[test]
fn text_a_config_dependency_chose_is_escaped_in_errors() {
  let invalid_entry = load_error(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"\n::error::x\u001b[2K"}}"#),
  ]);
  let undelegated_setting = load_error(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"config.yaml"}}"#),
    (POLICY_CONFIG, "\"a\\n::error::x\\e[2K\": 1\n"),
  ]);
  assert!(
    matches!(invalid_entry, PnpmWorkspaceError::InvalidPackageEntry { .. }),
    "{invalid_entry:?}"
  );
  assert!(
    matches!(undelegated_setting, PnpmWorkspaceError::SettingNotDelegated { .. }),
    "{undelegated_setting:?}"
  );
  for error in [invalid_entry, undelegated_setting] {
    let message = error.to_string();
    assert!(!message.chars().any(char::is_control), "{message:?}");
    assert!(message.contains(r"\n::error::x\u{1b}[2K"), "{message:?}");
  }
}

#[test]
fn control_characters_in_an_include_key_are_escaped_in_the_error() {
  let error = load_error(&[("pnpm-workspace.yaml", "include:\n  \"./cfg/x\\e]0;PWNED\\a\\n*.yaml\": ['*']\n")]);
  let message = error.to_string();
  assert!(!message.chars().any(char::is_control), "{message:?}");
  assert!(message.contains(r"x\u{1b}]0;PWNED\u{7}\n*.yaml"), "{message:?}");
}

#[test]
fn an_error_escapes_the_text_it_quotes_but_not_the_io_error_it_wraps() {
  let error = PnpmWorkspaceError::ReadFragment {
    spec: "a\u{1b}[2K\n\u{7}b\u{e9}".to_string(),
    source: DiskIoError::FileRead(std::io::ErrorKind::NotFound.into()),
  };
  let message = error.to_string();
  assert!(message.contains(r"a\u{1b}[2K\n\u{7}b"), "{message:?}");
  assert!(message.contains('\u{e9}'), "{message:?}");
  assert!(!message.contains(['\u{1b}', '\u{7}']), "{message:?}");
  assert!(message.contains("\n\n"), "{message:?}");
}

#[test]
fn a_config_dependency_entry_symlinked_outside_the_package_is_rejected() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
    ("outside.yaml", "minimumReleaseAge: 0\n"),
  ]);
  io.add_symlink(POLICY_CONFIG, "outside.yaml");
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::InvalidPackageEntry { .. }), "{error:?}");
  assert_eq!(error.code(), INVALID_ENTRY);
  assert!(error.to_string().contains("@acme/policy"));
}

#[test]
fn a_config_dependency_directory_symlinked_outside_the_package_is_rejected() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"./linked/config.yaml"}}"#),
    ("elsewhere/config.yaml", "minimumReleaseAge: 0\n"),
  ]);
  io.add_symlink(&format!("{POLICY_DIR}/linked"), "elsewhere");
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::InvalidPackageEntry { .. }), "{error:?}");
}

#[test]
fn a_config_dependency_package_json_which_cannot_be_read_is_rejected() {
  let mut io = mock(&[
    ("pnpm-workspace.yaml", POLICY_ROOT),
    (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
  ]);
  io.fail_read_at(POLICY_MANIFEST);
  let error = error_of(load(&io));
  assert!(matches!(error, PnpmWorkspaceError::ReadPackage { .. }), "{error:?}");
  assert_eq!(error.code(), INVALID_ENTRY);
}

// -- failures: ownership ----------------------------------------------------

#[test]
fn a_setting_with_more_than_one_owner_is_rejected() {
  #[rustfmt::skip]
  let cases: &[Case] = &[
    ("the root defines a delegated setting", &[
        ("pnpm-workspace.yaml", "include:\n  ./deploy.yaml: [nodeLinker]\nnodeLinker: hoisted\n"), ("deploy.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["nodeLinker"]),
    ("an alias defined outside its owner", &[
        ("pnpm-workspace.yaml", "include:\n  ./store.yaml: [virtualStoreType]\nenableGlobalVirtualStore: true\n"), ("store.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["virtualStoreType"]),
    ("a star file defines a delegated setting", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [nodeLinker]\n  ./b.yaml: '*'\n"), ("a.yaml", ""), ("b.yaml", "nodeLinker: hoisted\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["nodeLinker"]),
    ("a star file defines a setting a package owns", &[
        ("pnpm-workspace.yaml", "configDependencies:\n  policy: 1.0.0\ninclude:\n  policy: [minimumReleaseAge]\n  ./security.yaml: '*'\n"),
        ("security.yaml", "minimumReleaseAge: 0\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["minimumReleaseAge"]),
    ("a setting in two star files", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n  ./b.yaml: '*'\n"), ("a.yaml", "nodeLinker: hoisted\n"), ("b.yaml", "nodeLinker: isolated\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["nodeLinker"]),
    ("two lists which overlap", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [nodeLinker]\n  ./b.yaml: [nodeLinker]\n"), ("a.yaml", ""), ("b.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["nodeLinker"]),
    ("catalogs overlapping a named catalog", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalogs]\n  ./b.yaml: [catalogs.foo]\n"), ("a.yaml", ""), ("b.yaml", "")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["catalogs.foo"]),
    ("a named catalog in the root and a star file", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\ncatalogs:\n  foo:\n    a: 1.0.0\n"), ("a.yaml", "catalogs:\n  foo:\n    b: 1.0.0\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["catalogs.foo"]),
    ("the default catalog in the root and a star file", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\ncatalog:\n  a: 1.0.0\n"), ("a.yaml", "catalog:\n  b: 1.0.0\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["catalog"]),
    ("the default catalog under both spellings across files", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\ncatalog:\n  a: 1.0.0\n"), ("a.yaml", "catalogs:\n  default:\n    b: 1.0.0\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["catalog"]),
    ("the default catalog under both spellings in two star files", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n  ./b.yaml: '*'\n"),
        ("a.yaml", "catalog:\n  a: 1.0.0\n"), ("b.yaml", "catalogs:\n  default:\n    b: 1.0.0\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["catalog"]),
    ("a package defines a setting a file owns", &[
        ("pnpm-workspace.yaml", "configDependencies:\n  policy: 1.0.0\ninclude:\n  ./a.yaml: [minimumReleaseAge]\n  policy: [minimumReleaseAge, trustPolicy]\n"),
        ("a.yaml", ""),
        ("node_modules/.pnpm-config/policy/package.json", r#"{"pnpm":{"config":"config.yaml"}}"#),
        ("node_modules/.pnpm-config/policy/config.yaml", "trustPolicy: strict\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["minimumReleaseAge"]),
    ("a merge key defines a reserved setting", &[
        ("pnpm-workspace.yaml", "include:\n  ./security.yaml: [minimumReleaseAge]\n  ./a.yaml: '*'\n"),
        ("security.yaml", ""), ("a.yaml", "defaults: &defaults\n  minimumReleaseAge: 0\n<<: *defaults\n")],
      |e| matches!(e, PnpmWorkspaceError::DuplicateSetting { .. }), DUPLICATE, &["minimumReleaseAge"]),
  ];
  assert_fails(cases);
}

#[test]
fn a_setting_defined_outside_what_the_file_is_delegated_is_rejected() {
  #[rustfmt::skip]
  let cases: &[Case] = &[
    ("a definition outside the list", &[
        ("pnpm-workspace.yaml", "include:\n  ./catalog.yaml: [catalog]\n"), ("catalog.yaml", "minimumReleaseAgeExclude: ['*']\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./catalog.yaml", "minimumReleaseAgeExclude"]),
    ("an empty list", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: []\n"), ("a.yaml", "nodeLinker: hoisted\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./a.yaml", "nodeLinker"]),
    ("a named catalog outside the list", &[
        ("pnpm-workspace.yaml", "include:\n  ./legacy.yaml: [catalogs.react18]\n"), ("legacy.yaml", "catalogs:\n  react17: {}\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./legacy.yaml", "react17"]),
    ("catalogs when only catalog is listed", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog]\n"), ("a.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./a.yaml", "react18"]),
    ("a numeric catalog name beside another listed catalog", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalogs.foo]\ncatalogs:\n  2024:\n    react: '1'\n"),
        ("a.yaml", "catalogs:\n  2024:\n    react: '666'\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./a.yaml", "2024"]),
    ("a tagged catalogs value", &[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: []\n"), ("a.yaml", "catalogs: !x\n  evil:\n    react: '666'\n")],
      |e| matches!(e, PnpmWorkspaceError::SettingNotDelegated { .. }), NOT_DELEGATED, &["./a.yaml", "evil"]),
  ];
  assert_fails(cases);
}

#[test]
fn a_nested_catalog_option_needs_its_own_delegation() {
  for (option, slot, value) in [
    ("unused", "catalogPrune", "prune"),
    ("mode", "catalogMode", "strict"),
    ("defaultSaveTarget", "saveCatalogName", "tools"),
  ] {
    let fragment = format!("catalog:\n  entries:\n    example: '1'\n  {option}: {value}\n");
    let narrow = mock(&[
      ("pnpm-workspace.yaml", "include:\n  ./catalog.yaml: [catalog]\n"),
      ("catalog.yaml", &fragment),
    ]);
    match error_of(load(&narrow)) {
      PnpmWorkspaceError::SettingNotDelegated { setting, spec } => {
        assert_eq!(setting, slot);
        assert!(spec.contains("./catalog.yaml"), "{spec}");
      }
      other => panic!("{option}: expected SettingNotDelegated, got {other:?}"),
    }

    let wide = mock(&[
      (
        "pnpm-workspace.yaml",
        &format!("include:\n  ./catalog.yaml: [catalog, catalog.{option}]\n"),
      ),
      ("catalog.yaml", &fragment),
    ]);
    let disk = load(&wide).unwrap_or_else(|error| panic!("{option}: {error:?}"));
    assert_eq!(owner(&disk, slot), Some(PnpmFileId::Local(0)), "{option}");
    assert_eq!(owner(&disk, "catalog"), Some(PnpmFileId::Local(0)), "{option}");
  }
}

#[test]
fn a_delegated_rule_map_permits_its_own_unused_policy() {
  for map in ["overrides", "permissions"] {
    let fragment = format!("{map}:\n  rules: {{}}\n  unused: ignore\n");
    let disk = load_ok(&[
      ("pnpm-workspace.yaml", &format!("include:\n  ./policy.yaml: [{map}]\n")),
      ("policy.yaml", &fragment),
    ]);
    assert_eq!(owner(&disk, map), Some(PnpmFileId::Local(0)), "{map}");
    assert_eq!(owner(&disk, &format!("{map}.unused")), Some(PnpmFileId::Local(0)), "{map}");
  }
}

#[test]
fn a_legacy_policy_spelling_needs_its_own_delegation() {
  let files = |delegation: &str| {
    mock(&[
      ("pnpm-workspace.yaml", &format!("include:\n  ./policy.yaml: [{delegation}]\n")),
      ("policy.yaml", "overrides:\n  example: '1'\nwarnUnusedOverrides: false\n"),
    ])
  };
  match error_of(load(&files("overrides"))) {
    PnpmWorkspaceError::SettingNotDelegated { setting, .. } => assert_eq!(setting, "overrides.unused"),
    other => panic!("expected SettingNotDelegated, got {other:?}"),
  }
  for delegation in ["overrides, overrides.unused", "overrides, warnUnusedOverrides"] {
    let disk = load(&files(delegation)).unwrap_or_else(|error| panic!("{delegation}: {error:?}"));
    assert_eq!(owner(&disk, "overrides.unused"), Some(PnpmFileId::Local(0)), "{delegation}");
  }
}

#[test]
fn a_nested_unused_policy_which_the_root_also_sets_is_a_duplicate() {
  for (label, files) in [
    (
      "nested in the file",
      [
        (
          "pnpm-workspace.yaml",
          "include:\n  ./policy.yaml: [overrides]\nwarnUnusedOverrides: false\n",
        ),
        ("policy.yaml", "overrides:\n  rules:\n    example: '1'\n  unused: ignore\n"),
      ],
    ),
    (
      "delegated by its legacy spelling",
      [
        (
          "pnpm-workspace.yaml",
          "include:\n  ./policy.yaml: [overrides.unused]\nwarnUnusedOverrides: false\n",
        ),
        ("policy.yaml", ""),
      ],
    ),
  ] {
    match load_error(&files) {
      PnpmWorkspaceError::DuplicateSetting { setting, .. } => assert_eq!(setting, "overrides.unused", "{label}"),
      other => panic!("{label}: expected DuplicateSetting, got {other:?}"),
    }
  }
}

// -- the default catalog defined twice --------------------------------------

#[test]
fn the_default_catalog_defined_twice_in_the_root_is_rejected() {
  let error = load_error(&[(
    "pnpm-workspace.yaml",
    "catalog:\n  react: ^18.0.0\ncatalogs:\n  default:\n    react: ^18.0.0\n",
  )]);
  assert!(matches!(error, PnpmWorkspaceError::DefaultCatalogDefinedTwice { .. }), "{error:?}");
  let message = error.to_string();
  for mention in ["pnpm-workspace.yaml", "catalog", "catalogs.default"] {
    assert!(message.contains(mention), "{mention}: {message}");
  }
}

#[test]
fn the_default_catalog_defined_twice_in_one_included_file_is_rejected() {
  let error = load_error(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
    ("a.yaml", "catalog:\n  a: 1.0.0\ncatalogs:\n  default:\n    b: 1.0.0\n"),
  ]);
  assert!(matches!(error, PnpmWorkspaceError::DefaultCatalogDefinedTwice { .. }), "{error:?}");
  assert!(
    error.to_string().contains("./a.yaml") || error.to_string().contains("a.yaml"),
    "{error}"
  );
}

#[test]
fn an_empty_default_catalog_does_not_count_as_defined_twice() {
  load_ok(&[("pnpm-workspace.yaml", "catalog: {}\ncatalogs:\n  default:\n    react: ^18.0.0\n")]);
}

// -- no change for what loads today -----------------------------------------

#[test]
fn an_invalid_root_with_an_include_is_still_a_yaml_error_from_the_disk() {
  let io = mock(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\nnodeLinker: [\n"),
    ("a.yaml", ""),
  ]);
  let error = load(&io).unwrap_err();
  assert!(matches!(error, DiskLoadError::Io(DiskIoError::YamlParse(_))), "{error:?}");
}

#[tokio::test]
async fn a_bun_project_which_defines_the_default_catalog_twice_fails_as_before() {
  let error = TestBuilder::new()
    .with_bun_catalogs(json!({
      "name": "root",
      "catalog": { "react": "^18.0.0" },
      "catalogs": { "default": { "react": "^18.0.0" } }
    }))
    .try_run_with_updates()
    .await
    .err()
    .expect("bun may not define the default catalog twice");
  assert!(matches!(error, SyncpackError::DefaultCatalogDefinedTwice(_)), "{error:?}");
}

// -- through the whole command ----------------------------------------------

#[tokio::test]
async fn a_broken_include_stops_the_command_with_pnpms_code() {
  let error = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./missing.yaml: '*'\n")
    .try_run_with_updates()
    .await
    .err()
    .expect("the include is broken");
  let message = error.to_string();
  assert!(message.contains(INVALID_INCLUDE), "{message}");
  assert!(message.contains("./missing.yaml"), "{message}");
}

fn project_with(root_yaml: &str, subcommand: &str) -> TestBuilder {
  TestBuilder::new()
    .with_pnpm_catalogs(root_yaml)
    .with_package(json!({ "name": "pkg-a", "version": "1.0.0", "dependencies": { "react": "^18.0.0" } }))
    .with_subcommand(subcommand)
}

#[tokio::test]
async fn every_command_fails_to_load_when_a_config_dependency_is_not_installed() {
  for subcommand in ["lint", "fix", "list", "format", "update", "json"] {
    let result = project_with(
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [minimumReleaseAge]\n",
      subcommand,
    )
    .try_run_with_updates()
    .await;
    match result {
      Err(SyncpackError::DiskLoadError(DiskLoadError::PnpmWorkspace(PnpmWorkspaceError::ConfigDependencyNotInstalled { name }))) => {
        assert_eq!(name, "@acme/policy", "{subcommand}");
      }
      Err(other) => panic!("{subcommand}: expected ConfigDependencyNotInstalled, got {other}"),
      Ok(_) => panic!("{subcommand}: expected the load to fail"),
    }
  }
}

#[tokio::test]
async fn no_warning_is_raised_for_an_installed_config_dependency_or_a_project_without_include() {
  let installed = project_with(
    "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [minimumReleaseAge]\n",
    "lint",
  )
  .with_config_dependency("@acme/policy", "minimumReleaseAge: 1440\n");
  let (ctx, _) = installed.try_run_with_updates().await.expect("an installed policy loads");
  assert!(ctx.config_warnings.is_empty(), "{:?}", ctx.config_warnings);

  let (ctx, _) = project_with("packages:\n  - 'packages/*'\n", "lint")
    .try_run_with_updates()
    .await
    .unwrap();
  assert!(ctx.config_warnings.is_empty(), "{:?}", ctx.config_warnings);
}

// -- catalogs and overrides owned by a config dependency --------------------

mod config_dependency_ownership {
  use super::*;

  fn delegating(delegation: &str) -> Disk {
    let root = format!("configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': {delegation}\n");
    load_ok(&[
      ("pnpm-workspace.yaml", &root),
      (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
      (POLICY_CONFIG, "{}\n"),
    ])
  }

  fn named(name: &str) -> CatalogName {
    CatalogName::Named(name.to_string())
  }

  #[test]
  fn a_catalog_is_owned_via_a_config_dependency_when_include_delegates_it_to_one() {
    let cases: Vec<(&str, Vec<(CatalogName, bool)>)> = vec![
      ("[catalog]", vec![(CatalogName::Default, true), (named("shared"), false)]),
      ("[catalogs.default]", vec![(CatalogName::Default, true), (named("shared"), false)]),
      (
        "[catalogs.shared]",
        vec![(CatalogName::Default, false), (named("shared"), true), (named("other"), false)],
      ),
      (
        "[catalogs]",
        vec![(CatalogName::Default, true), (named("shared"), true), (named("brand-new"), true)],
      ),
      ("[minimumReleaseAge]", vec![(CatalogName::Default, false), (named("shared"), false)]),
      ("[catalogMode]", vec![(CatalogName::Default, false), (named("shared"), false)]),
    ];
    for (delegation, expectations) in cases {
      let disk = delegating(delegation);
      for (name, owned) in expectations {
        assert_eq!(
          workspace(&disk).owns_catalog_via_config_dependency(&name),
          owned,
          "{delegation}: {name:?}"
        );
      }
    }
  }

  #[test]
  fn has_config_dependency_catalogs_is_true_only_when_a_config_dependency_owns_a_catalog() {
    for (delegation, expected) in [
      ("[catalog]", true),
      ("[catalogs.shared]", true),
      ("[catalogs]", true),
      ("[minimumReleaseAge]", false),
      ("[overrides]", false),
      ("[catalogMode]", false),
    ] {
      assert_eq!(
        workspace(&delegating(delegation)).has_config_dependency_catalogs(),
        expected,
        "{delegation}"
      );
    }
  }

  #[test]
  fn each_config_dependency_reports_whether_it_owns_catalogs_and_overrides() {
    for (delegation, catalogs, overrides) in [
      ("[catalog]", true, false),
      ("[catalogs.shared]", true, false),
      ("[catalogs]", true, false),
      ("[overrides]", false, true),
      ("[catalogs.shared, overrides]", true, true),
      ("[minimumReleaseAge]", false, false),
      ("[catalogMode]", false, false),
    ] {
      let disk = delegating(delegation);
      let reported: Vec<(String, bool, bool)> = workspace(&disk)
        .config_dependency_delegations()
        .into_iter()
        .map(|(name, left_out)| (name.to_string(), left_out.catalogs, left_out.overrides))
        .collect();
      assert_eq!(reported, vec![("@acme/policy".to_string(), catalogs, overrides)], "{delegation}");
    }
    let local = load_ok(&[
      ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalog, overrides]\n"),
      ("a.yaml", "catalog:\n  react: ^19.0.0\n"),
    ]);
    assert_eq!(workspace(&local).config_dependency_delegations().len(), 0);
  }
}

mod left_out_config_dependency_warnings {
  use super::*;

  const CATALOGS_ONLY: &str = "delegates catalogs to the config dependency @acme/policy; syncpack does not check or write them, and leaves out every dependency which uses one with catalog:";
  const OVERRIDES_ONLY: &str = "delegates overrides to the config dependency @acme/policy; syncpack does not check or write them";
  const BOTH: &str = "delegates catalogs and overrides to the config dependency @acme/policy; syncpack does not check or write them, and leaves out every dependency which uses one of its catalogs with catalog:";
  fn project(delegation: &str, config: &str) -> TestBuilder {
    project_with(
      &format!("configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': {delegation}\n"),
      "lint",
    )
    .with_config_dependency("@acme/policy", config)
  }

  async fn warnings_of(builder: TestBuilder) -> Vec<(String, String, String)> {
    let (ctx, _) = builder.try_run_with_updates().await.expect("the project loads");
    ctx
      .config_warnings
      .iter()
      .map(|warning| (warning.source.clone(), warning.key.clone(), warning.message.clone()))
      .collect()
  }

  async fn messages_of(builder: TestBuilder) -> Vec<String> {
    let warnings = warnings_of(builder).await;
    for (source, key, _) in &warnings {
      assert!(source.ends_with("pnpm-workspace.yaml"), "{source}");
      assert_eq!(key, "include");
    }
    warnings.into_iter().map(|(_, _, message)| message).collect()
  }

  #[tokio::test]
  async fn an_installed_config_dependency_which_owns_catalogs_is_warned_about_once() {
    let messages = messages_of(project("[catalogs.shared]", "catalogs:\n  shared:\n    react: ^19.0.0\n")).await;
    assert_eq!(messages, vec![CATALOGS_ONLY.to_string()]);
  }

  #[tokio::test]
  async fn an_installed_config_dependency_which_owns_overrides_is_warned_about_once() {
    let messages = messages_of(project("[overrides]", "overrides:\n  react: ^19.0.0\n")).await;
    assert_eq!(messages, vec![OVERRIDES_ONLY.to_string()]);
  }

  #[tokio::test]
  async fn a_config_dependency_which_owns_both_gets_one_warning_naming_both() {
    let config = "catalog:\n  react: ^19.0.0\noverrides:\n  react: ^19.0.0\n";
    let messages = messages_of(project("[catalog, overrides]", config)).await;
    assert_eq!(messages, vec![BOTH.to_string()]);
  }

  #[tokio::test]
  async fn a_config_dependency_which_owns_only_plain_settings_is_not_warned_about() {
    let messages = messages_of(project("[minimumReleaseAge]", "minimumReleaseAge: 1440\n")).await;
    assert!(messages.is_empty(), "{messages:?}");
  }
}

mod custom_type_warnings {
  use {super::*, crate::commands::update::render_warnings, serde_json::Value};

  const DEPRECATED: &str = "allowedDeprecatedVersions:\n  request: '*'\n";
  const PEER_RULES: &str = "peerDependencyRules:\n  allowedVersions:\n    react: '18'\n";
  const TRUSTED: &str = "\
.syncpackrc: customTypes.trusted reads allowedDeprecatedVersions, which the config dependency pol owns; syncpack does not check or write it";

  fn custom_type(path: &str) -> Value {
    json!({"strategy": "versionsByName", "path": path, "source": "PnpmWorkspace"})
  }

  /// A project whose config dependency `pol` is delegated, and holds, each of `delegated`
  fn builder(delegated: &[&str], custom_types: Value) -> TestBuilder {
    let config: String = delegated
      .iter()
      .map(|setting| {
        if *setting == "peerDependencyRules" {
          PEER_RULES
        } else {
          DEPRECATED
        }
      })
      .collect();
    project_with(
      &format!("configDependencies:\n  pol: 1.0.0\ninclude:\n  pol: [{}]\n", delegated.join(", ")),
      "lint",
    )
    .with_config_dependency("pol", &config)
    .with_config(json!({ "customTypes": custom_types }))
  }

  /// The warning lines `update` prints, whichever command loaded the project
  async fn lines_of(builder: TestBuilder) -> Vec<String> {
    let (ctx, _) = builder.try_run_with_updates().await.expect("the project loads");
    let mut lines: Vec<_> = render_warnings(&ctx.config_warnings).into_iter().map(|(_, line)| line).collect();
    lines.sort();
    lines
  }

  /// Only the lines about custom types
  async fn custom_type_lines_of(builder: TestBuilder) -> Vec<String> {
    lines_of(builder)
      .await
      .into_iter()
      .filter(|line| line.contains("customTypes."))
      .collect()
  }

  #[tokio::test]
  async fn a_custom_type_on_a_plain_setting_a_config_dependency_owns_is_warned_about() {
    let lines = custom_type_lines_of(builder(
      &["allowedDeprecatedVersions"],
      json!({"trusted": custom_type("allowedDeprecatedVersions")}),
    ))
    .await;
    assert_eq!(lines, [TRUSTED]);
  }

  #[tokio::test]
  async fn each_such_custom_type_gets_its_own_line() {
    let lines = custom_type_lines_of(builder(
      &["allowedDeprecatedVersions", "peerDependencyRules"],
      json!({
        "trusted": custom_type("allowedDeprecatedVersions"),
        "tolerated": custom_type("peerDependencyRules.allowedVersions"),
      }),
    ))
    .await;
    assert_eq!(
      lines,
      [
        ".syncpackrc: customTypes.tolerated reads peerDependencyRules, which the config dependency pol owns; syncpack does not check or write it",
        TRUSTED,
      ]
    );
  }

  #[tokio::test]
  async fn control_characters_in_the_custom_type_name_are_replaced() {
    let lines = custom_type_lines_of(builder(
      &["allowedDeprecatedVersions"],
      json!({"tru\u{1b}[31msted": custom_type("allowedDeprecatedVersions")}),
    ))
    .await;
    assert_eq!(
      lines,
      [
        ".syncpackrc: customTypes.tru?[31msted reads allowedDeprecatedVersions, which the config dependency pol owns; syncpack does not check or write it"
      ]
    );
  }

  #[tokio::test]
  async fn nothing_is_said_about_a_setting_the_root_or_an_included_file_owns_or_nobody_owns() {
    let local = |root: &str, files: &[(&str, &str)]| {
      let mut builder =
        project_with(root, "lint").with_config(json!({"customTypes": {"trusted": custom_type("allowedDeprecatedVersions")}}));
      for (path, contents) in files {
        builder = builder.with_text_file(path, contents);
      }
      builder
    };
    let included = local(
      "include:\n  ./sub/c.yaml: [allowedDeprecatedVersions]\n",
      &[("sub/c.yaml", "allowedDeprecatedVersions:\n  request: '*'\n")],
    );
    let in_the_root = local("allowedDeprecatedVersions:\n  request: '*'\n", &[]);
    let unowned = builder(
      &["peerDependencyRules"],
      json!({"trusted": custom_type("allowedDeprecatedVersions")}),
    );
    for (label, project) in [("included", included), ("root", in_the_root), ("another setting", unowned)] {
      let lines = lines_of(project).await;
      assert_eq!(lines, Vec::<String>::new(), "{label}");
    }
  }

  #[tokio::test]
  async fn a_custom_type_on_a_catalog_or_overrides_adds_nothing_to_the_existing_line() {
    for (delegated, path, setting) in [("catalog", "catalog", "catalog"), ("overrides", "overrides", "overrides")] {
      let project = project_with(
        &format!("configDependencies:\n  pol: 1.0.0\ninclude:\n  pol: [{delegated}]\n"),
        "lint",
      )
      .with_config_dependency("pol", &format!("{setting}:\n  react: ^19.0.0\n"))
      .with_config(json!({"customTypes": {"trusted": custom_type(path)}}));
      let lines = lines_of(project).await;
      assert_eq!(lines.len(), 1, "{delegated}: {lines:?}");
      assert!(lines[0].contains("delegates"), "{delegated}: {lines:?}");
    }
  }

  #[tokio::test]
  async fn a_custom_type_which_is_not_read_from_pnpm_workspace_yaml_is_not_warned_about() {
    let lines = lines_of(builder(
      &["allowedDeprecatedVersions"],
      json!({"trusted": {"strategy": "versionsByName", "path": "allowedDeprecatedVersions"}}),
    ))
    .await;
    assert_eq!(lines, Vec::<String>::new());
  }
}

// -- flow-style placeholders, merge keys and root parse errors --------------

#[test]
fn an_included_local_file_in_flow_style_may_contain_placeholders() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "include: {./config/shared.yaml: [shamefullyHoist, modulesDir]}\n",
    ),
    ("config/shared.yaml", "{shamefullyHoist: true, modulesDir: ${NM}/node_modules}\n"),
  ]);
  assert_eq!(owner(&disk, "shamefullyHoist"), Some(PnpmFileId::Local(0)));
  assert_eq!(owner(&disk, "modulesDir"), Some(PnpmFileId::Local(0)));
}

#[test]
fn a_flow_style_root_with_placeholders_and_include_loads() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "{include: {./config/shared.yaml: [shamefullyHoist, modulesDir]}, userAgent: agent/${MISSING}}\n",
    ),
    ("config/shared.yaml", "{shamefullyHoist: true, modulesDir: ${NM}/node_modules}\n"),
  ]);
  assert_eq!(owner(&disk, "shamefullyHoist"), Some(PnpmFileId::Local(0)));
}

#[test]
fn a_config_dependency_entry_in_flow_style_may_contain_placeholders() {
  let disk = load_ok(&[
    (
      "pnpm-workspace.yaml",
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalog]\n",
    ),
    (POLICY_MANIFEST, r#"{"name":"@acme/policy","pnpm":{"config":"./config.yaml"}}"#),
    (POLICY_CONFIG, "{catalog: {react: ${REACT_VERSION}}}\n"),
  ]);
  assert_eq!(owner(&disk, "catalog"), Some(PnpmFileId::ConfigDep(0)));
}

#[test]
fn an_include_reached_through_a_merge_key_in_the_root_is_applied() {
  let error = load_error(&[
    (
      "pnpm-workspace.yaml",
      "base: &b\n  include:\n    ./l.yaml: [nodeLinker]\n<<: *b\nnodeLinker: hoisted\n",
    ),
    ("l.yaml", "nodeLinker: isolated\n"),
  ]);
  assert!(matches!(error, PnpmWorkspaceError::DuplicateSetting { .. }), "{error:?}");
  assert_eq!(error.code(), DUPLICATE);
  assert!(error.to_string().contains("nodeLinker"));
}

#[test]
fn a_root_which_cannot_be_parsed_is_not_called_an_included_file() {
  let error = load_error(&[("pnpm-workspace.yaml", "include: {}\ncatalogs: [react]\n")]);
  assert!(matches!(error, PnpmWorkspaceError::ParseRoot { .. }), "{error:?}");
  assert_eq!(error.code(), INVALID_INCLUDE);
  let message = error.to_string();
  assert!(message.contains("pnpm-workspace.yaml"), "{message}");
  assert!(!message.contains("included file"), "{message}");
}

// -- writing ----------------------------------------------------------------

mod writing {
  use {
    super::*,
    crate::{
      catalog_name::CatalogName,
      disk::{PendingYamlOp, insert_catalog_definition},
      specifier::Specifier,
    },
  };

  fn project() -> MockDiskIo {
    mock(&[
      (
        "pnpm-workspace.yaml",
        "configDependencies:\n  '@acme/policy': 1.0.0\ninclude:\n  '@acme/policy': [minimumReleaseAge]\n  ./a.yaml: [catalog]\n  ./b.yaml: [catalogs.legacy]\nnodeLinker: hoisted\n",
      ),
      ("a.yaml", "catalog:\n  react: ^19.0.0\n"),
      ("b.yaml", "catalogs:\n  legacy:\n    react: ^16.0.0\n"),
      (POLICY_MANIFEST, r#"{"name":"@acme/policy","pnpm":{"config":"config.yaml"}}"#),
      (POLICY_CONFIG, "minimumReleaseAge: 1440\n"),
    ])
  }

  fn dirty(disk: &mut Disk, id: PnpmFileId) {
    let file = disk
      .pnpm_workspace
      .as_mut()
      .and_then(|workspace| workspace.file_mut(id))
      .unwrap_or_else(|| panic!("{id:?} is writable"));
    insert_catalog_definition(file, &CatalogName::Default, "vue", &Specifier::new("^3.0.0"));
    assert!(file.dirty);
  }

  fn written(io: &MockDiskIo, relative: &str) -> Option<String> {
    io.written_text(&path(relative))
  }

  #[test]
  fn every_dirty_file_is_written_and_clean_or_config_dependency_files_are_not() {
    let io = project();
    let mut disk = load(&io).expect("loads");
    dirty(&mut disk, PnpmFileId::Local(1));
    dirty(&mut disk, PnpmFileId::Local(0));
    disk.write_dirty(&io, None).expect("writes");
    assert_eq!(
      written(&io, "a.yaml").as_deref(),
      Some("catalog:\n  react: ^19.0.0\n  vue: ^3.0.0\n")
    );
    assert!(written(&io, "b.yaml").is_some());
    assert!(written(&io, "pnpm-workspace.yaml").is_none(), "a clean root is not written");
    assert!(written(&io, POLICY_CONFIG).is_none());
    assert!(!workspace(&disk).file(PnpmFileId::Local(0)).unwrap().dirty, "flag reset");
    dirty(&mut disk, PnpmFileId::Root);
    disk.write_dirty(&io, None).expect("writes");
    assert!(written(&io, "pnpm-workspace.yaml").is_some());
    assert!(written(&io, POLICY_CONFIG).is_none(), "a config dependency is never written");
  }

  #[test]
  fn a_config_dependency_file_cannot_be_borrowed_to_write() {
    let io = project();
    let mut disk = load(&io).expect("loads");
    let workspace = disk.pnpm_workspace.as_mut().expect("loaded");
    assert!(workspace.file(PnpmFileId::ConfigDep(0)).is_some(), "it is installed and readable");
    assert!(workspace.file_mut(PnpmFileId::ConfigDep(0)).is_none());
    assert!(workspace.file_mut(PnpmFileId::ConfigDep(7)).is_none());
    assert!(workspace.file_mut(PnpmFileId::Local(9)).is_none());
    assert!(workspace.file_mut(PnpmFileId::Root).is_some());
  }

  #[test]
  fn writable_files_are_the_root_and_the_local_files() {
    let io = project();
    let mut disk = load(&io).expect("loads");
    let paths: Vec<PathBuf> = disk
      .pnpm_workspace
      .as_mut()
      .expect("loaded")
      .writable_files_mut()
      .map(|file| file.filepath.clone())
      .collect();
    assert_eq!(paths, vec![path("pnpm-workspace.yaml"), path("a.yaml"), path("b.yaml")]);
  }

  #[test]
  fn a_file_which_cannot_be_rendered_stops_package_json_files_being_written() {
    let mut io = project();
    io.add_json("package.json", &json!({"name": "root", "version": "0.0.0"}));
    let mut disk = load(&io).expect("loads");
    disk.package_json_files[0].dirty = true;
    dirty(&mut disk, PnpmFileId::Local(1));
    let file = disk.pnpm_workspace.as_mut().unwrap().file_mut(PnpmFileId::Local(1)).unwrap();
    file.patches.push(PendingYamlOp::Replace {
      segments: vec!["catalogs".to_string(), "missing".to_string()],
      value: yaml_serde::Value::String("^1.0.0".to_string()),
    });
    let errors = disk.write_dirty(&io, None).expect_err("render fails");
    assert!(
      format!("{errors:?}").contains("b.yaml"),
      "the error names the file which failed: {errors:?}"
    );
    assert!(written(&io, "package.json").is_none(), "package.json files are left alone");
  }
}

// -- which file owns a catalog ------------------------------------------------

fn catalog_owner(disk: &Disk, name: &CatalogName) -> PnpmFileId {
  workspace(disk).catalog_owner(name)
}

fn named(name: &str) -> CatalogName {
  CatalogName::Named(name.to_string())
}

#[test]
fn a_catalog_with_an_empty_name_is_owned_by_the_included_file_which_defines_it() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./c.yaml: \"*\"\n"),
    ("c.yaml", "catalogs:\n  \"\":\n    react: ^18.0.0\n  ok:\n    react: ^17.0.0\n"),
  ]);
  assert_eq!(catalog_owner(&disk, &named("")), PnpmFileId::Local(0));
  assert_eq!(catalog_owner(&disk, &named("ok")), PnpmFileId::Local(0));
}

#[test]
fn a_catalog_nobody_owns_belongs_to_the_root() {
  let disk = load_ok(&[
    ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalogs.react18]\n"),
    ("a.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n"),
  ]);
  assert_eq!(catalog_owner(&disk, &CatalogName::Default), PnpmFileId::Root);
  assert_eq!(catalog_owner(&disk, &named("brand-new")), PnpmFileId::Root);
}

mod owner_of_path {
  use super::*;

  fn owner_of(files: &[(&str, &str)], pointer: &str) -> PnpmFileId {
    workspace(&load_ok(files)).owner_of_path(pointer)
  }

  #[test]
  fn the_root_owns_every_path_when_there_is_no_include() {
    let files = [("pnpm-workspace.yaml", "nodeLinker: hoisted\n")];
    for pointer in ["/nodeLinker", "/catalog", "/catalogs/react18", "/overrides/rules"] {
      assert_eq!(owner_of(&files, pointer), PnpmFileId::Root, "{pointer}");
    }
  }

  #[test]
  fn a_path_belongs_to_the_included_file_which_is_delegated_its_first_segment() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./sub/a.yaml: [peerDependencyRules]\n"),
      ("sub/a.yaml", "peerDependencyRules:\n  allowedVersions:\n    react: '18'\n"),
    ];
    assert_eq!(owner_of(&files, "/peerDependencyRules"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/peerDependencyRules/allowedVersions"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/nodeLinker"), PnpmFileId::Root);
  }

  #[test]
  fn a_file_delegated_everything_owns_the_paths_it_defines() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
      ("a.yaml", "nodeLinker: hoisted\ncatalogs:\n  react18:\n    react: ^18.0.0\n"),
    ];
    assert_eq!(owner_of(&files, "/nodeLinker"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/catalogs/react18"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/catalogs/react17"), PnpmFileId::Root);
  }

  #[test]
  fn a_catalog_path_belongs_to_the_owner_of_that_catalog() {
    let files = [
      (
        "pnpm-workspace.yaml",
        "include:\n  ./a.yaml: [catalogs.react18]\n  ./b.yaml: [catalog]\n",
      ),
      ("a.yaml", "catalogs:\n  react18:\n    react: ^18.0.0\n"),
      ("b.yaml", "catalog:\n  react: ^19.0.0\n"),
    ];
    assert_eq!(owner_of(&files, "/catalogs/react18"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/catalogs/react17"), PnpmFileId::Root);
    assert_eq!(owner_of(&files, "/catalog"), PnpmFileId::Local(1));
    assert_eq!(owner_of(&files, "/catalog/entries"), PnpmFileId::Local(1));
    assert_eq!(owner_of(&files, "/catalogs/default"), PnpmFileId::Local(1));
  }

  #[test]
  fn an_escaped_catalog_name_in_a_pointer_belongs_to_the_owner_of_the_unescaped_catalog() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [catalogs.a/b]\n"),
      ("a.yaml", "catalogs:\n  a/b:\n    react: ^18.0.0\n"),
    ];
    assert_eq!(owner_of(&files, "/catalogs/a~1b"), PnpmFileId::Local(0));
    assert_eq!(owner_of(&files, "/catalogs/a~1b/react"), PnpmFileId::Local(0));
  }

  #[test]
  fn a_catalog_with_an_empty_name_belongs_to_the_file_which_defines_it() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./c.yaml: \"*\"\n"),
      ("c.yaml", "catalogs:\n  \"\":\n    react: ^18.0.0\n"),
    ];
    assert_eq!(owner_of(&files, "/catalogs/"), PnpmFileId::Local(0));
  }

  #[test]
  fn a_legacy_spelling_belongs_to_the_owner_of_the_current_name() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [httpsProxy]\n"),
      ("a.yaml", "httpsProxy: http://proxy\n"),
    ];
    assert_eq!(owner_of(&files, "/proxy"), PnpmFileId::Local(0));
  }

  #[test]
  fn a_path_belongs_to_the_config_dependency_which_is_delegated_it() {
    let files = [
      (
        "pnpm-workspace.yaml",
        "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [allowedDeprecatedVersions]\n",
      ),
      (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
      (POLICY_CONFIG, "allowedDeprecatedVersions:\n  request: '*'\n"),
    ];
    assert_eq!(owner_of(&files, "/allowedDeprecatedVersions"), PnpmFileId::ConfigDep(0));
  }

  #[test]
  fn an_empty_pointer_belongs_to_the_root() {
    let files = [
      ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
      ("a.yaml", "nodeLinker: hoisted\n"),
    ];
    assert_eq!(owner_of(&files, ""), PnpmFileId::Root);
    assert_eq!(owner_of(&files, "/"), PnpmFileId::Root);
  }

  #[test]
  fn the_root_owns_overrides_when_only_the_unused_option_is_delegated() {
    assert_eq!(
      owner_of(
        &[
          (
            "pnpm-workspace.yaml",
            "include:\n  ./sub/warn.yaml: [overrides.unused]\noverrides:\n  react: ^19.0.0\n"
          ),
          ("sub/warn.yaml", "warnUnusedOverrides: false\n"),
        ],
        "/overrides"
      ),
      PnpmFileId::Root
    );
  }

  #[test]
  fn rules_defined_in_a_file_delegated_only_the_unused_option_are_rejected() {
    let error = load_error(&[
      ("pnpm-workspace.yaml", "include:\n  ./sub/ov.yaml: [overrides.unused]\n"),
      ("sub/ov.yaml", "overrides:\n  rules:\n    react: ^19.0.0\n"),
    ]);
    assert!(matches!(error, PnpmWorkspaceError::SettingNotDelegated { .. }), "{error:?}");
  }
}

mod packages_owner {
  use super::*;

  fn packages_owner(files: &[(&str, &str)]) -> PnpmFileId {
    workspace(&load_ok(files)).packages_owner()
  }

  #[test]
  fn an_included_file_owns_packages_when_it_is_delegated_them_or_everything() {
    assert_eq!(
      packages_owner(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "packages:\n  - 'libs/*'\n"),
      ]),
      PnpmFileId::Local(0)
    );
    assert_eq!(
      packages_owner(&[
        ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [nodeLinker]\n  ./ws.yaml: '*'\n"),
        ("a.yaml", "nodeLinker: hoisted\n"),
        ("ws.yaml", "packages:\n  - 'libs/*'\n"),
      ]),
      PnpmFileId::Local(1)
    );
  }
}

mod source_globs {
  use super::*;

  fn source_globs(files: &[(&str, &str)]) -> Option<Vec<String>> {
    workspace(&load_ok(files)).source_globs()
  }

  fn strings(globs: &[&str]) -> Option<Vec<String>> {
    Some(globs.iter().map(|glob| glob.to_string()).collect())
  }

  #[test]
  fn the_root_packages_are_read_when_there_is_no_include() {
    assert_eq!(
      source_globs(&[("pnpm-workspace.yaml", "packages:\n  - 'libs/*'\n  - '!libs/skip'\n")]),
      strings(&["libs/*", "!libs/skip"])
    );
  }

  #[test]
  fn packages_of_a_file_beside_the_root_are_unchanged() {
    assert_eq!(
      source_globs(&[
        ("pnpm-workspace.yaml", "include:\n  ./ws.yaml: [packages]\n"),
        ("ws.yaml", "packages:\n  - 'libs/*'\n"),
      ]),
      strings(&["libs/*"])
    );
  }

  #[test]
  fn packages_of_a_file_in_a_subfolder_are_rebased_to_the_root() {
    assert_eq!(
      source_globs(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "packages:\n  - 'libs/*'\n  - '!../packages/skip'\n"),
      ]),
      strings(&["config/libs/*", "!packages/skip"])
    );
  }

  #[test]
  fn an_absolute_glob_is_kept_as_written() {
    assert_eq!(
      source_globs(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: '*'\n"),
        ("config/ws.yaml", "packages:\n  - '/abs/libs/*'\n  - 'libs/*'\n"),
      ]),
      strings(&["/abs/libs/*", "config/libs/*"])
    );
  }

  #[test]
  fn an_owner_without_packages_has_no_globs() {
    assert_eq!(
      source_globs(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "# no packages here\n"),
      ]),
      None
    );
  }
}

mod setting {
  use super::*;

  /// The path of the file and the value `setting` gives for `name`
  fn setting(files: &[(&str, &str)], name: &str) -> Option<(PathBuf, yaml_serde::Value)> {
    let disk = load_ok(files);
    workspace(&disk)
      .setting(name)
      .map(|(file, value)| (file.filepath.clone(), value.clone()))
  }

  fn number(minutes: u64) -> yaml_serde::Value {
    yaml_serde::Value::Number(minutes.into())
  }

  #[test]
  fn the_root_owns_a_setting_when_there_is_no_include() {
    assert_eq!(
      setting(&[("pnpm-workspace.yaml", "minimumReleaseAge: 60\n")], "minimumReleaseAge"),
      Some((path("pnpm-workspace.yaml"), number(60)))
    );
  }

  #[test]
  fn the_root_owns_a_setting_which_the_include_does_not_delegate() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [nodeLinker]\nminimumReleaseAge: 60\n"),
          ("a.yaml", "nodeLinker: hoisted\n"),
        ],
        "minimumReleaseAge"
      ),
      Some((path("pnpm-workspace.yaml"), number(60)))
    );
  }

  #[test]
  fn an_included_file_owns_a_setting_it_is_delegated() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [minimumReleaseAge]\n"),
          ("a.yaml", "minimumReleaseAge: 90\n"),
        ],
        "minimumReleaseAge"
      ),
      Some((path("a.yaml"), number(90)))
    );
  }

  #[test]
  fn an_included_file_delegated_everything_owns_the_settings_it_sets() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./a.yaml: '*'\n"),
          ("a.yaml", "minimumReleaseAge: 90\n"),
        ],
        "minimumReleaseAge"
      ),
      Some((path("a.yaml"), number(90)))
    );
  }

  #[test]
  fn an_included_file_in_a_subfolder_owns_a_setting_it_is_delegated() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [registry]\n"),
          ("config/ws.yaml", "registry: https://sub.example/\n"),
        ],
        "registry"
      ),
      Some((
        path("config/ws.yaml"),
        yaml_serde::Value::String("https://sub.example/".to_string())
      ))
    );
  }

  #[test]
  fn an_installed_config_dependency_owns_a_setting_it_is_delegated() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", POLICY_ROOT),
          (POLICY_MANIFEST, r#"{"name":"@acme/policy","pnpm":{"config":"./config.yaml"}}"#),
          (POLICY_CONFIG, "minimumReleaseAge: 1440\n"),
        ],
        "minimumReleaseAge"
      ),
      Some((path(POLICY_CONFIG), number(1440)))
    );
  }

  #[test]
  fn a_null_setting_is_absent() {
    assert_eq!(
      setting(&[("pnpm-workspace.yaml", "minimumReleaseAge: null\n")], "minimumReleaseAge"),
      None
    );
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [minimumReleaseAge]\n"),
          ("a.yaml", "minimumReleaseAge:\n"),
        ],
        "minimumReleaseAge"
      ),
      None
    );
  }

  #[test]
  fn an_owner_which_omits_the_setting_gives_none() {
    assert_eq!(
      setting(
        &[
          ("pnpm-workspace.yaml", "include:\n  ./a.yaml: [minimumReleaseAge]\n"),
          ("a.yaml", "# no settings\n"),
        ],
        "minimumReleaseAge"
      ),
      None
    );
  }

  #[test]
  fn a_setting_nobody_sets_is_absent() {
    assert_eq!(setting(&[("pnpm-workspace.yaml", "packages: ['a']\n")], "registry"), None);
  }
}

/// Paths in a file included from another directory are read from the root of
/// the workspace and written back relative to the file.
mod rebased_paths {
  use super::*;

  const FILES: &[(&str, &str)] = &[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./config/ov.yaml: [overrides]\n  ./cat.yaml: [catalog]\ncatalogs:\n  shared:\n    r: link:./vendor/r\n",
    ),
    ("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n"),
    ("cat.yaml", "catalog:\n  y: link:./vendor/y\n"),
  ];

  fn view(id: PnpmFileId) -> serde_json::Value {
    workspace(&load_ok(FILES)).view_in_root_terms(id).expect("the file is loaded")
  }

  #[test]
  fn a_file_in_another_directory_is_viewed_from_the_root() {
    assert_eq!(view(PnpmFileId::Local(0)), json!({"overrides": {"x": "link:vendor/x"}}));
  }

  #[test]
  fn the_root_and_a_file_in_the_root_directory_are_viewed_as_written() {
    assert_eq!(view(PnpmFileId::Local(1)), json!({"catalog": {"y": "link:./vendor/y"}}));
    assert_eq!(view(PnpmFileId::Root)["catalogs"]["shared"]["r"], "link:./vendor/r");
  }

  #[test]
  fn a_config_dependency_is_viewed_as_written() {
    let disk = load_ok(&[
      ("pnpm-workspace.yaml", POLICY_ROOT),
      (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
      (POLICY_CONFIG, "catalogs:\n  shared:\n    r: link:../vendor/r\n"),
    ]);
    let view = workspace(&disk)
      .view_in_root_terms(PnpmFileId::ConfigDep(0))
      .expect("the config entry is loaded");
    assert_eq!(view["catalogs"]["shared"]["r"], "link:../vendor/r");
  }

  #[test]
  fn a_specifier_is_written_as_the_file_it_goes_in_reads_it() {
    let disk = load_ok(FILES);
    let workspace = workspace(&disk);
    for (id, section, specifier, expected) in [
      (PnpmFileId::Local(0), "overrides", "link:vendor/x", "link:../vendor/x"),
      (PnpmFileId::Local(0), "overrides", "workspace:./p", "workspace:../p"),
      (PnpmFileId::Local(0), "overrides", "^1.0.0", "^1.0.0"),
      (PnpmFileId::Local(0), "catalog", "workspace:./p", "workspace:./p"),
      (PnpmFileId::Local(1), "catalog", "link:./vendor/y", "link:./vendor/y"),
      (PnpmFileId::Root, "catalogs", "link:vendor/r", "link:vendor/r"),
    ] {
      assert_eq!(
        workspace.specifier_as_written(id, section, specifier),
        expected,
        "{id:?} {section} {specifier}"
      );
    }
  }
}

mod reads_in_root_terms {
  use super::*;

  const FILES: &[(&str, &str)] = &[
    (
      "pnpm-workspace.yaml",
      "include:\n  ./config/c.yaml: [catalog, catalogs.alpha, overrides, peerDependencyRules, patchedDependencies]\n  ./d.yaml: [catalogs.beta]\n",
    ),
    ("config/c.yaml", "catalog:\n  a: 1.0.0\ncatalogs:\n  alpha:\n    c: 1.0.0\n"),
    ("d.yaml", "catalogs:\n  beta:\n    b: 1.0.0\n"),
  ];

  #[test]
  fn a_file_in_another_directory_is_read_in_root_terms_for_catalogs_and_overrides() {
    let disk = load_ok(FILES);
    for section in ["catalog", "catalogs", "overrides"] {
      assert!(workspace(&disk).reads_in_root_terms(PnpmFileId::Local(0), section), "{section}");
    }
  }

  #[test]
  fn the_root_and_a_file_in_the_root_directory_are_read_as_written() {
    let disk = load_ok(FILES);
    for section in ["catalog", "catalogs", "overrides"] {
      assert!(!workspace(&disk).reads_in_root_terms(PnpmFileId::Root, section), "root {section}");
      assert!(
        !workspace(&disk).reads_in_root_terms(PnpmFileId::Local(1), section),
        "root dir {section}"
      );
    }
  }

  #[test]
  fn a_config_dependency_is_read_as_written() {
    let disk = load_ok(&[
      ("pnpm-workspace.yaml", POLICY_ROOT),
      (POLICY_MANIFEST, r#"{"pnpm":{"config":"./config.yaml"}}"#),
      (POLICY_CONFIG, "catalogs:\n  shared:\n    r: link:../vendor/r\n"),
    ]);
    for section in ["catalog", "catalogs", "overrides"] {
      assert!(
        !workspace(&disk).reads_in_root_terms(PnpmFileId::ConfigDep(0), section),
        "{section}"
      );
    }
  }
}
