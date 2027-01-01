use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    dependency::{DependencyType, Strategy},
    disk::{Disk, File, detect_formatting, parse_yaml_file},
    instance::{InstanceState, ValidInstance::IsScopedOverride},
    source::SourceKind,
    sources::Sources,
  },
  serde_json::json,
  std::path::PathBuf,
};

fn pkg_json_dep_type(name: &str, path: &str, strategy: Strategy) -> DependencyType {
  DependencyType {
    name_path: None,
    name: name.to_string(),
    path: path.to_string(),
    strategy,
    source: SourceKind::PackageJson,
    catalog: None,
    is_custom: false,
  }
}

fn pnpm_yaml_user_dep_type(name: &str, path: &str) -> DependencyType {
  DependencyType {
    name_path: None,
    name: name.to_string(),
    path: path.to_string(),
    strategy: Strategy::VersionsByName,
    source: SourceKind::PnpmWorkspace,
    catalog: None,
    is_custom: false,
  }
}

fn auto_gen_pnpm_catalog_dep_type(catalog_name: CatalogName) -> DependencyType {
  DependencyType {
    name_path: None,
    name: catalog_name.dep_type_name("pnpmCatalog"),
    path: catalog_name.json_pointer(""),
    strategy: Strategy::VersionsByName,
    source: SourceKind::PnpmWorkspace,
    catalog: Some(catalog_name),
    is_custom: false,
  }
}

fn name_version_props_dep_type(name: &str, name_path: &str, path: &str) -> DependencyType {
  DependencyType {
    name_path: Some(name_path.to_string()),
    name: name.to_string(),
    path: path.to_string(),
    strategy: Strategy::NameAndVersionProps,
    source: SourceKind::PackageJson,
    catalog: None,
    is_custom: false,
  }
}

/// Build a `Disk` with N synthetic package.json files at /packages/{name}/package.json
/// plus optional yaml. Returns disk + all paths (used as user-pattern-filtered list).
fn disk_with_packages(values: &[serde_json::Value], yaml: Option<&str>) -> (Disk, Vec<PathBuf>) {
  let mut package_json_files: Vec<File<serde_json::Value>> = Vec::new();
  let mut all_paths: Vec<PathBuf> = Vec::new();
  for value in values {
    let name = value
      .pointer("/name")
      .and_then(|n| n.as_str())
      .unwrap_or("NAME_IS_MISSING")
      .to_string();
    let raw = serde_json::to_string_pretty(value).unwrap_or_default();
    let filepath = PathBuf::from(format!("/packages/{name}/package.json"));
    package_json_files.push(File {
      filepath: filepath.clone(),
      formatting: detect_formatting(&raw),
      contents: value.clone(),
      dirty: false,
    });
    all_paths.push(filepath);
  }
  let pnpm_workspace = yaml
    .and_then(|raw| parse_yaml_file(raw.to_string(), PathBuf::from("/test/pnpm-workspace.yaml")))
    .map(crate::disk::PnpmWorkspace::from_root);
  let disk = Disk {
    cwd: PathBuf::from("/test"),
    lerna_json: None,
    package_json_files,
    package_json_root_idx: None,
    package_manager: None,
    pnpm_workspace,
    yarn_flavour: None,
    yarnrc: None,
  };
  (disk, all_paths)
}

