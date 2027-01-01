use crate::source_patterns::{get_source_patterns, normalise_pattern};

#[test]
fn normalizes_patterns() {
  // As in node-glob, a backslash escapes the character after it, so is not
  // a path separator
  let backslashes = [
    ("packages/x\\[1\\]", "packages/x\\[1\\]/package.json"),
    ("projects\\apps\\*", "projects\\apps\\*/package.json"),
    (".\\packages\\a", ".\\packages\\a/package.json"),
    ("!projects\\apps\\*", "!projects\\apps\\*/package.json"),
  ];
  let forward_slashes = [
    ("projects/apps/*", "projects/apps/*/package.json"),
    ("packages/*", "packages/*/package.json"),
  ];
  let forward_slashes_with_package_json = [
    ("apps/*/package.json", "apps/*/package.json"),
    ("packages/*/package.json", "packages/*/package.json"),
  ];
  let bare_package_json = [("package.json", "/package.json")];
  let relative_and_trailing = [
    (".", "/package.json"),
    ("./", "/package.json"),
    ("./packages/*", "packages/*/package.json"),
    ("packages/*/", "packages/*/package.json"),
    ("!./packages/a/", "!packages/a/package.json"),
  ];
  let glob_patterns = [
    ("**/*/package.json", "**/*/package.json"),
    ("src/**/tests", "src/**/tests/package.json"),
    ("packages/{a,b}", "packages/{a,b}/package.json"),
  ];
  let negated_globs = [
    ("!apps/test2", "!apps/test2/package.json"),
    ("!packages/*", "!packages/*/package.json"),
    ("!apps/test2/package.json", "!apps/test2/package.json"),
  ];
  let non_standard_manifest_names = [
    ("packages/*/package.public.json", "packages/*/package.public.json"),
    ("packages/*/package.private.json", "packages/*/package.private.json"),
    ("packages/foo/manifest.json", "packages/foo/manifest.json"),
    ("package.public.json", "/package.public.json"),
    ("packages/*/*.json", "packages/*/*.json"),
    ("!packages/foo/package.public.json", "!packages/foo/package.public.json"),
    ("!packages/*/*.json", "!packages/*/*.json"),
  ];

  let cases = backslashes
    .iter()
    .chain(forward_slashes.iter())
    .chain(forward_slashes_with_package_json.iter())
    .chain(bare_package_json.iter())
    .chain(relative_and_trailing.iter())
    .chain(glob_patterns.iter())
    .chain(negated_globs.iter())
    .chain(non_standard_manifest_names.iter());

  for (input, expected) in cases {
    let result = normalise_pattern(input.to_string());
    assert_eq!(result, *expected, "normalize_pattern({input:?}) should return {expected:?}");
  }
}

mod source_mode {
  use {
    super::get_source_patterns,
    crate::{
      context::Config,
      disk::{Disk, File, PackageManager, detect_formatting},
      rcfile::{RawRcfile, Rcfile, SourceMode},
      test::mock,
    },
    serde_json::{Value, json},
    std::path::PathBuf,
  };

  fn empty_disk() -> Disk {
    Disk {
      cwd: PathBuf::from("/test"),
      lerna_json: None,
      package_json_files: vec![],
      package_json_root_idx: None,
      package_manager: None,
      pnpm_workspace: None,
      yarn_flavour: None,
      yarnrc: None,
    }
  }

  fn disk_with_root(root: Value) -> Disk {
    let raw = serde_json::to_string_pretty(&root).unwrap();
    let file = File {
      filepath: PathBuf::from("/test/package.json"),
      formatting: detect_formatting(&raw),
      contents: root,
      dirty: false,
    };
    Disk {
      cwd: PathBuf::from("/test"),
      lerna_json: None,
      package_json_files: vec![file],
      package_json_root_idx: Some(0),
      package_manager: None,
      pnpm_workspace: None,
      yarn_flavour: None,
      yarnrc: None,
    }
  }

  fn disk_with_npm_workspaces(patterns: &[&str]) -> Disk {
    let ws: Vec<Value> = patterns.iter().map(|s| json!(s)).collect();
    disk_with_root(json!({ "name": "root", "workspaces": ws }))
  }

  fn disk_with_pnpm(patterns: &[&str]) -> Disk {
    let lines: Vec<String> = patterns.iter().map(|p| format!("  - \"{p}\"")).collect();
    let yaml = format!("packages:\n{}\n", lines.join("\n"));
    let mut disk = empty_disk();
    disk.package_manager = Some(PackageManager::Pnpm);
    disk.pnpm_workspace = Some(crate::disk::PnpmWorkspace::from_root(mock::pnpm_yaml_file_from_str(&yaml)));
    disk
  }

