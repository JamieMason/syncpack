use {
  crate::{
    catalog_name::CatalogName,
    catalog_strategy::pnpm_or_bun_catalog_name,
    disk::{
      Disk, DiskIoError, DiskLoadError, File, PackageJsonRead, PackageManager, PendingYamlOp, YarnFlavour, detect_formatting,
      empty_yaml_file, ensure_object_path, insert_catalog_definition, json_values_differ, json_view, parse_yaml_file, remove_from_block,
      remove_prop, render_yaml_bytes, set_nested_prop, set_prop,
    },
    specifier::Specifier,
    test::{builder::TestBuilder, log_capture::capture, mock_disk::MockDiskIo},
  },
  log::Level,
  serde_json::json,
  std::path::PathBuf,
};

/// Loading and validating the `include` of pnpm-workspace.yaml
#[path = "disk/pnpm_workspace_test.rs"]
mod pnpm_workspace_test;

/// Re-anchoring globs and paths from an included file to the workspace root
#[path = "disk/pnpm_workspace/rebase_test.rs"]
mod rebase_test;

fn legacy() -> CatalogName {
  CatalogName::Named("legacy".to_string())
}

fn json_file_from_value(value: serde_json::Value) -> File<serde_json::Value> {
  File {
    filepath: PathBuf::from("/test/package.json"),
    formatting: Default::default(),
    contents: value,
    dirty: false,
  }
}

#[test]
fn detects_pnpm_from_workspace_yaml_without_lockfile() {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-workspace.yaml", "packages:\n  - 'apps/*'\n".to_string());
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert_eq!(disk.package_manager, Some(PackageManager::Pnpm));
  assert!(disk.pnpm_workspace.is_some(), "pnpm-workspace.yaml should be loaded");
}

#[test]
fn reports_invalid_pnpm_workspace_yaml_instead_of_ignoring_it() {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-workspace.yaml", "catalogs:\n  tooling: [\n".to_string());
  let err = Disk::from_workspace(&io, io.root()).unwrap_err();
  assert!(
    matches!(err, DiskLoadError::Io(DiskIoError::YamlParse(_))),
    "malformed workspace YAML must be reported, got {err:?}"
  );
}

#[test]
fn detects_bun_from_legacy_binary_lockfile() {
  let mut io = MockDiskIo::new();
  io.add_file("bun.lockb", String::new());
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert_eq!(disk.package_manager, Some(PackageManager::Bun));
}

#[test]
fn detects_the_package_manager_from_package_manager_then_lock_files() {
  use PackageManager::*;
  let cases: &[(&str, &[&str], Option<serde_json::Value>, PackageManager)] = &[
    (
      "packageManager beats a yarn lock file",
      &["yarn.lock"],
      Some(json!("pnpm@9.1.0+sha512.abc")),
      Pnpm,
    ),
    (
      "packageManager beats a pnpm lock file",
      &["pnpm-lock.yaml"],
      Some(json!("yarn@4.0.0")),
      Yarn,
    ),
    (
      "packageManager beats pnpm-workspace.yaml",
      &["pnpm-workspace.yaml"],
      Some(json!("npm@10.0.0")),
      Npm,
    ),
    ("packageManager without a lock file", &[], Some(json!("bun@1.1.0")), Bun),
    ("packageManager without a version", &["yarn.lock"], Some(json!("pnpm")), Pnpm),
    (
      "an unknown packageManager falls back to lock files",
      &["yarn.lock"],
      Some(json!("cnpm@1.0.0")),
      Yarn,
    ),
    (
      "a non-string packageManager falls back to lock files",
      &["package-lock.json"],
      Some(json!(42)),
      Npm,
    ),
    ("pnpm lock file beats yarn lock file", &["yarn.lock", "pnpm-lock.yaml"], None, Pnpm),
    (
      "yarn lock file beats npm lock file",
      &["package-lock.json", "yarn.lock"],
      None,
      Yarn,
    ),
    ("npm lock file beats bun lock file", &["bun.lock", "package-lock.json"], None, Npm),
    ("nothing to go on", &[], None, Unknown),
  ];
  for (name, lock_files, package_manager, expected) in cases {
    let mut io = MockDiskIo::new();
    for lock_file in *lock_files {
      io.add_file(lock_file, String::new());
    }
    let mut root = json!({ "name": "root" });
    if let Some(value) = package_manager {
      root["packageManager"] = value.clone();
    }
    io.add_file("package.json", root.to_string());
    let disk = Disk::from_workspace(&io, io.root()).unwrap();
    assert_eq!(disk.package_manager, Some(*expected), "{name}");
  }
}

#[test]
fn detects_the_yarn_flavour_only_for_yarn_projects() {
  use YarnFlavour::*;
  const BERRY_LOCKFILE: &str = "__metadata:\n  version: 8\n";
  /// Label, files and their contents, expected flavour
  type Case = (&'static str, &'static [(&'static str, &'static str)], Option<YarnFlavour>);
  let cases: &[Case] = &[
    ("an empty yarn lock file", &[("yarn.lock", "")], Some(Classic)),
    (
      "a yarn lock file opening with the metadata key",
      &[("yarn.lock", BERRY_LOCKFILE)],
      Some(Berry),
    ),
    (
      "a project yarnrc.yml beside an empty yarn lock file",
      &[(".yarnrc.yml", "nodeLinker: node-modules\n"), ("yarn.lock", "")],
      Some(Berry),
    ),
    (
      "packageManager names yarn 2 or later and there is no lock file",
      &[("package.json", r#"{"packageManager":"yarn@4.1.0+sha512.x"}"#)],
      Some(Berry),
    ),
    (
      "an invalid root package.json beside a berry yarn lock file",
      &[("package.json", r#"{"packageManager": "#), ("yarn.lock", BERRY_LOCKFILE)],
      Some(Berry),
    ),
    (
      "a yarnrc.yml in a pnpm project",
      &[("pnpm-lock.yaml", ""), (".yarnrc.yml", "nodeLinker: node-modules\n")],
      None,
    ),
    (
      "a berry yarn lock file when packageManager names pnpm",
      &[
        ("package.json", r#"{"packageManager":"pnpm@9.0.0"}"#),
        ("yarn.lock", BERRY_LOCKFILE),
      ],
      None,
    ),
    ("nothing to go on", &[], None),
  ];
  for (name, files, expected) in cases {
    let mut io = MockDiskIo::new();
    for (path, contents) in *files {
      io.add_file(path, contents.to_string());
    }
    let disk = Disk::from_workspace(&io, io.root()).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    assert_eq!(disk.yarn_flavour, *expected, "{name}");
  }
}

#[test]
fn pnpm_workspace_yaml_is_not_loaded_when_package_manager_names_another() {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-workspace.yaml", "packages:\n  - 'apps/*'\n".to_string());
  io.add_file("package.json", json!({ "packageManager": "yarn@4.0.0" }).to_string());
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert_eq!(disk.package_manager, Some(PackageManager::Yarn));
  assert!(disk.pnpm_workspace.is_none());
}

#[test]
fn file_dirty_defaults_false() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  let pkg = disk.package_json_root().expect("root should be loaded");
  assert!(!pkg.dirty, "freshly parsed File should default dirty=false");
  assert!(!pkg.is_dirty(), "is_dirty() should match field");
}

#[test]
fn file_dirty_settable() {
  let mut file: File<serde_json::Value> = File {
    filepath: std::path::PathBuf::from("/test/package.json"),
    formatting: Default::default(),
    contents: serde_json::Value::Null,
    dirty: false,
  };
  assert!(!file.is_dirty());
  file.mark_dirty();
  assert!(file.is_dirty(), "mark_dirty() should flip dirty to true");
  assert!(file.dirty, "field should reflect mutation");
}

#[test]
fn disk_from_workspace_works_without_lifetime() {
  // Disk owns no borrow of `io`; returned Disk has no lifetime parameter.
  let io = MockDiskIo::new();
  let disk: Disk = Disk::from_workspace(&io, io.root()).unwrap();
  // Drop io to prove Disk does not borrow it.
  drop(io);
  assert!(disk.package_json_root().is_none());
}

#[test]
fn disk_constructs_without_io_field() {
  // Compile-time check: Disk has no `io` field. Field-init shorthand would
  // fail to compile if `io` were still required.
  let disk = Disk {
    cwd: std::path::PathBuf::from("/test"),
    lerna_json: None,
    package_json_files: vec![],
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: None,
    yarn_flavour: None,
    yarnrc: None,
  };
  assert_eq!(disk.cwd, std::path::PathBuf::from("/test"));
}

#[test]
fn disk_root_idx_set_when_root_pkg_exists() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert_eq!(disk.package_json_root_idx, Some(0), "root_idx should be Some(0) when root exists");
  assert_eq!(disk.package_json_files.len(), 1, "root pkg should be in package_json_files");
  let root = disk.package_json_root().expect("root accessor returns Some");
  assert_eq!(
    root.contents.pointer("/name").and_then(|v| v.as_str()),
    Some("root"),
    "accessor returns the root file"
  );
}

#[test]
fn disk_load_package_files_appends_after_root() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  io.add_file("packages/a/package.json", "{\"name\":\"a\"}".to_string());
  io.add_file("packages/b/package.json", "{\"name\":\"b\"}".to_string());
  let mut disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert_eq!(disk.package_json_files.len(), 1, "starts with just root");
  let a_path = io.root().join("packages/a/package.json");
  let b_path = io.root().join("packages/b/package.json");
  disk.load_package_files(&io, &[a_path, b_path]);
  assert_eq!(disk.package_json_files.len(), 3, "root + 2 appended");
}

#[test]
fn disk_load_package_files_skips_root_path() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  io.add_file("packages/a/package.json", "{\"name\":\"a\"}".to_string());
  let mut disk = Disk::from_workspace(&io, io.root()).unwrap();
  let root_path = io.root().join("package.json");
  let a_path = io.root().join("packages/a/package.json");
  disk.load_package_files(&io, &[root_path, a_path]);
  assert_eq!(disk.package_json_files.len(), 2, "root must not be re-loaded; only `a` appended");
}

#[test]
fn reading_package_files_changes_nothing_until_they_are_added() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  io.add_file("packages/a/package.json", "{\"name\":\"a\"}".to_string());
  io.add_file("packages/b/package.json", "not json".to_string());
  let mut disk = Disk::from_workspace(&io, io.root()).unwrap();
  let paths = [
    io.root().join("package.json"),
    io.root().join("packages/a/package.json"),
    io.root().join("packages/b/package.json"),
    io.root().join("packages/missing/package.json"),
  ];
  let reads = disk.read_package_files(&io, &paths);
  assert_eq!(disk.package_json_files.len(), 1, "nothing appended by reading");
  assert_eq!(reads.len(), 3, "one outcome per path which is not the root");
  assert!(matches!(&reads[0], PackageJsonRead::Parsed(file) if file.filepath == paths[1]));
  assert!(matches!(&reads[1], PackageJsonRead::InvalidJson { path, .. } if *path == paths[2]));
  assert!(matches!(&reads[2], PackageJsonRead::Missing { path } if *path == paths[3]));
  let ((), log) = capture(|| disk.add_package_files(reads));
  assert!(
    log
      .iter()
      .any(|(level, line)| *level == Level::Error && line.starts_with(&format!("Invalid JSON at {}", paths[2].display()))),
    "{log:?}"
  );
  assert_eq!(disk.package_json_files.len(), 2, "only the valid file is appended");
  assert_eq!(disk.package_json_files[1].filepath, paths[1]);
}

#[test]
fn package_files_keep_the_order_of_their_paths_when_read_on_many_threads() {
  let mut io = MockDiskIo::new();
  io.add_file("package.json", "{\"name\":\"root\"}".to_string());
  let paths: Vec<PathBuf> = (0..500)
    .map(|i| {
      let relative = format!("packages/p{i}/package.json");
      io.add_file(&relative, format!("{{\"name\":\"p{i}\"}}"));
      io.root().join(relative)
    })
    .collect();
  let mut disk = Disk::from_workspace(&io, io.root()).unwrap();
  disk.load_package_files(&io, &paths);
  let loaded: Vec<&PathBuf> = disk.package_json_files.iter().skip(1).map(|file| &file.filepath).collect();
  assert_eq!(loaded, paths.iter().collect::<Vec<_>>());
}

#[test]
fn set_prop_marks_file_dirty() {
  let mut file = json_file_from_value(json!({"name": "pkg", "version": "1.0.0"}));
  assert!(!file.dirty);
  set_prop(&mut file, "/version", json!("2.0.0"));
  assert!(file.dirty, "set_prop must flip File.dirty when value changes");
  assert_eq!(file.contents.pointer("/version"), Some(&json!("2.0.0")));
}

#[test]
fn set_nested_prop_marks_file_dirty() {
  let mut file = json_file_from_value(json!({"dependencies": {"react": "17.0.0"}}));
  assert!(!file.dirty);
  set_nested_prop(&mut file, "/dependencies", "react", json!("18.0.0"));
  assert!(file.dirty, "set_nested_prop must flip File.dirty when value changes");
  let deps = file.contents.pointer("/dependencies").and_then(|v| v.as_object()).unwrap();
  assert_eq!(deps.get("react"), Some(&json!("18.0.0")));
}

#[test]
fn remove_prop_marks_file_dirty() {
  let mut file = json_file_from_value(json!({"dependencies": {"react": "17.0.0"}}));
  assert!(!file.dirty);
  remove_prop(&mut file, "/dependencies", "react");
  assert!(file.dirty, "remove_prop must flip File.dirty when key existed");
  let deps = file.contents.pointer("/dependencies").and_then(|v| v.as_object()).unwrap();
  assert!(!deps.contains_key("react"));
}

#[test]
fn ensure_object_path_walks_segments() {
  let mut file = json_file_from_value(json!({}));
  ensure_object_path(&mut file, "/workspaces/catalog");
  assert!(
    file.contents.pointer("/workspaces").and_then(|v| v.as_object()).is_some(),
    "first segment created as object"
  );
  assert!(
    file.contents.pointer("/workspaces/catalog").and_then(|v| v.as_object()).is_some(),
    "nested segment created as object"
  );
}

#[test]
fn insert_catalog_definition_marks_yaml_dirty() {
  let raw = "";
  let mut yaml = parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml"))
    .unwrap_or_else(|| empty_yaml_file(PathBuf::from("/test/pnpm-workspace.yaml")));
  yaml.dirty = false;
  let specifier = Specifier::new("^18.0.0");
  let changed = insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  assert!(changed, "first insert reports state change");
  assert!(yaml.dirty, "insert_catalog_definition must flip yaml.dirty");
}

/// Helper: build a YamlFile from a raw string for tests.
fn yaml_from(raw: &str) -> crate::disk::YamlFile {
  parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).expect("yaml fixture must parse")
}

/// Helper: render a YamlFile to text using the production serialiser
/// (yamlpatch path when raw + patches; fresh-serialize otherwise).
fn render(yaml: &crate::disk::YamlFile) -> String {
  let bytes = render_yaml_bytes(yaml).expect("render must succeed");
  String::from_utf8(bytes).expect("output must be UTF-8")
}