#[test]
fn sources_packages_iter_only_yields_packages() {
  let (disk, file_paths) = disk_with_packages(&[json!({"name": "a"}), json!({"name": "b"})], Some("packages: ['*']\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let names: Vec<&str> = sources.packages_iter().map(|(_, s)| s.name()).collect();
  assert_eq!(names, vec!["a", "b"], "yaml source must be excluded");
}

#[test]
fn sources_find_package_returns_idx_or_none() {
  let (disk, file_paths) = disk_with_packages(&[json!({"name": "a"}), json!({"name": "b"})], Some("packages: ['*']\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let a_idx = sources.find_package("a").expect("found a");
  let b_idx = sources.find_package("b").expect("found b");
  assert_eq!(a_idx.0, 0, "a is at arena slot 0");
  assert_eq!(b_idx.0, 1, "b is at arena slot 1");
  assert!(sources.find_package("missing").is_none());
}

#[test]
fn iter_skips_dep_type_with_mismatched_source() {
  let (disk, file_paths) = disk_with_packages(
    &[json!({
      "name": "a",
      "dependencies": { "react": "^18.0.0" }
    })],
    None,
  );
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![pnpm_yaml_user_dep_type("foo", "/catalog")];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert!(descriptors.is_empty(), "package source must not be iterated by yaml dep type");
}

#[test]
fn iter_emits_instance_for_matching_source() {
  let (disk, file_paths) = disk_with_packages(&[], Some("catalog:\n  react: ^18.0.0\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![auto_gen_pnpm_catalog_dep_type(CatalogName::Default)];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert_eq!(descriptors.len(), 1);
  assert_eq!(descriptors[0].name, "react");
  assert_eq!(
    descriptors[0].dependency_type.catalog,
    Some(CatalogName::Default),
    "expected catalog instance source"
  );
}

#[test]
fn iter_emits_catalog_variant_for_catalog_dep_type() {
  let (disk, file_paths) = disk_with_packages(&[], Some("catalogs:\n  react18:\n    react: ^18.0.0\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![auto_gen_pnpm_catalog_dep_type(CatalogName::Named("react18".to_string()))];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert_eq!(descriptors.len(), 1);
  assert_eq!(
    descriptors[0].dependency_type.catalog,
    Some(CatalogName::Named("react18".to_string())),
    "expected catalog source for catalog dep type"
  );
}

#[test]
fn iter_emits_package_variant_for_user_customtype_pnpm_workspace_source() {
  let (disk, file_paths) = disk_with_packages(&[], Some("foo:\n  react: ^18.0.0\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  // User customType reading yaml — not a catalog.
  let dep_types = vec![pnpm_yaml_user_dep_type("foo", "/foo")];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert_eq!(descriptors.len(), 1);
  assert!(
    descriptors[0].dependency_type.catalog.is_none(),
    "user customType yaml source must NOT produce a catalog instance"
  );
}

#[test]
fn iter_handles_versions_by_name_strategy() {
  let (disk, file_paths) = disk_with_packages(&[], Some("catalog:\n  react: ^18.0.0\n  vue: ^3.0.0\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![auto_gen_pnpm_catalog_dep_type(CatalogName::Default)];
  let mut names: Vec<String> = sources.iter_instances(&disk, &dep_types).map(|d| d.name.to_string()).collect();
  names.sort();
  assert_eq!(names, vec!["react".to_string(), "vue".to_string()]);
}

#[test]
fn iter_handles_name_and_version_props_strategy() {
  // Pick a non-`local` name to avoid the empty-version fallback baked into
  // the iteration.
  let dep_types = vec![name_version_props_dep_type("custom", "/name", "/version")];

  let (disk, file_paths) = disk_with_packages(
    &[json!({
      "name": "a",
      "dependencies": { "react": "^18.0.0" }
    })],
    None,
  );
  let sources = Sources::from_disk(&disk, &file_paths);
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert!(descriptors.is_empty(), "no /version → silent skip");

  let (disk, file_paths) = disk_with_packages(
    &[json!({
      "name": "a",
      "version": "1.2.3"
    })],
    None,
  );
  let sources = Sources::from_disk(&disk, &file_paths);
  let names: Vec<String> = sources.iter_instances(&disk, &dep_types).map(|d| d.name.to_string()).collect();
  assert_eq!(names, vec!["a".to_string()]);
}

#[test]
fn iter_silent_skip_on_no_match() {
  let (disk, file_paths) = disk_with_packages(&[], Some("# empty\n"));
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![DependencyType {
    name_path: Some("/catalog/name".to_string()),
    name: "weirdo".to_string(),
    path: "/catalog/version".to_string(),
    strategy: Strategy::NameAndVersionProps,
    source: SourceKind::PnpmWorkspace,
    catalog: None,
    is_custom: false,
  }];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert!(descriptors.is_empty());
}

#[test]
fn iter_local_package_names_excludes_yaml_sources() {
  // yaml's "name" is the literal "pnpm-workspace.yaml" — must NOT be treated
  // as a local package when computing is_local_dependency for catalog defs.
  let (disk, file_paths) = disk_with_packages(
    &[json!({"name": "real-package"})],
    Some("catalog:\n  pnpm-workspace.yaml: ^1.0.0\n  real-package: ^2.0.0\n"),
  );
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![auto_gen_pnpm_catalog_dep_type(CatalogName::Default)];
  let mut got: Vec<(String, bool)> = sources
    .iter_instances(&disk, &dep_types)
    .map(|d| (d.name.to_string(), d.is_local_dependency))
    .collect();
  got.sort();
  assert_eq!(
    got,
    vec![("pnpm-workspace.yaml".to_string(), false), ("real-package".to_string(), true),]
  );
}

#[test]
fn iter_pkg_json_dep_type_emits_package_variant() {
  let (disk, file_paths) = disk_with_packages(
    &[json!({
      "name": "a",
      "dependencies": { "react": "^18.0.0" }
    })],
    None,
  );
  let sources = Sources::from_disk(&disk, &file_paths);
  let dep_types = vec![pkg_json_dep_type("dev", "/dependencies", Strategy::VersionsByName)];
  let descriptors: Vec<_> = sources.iter_instances(&disk, &dep_types).collect();
  assert_eq!(descriptors.len(), 1);
  assert_eq!(descriptors[0].name, "react");
  assert!(descriptors[0].dependency_type.catalog.is_none());
}

#[test]
fn sources_from_disk_mirrors_package_json_files_one_to_one() {
  let (disk, all_paths) = disk_with_packages(&[json!({"name": "a"}), json!({"name": "b"})], None);
  let sources = Sources::from_disk(&disk, &all_paths);
  assert_eq!(sources.all.len(), 2, "no yaml: 1:1 with disk.package_json_files");

  let (disk_y, all_paths_y) = disk_with_packages(&[json!({"name": "a"}), json!({"name": "b"})], Some("packages: ['*']\n"));
  let sources_y = Sources::from_disk(&disk_y, &all_paths_y);
  assert_eq!(sources_y.all.len(), 3, "with yaml: +1 for PnpmYaml unit variant");
  assert_eq!(sources_y.pnpm_yaml_source_idx, Some(2), "yaml at tail slot");
}

mod via_full_pipeline {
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
  async fn iter_instances_pass1_bun_catalog_against_root_regardless_of_user_pattern() {
    // Bun catalog discovery against root pkg.json runs even when the user
    // `source` pattern excludes the root. The catalog instance still appears;
    // the root's non-catalog deps do not.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "root",
        "version": "0.0.0",
        "catalog": {"react": "^18.0.0"}
      }))
      .with_packages(vec![json!({
        "name": "a",
        "version": "0.0.0",
        "dependencies": {"foo": "1.0.0"}
      })])
      .with_config(json!({"source": ["packages/*"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of root",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn iter_instances_pass2_non_catalog_skips_non_user_sources() {
    // Bun root's regular `/dependencies` is NOT iterated when user `source`
    // pattern excludes root. Only the workspace package's dep surfaces.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "root",
        "version": "0.0.0",
        "dependencies": {"root-only": "1.0.0"}
      }))
      .with_packages(vec![json!({
        "name": "a",
        "version": "0.0.0",
        "dependencies": {"react": "^18.0.0"}
      })])
      .with_config(json!({"source": ["packages/*"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /dependencies of a",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn sources_user_source_indices_excludes_root_when_user_pattern_excludes_root() {
    // User pattern excludes root → root's /version + /dependencies are not
    // emitted; only the workspace package's instances appear.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "root",
        "version": "0.0.0",
        "dependencies": {"root-only": "1.0.0"}
      }))
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0"}),
        json!({"name": "b", "version": "0.0.0"}),
      ])
      .with_config(json!({"source": ["packages/*"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "b",
        id: "b in /version of b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn sources_user_source_indices_includes_root_when_user_pattern_includes_root() {
    // User pattern includes root → root's /version + /dependencies surface
    // alongside the workspace package's instances.
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "root",
        "version": "0.0.0",
        "dependencies": {"root-only": "1.0.0"}
      }))
      .with_packages(vec![json!({"name": "a", "version": "0.0.0"})])
      .with_config(json!({"source": ["package.json", "packages/*"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "root",
        id: "root in /version of root",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "root-only",
        id: "root-only in /dependencies of root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn a_negated_pnpm_workspace_glob_leaves_a_package_out() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("packages:\n  - \"apps/*\"\n  - \"!apps/test2\"\n")
      .with_manifest_at("apps/test1/package.json", json!({"name": "test1", "version": "0.0.0"}))
      .with_manifest_at("apps/test2/package.json", json!({"name": "test2", "version": "0.0.0"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "test1",
      id: "test1 in /version of test1",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }]);
  }
}

/// Names and specifiers are read on several threads and then shared between
/// the instances which have them.
mod interning {
  use {
    super::{disk_with_packages, pkg_json_dep_type},
    crate::{dependency::Strategy, sources::Sources},
    serde_json::{Value, json},
    std::{collections::HashSet, rc::Rc},
  };

  /// Enough packages that they are read on several threads. Names recur
  /// within a package, between packages and between threads, and are not
  /// first met in the same order by every thread.
  fn packages() -> Vec<Value> {
    (0..900)
      .map(|i| {
        let shared = format!("shared-{}", i % 7);
        let shared_version = format!("^{}.0.0", i % 3);
        let own = format!("only-in-{i}");
        json!({
          "name": format!("pkg-{i}"),
          "version": "1.0.0",
          "dependencies": { shared.as_str(): shared_version, "everywhere": "1.2.3", own.as_str(): "0.0.1", "pkg-5": "1.0.0" },
          "devDependencies": { "everywhere": "1.2.3", shared.as_str(): "*" }
        })
      })
      .collect()
  }

  fn dep_types() -> Vec<crate::dependency::DependencyType> {
    vec![
      pkg_json_dep_type("prod", "/dependencies", Strategy::VersionsByName),
      pkg_json_dep_type("dev", "/devDependencies", Strategy::VersionsByName),
    ]
  }

  #[test]
  fn each_instance_has_the_name_and_specifier_written_in_its_file() {
    let packages = packages();
    let (disk, file_paths) = disk_with_packages(&packages, None);
    let sources = Sources::from_disk(&disk, &file_paths);
    let dep_types = dep_types();
    let read = sources.read_instances(&disk, &dep_types);
    // every dependency of every file, in the order of the dependency types
    // and then of the files, as reading them one at a time gives
    let mut expected: Vec<(String, String, usize, &str)> = vec![];
    for (dep_type, property) in [("prod", "dependencies"), ("dev", "devDependencies")] {
      for (source_idx, file) in disk.package_json_files.iter().enumerate() {
        for (name, specifier) in file.contents[property].as_object().unwrap() {
          expected.push((name.clone(), specifier.as_str().unwrap().to_string(), source_idx, dep_type));
        }
      }
    }
    let actual: Vec<(String, String, usize, &str)> = read
      .descriptors
      .iter()
      .map(|descriptor| {
        (
          descriptor.name.to_string(),
          descriptor.specifier.get_raw().to_string(),
          descriptor.source_idx.0,
          descriptor.dependency_type.name.as_str(),
        )
      })
      .collect();
    assert_eq!(actual.len(), 900 * 6);
    assert_eq!(actual, expected);
    for descriptor in &read.descriptors {
      assert_eq!(descriptor.internal_name, descriptor.name);
      assert_eq!(descriptor.is_local_dependency, &*descriptor.name == "pkg-5", "{}", descriptor.name);
    }
  }

  #[test]
  fn each_distinct_name_is_listed_once_and_every_instance_points_at_its_own() {
    let packages = packages();
    let (disk, file_paths) = disk_with_packages(&packages, None);
    let sources = Sources::from_disk(&disk, &file_paths);
    let dep_types = dep_types();
    let read = sources.read_instances(&disk, &dep_types);
    // 7 shared names, "everywhere", "pkg-5" and one of its own per package
    assert_eq!(read.names.len(), 7 + 2 + 900);
    let distinct: HashSet<&str> = read.names.iter().map(|name| name.as_str()).collect();
    assert_eq!(distinct.len(), read.names.len(), "no name is listed twice");
    assert_eq!(read.name_positions.len(), read.descriptors.len());
    for (descriptor, position) in read.descriptors.iter().zip(&read.name_positions) {
      assert_eq!(read.names[*position], descriptor.name);
    }
  }

  #[test]
  fn instances_written_alike_share_one_specifier() {
    let packages = packages();
    let (disk, file_paths) = disk_with_packages(&packages, None);
    let sources = Sources::from_disk(&disk, &file_paths);
    let dep_types = dep_types();
    let read = sources.read_instances(&disk, &dep_types);
    let everywhere: Vec<_> = read
      .descriptors
      .iter()
      .filter(|descriptor| descriptor.name == "everywhere")
      .collect();
    assert_eq!(everywhere.len(), 1800);
    assert!(
      everywhere
        .iter()
        .all(|descriptor| Rc::ptr_eq(&descriptor.specifier, &everywhere[0].specifier))
    );
    assert!(Rc::ptr_eq(&everywhere[0].specifier, &crate::specifier::Specifier::new("1.2.3")));
  }

  #[test]
  fn reading_is_the_same_every_time() {
    let packages = packages();
    let (disk, file_paths) = disk_with_packages(&packages, None);
    let sources = Sources::from_disk(&disk, &file_paths);
    let dep_types = dep_types();
    let summary = || {
      let read = sources.read_instances(&disk, &dep_types);
      let names: Vec<String> = read.names.iter().map(|name| name.to_string()).collect();
      (names, read.name_positions)
    };
    let first = summary();
    for _ in 0..5 {
      assert_eq!(summary(), first);
    }
  }
}

/// (name, key, is scoped) of each instance read from `block`, sorted by key.
fn read<'a>(ctx: &'a Context, block: &str) -> Vec<(&'a str, &'a str, bool)> {
  let suffix = format!(" in {block}");
  let mut rows: Vec<_> = ctx
    .instances
    .iter()
    .filter(|instance| instance.id.ends_with(&suffix))
    .map(|instance| {
      (
        instance.descriptor.name.as_ref(),
        instance.descriptor.key.as_ref(),
        *instance.state.borrow() == InstanceState::valid(IsScopedOverride),
      )
    })
    .collect();
  rows.sort_by_key(|row| row.1);
  rows
}

mod pnpm_override_keys {
  use {
    crate::{sources::sources_test::read, test::builder::TestBuilder},
    serde_json::json,
  };

  const YAML: &str = "overrides:\n  zoo: ^1.0.0\n  \"zoo:prod\": ^1.0.0\n  \"qar@1>zoo\": ^1.0.0\n  \"zoo@<2\": ^1.0.0\n  \"zoo@\": 1.0.0\n  \"@scope/foo@^1\": ^1.0.0\n  \"@babel/*\": ^7.0.0\n  \"foo > bar\": ^1.0.0\n";

  #[tokio::test]
  async fn yaml_override_keys_are_split_into_a_target_name_and_a_raw_key() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .run()
      .await;
    assert_eq!(
      read(&ctx, "/overrides of pnpm-workspace.yaml"),
      [
        ("@babel/*", "@babel/*", false),
        ("@scope/foo", "@scope/foo@^1", true),
        ("foo > bar", "foo > bar", false),
        ("zoo", "qar@1>zoo", true),
        ("zoo", "zoo", false),
        ("zoo", "zoo:prod", true),
        ("zoo", "zoo@", true),
        ("zoo", "zoo@<2", true),
      ]
    );
  }

  #[tokio::test]
  async fn custom_type_at_pnpm_overrides_in_package_json_is_parsed_too() {
    let ctx = TestBuilder::new()
      .with_config(json!({"customTypes": {"pnpmOverridesLegacy": {"strategy": "versionsByName", "path": "pnpm.overrides"}}}))
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "pnpm": {"overrides": {"qar@1>zoo": "^1.0.0", "zoo": "^1.0.0"}}
      })])
      .run()
      .await;
    assert_eq!(
      read(&ctx, "/pnpm/overrides of pkg-a"),
      [("zoo", "qar@1>zoo", true), ("zoo", "zoo", false)]
    );
  }

  #[tokio::test]
  async fn keys_outside_pnpm_override_locations_are_kept_as_the_name() {
    let ctx = TestBuilder::new()
      .with_config(json!({"customTypes": {"other": {"strategy": "versionsByName", "path": "config.overrides"}}}))
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "overrides": {"qar@1>zoo": "^1.0.0"},
        "config": {"overrides": {"qar@1>zoo": "^1.0.0"}}
      })])
      .run()
      .await;
    assert_eq!(read(&ctx, "/overrides of pkg-a"), [("qar", "qar@1>zoo", true)]);
    assert_eq!(read(&ctx, "/config/overrides of pkg-a"), [("qar@1>zoo", "qar@1>zoo", false)]);
  }
}

mod yarn_resolution_keys {
  use {
    crate::{sources::sources_test::read, test::builder::TestBuilder},
    serde_json::json,
  };

  fn resolutions() -> serde_json::Value {
    json!({
      "zoo": "^1.0.0",
      "**/zoo": "^1.0.0",
      "qar/zoo": "^1.0.0",
      "qar/**/zoo": "^1.0.0",
      "@s/qar/@s/zoo": "^1.0.0",
      "zoo@^1": "^1.0.0",
      "qar@1/zoo": "^1.0.0",
      "**": "^1.0.0",
      "qar@1>zoo": "^1.0.0",
      "zoo:peer": "^1.0.0",
      "zoo:prod": "^1.0.0",
      "@a/zoo:optional": "^1.0.0",
      "**/zoo@>=1": "^1.0.0",
      "zoo@npm:>1": "^1.0.0",
      "zoo@npm:bar@>1": "^1.0.0",
      "zoo@>=1": "^1.0.0"
    })
  }

  fn expected<'a>() -> Vec<(&'a str, &'a str, bool)> {
    vec![
      ("**", "**", false),
      ("zoo", "**/zoo", false),
      ("zoo", "**/zoo@>=1", true),
      ("@a/zoo:optional", "@a/zoo:optional", false),
      ("@s/zoo", "@s/qar/@s/zoo", true),
      ("zoo", "qar/**/zoo", true),
      ("zoo", "qar/zoo", true),
      ("zoo", "qar@1/zoo", true),
      ("zoo", "qar@1>zoo", true),
      ("zoo", "zoo", false),
      ("zoo:peer", "zoo:peer", false),
      ("zoo:prod", "zoo:prod", false),
      ("zoo", "zoo@>=1", true),
      ("zoo", "zoo@^1", true),
      ("zoo", "zoo@npm:>1", true),
      ("zoo", "zoo@npm:bar@>1", true),
    ]
  }

  #[tokio::test]
  async fn root_resolution_keys_are_split_into_a_target_name_and_a_raw_key() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "resolutions": resolutions()})])
      .run()
      .await;
    assert_eq!(read(&ctx, "/resolutions of pkg-a"), expected());
  }

  #[tokio::test]
  async fn yarn_2_keeps_globs_and_paths_of_more_than_one_parent_as_written() {
    let as_written = ["**/zoo", "qar/**/zoo", "**/zoo@>=1", "*/zoo", "a/b/zoo"];
    let mut resolutions = resolutions();
    resolutions["*/zoo"] = json!("^1.0.0");
    resolutions["a/b/zoo"] = json!("^1.0.0");
    let ctx = TestBuilder::new()
      .with_yarn_berry_package_manager()
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "resolutions": resolutions})])
      .run()
      .await;
    let mut rows: Vec<_> = expected()
      .into_iter()
      .filter(|row| !as_written.contains(&row.1))
      .chain(as_written.iter().map(|key| (*key, *key, false)))
      .collect();
    rows.sort_by_key(|row| row.1);
    assert_eq!(read(&ctx, "/resolutions of pkg-a"), rows);
  }

  /// Only Yarn reads `resolutions`, so elsewhere each key is its own dependency.
  fn expected_as_written(resolutions: &serde_json::Value) -> Vec<(&str, &str, bool)> {
    let mut rows: Vec<_> = resolutions
      .as_object()
      .unwrap()
      .keys()
      .map(|key| (key.as_str(), key.as_str(), false))
      .collect();
    rows.sort_by_key(|row| row.1);
    rows
  }

  #[tokio::test]
  async fn resolution_keys_outside_yarn_projects_are_kept_as_written() {
    let mut resolutions = resolutions();
    resolutions["zoo@"] = json!("1.0.0");
    type WithPackageManager = fn(TestBuilder) -> TestBuilder;
    let projects: [(&str, WithPackageManager); 4] = [
      ("pnpm", TestBuilder::with_pnpm_package_manager),
      ("npm", TestBuilder::with_npm_package_manager),
      ("bun", TestBuilder::with_bun_package_manager),
      ("unknown", TestBuilder::with_unknown_package_manager),
    ];
    for (project, with_package_manager) in projects {
      let ctx = with_package_manager(TestBuilder::new())
        .with_packages(vec![
          json!({"name": "pkg-a", "version": "0.0.0", "resolutions": resolutions.clone()}),
        ])
        .run()
        .await;
      assert_eq!(read(&ctx, "/resolutions of pkg-a"), expected_as_written(&resolutions), "{project}");
    }
  }

  #[test]
  fn resolution_keys_are_kept_as_written_when_no_package_manager_is_detected() {
    let mut resolutions = resolutions();
    resolutions["zoo@"] = json!("1.0.0");
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "resolutions": resolutions.clone()}),
      ])
      .build_and_visit_packages();
    assert_eq!(read(&ctx, "/resolutions of pkg-a"), expected_as_written(&resolutions));
  }

  #[tokio::test]
  async fn resolutions_of_a_non_root_package_are_read_the_same_way() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0"}),
        json!({"name": "pkg-b", "version": "0.0.0", "resolutions": resolutions()}),
      ])
      .run()
      .await;
    assert_eq!(read(&ctx, "/resolutions of pkg-b"), expected());
  }
}