  fn disk_with_lerna(patterns: &[&str]) -> Disk {
    let packages: Vec<Value> = patterns.iter().map(|s| json!(s)).collect();
    let contents = json!({ "packages": packages });
    let raw = serde_json::to_string_pretty(&contents).unwrap();
    let file = File {
      filepath: PathBuf::from("/test/lerna.json"),
      formatting: detect_formatting(&raw),
      contents,
      dirty: false,
    };
    let mut disk = empty_disk();
    disk.lerna_json = Some(file);
    disk
  }

  fn config_with(rcfile_json: Value, cli_source: &[&str], cli_mode: Option<SourceMode>) -> Config {
    let raw: RawRcfile = serde_json::from_value(rcfile_json).unwrap();
    let rcfile: Rcfile = raw.try_into().unwrap();
    let mut cli = mock::cli();
    cli.source_patterns = cli_source.iter().map(|s| s.to_string()).collect();
    cli.source_mode = cli_mode;
    Config { cli, rcfile }
  }

  // ----- replace mode (default) is unchanged ---------------------------------

  #[test]
  fn replace_with_cli_returns_only_cli() {
    let config = config_with(json!({}), &["custom/*"], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(get_source_patterns(&config, &disk), vec!["custom/*/package.json"]);
  }

  #[test]
  fn replace_with_rcfile_source_only_returns_rcfile() {
    let config = config_with(json!({ "source": ["custom/*"] }), &[], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(get_source_patterns(&config, &disk), vec!["custom/*/package.json"]);
  }

  #[test]
  fn replace_with_no_user_input_uses_discovered() {
    let config = config_with(json!({}), &[], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json"],
    );
  }

  // ----- extend mode merges user patterns onto discovered --------------------

  #[test]
  fn extend_via_rcfile_appends_to_npm_discovered() {
    let config = config_with(json!({ "sourceMode": "extend", "source": ["custom/extra"] }), &[], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json", "custom/extra/package.json"],
    );
  }

  #[test]
  fn extend_via_rcfile_appends_to_pnpm_discovered() {
    let config = config_with(json!({ "sourceMode": "extend", "source": ["custom/extra"] }), &[], None);
    let disk = disk_with_pnpm(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json", "custom/extra/package.json"],
    );
  }

  #[test]
  fn extend_via_rcfile_appends_to_lerna_discovered() {
    let config = config_with(json!({ "sourceMode": "extend", "source": ["custom/extra"] }), &[], None);
    let disk = disk_with_lerna(&["legacy/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["legacy/*/package.json", "/package.json", "custom/extra/package.json"],
    );
  }

  #[test]
  fn extend_cli_overrides_rcfile_inside_user_slice() {
    let config = config_with(json!({ "sourceMode": "extend", "source": ["from-rcfile"] }), &["from-cli"], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json", "from-cli/package.json"],
    );
  }

  #[test]
  fn extend_with_no_user_patterns_equals_discovered() {
    let config = config_with(json!({ "sourceMode": "extend" }), &[], None);
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json"],
    );
  }

  #[test]
  fn extend_with_user_patterns_but_no_discovery_returns_only_user() {
    let config = config_with(json!({ "sourceMode": "extend", "source": ["custom/extra"] }), &[], None);
    let disk = empty_disk();
    assert_eq!(get_source_patterns(&config, &disk), vec!["custom/extra/package.json"]);
  }

  #[test]
  fn extend_with_nothing_falls_back_to_defaults() {
    let config = config_with(json!({ "sourceMode": "extend" }), &[], None);
    let disk = empty_disk();
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["/package.json", "packages/*/package.json"],
    );
  }

  // ----- CLI sourceMode overrides rcfile sourceMode --------------------------

  #[test]
  fn cli_extend_overrides_rcfile_replace() {
    let config = config_with(
      json!({ "sourceMode": "replace", "source": ["from-rcfile"] }),
      &["from-cli"],
      Some(SourceMode::Extend),
    );
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["packages/*/package.json", "/package.json", "from-cli/package.json"],
    );
  }

  #[test]
  fn cli_replace_overrides_rcfile_extend() {
    let config = config_with(
      json!({ "sourceMode": "extend", "source": ["from-rcfile"] }),
      &["from-cli"],
      Some(SourceMode::Replace),
    );
    let disk = disk_with_npm_workspaces(&["packages/*"]);
    assert_eq!(get_source_patterns(&config, &disk), vec!["from-cli/package.json"]);
  }

  // ----- discovery reads the detected package manager's own file -------------

  #[test]
  fn pnpm_reads_pnpm_workspace_yaml_and_not_workspaces() {
    let config = config_with(json!({}), &[], None);
    let mut disk = disk_with_pnpm(&["apps/*"]);
    let with_workspaces = disk_with_npm_workspaces(&["packages/*"]);
    disk.package_json_files = with_workspaces.package_json_files;
    disk.package_json_root_idx = with_workspaces.package_json_root_idx;
    assert_eq!(get_source_patterns(&config, &disk), vec!["apps/*/package.json", "/package.json"]);
    disk.pnpm_workspace = Some(crate::disk::PnpmWorkspace::from_root(mock::pnpm_yaml_file_from_str(
      "catalog:\n  zoo: 1.0.0\n",
    )));
    assert_eq!(
      get_source_patterns(&config, &disk),
      vec!["/package.json", "packages/*/package.json"],
      "pnpm ignores `workspaces`, so a pnpm-workspace.yaml without `packages` falls back to the defaults",
    );
  }

  #[test]
  fn every_other_package_manager_reads_workspaces() {
    let config = config_with(json!({}), &[], None);
    for package_manager in [
      Some(PackageManager::Npm),
      Some(PackageManager::Yarn),
      Some(PackageManager::Bun),
      Some(PackageManager::Unknown),
      None,
    ] {
      let mut disk = disk_with_npm_workspaces(&["packages/*"]);
      disk.package_manager = package_manager;
      assert_eq!(
        get_source_patterns(&config, &disk),
        vec!["packages/*/package.json", "/package.json"],
        "{package_manager:?}",
      );
    }
  }
}

/// Which files are read when `--source` is given on the command line
mod source_flag {
  use {
    crate::{
      instance::{InstanceState, ValidInstance::*},
      test::{
        builder::TestBuilder,
        expect::{ExpectedInstance, expect},
      },
    },
    serde_json::json,
  };

  #[tokio::test]
  async fn only_its_packages_are_read_whatever_the_config_and_workspaces_name() {
    let ctx = TestBuilder::new()
      .with_text_file(
        "package.json",
        r#"{"name":"root","version":"0.0.0","workspaces":["apps/*","libs/*"]}"#,
      )
      .with_manifest_at(
        "apps/a/package.json",
        json!({ "name": "a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      )
      .with_manifest_at(
        "libs/b/package.json",
        json!({ "name": "b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
      )
      .with_config(json!({ "source": ["apps/*/package.json"] }))
      .with_flag("--source")
      .with_flag("libs/*/package.json")
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "b",
        id: "b in /version of b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// Source patterns of a workspace whose `packages` setting lives in a file
/// pulled in through pnpm-workspace.yaml `include`
mod pnpm_include {
  use {
    super::get_source_patterns,
    crate::{
      disk::Disk,
      test::{mock, mock_disk::MockDiskIo},
    },
    serde_json::json,
  };

  const DEFAULTS: [&str; 2] = ["/package.json", "packages/*/package.json"];

  fn patterns(files: &[(&str, &str)]) -> Vec<String> {
    let mut io = MockDiskIo::new();
    for (path, contents) in files {
      io.add_file(path, contents.to_string());
    }
    let disk = Disk::from_workspace(&io, io.root()).expect("the workspace loads");
    get_source_patterns(&mock::config_from_mock(json!({})), &disk)
  }

  #[test]
  fn packages_of_an_included_file_in_a_subfolder_are_rebased_to_the_root() {
    assert_eq!(
      patterns(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "packages:\n  - 'libs/*'\n  - '!../packages/skip'\n"),
      ]),
      ["config/libs/*/package.json", "!packages/skip/package.json", "/package.json"]
    );
  }

  #[test]
  fn an_owner_without_packages_falls_back_to_the_defaults() {
    assert_eq!(
      patterns(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "# no packages here\n"),
      ]),
      DEFAULTS
    );
  }

  #[test]
  fn an_owner_with_empty_packages_reads_only_the_root_package() {
    let root_only = patterns(&[("pnpm-workspace.yaml", "packages: []\n")]);
    assert_eq!(root_only, ["/package.json"]);
    assert_eq!(
      patterns(&[
        ("pnpm-workspace.yaml", "include:\n  ./config/ws.yaml: [packages]\n"),
        ("config/ws.yaml", "packages: []\n"),
      ]),
      root_only
    );
  }
}