/// Pretty-printed package.json text with `newline` between every line and after the last (10 breaks).
fn nested_json_raw(newline: &str) -> String {
  [
    "{",
    "  \"name\": \"pkg\",",
    "  \"version\": \"1.0.0\",",
    "  \"dependencies\": {",
    "    \"react\": \"17.0.0\"",
    "  },",
    "  \"files\": [",
    "    \"dist\"",
    "  ]",
    "}",
    "",
  ]
  .join(newline)
}

/// Fails on a bare LF or a lone CR, and when fewer than `at_least` breaks exist.
fn assert_all_breaks_are_crlf(text: &str, at_least: usize) {
  let crlf = text.matches("\r\n").count();
  assert!(
    crlf >= at_least,
    "expected at least {at_least} CRLF breaks, found {crlf} in {text:?}"
  );
  assert_eq!(text.matches('\n').count(), crlf, "bare LF among the CRLF breaks in {text:?}");
  assert_eq!(text.matches('\r').count(), crlf, "lone CR among the CRLF breaks in {text:?}");
  assert!(text.ends_with("\r\n"), "expected a trailing CRLF in {text:?}");
}

#[test]
fn insert_into_existing_default_block_records_add_patch() {
  // Default block exists; new dep absent. Expect a single Add patch
  // at route ["catalog"] with key=dep_name, value=specifier string.
  let raw = "catalog:\n  lodash: ^4.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  assert_eq!(yaml.patches.len(), 1, "exactly one Add patch expected");
  match &yaml.patches[0] {
    PendingYamlOp::Add { segments, key, value } => {
      assert_eq!(segments, &vec!["catalog".to_string()]);
      assert_eq!(key, "react");
      assert_eq!(value, &yaml_serde::Value::String("^18.0.0".to_string()));
    }
    other => panic!("expected Add, got {:?}", other),
  }
}

#[test]
fn insert_existing_dep_records_replace_patch() {
  // Default block has the dep with a different value. Expect a single
  // Replace patch at route ["catalog", dep_name].
  let raw = "catalog:\n  react: ^17.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  assert_eq!(yaml.patches.len(), 1, "exactly one Replace patch expected");
  match &yaml.patches[0] {
    PendingYamlOp::Replace { segments, value } => {
      assert_eq!(segments, &vec!["catalog".to_string(), "react".to_string()]);
      assert_eq!(value, &yaml_serde::Value::String("^18.0.0".to_string()));
    }
    other => panic!("expected Replace, got {:?}", other),
  }
}

#[test]
fn insert_into_missing_default_block_records_root_add() {
  // No `catalog:` exists. Expect Add at root with key=catalog,
  // value=Mapping{dep: specifier}.
  let raw = "packages:\n  - 'apps/*'\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  assert_eq!(yaml.patches.len(), 1, "exactly one root Add patch expected");
  match &yaml.patches[0] {
    PendingYamlOp::Add { segments, key, value } => {
      assert!(segments.is_empty(), "root-level segments must be empty");
      assert_eq!(key, "catalog");
      let yaml_serde::Value::Mapping(m) = value else {
        panic!("expected Mapping value, got {:?}", value);
      };
      assert_eq!(m.get("react"), Some(&yaml_serde::Value::String("^18.0.0".to_string())));
    }
    other => panic!("expected Add, got {:?}", other),
  }
}

#[test]
fn insert_into_missing_named_catalog_records_named_add() {
  // `catalogs:` exists but the named catalog doesn't. Expect Add at
  // ["catalogs"] with key=name, value=Mapping{dep: specifier}.
  let raw = "catalogs:\n  modern:\n    react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^16.0.0");
  insert_catalog_definition(&mut yaml, &legacy(), "react", &specifier);
  assert_eq!(yaml.patches.len(), 1);
  match &yaml.patches[0] {
    PendingYamlOp::Add { segments, key, value } => {
      assert_eq!(segments, &vec!["catalogs".to_string()]);
      assert_eq!(key, "legacy");
      let yaml_serde::Value::Mapping(m) = value else {
        panic!("expected Mapping value, got {:?}", value);
      };
      assert_eq!(m.get("react"), Some(&yaml_serde::Value::String("^16.0.0".to_string())));
    }
    other => panic!("expected Add, got {:?}", other),
  }
}

#[test]
fn insert_into_missing_catalogs_root_records_root_add() {
  // Neither `catalogs:` nor the named catalog exists. Expect Add at
  // root with key=catalogs, value=Mapping{name: Mapping{dep: spec}}.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^16.0.0");
  insert_catalog_definition(&mut yaml, &legacy(), "react", &specifier);
  assert_eq!(yaml.patches.len(), 1);
  match &yaml.patches[0] {
    PendingYamlOp::Add { segments, key, value } => {
      assert!(segments.is_empty(), "expected root-level Add");
      assert_eq!(key, "catalogs");
      let yaml_serde::Value::Mapping(m) = value else {
        panic!("expected Mapping value, got {:?}", value);
      };
      let legacy = m.get("legacy").expect("legacy entry exists");
      let yaml_serde::Value::Mapping(legacy_map) = legacy else {
        panic!("expected nested Mapping, got {:?}", legacy);
      };
      assert_eq!(legacy_map.get("react"), Some(&yaml_serde::Value::String("^16.0.0".to_string())));
    }
    other => panic!("expected Add, got {:?}", other),
  }
}

#[test]
fn insert_idempotent_records_no_patch() {
  // Existing value already equals the requested value. No patch
  // should be pushed; dirty must remain false.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  let changed = insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  assert!(!changed, "idempotent insert reports no state change");
  assert!(yaml.patches.is_empty(), "no patch pushed on idempotent insert");
  assert!(!yaml.dirty, "dirty must stay false on idempotent insert");
}

#[test]
fn remove_dep_with_siblings_records_single_remove() {
  // Removing one of multiple deps. Parent block stays. One Remove
  // patch at route ["catalog", dep_name].
  let raw = "catalog:\n  react: ^18.0.0\n  lodash: ^4.0.0\n";
  let mut yaml = yaml_from(raw);
  let removed = remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  assert!(removed, "remove returns true when something was removed");
  assert_eq!(yaml.patches.len(), 1, "single Remove patch expected");
  match &yaml.patches[0] {
    PendingYamlOp::Remove { segments } => {
      assert_eq!(segments, &vec!["catalog".to_string(), "react".to_string()]);
    }
    other => panic!("expected Remove, got {:?}", other),
  }
}

#[test]
fn remove_last_dep_in_default_block_records_two_removes() {
  // Removing the only dep. Block becomes empty → also remove parent.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  let removed = remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  assert!(removed);
  assert_eq!(yaml.patches.len(), 2, "two Remove patches expected (dep + parent)");
  match &yaml.patches[0] {
    PendingYamlOp::Remove { segments } => {
      assert_eq!(segments, &vec!["catalog".to_string(), "react".to_string()]);
    }
    other => panic!("expected dep Remove, got {:?}", other),
  }
  match &yaml.patches[1] {
    PendingYamlOp::Remove { segments } => {
      assert_eq!(segments, &vec!["catalog".to_string()]);
    }
    other => panic!("expected parent Remove, got {:?}", other),
  }
}

#[test]
fn remove_last_dep_in_only_named_catalog_records_three_removes() {
  // Remove a dep from the only named catalog with one dep. The dep,
  // the named catalog, and the `catalogs:` map all become empty.
  let raw = "catalogs:\n  legacy:\n    react: ^16.0.0\n";
  let mut yaml = yaml_from(raw);
  let removed = remove_from_block(&mut yaml, &["catalogs".to_string(), "legacy".to_string()], "react");
  assert!(removed);
  assert_eq!(yaml.patches.len(), 3, "three Remove patches expected");
  let segs: Vec<_> = yaml
    .patches
    .iter()
    .map(|op| match op {
      PendingYamlOp::Remove { segments } => segments.clone(),
      other => panic!("expected Remove, got {:?}", other),
    })
    .collect();
  assert_eq!(segs[0], vec!["catalogs".to_string(), "legacy".to_string(), "react".to_string()]);
  assert_eq!(segs[1], vec!["catalogs".to_string(), "legacy".to_string()]);
  assert_eq!(segs[2], vec!["catalogs".to_string()]);
}

#[test]
fn remove_absent_dep_records_no_patch() {
  // Removing a dep that doesn't exist is a no-op.
  let raw = "catalog:\n  lodash: ^4.0.0\n";
  let mut yaml = yaml_from(raw);
  let removed = remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  assert!(!removed, "remove returns false on absent dep");
  assert!(yaml.patches.is_empty(), "no patch pushed when nothing removed");
  assert!(!yaml.dirty, "dirty stays false on no-op remove");
}

#[test]
fn remove_from_non_mapping_block_records_no_patch() {
  let mut yaml = yaml_from("catalog: ~\n");
  let removed = remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  assert!(!removed, "remove returns false when block is not a mapping");
  assert!(yaml.patches.is_empty(), "no patch pushed when nothing removed");
  assert!(!yaml.dirty, "dirty stays false on no-op remove");
}

#[test]
fn yamlpatch_add_quotes_keys_with_reserved_chars() {
  // Keys that start with reserved YAML chars (`@`, `` ` ``) or contain
  // syntactically significant punctuation must be quoted on output,
  // otherwise the resulting YAML is invalid.
  let raw = "catalog:\n  typescript: ^5.9.3\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^1.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "@astrojs/check", &specifier);
  let out = render(&yaml);
  // Output must contain a quoted key and parse as valid YAML.
  assert!(
    out.contains("\"@astrojs/check\":") || out.contains("'@astrojs/check':"),
    "key must be quoted in output:\n{out}"
  );
  yaml_serde::from_str::<yaml_serde::Value>(&out).expect("output must be valid YAML");
}

#[test]
fn yamlpatch_add_handles_many_scoped_keys_in_one_pass() {
  // Mirrors the real-world case: many sequential Add patches against
  // a catalog block, with several keys starting with `@` (npm scope).
  // Without quoting these keys yamlpatch produces invalid YAML and
  // fails on its post-patch reparse.
  let raw = "catalog:\n  typescript: ^5.9.3\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^1.0.0");
  for name in [
    "@astrojs/check",
    "@astrojs/cloudflare",
    "@biomejs/biome",
    "@clack/prompts",
    "@playwright/test",
    "lodash",
    "react",
  ] {
    insert_catalog_definition(&mut yaml, &CatalogName::Default, name, &specifier);
  }
  let out = render(&yaml);
  yaml_serde::from_str::<yaml_serde::Value>(&out).expect("output must be valid YAML");
  assert!(out.contains("typescript: ^5.9.3"), "original key preserved:\n{out}");
}

#[test]
fn yamlpatch_replace_preserves_inline_comment() {
  // T1: replace a value, comment on the same line stays.
  let raw = "catalog:\n  react: ^17.0.0 # pinned for legacy\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  let out = render(&yaml);
  assert_eq!(out, "catalog:\n  react: ^18.0.0 # pinned for legacy\n");
}

#[test]
fn yamlpatch_replace_preserves_blank_lines_between_blocks() {
  // T2: replace touches one block; blank lines and the other block
  // stay verbatim.
  let raw = "catalog:\n  react: ^17.0.0\n\ncatalogs:\n  legacy:\n    react: ^16.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  let out = render(&yaml);
  assert_eq!(out, "catalog:\n  react: ^18.0.0\n\ncatalogs:\n  legacy:\n    react: ^16.0.0\n");
}

#[test]
fn yamlpatch_add_keeps_neighbouring_keys_in_place() {
  // T3: adding a new key into an existing block leaves existing keys
  // untouched and appended-style.
  let raw = "catalog:\n  react: ^18.0.0\n  lodash: ^4.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^3.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "vue", &specifier);
  let out = render(&yaml);
  // Existing keys retain order; new key appended at end of block.
  assert!(out.contains("react: ^18.0.0"), "react retained:\n{out}");
  assert!(out.contains("lodash: ^4.0.0"), "lodash retained:\n{out}");
  assert!(out.contains("vue: ^3.0.0"), "vue inserted:\n{out}");
  let react_pos = out.find("react").unwrap();
  let lodash_pos = out.find("lodash").unwrap();
  let vue_pos = out.find("vue").unwrap();
  assert!(react_pos < lodash_pos, "react before lodash");
  assert!(lodash_pos < vue_pos, "vue appended after lodash");
}

#[test]
fn yamlpatch_add_creates_missing_default_block() {
  // T4: file with no `catalog:` block. Insert creates it. Existing
  // `packages:` block is untouched.
  let raw = "packages:\n  - 'apps/*'\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  let out = render(&yaml);
  assert!(out.contains("packages:\n  - 'apps/*'"), "packages preserved:\n{out}");
  assert!(out.contains("catalog:\n  react: ^18.0.0"), "catalog block created:\n{out}");
}

#[test]
fn yamlpatch_add_creates_missing_named_catalog_parent() {
  // T5: insert into a named catalog when `catalogs:` doesn't exist.
  // The `catalog:` block stays.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  let specifier = Specifier::new("^16.0.0");
  insert_catalog_definition(&mut yaml, &legacy(), "react", &specifier);
  let out = render(&yaml);
  assert!(out.contains("catalog:\n  react: ^18.0.0"), "default catalog preserved:\n{out}");
  assert!(out.contains("catalogs:"), "catalogs parent created:\n{out}");
  assert!(out.contains("legacy:"), "named catalog created:\n{out}");
  assert!(out.contains("react: ^16.0.0"), "legacy.react inserted:\n{out}");
}

/// (label, raw with `\n` breaks, catalog to insert `lodash` into)
const YAML_ADD_CASES: [(&str, &str, &str); 4] = [
  (
    "entry added to an existing default block",
    "packages:\n  - \"p/*\"\ncatalog:\n  react: ^18.0.0\n",
    "default",
  ),
  ("missing default block created", "packages:\n  - \"p/*\"\n", "default"),
  (
    "entry added to an existing named catalog",
    "catalogs:\n  legacy:\n    react: ^16.0.0\n",
    "legacy",
  ),
  ("missing named catalog created", "catalog:\n  react: ^18.0.0\n", "legacy"),
];

#[test]
fn yamlpatch_add_to_crlf_file_writes_crlf_on_every_added_line() {
  for (label, lf_raw, catalog) in YAML_ADD_CASES {
    let mut yaml = yaml_from(&lf_raw.replace('\n', "\r\n"));
    insert_catalog_definition(&mut yaml, &pnpm_or_bun_catalog_name(catalog), "lodash", &Specifier::new("^4.0.0"));
    let out = render(&yaml);
    assert!(out.contains("lodash: ^4.0.0"), "{label}: lodash inserted:\n{out:?}");
    assert_all_breaks_are_crlf(&out, 3);
  }
}