mod npm_override_keys {
  use {
    crate::{
      context::Context,
      instance::{InstanceState, ValidInstance::IsScopedOverride},
      test::builder::TestBuilder,
    },
    serde_json::json,
  };

  /// (name, key, is scoped) of each instance read from `/overrides of pkg-a`, sorted by key.
  fn read(ctx: &Context) -> Vec<(&str, &str, bool)> {
    let mut rows: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.id.ends_with(" in /overrides of pkg-a"))
      .map(|instance| {
        (
          instance.descriptor.name.as_ref(),
          instance.descriptor.key.as_ref(),
          *instance.state.borrow() == InstanceState::valid(IsScopedOverride),
        )
      })
      .collect();
    rows.sort_by_key(|row| row.1);
    rows
  }

  async fn read_overrides(overrides: serde_json::Value) -> Vec<(String, String, bool)> {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0", "overrides": overrides})])
      .run()
      .await;
    read(&ctx)
      .into_iter()
      .map(|(name, key, scoped)| (name.to_string(), key.to_string(), scoped))
      .collect()
  }

  fn expected(rows: &[(&str, &str, bool)]) -> Vec<(String, String, bool)> {
    let mut rows: Vec<_> = rows.iter().map(|(n, k, s)| (n.to_string(), k.to_string(), *s)).collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1));
    rows
  }

  #[tokio::test]
  async fn every_string_leaf_at_any_depth_has_a_target_name_a_joined_key_and_a_scope() {
    let rows = read_overrides(json!({
      ".": "1.0.0",
      "zoo": "^1.0.0",
      "zoo@": "^1.0.0",
      "zoo@*": "^1.0.0",
      "zoo@^1": "^1.0.0",
      "zoo@>=1 <2": "^1.0.0",
      "@s/zoo": "^1.0.0",
      "@s/zoo@^1": "^1.0.0",
      "./x": "^1.0.0",
      "qar@1": {"zoo": "^1.0.0"},
      "@s/qar": {"@s/zoo": "^1.0.0"},
      "a": {"b": {"zoo": "^1.0.0"}},
      "foo": {".": "^1.0.0", "bar": "^1.0.0"},
      "baz@^2": {".": "^1.0.0"},
      "nul": null,
      "num": 1,
      "flag": true,
      "list": ["^1.0.0"],
      "empty": {},
      "inner": {"nul": null, "num": 2, "list": []}
    }))
    .await;
    assert_eq!(
      rows,
      expected(&[
        ("zoo", "zoo", false),
        ("zoo", "zoo@", false),
        ("zoo", "zoo@*", false),
        ("zoo", "zoo@^1", true),
        ("zoo", "zoo@>=1 <2", true),
        ("@s/zoo", "@s/zoo", false),
        ("@s/zoo", "@s/zoo@^1", true),
        ("./x", "./x", false),
        ("zoo", "qar@1>zoo", true),
        ("@s/zoo", "@s/qar>@s/zoo", true),
        ("zoo", "a>b>zoo", true),
        ("foo", "foo", false),
        ("bar", "foo>bar", true),
        ("baz", "baz@^2", true),
      ])
    );
  }

  #[tokio::test]
  async fn a_dot_key_holding_an_object_is_skipped_at_every_level() {
    type Row = (&'static str, &'static str, bool);
    let cases: Vec<(serde_json::Value, Vec<Row>)> = vec![
      (json!({".": {"zoo": "1.0.0"}, "a": {".": {"b": "3.0.0"}}}), vec![]),
      (json!({".": {"zoo": "1.0.0"}, "zoo": "2.0.0"}), vec![("zoo", "zoo", false)]),
      (json!({"a": {".": {".": "1.0.0"}}}), vec![]),
      (
        json!({"a": {".": "1.0.0", "b": {".": "2.0.0"}}}),
        vec![("a", "a", false), ("b", "a>b", true)],
      ),
    ];
    let mut actual = vec![];
    let mut wanted = vec![];
    for (overrides, rows) in cases {
      actual.push((overrides.to_string(), read_overrides(overrides.clone()).await));
      wanted.push((overrides.to_string(), expected(&rows)));
    }
    assert_eq!(actual, wanted);
  }
}