#[test]
fn yamlpatch_replace_and_remove_in_crlf_file_keep_crlf() {
  let raw = "catalog:\r\n  react: ^17.0.0\r\n  lodash: ^4.0.0\r\n";
  let mut replaced = yaml_from(raw);
  insert_catalog_definition(&mut replaced, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  assert_eq!(render(&replaced), "catalog:\r\n  react: ^18.0.0\r\n  lodash: ^4.0.0\r\n");
  let mut removed = yaml_from(raw);
  remove_from_block(&mut removed, &["catalog".to_string()], "react");
  assert_eq!(render(&removed), "catalog:\r\n  lodash: ^4.0.0\r\n");
}

#[test]
fn yamlpatch_edit_in_a_mostly_lf_file_keeps_its_crlf_lines() {
  // Two LF lines outnumber the one CRLF line, so the file counts as LF
  let mut yaml = yaml_from("catalog:\r\n  react: ^17.0.0\n  lodash: ^4.0.0\n");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  assert_eq!(render(&yaml), "catalog:\r\n  react: ^18.0.0\n  lodash: ^4.0.0\n");
}

#[test]
fn fresh_yaml_ends_with_exactly_one_newline() {
  let mut created = empty_yaml_file(PathBuf::from("/test/pnpm-workspace.yaml"));
  insert_catalog_definition(&mut created, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  assert_eq!(render(&created), "catalog:\n  react: ^18.0.0\n", "auto-created file");
  // No recorded patches also takes the fresh-serialise path.
  let unpatched = yaml_from("catalog:\n  react: ^18.0.0\n");
  assert_eq!(render(&unpatched), "catalog:\n  react: ^18.0.0\n", "existing file without patches");
}

const BOM: &str = "\u{FEFF}";

/// Load yaml through the reader `Disk::from_workspace` uses.
fn yaml_loaded_from_workspace(raw: &str) -> Result<crate::disk::PnpmWorkspace, DiskLoadError> {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-workspace.yaml", raw.to_string());
  Disk::from_workspace(&io, io.root()).map(|disk| disk.pnpm_workspace.expect("pnpm-workspace.yaml should be loaded"))
}

#[test]
fn yaml_with_byte_order_mark_keeps_it_and_changes_only_the_added_line_on_render() {
  let body = "packages:\n  - \"packages/*\"\ncatalog:\n  react: ^18.0.0\n";
  let mut workspace =
    yaml_loaded_from_workspace(&format!("{BOM}{body}")).unwrap_or_else(|err| panic!("BOM-prefixed yaml must load: {err:?}"));
  let yaml = workspace.root_mut();
  insert_catalog_definition(yaml, &CatalogName::Default, "lodash", &Specifier::new("^4.0.0"));
  assert_eq!(render(yaml), format!("{BOM}{body}  lodash: ^4.0.0\n"));
}

#[test]
fn comment_only_yaml_gets_new_block_after_the_comment() {
  let mut yaml = yaml_from("# my workspace\n");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  let out = render(&yaml);
  assert_eq!(out, "# my workspace\ncatalog:\n  react: ^18.0.0\n");
}

#[test]
fn comment_only_crlf_yaml_gets_crlf_on_every_added_line() {
  let mut yaml = yaml_from("# c\r\n");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  assert_eq!(render(&yaml), "# c\r\ncatalog:\r\n  react: ^18.0.0\r\n");
}

#[test]
fn yaml_with_only_a_document_start_or_directive_gets_new_block_after_it() {
  for raw in ["---\n", "%YAML 1.2\n---\n"] {
    let mut yaml = yaml_from(raw);
    insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
    assert_eq!(render(&yaml), format!("{raw}catalog:\n  react: ^18.0.0\n"), "{raw:?}");
  }
}

#[test]
fn render_refuses_text_which_does_not_hold_the_edits() {
  // Removing a key which is not written leaves the text holding react
  let mut yaml = yaml_from("catalog:\n  react: ^18.0.0\n");
  yaml.contents = yaml_serde::Value::Mapping(yaml_serde::Mapping::new());
  yaml.patches.push(PendingYamlOp::Remove {
    segments: vec!["catalog".to_string(), "vue".to_string()],
  });
  let result = render_yaml_bytes(&yaml);
  assert!(matches!(result, Err(DiskIoError::YamlNotReadBack)), "{result:?}");
}

#[test]
fn yamlpatch_error_surfaces_as_disk_io_error() {
  // T11: pushing a Replace patch at a route that does not exist in
  // the underlying document forces yamlpatch to error. The error must
  // bubble up via DiskIoError rather than being swallowed.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  // Hand-craft an op that targets a missing route. This bypasses the
  // mutator helpers (which would correctly emit an Add).
  yaml.patches.push(PendingYamlOp::Replace {
    segments: vec!["catalog".to_string(), "missing-dep".to_string()],
    value: yaml_serde::Value::String("^1.0.0".to_string()),
  });
  yaml.dirty = true;
  let result = render_yaml_bytes(&yaml);
  assert!(
    matches!(result, Err(crate::disk::DiskIoError::YamlPatchApply(_))),
    "expected YamlPatchApply error, got: {result:?}"
  );
}

#[test]
fn indent_override_noops_on_existing_yaml() {
  // T12: file's on-disk indent is 4 spaces. Even if the user set
  // rcfile.indent = "  ", the existing indent stays.
  let raw = "catalog:\n    react: ^17.0.0\n";
  let mut yaml = yaml_from(raw);
  yaml.dirty = true;
  let mut io = MockDiskIo::new();
  io.add_file("test/pnpm-workspace.yaml", "placeholder for path lookup".to_string());
  // Drive the public write helper with a 2-space override.
  // Add a patch so the yamlpatch path runs.
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  // Write into the mock so we can read back.
  yaml.filepath = io.root().join("pnpm.yaml");
  let bytes = crate::disk::render_yaml_bytes(&yaml).expect("render must succeed");
  crate::disk::write_rendered_yaml_file(&mut yaml, &io, Some("  "), &bytes).expect("write must succeed");
  let written = io.written_text(&yaml.filepath).expect("yaml was written");
  assert!(
    written.contains("    react: ^18.0.0"),
    "4-space indent preserved despite 2-space override:\n{written}"
  );
}

#[test]
fn indent_override_applies_to_fresh_yaml() {
  // T13: empty `raw` (auto-created file). rcfile.indent="    " is
  // applied to the fresh-serialized output.
  let mut yaml = empty_yaml_file(PathBuf::from("/test/pnpm-workspace.yaml"));
  let specifier = Specifier::new("^18.0.0");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &specifier);
  let io = MockDiskIo::new();
  yaml.filepath = io.root().join("pnpm.yaml");
  let bytes = crate::disk::render_yaml_bytes(&yaml).expect("render must succeed");
  crate::disk::write_rendered_yaml_file(&mut yaml, &io, Some("    "), &bytes).expect("write must succeed");
  let written = io.written_text(&yaml.filepath).expect("yaml was written");
  // yaml_serde's to_string respects the `formatting.indent` we set —
  // it actually uses 2 spaces by default, so the assertion targets
  // the configured indent landing on `formatting`.
  // Note: yaml_serde ignores indent at serialize time; this test
  // therefore asserts that the formatting field carries the override
  // through (the indent on disk for fresh files is the yaml_serde
  // default of 2 spaces — but the formatting struct should reflect
  // what the user asked for so future render passes can honour it).
  // The contract under test: write_rendered_yaml_file rewrites file.formatting
  // for the empty-raw branch.
  assert_eq!(yaml.formatting.indent, "    ", "formatting.indent updated for fresh file");
  // Output is non-empty and contains the inserted dep.
  assert!(written.contains("react: ^18.0.0"), "output has the new dep:\n{written}");
}

#[test]
fn yamlpatch_remove_last_dep_prunes_default_block() {
  // T9: removing the only dep also prunes the empty parent.
  let raw = "catalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  let out = render(&yaml);
  assert!(!out.contains("react"), "react gone:\n{out}");
  assert!(!out.contains("catalog:"), "empty catalog block pruned:\n{out}");
}

#[test]
fn yamlpatch_remove_last_dep_prunes_named_catalog_and_catalogs() {
  // T10: removing the only dep in the only named catalog prunes the
  // named catalog AND the surrounding `catalogs:` parent.
  let raw = "catalogs:\n  legacy:\n    react: ^16.0.0\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalogs".to_string(), "legacy".to_string()], "react");
  let out = render(&yaml);
  assert!(!out.contains("react"), "react gone:\n{out}");
  assert!(!out.contains("legacy"), "empty legacy catalog pruned:\n{out}");
  assert!(!out.contains("catalogs:"), "empty catalogs map pruned:\n{out}");
}

#[test]
fn yamlpatch_remove_sole_flow_dep_prunes_flow_parent() {
  // Flow containers are not collapsed by `yamlpath`, so the parent-prune
  // patch is what removes the emptied `catalog:` key.
  let raw = "packages:\n  - 'apps/*'\ncatalog: {react: ^18.0.0}\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  let out = render(&yaml);
  assert!(!out.contains("react"), "react gone:\n{out}");
  assert!(!out.contains("catalog:"), "emptied flow catalog pruned:\n{out}");
  assert!(out.contains("packages:"), "unrelated keys untouched:\n{out}");
}

#[test]
fn yamlpatch_remove_sole_flow_dep_in_named_catalog_prunes_parents() {
  let raw = "catalogs:\n  legacy: {react: ^16.0.0}\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalogs".to_string(), "legacy".to_string()], "react");
  let out = render(&yaml);
  assert!(!out.contains("react"), "react gone:\n{out}");
  assert!(!out.contains("legacy"), "emptied flow catalog pruned:\n{out}");
  assert!(!out.contains("catalogs:"), "emptied catalogs map pruned:\n{out}");
}

#[test]
fn yamlpatch_remove_keeps_unrelated_keys_when_block_parent_collapses() {
  // The dep patch collapses `catalog:` itself; the skipped parent patch
  // must not disturb the rest of the document.
  let raw = "packages:\n  - 'apps/*'\ncatalog:\n  react: ^18.0.0\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  let out = render(&yaml);
  assert_eq!(out, "packages:\n  - 'apps/*'\n", "only the catalog block is removed");
}

#[test]
fn yamlpatch_remove_preserves_neighbouring_comments() {
  // T8: remove a dep with siblings. Comments on sibling keys stay.
  let raw = "catalog:\n  react: ^18.0.0 # to be removed\n  lodash: ^4.0.0 # keep me\n";
  let mut yaml = yaml_from(raw);
  remove_from_block(&mut yaml, &["catalog".to_string()], "react");
  let out = render(&yaml);
  assert!(!out.contains("react"), "react line removed:\n{out}");
  assert!(out.contains("lodash: ^4.0.0 # keep me"), "lodash + comment preserved:\n{out}");
}

#[test]
fn parse_yaml_file_captures_raw_text() {
  let raw = "catalog:\n  react: ^18.0.0  # pinned\n";
  let yaml = parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).expect("yaml fixture must parse");
  assert_eq!(yaml.raw, raw, "YamlFile.raw must equal the input string verbatim");
  assert!(yaml.patches.is_empty(), "fresh YamlFile starts with no pending patches");
}

#[test]
fn empty_yaml_file_has_empty_raw() {
  let yaml = empty_yaml_file(PathBuf::from("/test/pnpm-workspace.yaml"));
  assert_eq!(yaml.raw, "", "auto-created YamlFile has empty raw");
  assert!(yaml.patches.is_empty(), "auto-created YamlFile has no patches");
  assert!(!yaml.dirty, "auto-created YamlFile defaults dirty=false");
}

#[test]
fn json_view_returns_owned_eager() {
  let raw = "catalog:\n  react: ^18.0.0\n";
  let yaml = parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).expect("yaml fixture must parse");
  let first = json_view(&yaml);
  let second = json_view(&yaml);
  // Two calls return distinct owned Values — addresses must differ.
  let first_ptr = &first as *const serde_json::Value;
  let second_ptr = &second as *const serde_json::Value;
  assert_ne!(first_ptr, second_ptr, "owned Values must occupy distinct addresses");
  assert_eq!(first, second, "owned Values must contain equal data");
}

#[test]
fn json_view_keeps_number_and_bool_keys_as_text() {
  let yaml = yaml_from("catalogs:\n  18:\n    react: ^18.0.0\n  true:\n    vue: ^3.0.0\n");
  assert_eq!(
    json_view(&yaml),
    json!({ "catalogs": { "18": { "react": "^18.0.0" }, "true": { "vue": "^3.0.0" } } })
  );
}

#[test]
fn detects_tab_indent_and_crlf_newline() {
  let formatting = detect_formatting("{\r\n\t\"a\": 1\r\n}\r\n");
  assert_eq!(formatting.indent, "\t");
  assert_eq!(formatting.newline, "\r\n");
}

#[test]
fn detects_newline_by_strict_plurality_of_crlf_lf_and_cr() {
  let cases: [(&str, &str, &str); 5] = [
    ("cr only", "{\r  \"a\": 1\r}\r", "\r"),
    ("lf-cr pairs tie lf against cr", "{\n\r  \"a\": 1,\n\r  \"b\": 2\n\r}\n\r", "\n"),
    (
      "cr plurality over one lf and one crlf",
      "{\r  \"a\": 1,\r  \"b\": 2,\r  \"c\": 3,\n  \"d\": 4\r\n}",
      "\r",
    ),
    ("empty", "", "\n"),
    ("one crlf ties one cr", "{\r\n}\r", "\n"),
  ];
  for (name, raw, expected) in cases {
    assert_eq!(detect_formatting(raw).newline, expected, "{name}: {raw:?}");
  }
}

#[test]
fn falls_back_to_two_spaces_when_indent_cannot_be_detected() {
  // A single-line file gives detect_indent nothing to infer an indent from.
  let formatting = detect_formatting("{\"a\":1}");
  assert_eq!(formatting.indent, "  ");
}

#[test]
fn json_values_differ_is_order_aware_for_objects() {
  // serde_json's `preserve_order` `Value::eq` ignores key order, but
  // syncpack's sort rules care about it — hence this separate helper.
  assert!(json_values_differ(&json!({ "a": 1, "b": 2 }), &json!({ "b": 2, "a": 1 })));
  assert!(!json_values_differ(&json!({ "a": 1, "b": 2 }), &json!({ "a": 1, "b": 2 })));
}

#[test]
fn json_values_differ_detects_array_order_changes() {
  assert!(json_values_differ(&json!(["react", "vue"]), &json!(["vue", "react"])));
  assert!(
    json_values_differ(&json!(["react"]), &json!(["react", "vue"])),
    "a longer array differs"
  );
  assert!(
    json_values_differ(&json!([{ "a": 1, "b": 2 }]), &json!([{ "b": 2, "a": 1 }])),
    "key order inside an array counts"
  );
}

#[test]
fn render_yaml_bytes_skips_a_remove_whose_route_no_longer_resolves() {
  // Removing the only key under `catalog:` collapses the parent block, so a
  // second Remove that still targets `catalog` no longer resolves. Per
  // `render_yaml_bytes`'s documented contract this is skipped, not an error.
  let mut yaml = yaml_from("catalog:\n  react: ^18.0.0\n");
  assert!(remove_from_block(&mut yaml, &["catalog".to_string()], "react"));
  yaml.patches.push(PendingYamlOp::Remove {
    segments: vec!["catalog".to_string()],
  });
  let result = render_yaml_bytes(&yaml);
  assert!(result.is_ok(), "dangling remove should be skipped, not error: {result:?}");
}

mod disk_ops {
  use {
    super::*,
    crate::{
      dependency::{DependencyType, Strategy},
      disk::{
        DetectedFormatting, copy_expected_specifier_json, detect_formatting, get_pretty_json_bytes, has_prop, package_name,
        parse_json_file, remove_prop_and_emptied_parents,
      },
      instance::{FixableInstance, Instance, InstanceDescriptor},
      source::SourceKind,
      sources::SourceIdx,
    },
    serde_json::{Map, Value},
  };