/// One `Source::PnpmYaml` for every file pnpm reads settings from.
mod one_source_per_pnpm_file {
  use {
    crate::{
      disk::{Disk, PnpmFileId},
      source::Source,
      sources::Sources,
      test::mock_disk::MockDiskIo,
    },
    serde_json::json,
  };

  const ROOT: &str = "include:\n  ./config/catalogs.yaml: [catalog]\n  ./other/catalogs.yaml: [catalogs.legacy]\n  '@acme/policy': [minimumReleaseAge]\n\
                      configDependencies:\n  '@acme/policy': 1.0.0\n";

  fn project() -> MockDiskIo {
    let mut io = MockDiskIo::new();
    io.add_file("pnpm-workspace.yaml", ROOT.to_string());
    io.add_json("package.json", &json!({"name": "root", "version": "0.0.0"}));
    io.add_file("config/catalogs.yaml", "catalog:\n  react: ^19.0.0\n".to_string());
    io.add_file("other/catalogs.yaml", "catalogs:\n  legacy:\n    react: ^16.0.0\n".to_string());
    io.add_json(
      "node_modules/.pnpm-config/@acme/policy/package.json",
      &json!({"name": "@acme/policy", "pnpm": {"config": "config.yaml"}}),
    );
    io.add_file(
      "node_modules/.pnpm-config/@acme/policy/config.yaml",
      "minimumReleaseAge: 1440\n".to_string(),
    );
    io
  }

  fn yaml_sources(sources: &Sources) -> Vec<(usize, PnpmFileId, &str)> {
    sources
      .all
      .iter()
      .enumerate()
      .filter_map(|(idx, source)| match source {
        Source::PnpmYaml { file, .. } => Some((idx, *file, source.name())),
        Source::Package { .. } | Source::YarnRc => None,
      })
      .collect()
  }

  #[test]
  fn every_root_and_local_pnpm_file_has_a_source_in_the_order_root_then_locals() {
    let io = project();
    let disk = Disk::from_workspace(&io, io.root()).expect("loads");
    let sources = Sources::from_disk(&disk, &[]);
    let packages = sources.packages_iter().count();
    assert_eq!(
      yaml_sources(&sources),
      vec![
        (packages, PnpmFileId::Root, "pnpm-workspace.yaml"),
        (packages + 1, PnpmFileId::Local(0), "config/catalogs.yaml"),
        (packages + 2, PnpmFileId::Local(1), "other/catalogs.yaml"),
        (packages + 3, PnpmFileId::ConfigDep(0), "node_modules/.pnpm-config/@acme/policy"),
      ]
    );
    assert_eq!(sources.all.len(), packages + 4);
    assert_eq!(sources.pnpm_yaml_source_idx, Some(packages), "the root keeps its slot");
  }