  fn file_from_raw(raw: &str) -> File<Value> {
    parse_json_file(raw.to_string(), PathBuf::from("/packages/test/package.json")).expect("Failed to parse test package.json")
  }

  fn serialise_file(file: &File<Value>, formatting: DetectedFormatting) -> String {
    let snapshot = File {
      filepath: file.filepath.clone(),
      formatting,
      contents: &file.contents,
      dirty: false,
    };
    String::from_utf8(get_pretty_json_bytes(&snapshot).unwrap()).unwrap()
  }

  fn make_instance(name: &str, dep_type: DependencyType, expected: &str) -> Instance {
    let specifier = Specifier::new(expected);
    let descriptor = InstanceDescriptor {
      dependency_type: std::rc::Rc::new(dep_type),
      internal_name: name.into(),
      is_local_dependency: false,
      override_exemption: None,
      key: name.into(),
      name: name.into(),
      write_pointer: None,
      source_idx: SourceIdx(0),
      specifier: Specifier::new("0.0.0"), // ignored — overridden by mark_fixable below
      in_root_terms: false,
      from_root: None,
      is_in_config_dependency: false,
    };
    let instance = Instance::new(descriptor, "test-pkg", None, None);
    instance.mark_fixable(FixableInstance::DiffersToHighestOrLowestSemver, &specifier);
    instance
  }

  #[test]
  fn serialize_uses_detected_2_space_indent() {
    let raw = "{\n  \"name\": \"pkg\",\n  \"version\": \"1.0.0\"\n}\n";
    let file = file_from_raw(raw);
    let fmt = detect_formatting(raw);
    let result = serialise_file(&file, fmt);
    assert!(result.contains("  \"name\""), "expected 2-space indent, got:\n{result}");
    assert!(
      !result.contains("    \"name\""),
      "expected 2-space indent but got 4-space, got:\n{result}"
    );
  }

  #[test]
  fn serialize_uses_detected_4_space_indent() {
    let raw = "{\n    \"name\": \"pkg\",\n    \"version\": \"1.0.0\"\n}\n";
    let file = file_from_raw(raw);
    let fmt = detect_formatting(raw);
    let result = serialise_file(&file, fmt);
    assert!(result.contains("    \"name\""), "expected 4-space indent, got:\n{result}");
  }

  #[test]
  fn serialize_uses_detected_tab_indent() {
    let raw = "{\n\t\"name\": \"pkg\",\n\t\"version\": \"1.0.0\"\n}\n";
    let file = file_from_raw(raw);
    let fmt = detect_formatting(raw);
    let result = serialise_file(&file, fmt);
    assert!(result.contains("\t\"name\""), "expected tab indent, got:\n{result}");
  }

  #[test]
  fn serialize_uses_overridden_indent() {
    let raw = "{\n    \"name\": \"pkg\",\n    \"version\": \"1.0.0\"\n}\n";
    let file = file_from_raw(raw);
    let mut fmt = detect_formatting(raw);
    fmt.indent = "  ".to_string();
    let result = serialise_file(&file, fmt);
    assert!(
      result.contains("  \"name\""),
      "expected config 2-space indent to win, got:\n{result}"
    );
    assert!(
      !result.contains("    \"name\""),
      "expected config indent to override detected 4-space, got:\n{result}"
    );
  }

  #[test]
  fn serialize_preserves_lf_newline() {
    let raw = nested_json_raw("\n");
    let file = file_from_raw(&raw);
    let result = serialise_file(&file, detect_formatting(&raw));
    assert_eq!(result, raw);
  }

  #[test]
  fn serialize_preserves_crlf_newline() {
    let raw = nested_json_raw("\r\n");
    let file = file_from_raw(&raw);
    let result = serialise_file(&file, detect_formatting(&raw));
    assert_eq!(result, raw);
  }

  #[test]
  fn serialize_follows_the_dominant_newline_of_mixed_input() {
    // 4 CRLF against 1 LF.
    let raw = "{\r\n  \"name\": \"pkg\",\r\n  \"version\": \"1.0.0\",\r\n  \"private\": true\n}\r\n";
    let file = file_from_raw(raw);
    let result = serialise_file(&file, detect_formatting(raw));
    assert_all_breaks_are_crlf(&result, 5);
  }

  #[test]
  fn serialize_uses_lf_for_lf_majority_and_tied_input() {
    let lf_majority = "{\n  \"name\": \"pkg\",\r\n  \"version\": \"1.0.0\",\n  \"private\": true\n}\n";
    let tied = "{\r\n  \"name\": \"pkg\",\n  \"version\": \"1.0.0\",\r\n  \"private\": true\n}";
    for raw in [lf_majority, tied] {
      let file = file_from_raw(raw);
      let result = serialise_file(&file, detect_formatting(raw));
      assert!(!result.contains('\r'), "expected all LF for {raw:?}, got: {result:?}");
      assert!(result.ends_with("}\n"), "expected a trailing LF, got: {result:?}");
    }
  }

  /// Guard: no inner break to convert, only the trailing one.
  #[test]
  fn serialize_empty_object_is_one_line_plus_the_detected_newline() {
    for newline in ["\r\n", "\n"] {
      let raw = format!("{{}}{newline}");
      let file = file_from_raw(&raw);
      assert_eq!(serialise_file(&file, detect_formatting(&raw)), raw);
    }
  }

  #[test]
  fn serialize_keeps_newlines_inside_string_values_escaped() {
    let raw = nested_json_raw("\r\n");
    let mut file = file_from_raw(&raw);
    file.contents["description"] = json!("a\r\nb\nc\rd");
    let result = serialise_file(&file, detect_formatting(&raw));
    assert_eq!(
      serde_json::from_str::<Value>(&result).unwrap(),
      file.contents,
      "value must round-trip"
    );
    assert_all_breaks_are_crlf(&result, 11);
  }

  #[test]
  fn serialize_applies_an_indent_override_with_crlf() {
    let raw = nested_json_raw("\r\n");
    let file = file_from_raw(&raw);
    let mut fmt = detect_formatting(&raw);
    fmt.indent = "    ".to_string();
    let result = serialise_file(&file, fmt);
    assert!(
      result.contains("\r\n    \"name\""),
      "expected the 4-space override, got: {result:?}"
    );
    assert_all_breaks_are_crlf(&result, 10);
  }

  #[test]
  fn from_raw_is_not_dirty() {
    let file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    assert!(!file.dirty);
  }

  #[test]
  fn set_prop_marks_dirty_when_value_changes() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    set_prop(&mut file, "/version", json!("2.0.0"));
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/version"), Some(&json!("2.0.0")));
  }

  #[test]
  fn set_prop_does_not_mark_dirty_when_value_unchanged() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    set_prop(&mut file, "/version", json!("1.0.0"));
    assert!(!file.dirty);
  }

  #[test]
  fn set_prop_detects_object_key_reorder() {
    let mut file = file_from_raw("{\"b\": 1, \"a\": 2}");
    let mut reordered = Map::new();
    reordered.insert("a".to_string(), json!(2));
    reordered.insert("b".to_string(), json!(1));
    set_prop(&mut file, "/", Value::Object(reordered));
    assert!(file.dirty, "reordering object keys should mark dirty");
  }

  #[test]
  fn set_prop_does_not_mark_dirty_when_object_key_order_same() {
    let mut file = file_from_raw("{\"a\": 1, \"b\": 2}");
    let same_contents = file.contents.clone();
    set_prop(&mut file, "/", same_contents);
    assert!(!file.dirty);
  }

  #[test]
  fn set_nested_prop_marks_dirty_when_value_changes() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"17.0.0\"}}");
    set_nested_prop(&mut file, "/dependencies", "react", json!("18.0.0"));
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/dependencies/react"), Some(&json!("18.0.0")));
  }

  #[test]
  fn set_nested_prop_does_not_mark_dirty_when_value_unchanged() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"17.0.0\"}}");
    set_nested_prop(&mut file, "/dependencies", "react", json!("17.0.0"));
    assert!(!file.dirty);
  }

  #[test]
  fn set_nested_prop_works_with_slash_in_key() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"@scope/lib\": \"1.0.0\"}}");
    set_nested_prop(&mut file, "/dependencies", "@scope/lib", json!("2.0.0"));
    assert!(file.dirty);
    let deps = file.contents.pointer("/dependencies").unwrap().as_object().unwrap();
    assert_eq!(deps.get("@scope/lib"), Some(&json!("2.0.0")));
  }

  #[test]
  fn remove_prop_marks_dirty_when_key_exists() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"17.0.0\"}}");
    remove_prop(&mut file, "/dependencies", "react");
    assert!(file.dirty);
    let deps = file.contents.pointer("/dependencies").unwrap().as_object().unwrap();
    assert!(!deps.contains_key("react"));
  }

  #[test]
  fn remove_prop_keeps_the_order_of_the_other_keys() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"a\": \"1\", \"banned\": \"1\", \"c\": \"1\", \"d\": \"1\"}}");
    remove_prop(&mut file, "/dependencies", "banned");
    let deps = file.contents.pointer("/dependencies").unwrap().as_object().unwrap();
    assert_eq!(deps.keys().collect::<Vec<_>>(), ["a", "c", "d"]);
  }

  #[test]
  fn remove_prop_does_not_mark_dirty_when_key_missing() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"17.0.0\"}}");
    remove_prop(&mut file, "/dependencies", "lodash");
    assert!(!file.dirty);
  }

  #[test]
  fn remove_prop_works_with_slash_in_key() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"@scope/lib\": \"1.0.0\"}}");
    remove_prop(&mut file, "/dependencies", "@scope/lib");
    assert!(file.dirty);
    let deps = file.contents.pointer("/dependencies").unwrap().as_object().unwrap();
    assert!(!deps.contains_key("@scope/lib"));
  }

  #[test]
  fn remove_prop_and_emptied_parents_prunes_up_to_the_kept_object() {
    for (before, pointer, after, dirty) in [
      (json!({"overrides": {"a": "1"}}), "/overrides/a", json!({"overrides": {}}), true),
      (
        json!({"overrides": {"a": {"b": {"c": "1"}}}}),
        "/overrides/a/b/c",
        json!({"overrides": {}}),
        true,
      ),
      (
        json!({"overrides": {"x": "1", "a": {"b": {"c": "1"}, "d": "1"}, "z": "1"}}),
        "/overrides/a/b/c",
        json!({"overrides": {"x": "1", "a": {"d": "1"}, "z": "1"}}),
        true,
      ),
      (
        json!({"overrides": {"foo": {".": "1", "bar": "2"}}}),
        "/overrides/foo/.",
        json!({"overrides": {"foo": {"bar": "2"}}}),
        true,
      ),
      (
        json!({"overrides": {"@s/qar": {"@s/zoo": "1"}}}),
        "/overrides/@s~1qar/@s~1zoo",
        json!({"overrides": {}}),
        true,
      ),
      (
        json!({"overrides": {"a~b": {"c": "1"}}}),
        "/overrides/a~0b/c",
        json!({"overrides": {}}),
        true,
      ),
      (
        json!({"overrides": {"a": {"c": "1"}}}),
        "/overrides/a/missing",
        json!({"overrides": {"a": {"c": "1"}}}),
        false,
      ),
    ] {
      let mut file = file_from_raw(&before.to_string());
      remove_prop_and_emptied_parents(&mut file, pointer, "/overrides");
      assert_eq!(file.contents.to_string(), after.to_string(), "{pointer}");
      assert_eq!(file.dirty, dirty, "{pointer}");
    }
  }

  #[test]
  fn copy_expected_specifier_versions_by_name() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"17.0.0\"}}");
    let dep_type = DependencyType {
      name_path: None,
      name: "prod".to_string(),
      path: "/dependencies".to_string(),
      strategy: Strategy::VersionsByName,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("react", dep_type, "18.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/dependencies/react"), Some(&json!("18.0.0")));
  }

  #[test]
  fn copy_expected_specifier_versions_by_name_scoped_package() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"@scope/lib\": \"1.0.0\"}}");
    let dep_type = DependencyType {
      name_path: None,
      name: "prod".to_string(),
      path: "/dependencies".to_string(),
      strategy: Strategy::VersionsByName,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("@scope/lib", dep_type, "2.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty, "scoped package specifier was not applied");
    let deps = file.contents.pointer("/dependencies").unwrap().as_object().unwrap();
    assert_eq!(deps.get("@scope/lib"), Some(&json!("2.0.0")));
  }

  #[test]
  fn copy_expected_specifier_versions_by_name_deeply_nested_path() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"config\": {\"custom\": {\"dependencies\": {\"@scope/lib\": \"1.0.0\"}}}}");
    let dep_type = DependencyType {
      name_path: None,
      name: "customDeps".to_string(),
      path: "/config/custom/dependencies".to_string(),
      strategy: Strategy::VersionsByName,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("@scope/lib", dep_type, "2.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty, "deeply nested scoped package specifier was not applied");
    let deps = file.contents.pointer("/config/custom/dependencies").unwrap().as_object().unwrap();
    assert_eq!(deps.get("@scope/lib"), Some(&json!("2.0.0")));
  }

  #[test]
  fn copy_expected_specifier_versions_by_name_no_op() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"dependencies\": {\"react\": \"18.0.0\"}}");
    let dep_type = DependencyType {
      name_path: None,
      name: "prod".to_string(),
      path: "/dependencies".to_string(),
      strategy: Strategy::VersionsByName,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("react", dep_type, "18.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(!file.dirty, "same value should not mark dirty");
  }

  #[test]
  fn copy_expected_specifier_name_and_version_props() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    let dep_type = DependencyType {
      name_path: Some("/name".to_string()),
      name: "local".to_string(),
      path: "/version".to_string(),
      strategy: Strategy::NameAndVersionProps,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("pkg", dep_type, "2.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/version"), Some(&json!("2.0.0")));
  }

  #[test]
  fn copy_expected_specifier_named_version_string() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"packageManager\": \"pnpm@7.0.0\"}");
    let dep_type = DependencyType {
      name_path: None,
      name: "packageManager".to_string(),
      path: "/packageManager".to_string(),
      strategy: Strategy::NamedVersionString,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("pnpm", dep_type, "8.0.0");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/packageManager"), Some(&json!("pnpm@8.0.0")));
  }

  #[test]
  fn copy_expected_specifier_unnamed_version_string() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"engines\": {\"node\": \">=16\"}}");
    let dep_type = DependencyType {
      name_path: None,
      name: "node".to_string(),
      path: "/engines/node".to_string(),
      strategy: Strategy::UnnamedVersionString,
      source: SourceKind::PackageJson,
      catalog: None,
      is_custom: false,
    };
    let instance = make_instance("node", dep_type, ">=18");
    copy_expected_specifier_json(&mut file, &instance);
    assert!(file.dirty);
    assert_eq!(file.contents.pointer("/engines/node"), Some(&json!(">=18")));
  }

  #[test]
  fn parse_json_file_returns_none_for_invalid_json() {
    let result = parse_json_file("not json".to_string(), PathBuf::from("/test/package.json"));
    assert!(result.is_none());
  }

  #[test]
  fn package_name_uses_fallback_when_name_missing() {
    let file = file_from_raw("{\"version\": \"1.0.0\"}");
    assert_eq!(package_name(&file), "NAME_IS_MISSING");
  }

  #[test]
  fn has_prop_returns_true_when_exists() {
    let file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    assert!(has_prop(&file, "/version"));
  }

  #[test]
  fn has_prop_returns_false_when_missing() {
    let file = file_from_raw("{\"name\": \"pkg\"}");
    assert!(!has_prop(&file, "/version"));
  }

  #[test]
  fn set_prop_is_noop_when_path_missing() {
    let mut file = file_from_raw("{\"name\": \"pkg\"}");
    set_prop(&mut file, "/nonexistent/deep/path", json!("value"));
    assert!(!file.dirty);
  }

  #[test]
  fn set_nested_prop_is_noop_when_parent_missing() {
    let mut file = file_from_raw("{\"name\": \"pkg\"}");
    set_nested_prop(&mut file, "/nonexistent", "key", json!("value"));
    assert!(!file.dirty);
  }

  #[test]
  fn set_nested_prop_is_noop_when_parent_is_not_object() {
    let mut file = file_from_raw("{\"name\": \"pkg\", \"version\": \"1.0.0\"}");
    set_nested_prop(&mut file, "/version", "key", json!("value"));
    assert!(!file.dirty);
  }

  #[test]
  fn remove_prop_is_noop_when_parent_missing() {
    let mut file = file_from_raw("{\"name\": \"pkg\"}");
    remove_prop(&mut file, "/nonexistent", "key");
    assert!(!file.dirty);
  }

  #[test]
  fn set_prop_detects_nested_object_key_reorder() {
    let mut file = file_from_raw("{\"deps\": {\"b\": 1, \"a\": 2}}");
    let mut reordered = Map::new();
    reordered.insert("a".to_string(), json!(2));
    reordered.insert("b".to_string(), json!(1));
    set_prop(&mut file, "/deps", Value::Object(reordered));
    assert!(file.dirty, "reordering nested object keys should mark dirty");
  }

  #[test]
  fn serialize_preserves_key_order() {
    let raw = "{\n  \"z\": 1,\n  \"a\": 2,\n  \"m\": 3\n}\n";
    let file = file_from_raw(raw);
    let fmt = detect_formatting(raw);
    let result = serialise_file(&file, fmt);
    let z_pos = result.find("\"z\"").unwrap();
    let a_pos = result.find("\"a\"").unwrap();
    let m_pos = result.find("\"m\"").unwrap();
    assert!(z_pos < a_pos && a_pos < m_pos, "key order not preserved, got:\n{result}");
  }
}