  #[test]
  fn an_installed_config_dependency_has_a_source_but_is_never_written() {
    let io = project();
    let disk = Disk::from_workspace(&io, io.root()).expect("loads");
    let sources = Sources::from_disk(&disk, &[]);
    let workspace = disk.pnpm_workspace.as_ref().expect("loaded");
    assert!(workspace.file(PnpmFileId::ConfigDep(0)).is_some(), "it is installed");
    assert!(yaml_sources(&sources).iter().any(|(_, file, _)| *file == PnpmFileId::ConfigDep(0)));
  }

  #[test]
  fn the_yarnrc_source_comes_after_the_pnpm_sources() {
    let io = project();
    let mut disk = Disk::from_workspace(&io, io.root()).expect("loads");
    disk.yarnrc = crate::disk::parse_yaml_file("nodeLinker: node-modules\n".to_string(), io.root().join(".yarnrc.yml"));
    let sources = Sources::from_disk(&disk, &[]);
    assert_eq!(sources.yarnrc_source_idx, Some(sources.all.len() - 1));
    assert!(matches!(sources.all.last(), Some(Source::YarnRc)));
  }

  #[test]
  fn a_root_without_include_has_the_one_source_it_always_had() {
    let mut io = MockDiskIo::new();
    io.add_file("pnpm-workspace.yaml", "catalog:\n  react: ^19.0.0\n".to_string());
    let disk = Disk::from_workspace(&io, io.root()).expect("loads");
    let sources = Sources::from_disk(&disk, &[]);
    assert_eq!(yaml_sources(&sources), vec![(0, PnpmFileId::Root, "pnpm-workspace.yaml")]);
  }
}

/// Overrides are read from the file which owns the `overrides` setting.
mod overrides_by_owner {
  use {
    crate::{sources::sources_test::read, test::builder::TestBuilder},
    serde_json::json,
  };

  const DELEGATED: &str = "include:\n  ./sub/ov.yaml: [overrides]\n";

  async fn read_with(root: &str, files: &[(&str, &str)]) -> crate::context::Context {
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs(root)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})]);
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    builder.run().await
  }

  #[tokio::test]
  async fn flat_overrides_are_read_from_the_included_file_and_not_from_the_root() {
    let ctx = read_with(
      DELEGATED,
      &[("sub/ov.yaml", "overrides:\n  zoo: ^1.0.0\n  \"qar@1>zoo\": ^2.0.0\n  bar: $bar\n")],
    )
    .await;
    assert_eq!(
      read(&ctx, "/overrides of sub/ov.yaml"),
      [("bar", "bar", false), ("zoo", "qar@1>zoo", true), ("zoo", "zoo", false)]
    );
    assert_eq!(read(&ctx, "/overrides of pnpm-workspace.yaml"), []);
  }

  #[tokio::test]
  async fn nested_rules_are_read_from_the_included_file_and_unused_is_not_a_rule() {
    let ctx = read_with(
      DELEGATED,
      &[(
        "sub/ov.yaml",
        "overrides:\n  rules:\n    zoo: ^1.0.0\n    \"foo>bar\": ^2.0.0\n  unused: ignore\n",
      )],
    )
    .await;
    assert_eq!(
      read(&ctx, "/overrides/rules of sub/ov.yaml"),
      [("bar", "foo>bar", true), ("zoo", "zoo", false)]
    );
    assert_eq!(read(&ctx, "/overrides of sub/ov.yaml"), []);
  }

  #[tokio::test]
  async fn overrides_a_config_dependency_owns_are_read() {
    let root = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\n";
    let ctx = read_with(
      root,
      &[
        (
          "node_modules/.pnpm-config/@acme/policy/package.json",
          r#"{"pnpm":{"config":"./config.yaml"}}"#,
        ),
        ("node_modules/.pnpm-config/@acme/policy/config.yaml", "overrides:\n  zoo: ^1.0.0\n"),
      ],
    )
    .await;
    let ids: Vec<_> = ctx
      .instances
      .iter()
      .map(|instance| instance.id.as_str())
      .filter(|id| id.contains("/overrides"))
      .collect();
    assert_eq!(ids, vec!["zoo in /overrides of node_modules/.pnpm-config/@acme/policy"]);
  }
}

/// A custom type is read from the file which owns the setting its path is under.
mod custom_types_by_owner {
  use {crate::test::builder::TestBuilder, serde_json::json};

  const CONFIG_DEPENDENCY_ROOT: &str = "configDependencies:\n  pol: 1.0.0\ninclude:\n  pol: [allowedDeprecatedVersions]\n";

  /// (name, file) of each instance of the custom type `trusted`, sorted
  async fn read_trusted(root: &str, files: &[(&str, &str)], path: &str) -> Vec<(String, String)> {
    rows_of(&project(root, files, path).await, "trusted")
  }

  async fn project(root: &str, files: &[(&str, &str)], path: &str) -> crate::context::Context {
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs(root)
      .with_config(json!({"customTypes": {"trusted": {"strategy": "versionsByName", "path": path, "source": "PnpmWorkspace"}}}))
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})]);
    for (file, contents) in files {
      builder = builder.with_text_file(file, contents);
    }
    builder.run().await
  }

  /// (name, file) of each instance of the dependency type `name`, sorted
  fn rows_of(ctx: &crate::context::Context, name: &str) -> Vec<(String, String)> {
    let mut rows: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.descriptor.dependency_type.name == name)
      .map(|instance| {
        let file = instance.id.rsplit_once(" of ").map_or("", |(_, file)| file);
        (instance.descriptor.name.to_string(), file.to_string())
      })
      .collect();
    rows.sort();
    rows
  }

  fn row(name: &str, file: &str) -> (String, String) {
    (name.to_string(), file.to_string())
  }

  /// `built_in` reads `dependency` from `file`, and `trusted` naming the same
  /// entry finds it in that file too, so adds nothing.
  async fn assert_left_to(built_in: &str, dependency: &str, file: &str, root: &str, files: &[(&str, &str)], path: &str) {
    let ctx = project(root, files, path).await;
    assert_eq!(rows_of(&ctx, built_in), [row(dependency, file)], "{path}");
    assert_eq!(rows_of(&ctx, "trusted"), [], "{path}");
    assert_eq!(ctx.shadowed_custom_types.len(), 1, "{path}");
  }

  #[tokio::test]
  async fn a_named_catalog_is_read_from_the_file_which_owns_it() {
    let root = "include:\n  ./c.yaml: [catalogs.shared]\n";
    let files = [("c.yaml", "catalogs:\n  shared:\n    react: ^19.0.0\n")];
    assert_left_to("pnpmCatalog:shared", "react", "c.yaml", root, &files, "catalogs.shared").await;
  }

  #[tokio::test]
  async fn a_catalog_whose_name_contains_a_slash_is_read_from_the_file_which_owns_it() {
    let root = "include:\n  ./sub/c.yaml: [catalogs.a/b]\n";
    let files = [("sub/c.yaml", "catalogs:\n  a/b:\n    react: ^18.0.0\n")];
    assert_left_to("pnpmCatalog:a/b", "react", "sub/c.yaml", root, &files, "catalogs.a~1b").await;
  }

  #[tokio::test]
  async fn the_default_catalog_is_read_from_its_owner_by_either_path() {
    for (path, file) in [
      ("catalog", "catalog:\n  react: ^19.0.0\n"),
      ("catalogs.default", "catalogs:\n  default:\n    react: ^19.0.0\n"),
    ] {
      let root = "include:\n  ./c.yaml: [catalog]\n";
      assert_left_to("pnpmCatalog", "react", "c.yaml", root, &[("c.yaml", file)], path).await;
    }
  }

  #[tokio::test]
  async fn the_nested_entries_of_the_default_catalog_are_read_from_its_owner() {
    let root = "include:\n  ./c.yaml: [catalog, catalogMode]\n";
    let files = [("c.yaml", "catalog:\n  entries:\n    react: ^19.0.0\n  mode: strict\n")];
    assert_left_to("pnpmCatalog", "react", "c.yaml", root, &files, "catalog.entries").await;
  }

  #[tokio::test]
  async fn a_plain_setting_is_read_from_the_file_delegated_everything() {
    let rows = read_trusted(
      "include:\n  ./c.yaml: '*'\n",
      &[("c.yaml", "allowedDeprecatedVersions:\n  request: '*'\n")],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(rows, [row("request", "c.yaml")]);
  }

  #[tokio::test]
  async fn a_plain_setting_is_read_from_an_owner_in_a_subfolder() {
    let rows = read_trusted(
      "include:\n  ./sub/c.yaml: [allowedDeprecatedVersions]\n",
      &[("sub/c.yaml", "allowedDeprecatedVersions:\n  request: '*'\n")],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(rows, [row("request", "sub/c.yaml")]);
  }

  #[tokio::test]
  async fn a_nested_plain_setting_is_read_from_the_owner_of_its_first_segment() {
    let rows = read_trusted(
      "include:\n  ./c.yaml: [peerDependencyRules]\n",
      &[("c.yaml", "peerDependencyRules:\n  allowedVersions:\n    react: '18'\n")],
      "peerDependencyRules.allowedVersions",
    )
    .await;
    assert_eq!(rows, [row("react", "c.yaml")]);
  }

  #[tokio::test]
  async fn a_setting_under_its_legacy_name_follows_the_delegation_of_the_current_name() {
    let rows = read_trusted(
      "include:\n  ./c.yaml: [registries]\n",
      &[("c.yaml", "namedRegistries:\n  work: 1.0.0\n")],
      "namedRegistries",
    )
    .await;
    assert_eq!(rows, [row("work", "c.yaml")]);
  }

  #[tokio::test]
  async fn a_setting_nobody_owns_is_read_from_the_root() {
    let rows = read_trusted(
      "include:\n  ./c.yaml: [nodeLinker]\nallowedDeprecatedVersions:\n  request: '*'\n",
      &[("c.yaml", "nodeLinker: hoisted\n")],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(rows, [row("request", "pnpm-workspace.yaml")]);
  }

  #[tokio::test]
  async fn overrides_are_still_read_from_the_file_which_owns_them() {
    let root = "include:\n  ./c.yaml: [overrides]\n";
    let files = [("c.yaml", "overrides:\n  zoo: ^1.0.0\n")];
    assert_left_to("pnpmOverrides", "zoo", "c.yaml", root, &files, "overrides").await;
  }

  #[tokio::test]
  async fn a_setting_a_config_dependency_owns_is_read() {
    let rows = read_trusted(
      CONFIG_DEPENDENCY_ROOT,
      &[
        (
          "node_modules/.pnpm-config/pol/package.json",
          r#"{"pnpm":{"config":"./config.yaml"}}"#,
        ),
        (
          "node_modules/.pnpm-config/pol/config.yaml",
          "allowedDeprecatedVersions:\n  left-pad: '*'\n",
        ),
      ],
      "allowedDeprecatedVersions",
    )
    .await;
    assert_eq!(rows, [row("left-pad", "node_modules/.pnpm-config/pol")]);
  }
}

/// A path specifier in a file included from another directory is read as pnpm
/// reads it, from the workspace root.
mod rebased_specifiers {
  use {crate::test::builder::TestBuilder, serde_json::json};

  async fn read_from(root: &str, files: &[(&str, &str)], config: serde_json::Value) -> crate::context::Context {
    let mut builder = TestBuilder::new()
      .with_pnpm_catalogs(root)
      .with_config(config)
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})]);
    for (path, contents) in files {
      builder = builder.with_text_file(path, contents);
    }
    builder.run().await
  }

  /// (key, specifier) of each instance whose id ends with ` in {block}`, sorted
  fn specifiers(ctx: &crate::context::Context, block: &str) -> Vec<(String, String)> {
    let suffix = format!(" in {block}");
    let mut rows: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.id.ends_with(&suffix))
      .map(|instance| {
        (
          instance.descriptor.key.to_string(),
          instance.descriptor.specifier.get_raw().to_string(),
        )
      })
      .collect();
    rows.sort();
    rows
  }

  fn row(key: &str, specifier: &str) -> (String, String) {
    (key.to_string(), specifier.to_string())
  }

  #[tokio::test]
  async fn override_paths_in_a_subfolder_file_are_read_relative_to_the_root() {
    let ctx = read_from(
      "include:\n  ./config/ov.yaml: [overrides]\n",
      &[(
        "config/ov.yaml",
        "overrides:\n  a: file:../vendor/a\n  b: link:./b\n  c: ../c\n  d: workspace:../d\n  e: ^1.0.0\n  f: workspace:^\n  g: $g\n  h: \"catalog:\"\n",
      )],
      json!({}),
    )
    .await;
    assert_eq!(
      specifiers(&ctx, "/overrides of config/ov.yaml"),
      [
        row("a", "file:vendor/a"),
        row("b", "link:config/b"),
        row("c", "./c"),
        row("d", "workspace:./d"),
        row("e", "^1.0.0"),
        row("f", "workspace:^"),
        row("g", "$g"),
        row("h", "catalog:"),
      ]
    );
  }

  #[tokio::test]
  async fn nested_override_rules_are_read_relative_to_the_root() {
    let ctx = read_from(
      "include:\n  ./config/ov.yaml: [overrides]\n",
      &[(
        "config/ov.yaml",
        "overrides:\n  rules:\n    a: link:../vendor/a\n  unused: ignore\n",
      )],
      json!({}),
    )
    .await;
    assert_eq!(specifiers(&ctx, "/overrides/rules of config/ov.yaml"), [row("a", "link:vendor/a")]);
  }

  #[tokio::test]
  async fn catalog_paths_in_a_subfolder_file_are_read_relative_to_the_root() {
    let ctx = read_from(
      "include:\n  ./config/cat.yaml: [catalog, catalogs.shared]\n",
      &[(
        "config/cat.yaml",
        "catalog:\n  a: link:../vendor/a\ncatalogs:\n  shared:\n    b: file:../vendor/b\n    c: workspace:../c\n    d: ^1.0.0\n",
      )],
      json!({}),
    )
    .await;
    assert_eq!(specifiers(&ctx, "/catalog of config/cat.yaml"), [row("a", "link:vendor/a")]);
    assert_eq!(
      specifiers(&ctx, "/catalogs/shared of config/cat.yaml"),
      [row("b", "file:vendor/b"), row("c", "workspace:../c"), row("d", "^1.0.0")]
    );
  }

  #[tokio::test]
  async fn a_custom_type_under_overrides_reads_the_specifier_relative_to_the_root() {
    let ctx = read_from(
      "include:\n  ./config/ov.yaml: [overrides]\n",
      &[("config/ov.yaml", "overrides:\n  a: link:../vendor/a\n")],
      json!({"customTypes": {"trusted": {"strategy": "versionsByName", "path": "overrides", "source": "PnpmWorkspace"}}}),
    )
    .await;
    let rows: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| &*instance.descriptor.name == "a")
      .map(|instance| {
        (
          instance.descriptor.dependency_type.name.as_str(),
          instance.descriptor.specifier.get_raw().to_string(),
        )
      })
      .collect();
    assert_eq!(rows, [("pnpmOverrides", "link:vendor/a".to_string())]);
  }

  /// (id, in_root_terms) of each instance whose id ends with ` of {file}`
  fn flags(ctx: &crate::context::Context, file: &str) -> Vec<(String, bool)> {
    let suffix = format!(" of {file}");
    let mut rows: Vec<_> = ctx
      .instances
      .iter()
      .filter(|instance| instance.id.ends_with(&suffix))
      .map(|instance| (instance.id.clone(), instance.descriptor.in_root_terms))
      .collect();
    rows.sort();
    rows
  }

  #[tokio::test]
  async fn only_the_catalogs_and_overrides_of_pnpm_files_are_in_root_terms() {
    let ctx = read_from(
      "include:\n  ./config/ov.yaml: [overrides]\n  ./config/c.yaml: [peerDependencyRules]\ncatalog:\n  r: link:./vendor/r\n",
      &[
        ("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n"),
        (
          "config/c.yaml",
          "peerDependencyRules:\n  allowedVersions:\n    x: link:./vendor/x\n",
        ),
      ],
      json!({"customTypes": {"peer": {
        "strategy": "versionsByName",
        "path": "peerDependencyRules.allowedVersions",
        "source": "PnpmWorkspace"
      }}}),
    )
    .await;
    assert_eq!(
      flags(&ctx, "config/ov.yaml"),
      [("x in /overrides of config/ov.yaml".to_string(), true)]
    );
    assert_eq!(
      flags(&ctx, "config/c.yaml"),
      [("x in /peerDependencyRules/allowedVersions of config/c.yaml".to_string(), false)]
    );
    assert_eq!(
      flags(&ctx, "pnpm-workspace.yaml"),
      [("r in /catalog of pnpm-workspace.yaml".to_string(), true)]
    );
  }
}