#[test]
fn write_dirty_writes_only_dirty_files_and_resets_flags() {
  let io = MockDiskIo::new();
  let mut clean = json_file_from_value(json!({ "name": "clean" }));
  clean.filepath = io.root().join("clean/package.json");
  let mut dirty = json_file_from_value(json!({ "name": "dirty" }));
  dirty.filepath = io.root().join("dirty/package.json");
  dirty.dirty = true;
  let mut yaml = empty_yaml_file(io.root().join("pnpm-workspace.yaml"));
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  let mut disk = Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files: vec![clean, dirty],
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: Some(crate::disk::PnpmWorkspace::from_root(yaml)),
    yarn_flavour: None,
    yarnrc: None,
  };
  disk.write_dirty(&io, None).expect("write must succeed");
  assert!(
    io.written_text(&disk.package_json_files[0].filepath).is_none(),
    "clean file not written"
  );
  assert!(
    io.written_text(&disk.package_json_files[1].filepath).is_some(),
    "dirty file written"
  );
  let yaml = disk.pnpm_workspace.as_ref().unwrap().root();
  assert!(io.written_text(&yaml.filepath).is_some(), "dirty yaml written");
  assert!(!disk.package_json_files[1].dirty && !yaml.dirty, "dirty flags reset");
}

#[test]
fn write_dirty_writes_every_package_json_it_can_and_names_each_which_failed() {
  let mut io = MockDiskIo::new();
  io.fail_write_at("b/package.json");
  let dirty_package_json = |dir: &str| {
    let mut file = json_file_from_value(json!({ "name": dir }));
    file.filepath = io.root().join(dir).join("package.json");
    file.dirty = true;
    file
  };
  let mut yaml = empty_yaml_file(io.root().join("pnpm-workspace.yaml"));
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^18.0.0"));
  let mut disk = Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files: ["a", "b", "c"].map(dirty_package_json).into(),
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: Some(crate::disk::PnpmWorkspace::from_root(yaml)),
    yarn_flavour: None,
    yarnrc: None,
  };
  let err = disk
    .write_dirty(&io, None)
    .expect_err("a failed write must be an error")
    .to_string();
  let [a, b, c] = [0, 1, 2].map(|i| disk.package_json_files[i].filepath.clone());
  let yaml_path = disk.pnpm_workspace.as_ref().unwrap().root().filepath.clone();
  assert!(io.written_text(&a).is_some(), "file before the failure written");
  assert!(io.written_text(&c).is_some(), "file after the failure written");
  assert!(io.written_text(&b).is_none(), "failed file not written");
  assert!(
    err.contains(&b.display().to_string()),
    "error must name the failed file, got: {err}"
  );
  assert!(io.written_text(&yaml_path).is_some(), "writable yaml written");
  assert!(
    !err.contains(&yaml_path.display().to_string()),
    "error must not name the written yaml, got: {err}"
  );
  assert!(
    !err.contains(&a.display().to_string()),
    "error must not name a written file, got: {err}"
  );
  assert!(err.contains("permission denied"), "error must keep the cause, got: {err}");
}

/// Enough dirty files that they are written on several threads
#[test]
fn write_dirty_writes_many_files_and_reports_failures_in_file_order() {
  const FILES: usize = 200;
  let failing = [3usize, 57, 58, 199];
  let mut io = MockDiskIo::new();
  for i in failing {
    io.fail_write_at(&format!("p{i}/package.json"));
  }
  let package_json_files: Vec<_> = (0..FILES)
    .map(|i| {
      let mut file = json_file_from_value(json!({ "name": format!("p{i}") }));
      file.filepath = io.root().join(format!("p{i}")).join("package.json");
      // Every fifth file has nothing to write
      file.dirty = !i.is_multiple_of(5);
      file
    })
    .collect();
  let mut disk = Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files,
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace: None,
    yarn_flavour: None,
    yarnrc: None,
  };
  let errors = disk.write_dirty(&io, None).expect_err("failed writes must be an error");
  let failed_paths: Vec<PathBuf> = errors.0.iter().map(|error| error.path.clone()).collect();
  let expected_failed_paths: Vec<PathBuf> = failing.iter().map(|i| disk.package_json_files[*i].filepath.clone()).collect();
  assert_eq!(failed_paths, expected_failed_paths, "errors are in file order");
  for (i, file) in disk.package_json_files.iter().enumerate() {
    let was_dirty = !i.is_multiple_of(5);
    let fails = failing.contains(&i);
    match io.written_text(&file.filepath) {
      Some(written) => {
        assert!(was_dirty && !fails, "p{i} should not have been written");
        assert_eq!(written, format!("{{\n  \"name\": \"p{i}\"\n}}\n"), "p{i} holds its own contents");
      }
      None => assert!(!was_dirty || fails, "p{i} should have been written"),
    }
    assert_eq!(file.dirty, fails, "only a file which failed to write is still dirty (p{i})");
  }
}

#[test]
fn write_json_file_keeps_crlf_on_every_line_of_a_package_json() {
  let io = MockDiskIo::new();
  let path = io.root().join("crlf/package.json");
  let mut file = crate::disk::parse_json_file(nested_json_raw("\r\n"), path.clone()).expect("fixture must parse");
  set_prop(&mut file, "/dependencies/react", json!("18.0.0"));
  crate::disk::write_json_file(&mut file, &io, None).expect("write must succeed");
  let written = io.written_text(&path).expect("dirty file written");
  assert!(written.contains("\"react\": \"18.0.0\""), "edit applied:\n{written:?}");
  assert_all_breaks_are_crlf(&written, 10);
}

mod walk {
  use {
    crate::disk::{
      DiskIo, LiveDiskIo, PackageJsonRead, read_package_jsons,
      walk::{sort_into_walk_order, walk_builder, walk_in_parallel, walk_sequentially},
      walk_scope::WalkScope,
    },
    std::{
      fs,
      path::{Path, PathBuf},
      sync::Arc,
    },
  };

  fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name)
  }

  fn builder(root: &Path, patterns: &[&str]) -> (ignore::WalkBuilder, Arc<WalkScope>) {
    let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
    walk_builder(root, &patterns)
  }

  /// The same walk, entering every directory
  fn unpruned(root: &Path, patterns: &[&str]) -> (ignore::WalkBuilder, Arc<WalkScope>) {
    let owned: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
    (builder(root, patterns).0, Arc::new(WalkScope::everything(root, &owned)))
  }

  #[test]
  fn parallel_walk_yields_the_same_paths_in_the_same_order_as_the_sequential_walk() {
    let cases: [(&str, &[&str]); 5] = [
      ("fluid-framework", &["package.json", "**/package.json"]),
      ("fluid-framework", &["packages/**/package.json", "!**/test/**"]),
      (
        "fluid-framework",
        &["examples/*/*/package.json", "azure/**/package.json", "package.json"],
      ),
      ("the-repo", &["package.json", "apps/*/package.json", "libs/*/package.json"]),
      ("issue-334", &["**/package.json"]),
    ];
    for (name, patterns) in cases {
      let root = fixture(name);
      let (builder, scope) = builder(&root, patterns);
      let expected = walk_sequentially(&mut builder.clone(), &scope);
      assert!(!expected.is_empty(), "{name} {patterns:?} should match files");
      // Thread scheduling differs from run to run, the result must not
      for attempt in 0..20 {
        let actual = walk_in_parallel(&builder, &scope, None).expect("walk without errors");
        assert_eq!(actual, expected, "{name} {patterns:?} attempt {attempt}");
      }
    }
  }

  /// The path and contents of each file read, which must all have parsed
  fn parsed(reads: Vec<PackageJsonRead>) -> Vec<(PathBuf, serde_json::Value)> {
    reads
      .into_iter()
      .map(|read| match read {
        PackageJsonRead::Parsed(file) => (file.filepath, file.contents),
        other => panic!("expected every fixture file to parse, got {other:?}"),
      })
      .collect()
  }

  #[test]
  fn reading_files_while_walking_returns_the_same_as_walking_and_then_reading() {
    let io = LiveDiskIo::new();
    let root = fixture("fluid-framework");
    let patterns = ["package.json".to_string(), "**/package.json".to_string()];
    let root_package_json = root.join("package.json");
    let (mut builder, scope) = walk_builder(&root, &patterns);
    let expected_paths = walk_sequentially(&mut builder, &scope);
    let expected_reads = parsed(read_package_jsons(&io, &expected_paths, Some(&root_package_json)));
    assert!(expected_paths.contains(&root_package_json), "the root is found");
    assert_eq!(expected_reads.len(), expected_paths.len() - 1, "every file but the root is read");
    // Thread scheduling differs from run to run, the result must not
    for attempt in 0..10 {
      let found = io.find_and_read_package_jsons(&root, &patterns, Some(&root_package_json));
      assert_eq!(found.paths, expected_paths, "paths of attempt {attempt}");
      assert_eq!(parsed(found.reads), expected_reads, "reads of attempt {attempt}");
    }
  }

  #[test]
  fn reading_files_while_walking_reads_every_file_when_none_is_excepted() {
    let io = LiveDiskIo::new();
    let root = fixture("the-repo");
    let patterns = ["**/package.json".to_string()];
    let found = io.find_and_read_package_jsons(&root, &patterns, None);
    let read_paths: Vec<PathBuf> = parsed(found.reads).into_iter().map(|(path, _)| path).collect();
    assert!(!found.paths.is_empty());
    assert_eq!(read_paths, found.paths);
  }

  #[test]
  fn parallel_walk_declines_when_the_root_cannot_be_read() {
    let root = fixture("does-not-exist");
    let (builder, scope) = builder(&root, &["**/package.json"]);
    assert_eq!(walk_in_parallel(&builder, &scope, None), None);
  }

  #[test]
  fn files_are_ordered_depth_first_by_name_whatever_order_they_were_seen_in() {
    let root = Path::new("/root");
    // Not in name order, and directories are interleaved as if read by
    // different threads
    let found: Vec<PathBuf> = [
      "package.json",
      "apple/package.json",
      "zebra/package.json",
      "zebra/nested/package.json",
      "apple-pie/package.json",
    ]
    .iter()
    .map(|path| root.join(path))
    .collect();
    let actual = sort_into_walk_order(found);
    let expected: Vec<PathBuf> = [
      "apple/package.json",
      "apple-pie/package.json",
      "package.json",
      "zebra/nested/package.json",
      "zebra/package.json",
    ]
    .iter()
    .map(|path| root.join(path))
    .collect();
    assert_eq!(actual, expected);
  }

  fn scope(patterns: &[&str]) -> WalkScope {
    let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
    WalkScope::new(Path::new("/root"), &patterns)
  }

  fn may_contain(scope: &WalkScope, dir: &str) -> bool {
    scope.may_contain_matches(&Path::new("/root").join(dir))
  }

  #[test]
  fn a_pattern_without_double_star_reaches_only_as_deep_as_it_is_long() {
    let scope = scope(&["/package.json", "packages/*/package.json"]);
    assert!(may_contain(&scope, "packages"));
    assert!(may_contain(&scope, "packages/a"));
    assert!(
      !may_contain(&scope, "packages/a/src"),
      "the pattern names a file two levels down, not three"
    );
    assert!(!may_contain(&scope, "docs"), "nothing matches outside packages");
    assert!(!may_contain(&scope, "apps/a"));
  }

  #[test]
  fn each_part_of_a_pattern_is_matched_against_one_directory_name() {
    let scope = scope(&["apps/web-*/package.json", "libs/[ab]?/x/package.json"]);
    assert!(may_contain(&scope, "apps/web-admin"));
    assert!(!may_contain(&scope, "apps/api"));
    assert!(may_contain(&scope, "libs/a1"));
    assert!(may_contain(&scope, "libs/a1/x"));
    assert!(!may_contain(&scope, "libs/c1"));
    assert!(!may_contain(&scope, "libs/a1/y"));
  }

  #[test]
  fn double_star_reaches_any_depth_from_where_it_appears() {
    let scope = scope(&["packages/**/package.json"]);
    assert!(may_contain(&scope, "packages"));
    assert!(may_contain(&scope, "packages/a/b/c/d"));
    assert!(!may_contain(&scope, "tools"));
    assert!(may_contain(&self::scope(&["**/package.json"]), "anything/at/all"));
  }

  #[test]
  fn an_exclude_of_everything_inside_a_directory_rules_it_out() {
    let scope = scope(&[
      "packages/**/package.json",
      "!**/src/**/package.json",
      "!**/dist/**/package.json",
      "/package.json",
    ]);
    assert!(may_contain(&scope, "packages/a"));
    assert!(!may_contain(&scope, "packages/a/src"));
    assert!(!may_contain(&scope, "packages/a/dist"));
    assert!(may_contain(&scope, "packages/a/test"));
    assert!(may_contain(&scope, "packages/src-utils"), "only a directory called src is excluded");
    assert!(!may_contain(&scope, "src"), "nothing includes it in the first place");
  }

  #[test]
  fn an_exclude_does_not_rule_out_a_directory_a_later_include_reaches() {
    let scope = scope(&[
      "packages/**/package.json",
      "!**/src/**/package.json",
      "packages/a/src/fixtures/*/package.json",
    ]);
    assert!(may_contain(&scope, "packages/a/src"), "the last pattern puts files in here back");
    assert!(may_contain(&scope, "packages/a/src/fixtures"));
    assert!(!may_contain(&scope, "packages/b/src"), "the last pattern cannot reach in here");
  }

  #[test]
  fn an_exclude_does_not_rule_out_files_with_another_name() {
    let scope = scope(&["packages/**/package.json", "packages/**/deno.json", "!**/src/**/package.json"]);
    assert!(may_contain(&scope, "packages/a/src"), "a deno.json in here is still included");
  }

  #[test]
  fn an_exclude_before_the_include_does_not_rule_anything_out() {
    let scope = scope(&["!**/src/**/package.json", "packages/**/package.json"]);
    assert!(may_contain(&scope, "packages/a/src"), "the include comes last and wins");
  }

  #[test]
  fn braces_and_extglobs_are_reasoned_about_like_any_other_pattern() {
    let scope = scope(&["packages/{a,group/c}/package.json", "apps/@(web|api)/package.json"]);
    assert!(may_contain(&scope, "packages/a"));
    assert!(may_contain(&scope, "packages/group/c"));
    assert!(!may_contain(&scope, "packages/b"));
    assert!(may_contain(&scope, "apps/api"));
    assert!(!may_contain(&scope, "apps/docs"));
  }

  #[test]
  fn a_name_without_a_slash_is_only_looked_for_at_the_root() {
    let scope = scope(&["package.json"]);
    assert!(
      !may_contain(&scope, "packages"),
      "as in node-glob, not at any depth as in .gitignore"
    );
  }

  #[test]
  fn dot_directories_are_entered_only_when_a_pattern_names_them() {
    assert!(!may_contain(&scope(&["**/package.json"]), ".turbo"));
    assert!(!may_contain(&scope(&["packages/*/package.json"]), "packages/.hidden"));
    assert!(may_contain(&scope(&["packages/.*/package.json"]), "packages/.hidden"));
    assert!(may_contain(&scope(&["packages/.hidden/package.json"]), "packages/.hidden"));
  }

  #[test]
  fn an_exclude_does_not_rule_out_a_dot_directory_an_include_names() {
    // `**` in the exclude does not reach into `.config`
    let scope = scope(&["packages/**/src/.config/package.json", "!**/src/**/package.json"]);
    assert!(may_contain(&scope, "packages/a/src"));
  }

  #[test]
  fn nothing_is_entered_when_nothing_is_included() {
    for patterns in [&["!**/src/**/package.json"][..], &[]] {
      let scope = scope(patterns);
      assert!(!may_contain(&scope, "docs"), "{patterns:?}");
      assert!(!may_contain(&scope, "packages/a/src"), "{patterns:?}");
    }
  }

  /// A throwaway tree on the real disk
  pub(super) struct Tree(pub(super) PathBuf);

  impl Tree {
    /// A tree holding `files`, as `(relative path, contents)`
    pub(super) fn holding(name: &str, files: &[(&str, &str)]) -> Self {
      let root = std::env::temp_dir().join(format!("syncpack-walk-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      fs::create_dir_all(&root).expect("create root");
      for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a file is in a directory")).expect("create dir");
        fs::write(path, contents).expect("write file");
      }
      // Canonical, as the walk reports paths under it
      Self(root.canonicalize().expect("canonical root"))
    }

    /// A tree with a package.json and a deno.json in every directory
    fn new(name: &str) -> Self {
      let dirs = [
        "",
        "packages",
        "packages/a",
        "packages/a/src",
        "packages/a/src/fixtures",
        "packages/a/src/fixtures/one",
        "packages/a/dist",
        "packages/a/test",
        "packages/b",
        "packages/b/src",
        "packages/b/lib",
        "packages/b/lib/deep",
        "packages/src",
        "packages/.cache",
        "packages/a/src/.config",
        "apps",
        "apps/web-admin",
        "apps/web-admin/src",
        "apps/api",
        "docs",
        "docs/src",
        "tools",
        "tools/build",
        "tools/build/src",
        "node_modules",
        "node_modules/x",
      ];
      let tree = Self::holding(name, &[]);
      for dir in dirs {
        fs::create_dir_all(tree.0.join(dir)).expect("create dir");
        for file in ["package.json", "deno.json", "notes.txt"] {
          fs::write(tree.0.join(dir).join(file), "{}").expect("write file");
        }
      }
      tree
    }
  }

  impl Drop for Tree {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  #[test]
  fn skipping_directories_never_changes_what_is_found() {
    let tree = Tree::new("equivalence");
    let root = &tree.0;
    let pattern_sets: [&[&str]; 20] = [
      &["/package.json", "packages/*/package.json"],
      &["packages/**/package.json"],
      &["**/package.json"],
      &[
        "packages/**/package.json",
        "!**/src/**/package.json",
        "!**/dist/**/package.json",
        "/package.json",
      ],
      &[
        "packages/**/package.json",
        "!**/src/**/package.json",
        "packages/a/src/fixtures/*/package.json",
      ],
      &["packages/**/package.json", "packages/**/deno.json", "!**/src/**/package.json"],
      &["!**/src/**/package.json", "packages/**/package.json"],
      &["apps/web-*/package.json", "tools/*/src/package.json"],
      &["apps/**/package.json", "!apps/api/package.json"],
      &["packages/*/package.json", "!packages/b/package.json", "/package.json"],
      &["**/package.json", "!**/lib/**/package.json", "!docs/**/package.json"],
      &["packages/*/*/package.json", "!**/test/**/package.json"],
      &["package.json"],
      &["packages/{a,b}/package.json"],
      &["packages/**/*.json", "!**/src/**/package.json"],
      &[
        "packages/a/**/package.json",
        "!packages/a/src/**/package.json",
        "packages/a/src/package.json",
      ],
      &["packages/.*/package.json", "packages/**/.config/package.json"],
      &["packages/**/src/.config/package.json", "!**/src/**/package.json"],
      &["{packages,apps}/@(a|web-*)/package.json", "packages/!(a)/package.json"],
      &["packages/{a,b}/{src,lib}/package.json", "!packages/a/../b/**/package.json"],
    ];
    for patterns in pattern_sets {
      let (mut everywhere, everything) = unpruned(root, patterns);
      let expected = walk_sequentially(&mut everywhere, &everything);
      let (mut pruned, scope) = builder(root, patterns);
      assert_eq!(walk_sequentially(&mut pruned, &scope), expected, "sequential walk of {patterns:?}");
      for attempt in 0..5 {
        let actual = walk_in_parallel(&pruned, &scope, None).expect("walk without errors");
        assert_eq!(actual, expected, "parallel walk of {patterns:?}, attempt {attempt}");
      }
    }
  }

  #[test]
  fn directories_which_cannot_hold_a_match_are_not_entered() {
    let tree = Tree::new("pruning");
    let root = &tree.0;
    let (_, scope) = builder(root, &["packages/**/package.json", "!**/src/**/package.json", "/package.json"]);
    for (dir, entered) in [
      ("packages", true),
      ("packages/a", true),
      ("packages/a/test", true),
      ("packages/a/src", false),
      ("packages/b/src", false),
      ("packages/src", false),
      ("docs", false),
      ("apps", false),
      ("tools", false),
    ] {
      assert_eq!(scope.may_contain_matches(&root.join(dir)), entered, "{dir}");
    }
  }

  /// The files found in `tree` and then read, relative to it
  fn found(tree: &Tree, patterns: &[&str]) -> Vec<PathBuf> {
    let patterns: Vec<String> = patterns.iter().map(|pattern| pattern.to_string()).collect();
    let found = LiveDiskIo::new().find_and_read_package_jsons(&tree.0, &patterns, None);
    parsed(found.reads)
      .into_iter()
      .map(|(path, _)| path.strip_prefix(&tree.0).expect("found inside the tree").to_path_buf())
      .collect()
  }

  fn paths(relative: &[&str]) -> Vec<PathBuf> {
    relative.iter().map(PathBuf::from).collect()
  }

  /// Each `.gitignore` test names directories which a developer's own global
  /// gitignore is unlikely to, and shows they are found without the file
  #[test]
  fn a_directory_listed_in_the_roots_gitignore_is_left_out() {
    let tree = Tree::holding(
      "root-gitignore",
      &[
        (".gitignore", "left-out-by-root/\n"),
        ("apps/other/left-out-by-root/package.json", "{}"),
        ("apps/other/package.json", "{}"),
      ],
    );
    assert_eq!(found(&tree, &["**/package.json"]), paths(&["apps/other/package.json"]));
    fs::remove_file(tree.0.join(".gitignore")).expect("remove .gitignore");
    assert_eq!(
      found(&tree, &["**/package.json"]),
      paths(&["apps/other/left-out-by-root/package.json", "apps/other/package.json"])
    );
  }

  #[test]
  fn a_dot_directory_named_by_a_pattern_is_left_out_when_gitignore_lists_it() {
    let tree = Tree::holding(
      "ignored-dot-directory",
      &[
        (".gitignore", ".left-out-dot/\n"),
        ("apps/other/.left-out-dot/package.json", "{}"),
        ("apps/other/package.json", "{}"),
      ],
    );
    let patterns = ["apps/*/package.json", "apps/*/.left-out-dot/package.json"];
    assert_eq!(found(&tree, &patterns), paths(&["apps/other/package.json"]));
    fs::remove_file(tree.0.join(".gitignore")).expect("remove .gitignore");
    assert_eq!(
      found(&tree, &patterns),
      paths(&["apps/other/.left-out-dot/package.json", "apps/other/package.json"])
    );
  }

  #[test]
  fn a_gitignore_below_the_root_leaves_out_what_it_lists_beneath_it() {
    let tree = Tree::holding(
      "nested-gitignore",
      &[
        ("apps/other/left-out-below/package.json", "{}"),
        ("apps/test/.gitignore", "left-out-below/\n"),
        ("apps/test/left-out-below/package.json", "{}"),
        ("apps/test/package.json", "{}"),
      ],
    );
    assert_eq!(
      found(&tree, &["**/package.json"]),
      paths(&["apps/other/left-out-below/package.json", "apps/test/package.json"])
    );
    fs::remove_file(tree.0.join("apps/test/.gitignore")).expect("remove .gitignore");
    assert_eq!(
      found(&tree, &["**/package.json"]),
      paths(&[
        "apps/other/left-out-below/package.json",
        "apps/test/left-out-below/package.json",
        "apps/test/package.json"
      ])
    );
  }

  #[test]
  fn node_modules_is_never_walked() {
    let tree = Tree::holding(
      "node-modules",
      &[
        ("package.json", "{}"),
        ("node_modules/x/package.json", "{}"),
        ("packages/a/package.json", "{}"),
        ("packages/a/node_modules/y/package.json", "{}"),
      ],
    );
    assert_eq!(
      found(&tree, &["**/package.json"]),
      paths(&["package.json", "packages/a/package.json"])
    );
  }

  #[test]
  fn a_directory_named_like_a_matching_file_is_not_read() {
    let tree = Tree::holding(
      "directory-named-package-json",
      &[
        ("package.json", "{}"),
        ("packages/c/package.json/README.md", "a directory, not a package.json"),
      ],
    );
    assert_eq!(found(&tree, &["**/package.json"]), paths(&["package.json"]));
  }

  #[cfg(unix)]
  #[test]
  fn a_package_json_which_is_a_link_to_a_file_is_found() {
    let tree = Tree::holding("linked-package-json", &[("shared/a.json", "{}")]);
    for name in ["a", "b"] {
      fs::create_dir_all(tree.0.join("packages").join(name)).expect("create dir");
    }
    std::os::unix::fs::symlink("../../shared/a.json", tree.0.join("packages/a/package.json")).expect("link to a file");
    // A link to nothing is passed over
    std::os::unix::fs::symlink("../../nowhere.json", tree.0.join("packages/b/package.json")).expect("link to nothing");
    assert_eq!(found(&tree, &["packages/*/package.json"]), paths(&["packages/a/package.json"]));
  }

  /// Workspace patterns are meant to behave as they do in node-glob, which is
  /// what JavaScript developers expect. The expected answers here are
  /// node-glob 14's own, recorded by running it against the same files, apart
  /// from the few marked as syncpack's own.
  mod like_node_glob {
    use {
      super::Tree,
      crate::{cli::Cli, disk::LiveDiskIo, env::Env, errors::SyncpackError, syncpack::syncpack, test::mock},
      serde_json::json,
      std::{collections::BTreeSet, fs, path::Path},
    };

    /// A project holding a package.json in each of these folders, and one at
    /// the root whose workspaces are the pattern under test.
    const FOLDERS: &[&str] = &[
      "packages/a",
      "packages/b",
      "packages/.hidden",
      "packages/group/c",
      "packages/group/deep/d",
      "apps/web",
      "a",
      "Packages2/e",
      "packages/x[1]",
      "packages/node_modules/n",
    ];

    /// Each workspace pattern and the folders node-glob finds a package.json
    /// in, other than the root, for `<pattern>/package.json`. Patterns which
    /// already end in `.json` are used as they are.
    const FILE_PATTERNS: &[(&str, &[&str])] = &[
      ("packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
      ("./packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
      ("packages/*/", &["packages/a", "packages/b", "packages/x[1]"]),
      (
        "packages/**",
        &[
          "packages/a",
          "packages/b",
          "packages/group/c",
          "packages/group/deep/d",
          "packages/x[1]",
        ],
      ),
      (
        "packages/**/*",
        &[
          "packages/a",
          "packages/b",
          "packages/group/c",
          "packages/group/deep/d",
          "packages/x[1]",
        ],
      ),
      (
        "**",
        &[
          "Packages2/e",
          "a",
          "apps/web",
          "packages/a",
          "packages/b",
          "packages/group/c",
          "packages/group/deep/d",
          "packages/x[1]",
        ],
      ),
      ("*", &["a"]),
      ("**/a", &["a", "packages/a"]),
      ("a", &["a"]),
      (".", &[]),
      ("./", &[]),
      ("packages/{a,b}", &["packages/a", "packages/b"]),
      ("{packages,apps}/*", &["apps/web", "packages/a", "packages/b", "packages/x[1]"]),
      ("packages/{a,group/c}", &["packages/a", "packages/group/c"]),
      ("packages/?", &["packages/a", "packages/b"]),
      ("packages/[ab]", &["packages/a", "packages/b"]),
      ("packages/@(a|b)", &["packages/a", "packages/b"]),
      ("packages/!(a)", &["packages/b", "packages/x[1]"]),
      ("packages/+(a)", &["packages/a"]),
      ("packages/.*", &["packages/.hidden"]),
      ("packages/.hidden", &["packages/.hidden"]),
      ("packages/group/../a", &["packages/a"]),
      ("packages//a", &["packages/a"]),
      ("packages/x\\[1\\]", &["packages/x[1]"]),
      // A backslash escapes the `a`, it is not a path separator
      ("packages\\a", &[]),
      ("packages/*/package.json", &["packages/a", "packages/b", "packages/x[1]"]),
      (
        "**/package.json",
        &[
          "Packages2/e",
          "a",
          "apps/web",
          "packages/a",
          "packages/b",
          "packages/group/c",
          "packages/group/deep/d",
          "packages/x[1]",
        ],
      ),
      ("package.json", &[]),
      ("packages/{a..b}", &["packages/a", "packages/b"]),
      ("packages/[!a]", &["packages/b"]),
      ("apps/*{,/*}", &["apps/web"]),
      // A name starting with `.` is matched only by a `.` the pattern spells
      // out, which may be inside an extglob or a class
      ("packages/@(.hidden|a)", &["packages/.hidden", "packages/a"]),
      ("packages/?(.hidden)", &["packages/.hidden"]),
      ("packages/*(.hidden)", &["packages/.hidden"]),
      ("packages/+(.hidden)", &["packages/.hidden"]),
      ("packages/[.]hidden", &["packages/.hidden"]),
      ("packages/*.hidden", &[]),
      ("packages/[!a]hidden", &[]),
      // `..` after `**` is the parent of each folder `**` matches
      ("packages/**/../a", &["a", "packages/a"]),
      ("{x,packages}/**//../.hidden", &["packages/.hidden"]),
      ("packages/group/**/../c", &["packages/group/c"]),
      // node-glob reads this as an absolute path, so finds nothing. Syncpack has
      // always read it from the project's root, and keeps doing so.
      ("/packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
    ];

    /// node-glob ignores case where the file system does: on macOS and Windows.
    /// It reports what it found in the pattern's case, syncpack in the case on
    /// disk.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    const CASE_PATTERNS: &[(&str, &[&str])] = &[("PACKAGES/*", &["packages/a", "packages/b", "packages/x[1]"])];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const CASE_PATTERNS: &[(&str, &[&str])] = &[("PACKAGES/*", &[])];

    /// The folders, other than the root, of the packages read when the root's
    /// workspaces are `[pattern]`
    async fn folders_found(root: &Path, pattern: &str) -> Vec<String> {
      let root_json = json!({ "name": "root", "workspaces": [pattern] });
      fs::write(root.join("package.json"), root_json.to_string()).expect("write root package.json");
      let cli = Cli {
        cwd: root.to_path_buf(),
        ..mock::cli()
      };
      let env = Env::from_pairs("linux", Vec::<(String, String)>::new());
      let ctx = match syncpack(cli, &LiveDiskIo::new(), &env, None).await {
        Ok((ctx, _)) => ctx,
        // The pattern matches no file at all
        Err(SyncpackError::NoSourcesMatched(_)) => return vec![],
        Err(error) => panic!("{pattern}: {error}"),
      };
      let found: BTreeSet<String> = ctx
        .disk
        .package_json_files
        .iter()
        .map(|file| {
          let folder = file
            .filepath
            .strip_prefix(root)
            .expect("found inside the tree")
            .parent()
            .expect("a file is in a folder");
          // With `/` between the parts on every platform, as the tables are
          let parts: Vec<_> = folder.components().map(|part| part.as_os_str().to_string_lossy()).collect();
          parts.join("/")
        })
        .filter(|folder| !folder.is_empty())
        .collect();
      found.into_iter().collect()
    }

    async fn assert_cases(root: &Path, cases: &[(&str, &[&str])]) {
      let mut failures: Vec<String> = vec![];
      for (pattern, expected) in cases {
        let actual = folders_found(root, pattern).await;
        if actual != *expected {
          failures.push(format!("{pattern:<24} expected {expected:?}\n{:<24} actual   {actual:?}", ""));
        }
      }
      assert!(
        failures.is_empty(),
        "{} of {} patterns differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
      );
    }

    #[tokio::test]
    async fn workspace_patterns_find_what_node_glob_finds() {
      let files: Vec<(String, &str)> = FOLDERS.iter().map(|folder| (format!("{folder}/package.json"), "{}")).collect();
      let files: Vec<(&str, &str)> = files.iter().map(|(path, contents)| (path.as_str(), *contents)).collect();
      let tree = Tree::holding("like-node-glob", &files);
      assert_cases(&tree.0, FILE_PATTERNS).await;
      assert_cases(&tree.0, CASE_PATTERNS).await;
    }
  }
}

/// What is read from and written to a file is its exact bytes
mod files_on_the_real_disk {
  use {
    super::walk::Tree,
    crate::{
      catalog_name::CatalogName,
      disk::{DiskIo, LiveDiskIo, insert_catalog_definition, render_yaml_bytes},
      specifier::Specifier,
    },
    serde_json::{Value, json},
    std::fs,
  };

  fn crlf(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\r\n")).collect()
  }

  #[test]
  fn a_package_json_keeps_crlf_through_a_read_and_a_write() {
    let package_json = |version: &str| crlf(&["{", r#"  "name": "a","#, &format!(r#"  "version": "{version}""#), "}"]);
    let tree = Tree::holding("crlf-package-json", &[("package.json", &package_json("1.0.0"))]);
    let path = tree.0.join("package.json");
    let io = LiveDiskIo::new();
    let mut file = io.read_json_file::<Value>(&path).expect("the file exists").expect("it parses");
    file.contents["version"] = json!("2.0.0");
    io.write_json_file(&file).expect("the file is writable");
    assert_eq!(fs::read_to_string(&path).expect("read"), package_json("2.0.0"));
  }

  #[test]
  fn writing_bytes_creates_the_folders_which_do_not_exist_yet() {
    let tree = Tree::holding("write-into-missing-folders", &[]);
    let path = tree.0.join("cache").join("syncpack").join("cache.json");
    LiveDiskIo::new().write_bytes(&path, b"{}").expect("the folders are created");
    assert_eq!(fs::read(&path).expect("read"), b"{}");
  }

  #[test]
  fn pnpm_workspace_yaml_keeps_crlf_through_a_read_and_a_write() {
    let before = crlf(&["packages:", "  - 'packages/*'"]);
    let tree = Tree::holding("crlf-pnpm-workspace", &[("pnpm-workspace.yaml", &before)]);
    let path = tree.0.join("pnpm-workspace.yaml");
    let io = LiveDiskIo::new();
    let mut yaml = io.read_pnpm_yaml_file(&path).expect("the file exists").expect("it parses");
    insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^17.0.0"));
    let bytes = render_yaml_bytes(&yaml).expect("the edit renders");
    io.write_bytes(&path, &bytes).expect("the file is writable");
    assert_eq!(
      fs::read_to_string(&path).expect("read"),
      crlf(&["packages:", "  - 'packages/*'", "catalog:", "  react: ^17.0.0"])
    );
  }

  #[cfg(unix)]
  #[test]
  fn writing_a_read_only_package_json_is_an_error_and_leaves_it_unchanged() {
    use {
      crate::disk::DiskIoError,
      std::{io::ErrorKind, os::unix::fs::PermissionsExt},
    };
    let before = "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n";
    let tree = Tree::holding("read-only-package-json", &[("package.json", before)]);
    let path = tree.0.join("package.json");
    let io = LiveDiskIo::new();
    let mut file = io.read_json_file::<Value>(&path).expect("the file exists").expect("it parses");
    file.contents["version"] = json!("2.0.0");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("set permissions");
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
      eprintln!("skipped: the file is still writable, permissions are not enforced for this user (running as root?)");
      return;
    }
    let result = io.write_json_file(&file);
    assert!(
      matches!(&result, Err(DiskIoError::FileWrite(error)) if error.kind() == ErrorKind::PermissionDenied),
      "{result:?}"
    );
    assert_eq!(fs::read_to_string(&path).expect("read"), before);
  }
}

/// What `lint` makes of a project read from the real disk
mod lint_on_the_real_disk {
  use {
    super::walk::Tree,
    crate::{
      cli::Cli,
      context::Context,
      disk::LiveDiskIo,
      env::Env,
      errors::SyncpackError,
      instance::{InstanceState, ValidInstance::*},
      rcfile::from_disk::RcfileError,
      syncpack::syncpack,
      test::{
        expect::{ExpectedInstance, expect},
        mock,
      },
    },
  };

  /// What `lint` finds in `tree`, reading it all from the real disk
  async fn lint_on_the_real_disk(tree: &Tree) -> Context {
    let cli = Cli {
      cwd: tree.0.clone(),
      ..mock::cli()
    };
    let env = Env::from_pairs("linux", Vec::<(String, String)>::new());
    let (ctx, _) = syncpack(cli, &LiveDiskIo::new(), &env, None).await.expect("the project loads");
    ctx
  }

  #[tokio::test]
  async fn a_config_path_which_names_a_folder_is_not_a_config_file() {
    let tree = Tree::holding("config-is-a-folder", &[("package.json", r#"{"name":"root","version":"1.0.0"}"#)]);
    let cli = Cli {
      cwd: tree.0.clone(),
      config_path: Some(tree.0.join(".")),
      ..mock::cli()
    };
    let env = Env::from_pairs("linux", Vec::<(String, String)>::new());
    let error = syncpack(cli, &LiveDiskIo::new(), &env, None)
      .await
      .err()
      .expect("a folder cannot be read as a config file");
    assert!(
      matches!(
        &error,
        SyncpackError::RcfileError(RcfileError::InConfig { error, .. }) if matches!(**error, RcfileError::NotAConfigFile)
      ),
      "{error:?}"
    );
  }

  /// A `link:../a` specifier on real files satisfies local package `a`
  #[tokio::test]
  async fn a_link_to_a_local_package_is_satisfied_when_it_leads_to_the_directory_of_that_package() {
    let tree = Tree::holding(
      "link-to-local-package",
      &[
        ("package.json", r#"{"name":"root","version":"1.0.0","workspaces":["packages/*"]}"#),
        ("packages/a/package.json", r#"{"name":"a","version":"1.0.0"}"#),
        (
          "packages/b/package.json",
          r#"{"name":"b","version":"1.0.0","dependencies":{"a":"link:../a"}}"#,
        ),
      ],
    );
    let ctx = lint_on_the_real_disk(&tree).await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesLocal),
        dependency_name: "a",
        id: "a in /dependencies of b",
        actual: "link:../a",
        expected: Some("link:../a"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "b",
        id: "b in /version of b",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "root",
        id: "root in /version of root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// `.syncpackrc.yaml` is read from the real disk as a typed value
  #[tokio::test]
  async fn a_yaml_config_file_is_read() {
    let tree = Tree::holding(
      "yaml-config-file",
      &[
        (
          "package.json",
          r#"{"name":"root","version":"1.0.0","dependencies":{"react":"17.0.0"}}"#,
        ),
        (
          ".syncpackrc.yaml",
          "versionGroups:\n  - dependencies: [react]\n    isIgnored: true\n",
        ),
      ],
    );
    let ctx = lint_on_the_real_disk(&tree).await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "react",
        id: "react in /dependencies of root",
        actual: "17.0.0",
        expected: Some("17.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "root",
        id: "root in /version of root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// These run the `node` on the `PATH`, as the tests of JavaScript config
/// files in `tests/` do.
mod nodejs {
  use {
    crate::disk::{DiskIo, LiveDiskIo, NodeJsError},
    std::{
      path::Path,
      time::{Duration, Instant},
    },
  };

  /// What the script which loads a config file prints for `value`
  const PRINT_OK: &str = "console.log(JSON.stringify({ _tag: 'Ok', value: JSON.stringify({ indent: '    ' }), source: 'import' }));";
  const OK_LINE: &str = "{\"_tag\":\"Ok\",\"value\":\"{\\\"indent\\\":\\\"    \\\"}\",\"source\":\"import\"}\n";

  fn eval(script: &str) -> Result<String, NodeJsError> {
    LiveDiskIo::new().exec_node_command(Path::new(env!("CARGO_MANIFEST_DIR")), &["--eval", script])
  }

  #[test]
  fn a_result_is_returned_as_node_printed_it() {
    assert_eq!(eval(PRINT_OK).unwrap(), OK_LINE);
  }

  #[test]
  fn a_result_is_returned_without_waiting_for_node_to_exit() {
    // Node.js would run this for a minute
    let script = format!("{PRINT_OK} setTimeout(() => {{}}, 60000);");
    let start = Instant::now();
    assert_eq!(eval(&script).unwrap(), OK_LINE);
    assert!(start.elapsed() < Duration::from_secs(30), "took {:?}", start.elapsed());
  }

  #[test]
  fn a_result_is_returned_whatever_node_would_have_done_next() {
    let script = format!("{PRINT_OK} setTimeout(() => {{ console.log('more'); process.exit(3); }}, 500);");
    assert_eq!(eval(&script).unwrap(), OK_LINE);
  }

  #[test]
  fn a_result_longer_than_a_pipe_holds_is_returned_whole() {
    let script = "console.log(JSON.stringify({ _tag: 'Ok', value: 'x'.repeat(300000), source: 'import' }));";
    let stdout = eval(script).unwrap();
    assert_eq!(
      stdout.len(),
      "{\"_tag\":\"Ok\",\"value\":\"\",\"source\":\"import\"}\n".len() + 300_000
    );
    assert!(stdout.ends_with("\",\"source\":\"import\"}\n"));
  }

  #[test]
  fn all_output_is_returned_when_a_result_is_not_the_first_line() {
    let script = format!("console.log('loading'); {PRINT_OK} console.log('done');");
    assert_eq!(eval(&script).unwrap(), format!("loading\n{OK_LINE}done\n"));
  }

  #[test]
  fn an_error_result_waits_for_node_to_exit() {
    let script = "console.log(JSON.stringify({ _tag: 'Err', importError: 'a', requireError: 'b' })); console.log('after');";
    assert_eq!(
      eval(script).unwrap(),
      "{\"_tag\":\"Err\",\"importError\":\"a\",\"requireError\":\"b\"}\nafter\n"
    );
  }

  #[test]
  fn no_output_is_an_empty_string() {
    assert_eq!(eval("").unwrap(), "");
  }

  #[test]
  fn a_failure_before_any_result_reports_stderr() {
    match eval("console.error('it broke'); process.exit(2);") {
      Err(NodeJsError::ProcessFailed(stderr)) => assert_eq!(stderr, "it broke\n"),
      other => panic!("expected ProcessFailed, got {other:?}"),
    }
  }

  #[test]
  fn a_failure_after_other_output_reports_stderr() {
    let script = format!("console.log('loading'); {PRINT_OK} console.error('it broke'); process.exit(2);");
    match eval(&script) {
      Err(NodeJsError::ProcessFailed(stderr)) => assert_eq!(stderr, "it broke\n"),
      other => panic!("expected ProcessFailed, got {other:?}"),
    }
  }

  #[test]
  fn a_node_too_old_for_typescript_is_recognised() {
    match eval("console.error('bad option: --experimental-strip-types'); process.exit(9);") {
      Err(NodeJsError::CannotStripTypes) => {}
      other => panic!("expected CannotStripTypes, got {other:?}"),
    }
  }

  #[test]
  fn node_does_not_read_the_input_of_syncpack() {
    // Ends at once if stdin is closed, and never if it were inherited open
    let script = "process.stdin.on('data', () => {}); process.stdin.on('end', () => console.log('closed'));";
    assert_eq!(eval(script).unwrap(), "closed\n");
  }
}

/// Records `op` as production edits do: the patch and the same change to `contents`,
/// so the render reads back as `contents`.
fn push_patch(yaml: &mut crate::disk::YamlFile, op: PendingYamlOp) {
  fn mapping_at<'a>(value: &'a mut yaml_serde::Value, segments: &[String]) -> &'a mut yaml_serde::Mapping {
    segments
      .iter()
      .fold(value, |value, segment| value.get_mut(segment.as_str()).expect("segment exists"))
      .as_mapping_mut()
      .expect("a mapping")
  }
  match &op {
    PendingYamlOp::Replace { segments, value } => {
      let (key, parent) = segments.split_last().expect("a key");
      mapping_at(&mut yaml.contents, parent).insert(key.clone().into(), value.clone());
    }
    PendingYamlOp::Add { segments, key, value } => {
      mapping_at(&mut yaml.contents, segments).insert(key.clone().into(), value.clone());
    }
    PendingYamlOp::Remove { segments } => {
      let (key, parent) = segments.split_last().expect("a key");
      mapping_at(&mut yaml.contents, parent).remove(key.as_str());
    }
  }
  yaml.patches.push(op);
}

#[test]
fn render_yaml_bytes_replaces_and_removes_any_mapping_key_as_written() {
  let keys = [
    ("zoo:prod", "zoo:prod"),
    ("zoo:prod", "\"zoo:prod\""),
    ("qar>zoo:dev", "'qar>zoo:dev'"),
    ("a: b", "'a: b'"),
    ("a:", "\"a:\""),
    (":a", ":a"),
    ("a #b", "'a #b'"),
    ("a#b", "a#b"),
    ("a [b]", "a [b]"),
    ("[a]", "\"[a]\""),
    ("{a}", "'{a}'"),
    ("a\"b", "a\"b"),
    ("a\"b", "\"a\\\"b\""),
    ("a'b", "'a''b'"),
    ("a\\b", "\"a\\\\b\""),
    ("@scope/zoo@^1", "\"@scope/zoo@^1\""),
    ("a|b", "a|b"),
    ("*a", "'*a'"),
    ("a b", "a b"),
    ("-a", "-a"),
    ("?a", "\"?a\""),
  ];
  for (key, written) in keys {
    let raw = format!("overrides:\n  {written}: 0.8.0 # note\n  keep: 1.0.0\n");
    let segments = vec!["overrides".to_string(), key.to_string()];
    let mut replaced = yaml_from(&raw);
    push_patch(
      &mut replaced,
      PendingYamlOp::Replace {
        segments: segments.clone(),
        value: yaml_serde::Value::String("^1.0.0".to_string()),
      },
    );
    assert_eq!(
      render(&replaced),
      format!("overrides:\n  {written}: ^1.0.0 # note\n  keep: 1.0.0\n"),
      "replace {key:?} written as {written}"
    );
    let mut removed = yaml_from(&raw);
    push_patch(&mut removed, PendingYamlOp::Remove { segments });
    assert_eq!(
      render(&removed),
      "overrides:\n  keep: 1.0.0\n",
      "remove {key:?} written as {written}"
    );
  }
}

#[test]
fn render_yaml_bytes_adds_any_mapping_key_as_valid_yaml() {
  for key in [
    "zoo:prod",
    "qar>zoo:dev",
    "a: b",
    "a:",
    "a #b",
    "[a]",
    "{a}",
    "a\"b",
    "a'b",
    "a\\b",
    "@scope/zoo",
    "*a",
    "-a",
    "?a",
    "- a",
    "? a",
  ] {
    let mut yaml = yaml_from("overrides:\n  keep: 1.0.0\n");
    push_patch(
      &mut yaml,
      PendingYamlOp::Add {
        segments: vec!["overrides".to_string()],
        key: key.to_string(),
        value: yaml_serde::Value::String("^1.0.0".to_string()),
      },
    );
    let out = yaml_serde::from_str::<yaml_serde::Value>(&render(&yaml)).expect("output must be valid YAML");
    assert_eq!(
      out["overrides"][key],
      yaml_serde::Value::String("^1.0.0".to_string()),
      "add {key:?}"
    );
  }
}

#[test]
fn render_yaml_bytes_replaces_an_alias_without_touching_its_anchor() {
  let cases = [
    (
      "catalog:\n  react: &v 1.0.0\n  zoo: *v # note\n",
      "catalog:\n  react: &v 1.0.0\n  zoo: 3.0.0 # note\n",
    ),
    ("catalog: {react: &v 1.0.0, zoo: *v}\n", "catalog: {react: &v 1.0.0, zoo: 3.0.0}\n"),
    (
      "catalog: {react: &v 1.0.0, zoo: *v, b: 2}\n",
      "catalog: {react: &v 1.0.0, zoo: 3.0.0, b: 2}\n",
    ),
    (
      "catalog: {react: &v 1.0.0, \"zoo\" : *v}\n",
      "catalog: {react: &v 1.0.0, \"zoo\" : 3.0.0}\n",
    ),
  ];
  for (raw, expected) in cases {
    let mut yaml = yaml_from(raw);
    push_patch(
      &mut yaml,
      PendingYamlOp::Replace {
        segments: vec!["catalog".to_string(), "zoo".to_string()],
        value: yaml_serde::Value::String("3.0.0".to_string()),
      },
    );
    assert_eq!(render(&yaml), expected, "replace zoo in {raw:?}");
  }
}

/// Adds a catalog entry to `raw` and renders it, returning the render result.
fn render_after_adding_react(raw: &str) -> Result<Vec<u8>, DiskIoError> {
  let mut yaml = parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")).expect("fixture must load");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "react", &Specifier::new("^17.0.0"));
  render_yaml_bytes(&yaml)
}

fn assert_render_refuses_instead_of_writing_unparseable_yaml(raw: &str) {
  match render_after_adding_react(raw) {
    Ok(bytes) => panic!("render must refuse, but returned {:?}", String::from_utf8_lossy(&bytes)),
    Err(err) => {
      let message = format!("{err:?} {err}");
      let marker = raw.trim_matches(|c: char| c == '\u{FEFF}' || c.is_whitespace());
      assert!(
        marker.is_empty() || !message.contains(marker),
        "error must not include the file contents: {message}"
      );
    }
  }
}

#[test]
fn render_refuses_edits_that_would_not_read_back() {
  let double_bom = format!("{BOM}{BOM}packages:\n  - 'packages/*'\n");
  for raw in ["null\n", "~\n", "---\n...\n", double_bom.as_str()] {
    assert_render_refuses_instead_of_writing_unparseable_yaml(raw);
  }
  assert!(matches!(render_after_adding_react(&double_bom), Err(DiskIoError::YamlNotReadBack)));
}

const SECRET: &str = "SECRET-TOKEN-123";

fn yarn_io(yarnrc: impl Into<Vec<u8>>) -> MockDiskIo {
  let mut io = MockDiskIo::new();
  io.add_file("yarn.lock", String::new());
  io.add_bytes(".yarnrc.yml", &yarnrc.into());
  io
}

/// Every way a `.yarnrc.yml` can be unreadable: (label, contents, key text
/// which must not be quoted, phrase the error must contain).
fn unreadable_yarnrcs() -> Vec<(&'static str, Vec<u8>, &'static str, &'static str)> {
  let secret_key = "npmRegistries:\n  //r:SECRET-TOKEN-123@x: {}\n  //r:SECRET-TOKEN-123@x: {}\n";
  vec![
    (
      "syntax error",
      b"npmAuthToken: ok\ncatalog: [unclosed\n".to_vec(),
      "npmAuthToken",
      "not valid YAML at line",
    ),
    (
      "tagged secret",
      b"npmAuthToken: !!int SECRET-TOKEN-123\n".to_vec(),
      "npmAuthToken",
      "not valid YAML",
    ),
    (
      "repeated key",
      b"npmAuthToken: SECRET-TOKEN-123\nnpmAuthToken: other\n".to_vec(),
      "npmAuthToken",
      "not valid YAML",
    ),
    (
      "repeated secret key",
      secret_key.as_bytes().to_vec(),
      "npmRegistries",
      "not valid YAML",
    ),
    (
      "non-UTF-8 byte",
      b"# caf\xe9\nnpmAuthToken: SECRET-TOKEN-123\n".to_vec(),
      "npmAuthToken",
      "not valid UTF-8",
    ),
    (
      "scalar catalog",
      b"catalog: SECRET-TOKEN-123\n".to_vec(),
      "SECRET",
      "must map names to versions",
    ),
    (
      "sequence entry",
      b"catalog:\n  react: [x]\nnpmAuthToken: SECRET-TOKEN-123\n".to_vec(),
      "npmAuthToken",
      "must map names to versions",
    ),
  ]
}

#[test]
fn invalid_yarnrc_is_not_reported_when_the_package_manager_is_not_yarn() {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-lock.yaml", "lockfileVersion: '6.0'\n".to_string());
  io.add_file(".yarnrc.yml", "catalog: [unclosed\n".to_string());
  assert!(Disk::from_workspace(&io, io.root()).is_ok());
}

#[test]
fn debug_output_of_a_disk_with_a_yarnrc_omits_the_file_text() {
  let io = yarn_io(format!("npmAuthToken: \"{SECRET}\"\ncatalog:\n  react: ^18.3.1\n"));
  let disk = Disk::from_workspace(&io, io.root()).unwrap();
  assert!(!format!("{disk:?}").contains(SECRET), "Debug of Disk leaked .yarnrc.yml");
}

#[tokio::test]
async fn debug_output_of_a_context_with_a_yarnrc_omits_the_file_text() {
  let ctx = TestBuilder::new()
    .with_yarn_package_manager()
    .with_text_file(".yarnrc.yml", &format!("npmAuthToken: \"{SECRET}\"\ncatalog:\n  react: ^18.3.1\n"))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  assert!(
    ctx.instances.iter().any(|instance| instance.id.contains(".yarnrc.yml")),
    "the .yarnrc.yml must be loaded for this test to mean anything"
  );
  assert!(!format!("{ctx:?}").contains(SECRET), "Debug of Context leaked .yarnrc.yml");
}

#[test]
fn unreadable_yarnrc_is_reported_by_name_without_quoting_the_file() {
  for (label, contents, hidden_key, phrase) in unreadable_yarnrcs() {
    let io = yarn_io(contents);
    let err = Disk::from_workspace(&io, io.root()).expect_err("an unreadable .yarnrc.yml must be reported");
    assert!(
      matches!(err, DiskLoadError::Io(DiskIoError::YarnrcUnreadable { .. })),
      "[{label}] got {err:?}"
    );
    let display = format!("{err}");
    let debug = format!("{err:?}");
    assert!(display.contains(".yarnrc.yml"), "[{label}] Display must name the file: {display}");
    assert!(display.contains(phrase), "[{label}] Display must contain {phrase:?}: {display}");
    for (kind, text) in [("Display", &display), ("Debug", &debug)] {
      assert!(!text.contains(SECRET), "[{label}] {kind} leaked the file: {text}");
      assert!(!text.contains(hidden_key), "[{label}] {kind} quoted a key: {text}");
    }
  }
}

#[test]
fn a_yarnrc_which_cannot_be_read_is_not_reported_as_invalid_utf8() {
  let mut io = yarn_io("catalog:\n  react: ^18.3.1\n");
  io.fail_read_at(".yarnrc.yml");
  let display = Disk::from_workspace(&io, io.root())
    .expect_err("an unreadable .yarnrc.yml must be reported")
    .to_string();
  assert!(display.contains(".yarnrc.yml could not be read"), "{display}");
}

#[tokio::test]
async fn unreadable_yarnrc_aborts_the_command_without_quoting_the_file() {
  for (label, contents, _, phrase) in unreadable_yarnrcs() {
    let Ok(contents) = String::from_utf8(contents) else {
      continue;
    };
    let result = TestBuilder::new()
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", &contents)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .try_run_with_updates()
      .await;
    let Err(err) = result else {
      panic!("[{label}] an unreadable .yarnrc.yml must abort the command");
    };
    let text = format!("{err} {err:?}");
    assert!(text.contains(phrase), "[{label}] error must contain {phrase:?}: {text}");
    assert!(!text.contains(SECRET), "[{label}] the error leaked the file: {text}");
  }
}

#[test]
fn a_yarnrc_with_a_flow_style_placeholder_is_not_valid_yaml_as_yarn_reads_it() {
  let io = yarn_io("{catalog: {react: ^19.0.0}, cacheFolder: ${HOME}/c}\n");
  let err = Disk::from_workspace(&io, io.root()).expect_err("yarn has no placeholder retry, so the file is invalid");
  let display = err.to_string();
  assert!(
    display.contains(".yarnrc.yml is not valid YAML at line 1, column 43"),
    "got {display}"
  );
}

#[test]
fn a_double_quoted_escape_cannot_forge_a_placeholder_marker() {
  let yaml = yaml_from("{a: ${X}, b: \"syncpackplaceholder\\x30_0_\"}\n");
  assert_eq!(yaml.contents.get("a").and_then(|v| v.as_str()), Some("${X}"));
  assert_eq!(yaml.contents.get("b").and_then(|v| v.as_str()), Some("syncpackplaceholder0_0_"));
}

#[test]
fn thousands_of_placeholder_markers_in_the_text_still_leave_an_unused_one() {
  let markers = (0..5000)
    .map(|counter| format!("syncpackplaceholder{counter}_"))
    .collect::<Vec<_>>()
    .join(" ");
  let yaml = yaml_from(&format!("{{a: ${{X}}, b: \"{markers}\"}}\n# {markers}\n"));
  assert_eq!(yaml.contents.get("a").and_then(|v| v.as_str()), Some("${X}"));
  assert_eq!(yaml.contents.get("b").and_then(|v| v.as_str()), Some(markers.as_str()));
}

#[test]
fn a_double_quoted_line_continuation_cannot_forge_a_placeholder_marker() {
  let yaml = yaml_from("{a: ${X}, b: \"syncpackplace\\\n  holder0_0_\"}\n");
  assert_eq!(yaml.contents.get("a").and_then(|v| v.as_str()), Some("${X}"));
  assert_eq!(yaml.contents.get("b").and_then(|v| v.as_str()), Some("syncpackplaceholder0_0_"));
}

#[test]
fn invalid_pnpm_workspace_yaml_keeps_the_generic_yaml_error() {
  let mut io = MockDiskIo::new();
  io.add_file("pnpm-workspace.yaml", "catalogs:\n  tooling: [\n".to_string());
  let err = Disk::from_workspace(&io, io.root()).unwrap_err();
  assert!(matches!(err, DiskLoadError::Io(DiskIoError::YamlParse(_))), "got {err:?}");
  assert!(
    !format!("{err}").contains(".yarnrc.yml"),
    "pnpm error must not mention .yarnrc.yml: {err}"
  );
}

#[test]
fn insert_dep_name_with_whitespace_does_not_edit_a_numeric_key() {
  let mut yaml = yaml_from("catalog:\n  1: x\n");
  insert_catalog_definition(&mut yaml, &CatalogName::Default, "1 ", &Specifier::new("^18.0.0"));
  assert_eq!(yaml.patches.len(), 1, "exactly one patch expected");
  assert!(
    matches!(&yaml.patches[0], PendingYamlOp::Add { key, .. } if key == "1 "),
    "expected an Add of the key \"1 \", got {:?}",
    yaml.patches[0]
  );
}
