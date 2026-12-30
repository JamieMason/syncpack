use {
  crate::{
    catalog_strategy::CatalogStrategy,
    context::{Context, GroupedNames, Groups, find_memberships},
    disk::PackageManager,
    instance::{InstanceState, SuspectInstance::InvalidLocalVersion, ValidInstance::*},
    test::{
      self,
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

#[tokio::test]
async fn instance_descriptor_source_resolves_source_idx_for_regular_dep() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": { "react": "18.0.0" }
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "18.0.0",
      expected: Some("18.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn context_pnpm_yaml_absent_when_no_catalogs_configured() {
  // No yaml on disk → no catalog instances; only the local package surfaces.
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0"
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: "pkg-a",
    id: "pkg-a in /version of pkg-a",
    actual: "0.0.0",
    expected: Some("0.0.0"),
    overridden: None,
    severity: None,
  }]);
}

#[test]
fn context_package_manager_reflects_disk_package_manager_after_create() {
  for pm in [
    PackageManager::Pnpm,
    PackageManager::Bun,
    PackageManager::Npm,
    PackageManager::Yarn,
    PackageManager::Unknown,
  ] {
    let config = test::mock::config_from_mock(json!({}));
    let (mut disk, sources) = test::mock::disk_and_sources_from_mocks(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0"
    })]);
    disk.package_manager = Some(pm);
    let ctx = Context::create(config, disk, sources, vec![]).unwrap();
    assert_eq!(ctx.package_manager(), Some(pm));
  }

  let config = test::mock::config_from_mock(json!({}));
  let (disk, sources) = test::mock::disk_and_sources_from_mocks(vec![json!({
    "name": "pkg-a",
    "version": "0.0.0"
  })]);
  let ctx = Context::create(config, disk, sources, vec![]).unwrap();
  assert!(ctx.package_manager().is_none());
}

#[tokio::test]
async fn context_create_uses_sources_for_pkg_json_instances() {
  // Pkg.json deps come through Sources iteration as regular instances; one
  // package fixture emits exactly local + each declared dep.
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "dependencies": { "react": "^18.0.0", "lodash": "4.17.21" },
      "devDependencies": { "vitest": "^2.0.0" }
    })])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "react",
      id: "react in /dependencies of pkg-a",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "lodash",
      id: "lodash in /dependencies of pkg-a",
      actual: "4.17.21",
      expected: Some("4.17.21"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "vitest",
      id: "vitest in /devDependencies of pkg-a",
      actual: "^2.0.0",
      expected: Some("^2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn context_create_uses_sources_for_pnpm_catalog_instances() {
  let yaml = "catalog:\n  react: ^18.0.0\ncatalogs:\n  legacy:\n    react: ^17.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of pnpm-workspace.yaml",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalogs/legacy of pnpm-workspace.yaml",
      actual: "^17.0.0",
      expected: Some("^17.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn context_create_uses_sources_for_bun_catalog_instances() {
  // Bun catalog defs are sourced from the synthetic root package.json — both
  // default + legacy emit catalog instances against the bun-root source.
  let ctx = TestBuilder::new()
    .with_bun_catalogs(json!({"catalog": {"react": "^18.0.0"}, "catalogs": {"legacy": {"react": "^17.0.0"}}}))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "bun-root",
      id: "bun-root in /version of bun-root",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalog of bun-root",
      actual: "^18.0.0",
      expected: Some("^18.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "react",
      id: "react in /catalogs/legacy of bun-root",
      actual: "^17.0.0",
      expected: Some("^17.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn context_create_user_customtype_pnpm_workspace_source_emits_instance() {
  // User customType reading pnpm-workspace.yaml emits a regular (non-catalog)
  // instance — observable via PreferredSemver state, not via the
  // dep type's catalog.
  let yaml = "myStuff:\n  myDep: ^1.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_config(json!({
      "customTypes": {
        "myStuff": { "strategy": "versionsByName", "path": "myStuff", "source": "PnpmWorkspace" }
      }
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "myDep",
      id: "myDep in /myStuff of pnpm-workspace.yaml",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn context_create_user_customtype_targetable_in_version_group_via_dependencytypes_array() {
  // CAPABILITY GAP: a user `dependencyTypes: ["myStuff"]` selector claims the
  // customType instance into an `isIgnored` group; observable as Valid::IsIgnored
  // on the emitted myDep instance.
  let yaml = "myStuff:\n  myDep: ^1.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_config(json!({
      "customTypes": {
        "myStuff": { "strategy": "versionsByName", "path": "myStuff", "source": "PnpmWorkspace" }
      },
      "versionGroups": [
        { "label": "user-yaml-group", "dependencyTypes": ["myStuff"], "isIgnored": true }
      ]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "myDep",
      id: "myDep in /myStuff of pnpm-workspace.yaml",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[test]
fn context_disk_field_present() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .with_npm_package_manager()
    .build();
  let _: &crate::disk::Disk = &ctx.disk;
  assert_eq!(ctx.package_manager(), Some(PackageManager::Npm));
}

#[test]
fn context_package_manager_via_disk() {
  type Apply = fn(TestBuilder) -> TestBuilder;
  let cases: [(Apply, PackageManager); 5] = [
    (|b: TestBuilder| b.with_pnpm_package_manager(), PackageManager::Pnpm),
    (|b: TestBuilder| b.with_bun_package_manager(), PackageManager::Bun),
    (|b: TestBuilder| b.with_npm_package_manager(), PackageManager::Npm),
    (|b: TestBuilder| b.with_yarn_package_manager(), PackageManager::Yarn),
    (|b: TestBuilder| b.with_unknown_package_manager(), PackageManager::Unknown),
  ];
  for (with_pm, expected) in cases {
    let builder = TestBuilder::new().with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})]);
    let ctx = with_pm(builder).build();
    assert_eq!(ctx.package_manager(), Some(expected));
    assert_eq!(ctx.package_manager(), ctx.disk.package_manager);
  }
}

#[test]
fn instance_ids_use_the_raw_key_for_overrides_with_special_characters() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"foo@1>bar\": ^1.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .build();
  let ids: Vec<&str> = ctx.instances.iter().map(|instance| instance.id.as_str()).collect();
  assert!(
    ids.contains(&"foo@1>bar in /overrides of pnpm-workspace.yaml"),
    "yaml override id; got {ids:?}"
  );
}

#[test]
fn after_a_dependency_group_match_other_groups_match_its_label_and_not_the_raw_key() {
  let mut config = test::mock::config_from_mock(json!({
    "dependencyGroups": [{ "aliasName": "L", "dependencies": ["bar"] }],
    "versionGroups": [{ "dependencies": ["foo@1>bar"], "pinVersion": "1.0.0" }]
  }));
  let (disk, sources) = test::mock::disk_and_sources_from_mocks(vec![json!({
    "name": "pkg-a",
    "version": "0.0.0",
    "dependencies": { "bar": "1.0.0" }
  })]);
  let known = config.rcfile.all_dependency_types.clone();
  let groups = Groups::from_config(&mut config, &sources, &known, CatalogStrategy::None).unwrap();
  let mut read = sources.read_instances(&disk, &config.rcfile.all_dependency_types);
  // No source spells a key differently from its name yet
  let bar = read.descriptors.iter().position(|descriptor| descriptor.name == "bar").unwrap();
  read.descriptors[bar].key = "foo@1>bar".into();
  let names = GroupedNames::new(&read.names, &groups.dependency);
  let memberships = find_memberships(&read, &names, &groups, None, &sources);
  let membership = memberships[bar].as_ref().unwrap();
  assert_eq!(membership.dependency_group, Some(0));
  assert_ne!(membership.version_group, Some(0), "the raw key is not matched under a label");
}

#[test]
fn context_create_no_package_name_clone() {
  // Pins the invariant: every Instance.id ends with
  // "of {sources.all[source_idx].name()}" — package_name is read via that
  // lookup at use sites, not stored alongside descriptors as a String tuple.
  let yaml = "catalog:\n  react: ^18.0.0\n";
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs(yaml)
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": { "react": "^18.0.0", "lodash": "4.17.21" }
      }),
      json!({
        "name": "pkg-b",
        "version": "0.0.0",
        "devDependencies": { "vitest": "^2.0.0" }
      }),
    ])
    .build();

  for instance in &ctx.instances {
    let expected = ctx.sources.all[instance.source_idx().0].name();
    let suffix = format!(" of {expected}");
    assert!(
      instance.id.ends_with(&suffix),
      "instance id `{}` must end with `{}` (looked up from sources arena, not from a String tuple)",
      instance.id,
      suffix
    );
  }
}

#[test]
fn catalog_defs_group_not_injected_when_no_catalog_dep_types() {
  use crate::version_group::Rule;

  let config = test::mock::config_from_mock(json!({
    "versionGroups": [
      { "label": "pinned", "pinVersion": "1.0.0" }
    ]
  }));
  let (disk, sources) = test::mock::disk_and_sources_from_mocks(vec![json!({
    "name": "pkg-a",
    "version": "0.0.0",
    "dependencies": { "react": "18.0.0" }
  })]);
  let ctx = Context::create(config, disk, sources, vec![]).unwrap();

  let has_catalog_defs = ctx.version_groups.iter().any(|g| matches!(g.rule(), Rule::CatalogDefs));
  assert!(
    !has_catalog_defs,
    "CatalogDefs group should not be injected when no catalog dep types exist"
  );
}

/// Enough instances that they are matched against groups on several threads
#[test]
fn many_instances_are_assigned_to_the_same_groups_in_the_same_order_as_one_at_a_time() {
  const PACKAGES: usize = 700;
  let packages: Vec<serde_json::Value> = (0..PACKAGES)
    .map(|i| {
      json!({
        "name": format!("pkg-{i}"),
        "version": "0.0.0",
        "dependencies": { format!("alpha-{}", i % 7): "1.0.0", "beta": "^1.0.0" },
        "devDependencies": { "gamma": "1.0.0" }
      })
    })
    .collect();
  let every_fifth_package: Vec<String> = (0..PACKAGES).step_by(5).map(|i| format!("pkg-{i}")).collect();
  let ctx = TestBuilder::new()
    .with_packages(packages)
    .with_semver_group(json!({ "dependencies": ["beta"], "packages": every_fifth_package, "range": "~" }))
    .with_version_groups(vec![
      json!({ "label": "ignored alpha", "dependencies": ["alpha-3"], "isIgnored": true }),
      json!({ "label": "dev in every fifth", "dependencyTypes": ["dev"], "packages": every_fifth_package }),
      json!({ "label": "beta", "dependencies": ["beta"] }),
    ])
    .build();

  assert_eq!(ctx.instances.len(), PACKAGES * 4, "local, alpha, beta and gamma per package");

  // Which version group claimed each instance, and in what order
  let mut group_of: Vec<Option<String>> = vec![None; ctx.instances.len()];
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      assert!(
        dependency.instances.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "instances of {} are added in instance order",
        dependency.internal_name
      );
      for idx in &dependency.instances {
        assert!(group_of[idx.0].is_none(), "an instance belongs to one version group");
        group_of[idx.0] = Some(group.selector().label.clone());
      }
    }
  }

  let mut previous_package_in_type: Option<(String, usize)> = None;
  for (idx, instance) in ctx.instances.iter().enumerate() {
    let name = instance.descriptor.name.as_str();
    let dependency_type = instance.descriptor.dependency_type.name.as_str();
    let package: usize = instance.id.rsplit_once("of pkg-").expect("id names the package").1.parse().unwrap();
    let in_fifth = package.is_multiple_of(5);

    // Instances stay grouped by dependency type, in package order
    if let Some((previous_type, previous_package)) = &previous_package_in_type
      && previous_type == dependency_type
    {
      assert!(*previous_package <= package, "{} follows package {previous_package}", instance.id);
    }
    previous_package_in_type = Some((dependency_type.to_string(), package));

    let expected_group = if name == "alpha-3" {
      "ignored alpha"
    } else if dependency_type == "dev" && in_fifth {
      "dev in every fifth"
    } else if name == "beta" {
      "beta"
    } else {
      "Default Version Group"
    };
    assert_eq!(group_of[idx].as_deref(), Some(expected_group), "version group of {}", instance.id);

    let expects_range = name == "beta" && in_fifth;
    assert_eq!(
      instance.preferred_semver_range.is_some(),
      expects_range,
      "semver group of {}",
      instance.id
    );
  }
}

/// `format` looks at how package.json files are written, not at what they
/// depend on: it is given the files without any of their instances.
mod instances_are_read_only_for_commands_which_use_them {
  use {
    crate::{
      source::{FormatMismatchVariant, Source},
      test::builder::TestBuilder,
    },
    serde_json::{Value, json},
  };

  fn packages() -> Vec<Value> {
    vec![
      json!({ "version": "0.0.0", "name": "pkg-a", "dependencies": { "zebra": "1.0.0", "apple": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "devDependencies": { "apple": "2.0.0" } }),
    ]
  }

  #[tokio::test]
  async fn format_has_every_file_and_no_instances() {
    let ctx = TestBuilder::new().with_subcommand("format").with_packages(packages()).run().await;
    assert!(ctx.instances.is_empty());
    assert!(ctx.version_groups.iter().all(|group| group.dependencies().is_empty()));
    assert_eq!(ctx.disk.package_json_files.len(), 2);
    assert_eq!(ctx.sources.all.len(), 2);
  }

  #[tokio::test]
  async fn format_finds_mismatches_without_them() {
    let ctx = TestBuilder::new().with_subcommand("format").with_packages(packages()).run().await;
    assert!(ctx.instances.is_empty());
    // files are not found in a set order in these tests
    let mut found: Vec<(&str, Vec<FormatMismatchVariant>)> = ctx
      .sources
      .all
      .iter()
      .filter_map(|source| match source {
        Source::Package {
          name,
          formatting_mismatches,
          ..
        } => Some((
          name.as_str(),
          formatting_mismatches.iter().map(|mismatch| mismatch.variant.clone()).collect(),
        )),
        Source::PnpmYaml { .. } | Source::YarnRc => None,
      })
      .collect();
    found.sort_by_key(|(name, _)| *name);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].0, "pkg-a");
    assert!(!found[0].1.is_empty(), "pkg-a has its properties and dependencies out of order");
    assert_eq!(found[1], ("pkg-b", vec![]));
  }

  #[tokio::test]
  async fn every_other_command_has_instances() {
    for subcommand in ["lint", "fix", "list", "json", "update"] {
      let ctx = TestBuilder::new().with_subcommand(subcommand).with_packages(packages()).run().await;
      // two local packages and three dependencies
      assert_eq!(ctx.instances.len(), 5, "{subcommand}");
    }
  }

  #[tokio::test]
  async fn format_still_rejects_a_config_file_with_an_unknown_dependency_type() {
    let result = TestBuilder::new()
      .with_subcommand("format")
      .with_config(json!({ "versionGroups": [{ "dependencyTypes": ["nope"], "isIgnored": true }] }))
      .with_packages(packages())
      .try_run_with_updates()
      .await;
    assert!(result.is_err(), "the config file is checked in full");
  }
}

/// A dependency group's label takes the place of a name: an instance in the
/// group is matched and gathered under the label, whether or not a
/// dependency of that very name exists.
mod dependency_group_labels {
  use {crate::test::builder::TestBuilder, serde_json::json};

  fn dependencies_of_groups(label: &str) -> Vec<(String, Vec<String>)> {
    let ctx = TestBuilder::new()
      .with_config(json!({
        "dependencyGroups": [{ "aliasName": label, "dependencies": ["react-dom", "react-native"] }],
        "versionGroups": [{ "dependencies": [label], "pinVersion": "18.0.0" }]
      }))
      .with_packages(vec![
        json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "react": "17.0.0", "react-dom": "17.0.0" } }),
        json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "react-native": "0.70.0", "lodash": "4.0.0" } }),
      ])
      .build_and_visit_packages();
    let mut found: Vec<(String, Vec<String>)> = ctx
      .version_groups
      .iter()
      .filter(|group| group.variant_label() == "Pinned")
      .flat_map(|group| group.dependencies().values())
      .map(|dependency| {
        let mut names: Vec<String> = dependency
          .instances
          .iter()
          .map(|idx| ctx.instances[idx.0].descriptor.name.to_string())
          .collect();
        names.sort();
        assert!(
          dependency
            .instances
            .iter()
            .all(|idx| ctx.instances[idx.0].descriptor.internal_name == dependency.internal_name)
        );
        (dependency.internal_name.clone(), names)
      })
      .collect();
    found.sort();
    found
  }

  #[test]
  fn a_label_which_is_no_dependency_gathers_the_group() {
    assert_eq!(
      dependencies_of_groups("react-family"),
      vec![(
        "react-family".to_string(),
        vec!["react-dom".to_string(), "react-native".to_string()]
      )]
    );
  }

  #[test]
  fn a_label_which_is_also_a_dependency_gathers_both() {
    assert_eq!(
      dependencies_of_groups("react"),
      vec![(
        "react".to_string(),
        vec!["react".to_string(), "react-dom".to_string(), "react-native".to_string()]
      )]
    );
  }
}

/// A write goes to the pnpm file its instance was read from.
mod writes_go_to_the_file_the_instance_came_from {
  use {
    crate::{
      context::Context,
      disk::{Disk, PnpmFileId},
      instance::InstanceIdx,
      source::Source,
      sources::SourceIdx,
      specifier::Specifier,
      test::{builder::TestBuilder, mock_disk::MockDiskIo},
    },
    serde_json::json,
  };

  /// A context for a root which includes `a.yaml` and `b.yaml`, whose one
  /// catalog instance (react) is then said to come from `a.yaml`.
  fn context_with_instance_in_local_file() -> (Context, InstanceIdx) {
    let mut io = MockDiskIo::new();
    io.add_file(
      "pnpm-workspace.yaml",
      "include:\n  ./a.yaml: [catalog]\n  ./b.yaml: [catalogs.legacy]\n".to_string(),
    );
    io.add_file("a.yaml", "catalog:\n  react: ^18.0.0\n  vue: ^3.0.0\n".to_string());
    io.add_file("b.yaml", "catalogs:\n  legacy:\n    react: ^16.0.0\n".to_string());
    let included = Disk::from_workspace(&io, io.root()).expect("loads");
    let mut ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n  vue: ^3.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .build();
    ctx.disk.pnpm_workspace = included.pnpm_workspace;
    ctx.sources = crate::sources::Sources::from_disk(&ctx.disk, &[]);
    let slot = ctx
      .sources
      .all
      .iter()
      .position(|source| {
        matches!(
          source,
          Source::PnpmYaml {
            file: PnpmFileId::Local(0),
            ..
          }
        )
      })
      .expect("a.yaml has a source");
    let idx = ctx
      .instances
      .iter()
      .position(|instance| instance.descriptor.name == "react")
      .expect("react instance");
    ctx.instances[idx].descriptor.source_idx = SourceIdx(slot);
    (ctx, InstanceIdx(idx))
  }

  fn is_dirty(ctx: &Context, id: PnpmFileId) -> bool {
    ctx.disk.pnpm_workspace.as_ref().unwrap().file(id).unwrap().dirty
  }

  #[test]
  fn an_expected_specifier_is_written_to_the_included_file() {
    let (mut ctx, idx) = context_with_instance_in_local_file();
    *ctx.instances[idx.0].expected_specifier.borrow_mut() = Some(Specifier::new("^19.0.0"));
    ctx.write_expected_specifier(idx);
    assert!(is_dirty(&ctx, PnpmFileId::Local(0)));
    assert!(!is_dirty(&ctx, PnpmFileId::Root));
    assert!(!is_dirty(&ctx, PnpmFileId::Local(1)));
    let file = ctx.disk.pnpm_workspace.as_ref().unwrap().file(PnpmFileId::Local(0)).unwrap();
    assert_eq!(file.contents["catalog"]["react"].as_str(), Some("^19.0.0"));
  }

  #[test]
  fn a_removed_instance_is_removed_from_the_included_file() {
    let (mut ctx, idx) = context_with_instance_in_local_file();
    ctx.remove_instance(idx);
    assert!(is_dirty(&ctx, PnpmFileId::Local(0)));
    assert!(!is_dirty(&ctx, PnpmFileId::Root));
    let file = ctx.disk.pnpm_workspace.as_ref().unwrap().file(PnpmFileId::Local(0)).unwrap();
    assert!(file.contents["catalog"].get("react").is_none());
    assert!(file.contents["catalog"].get("vue").is_some());
  }

  #[test]
  fn an_instance_in_the_root_still_writes_to_the_root() {
    let mut ctx = TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .build();
    let idx = InstanceIdx(
      ctx
        .instances
        .iter()
        .position(|instance| instance.descriptor.name == "react")
        .expect("react instance"),
    );
    ctx.remove_instance(idx);
    assert!(is_dirty(&ctx, PnpmFileId::Root));
  }
}

/// npm's `overrides` in the root `package.json`, read by the built-in type and
/// by a custom type, each pinned to a different version.
fn overrides_read_twice() -> TestBuilder {
  TestBuilder::new()
    .with_manifest_at(
      "package.json",
      json!({"name": "root", "version": "0.0.0", "overrides": {"foo": "1.0.0", "@a/b": "1.0.0"}}),
    )
    .with_config(json!({
      "customTypes": {"mine": {"strategy": "versionsByName", "path": "overrides"}},
      "versionGroups": [
        {"dependencyTypes": ["overrides"], "pinVersion": "2.0.0"},
        {"dependencyTypes": ["mine"], "pinVersion": "3.0.0"}
      ]
    }))
}

#[tokio::test]
async fn a_custom_type_does_not_read_what_a_built_in_type_reads() {
  let ctx = overrides_read_twice().run().await;
  let types_of = |name: &str| -> Vec<&str> {
    ctx
      .instances
      .iter()
      .filter(|instance| &*instance.descriptor.name == name)
      .map(|instance| instance.descriptor.dependency_type.name.as_str())
      .collect()
  };
  assert_eq!(types_of("foo"), ["overrides"]);
  assert_eq!(types_of("@a/b"), ["overrides"]);
  let shadowed: Vec<(&str, &str)> = ctx
    .shadowed_custom_types
    .iter()
    .map(|shadowed| (shadowed.custom_type.as_str(), shadowed.built_in_type.as_str()))
    .collect();
  assert_eq!(shadowed, [("mine", "overrides")]);
}

#[tokio::test]
async fn one_fix_settles_an_entry_which_a_custom_type_also_names() {
  let [_, after] = crate::test::after_fix::before_and_after_fix(overrides_read_twice).await;
  assert_eq!(after, ["root 2.0.0 IsIdenticalToPin 2.0.0"]);
}

/// A config may name a catalog the project does not have, as after `fix`
/// removes the last entry of a banned one.
mod dependency_types_of_absent_catalogs {
  use super::*;

  async fn named(dependency_type: &str) -> Result<Vec<String>, String> {
    TestBuilder::new()
      .with_pnpm_catalogs("packages:\n  - packages/*\n")
      .with_packages(vec![json!({"name": "a", "version": "0.0.0"})])
      .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": [dependency_type], "isBanned": true}))
      .try_run_with_updates()
      .await
      .map(|(ctx, _)| ctx.absent_catalogs.iter().map(|absent| absent.name.clone()).collect())
      .map_err(|error| format!("{error:?}"))
  }

  #[tokio::test]
  async fn the_default_one_is_accepted() {
    assert_eq!(named("pnpmCatalog").await, Ok(vec![]));
    assert_eq!(named("!pnpmCatalog").await, Ok(vec![]));
  }

  #[tokio::test]
  async fn a_named_one_is_accepted_and_reported() {
    assert_eq!(named("pnpmCatalog:react18").await, Ok(vec!["pnpmCatalog:react18".to_string()]));
    assert_eq!(named("!pnpmCatalog:react18").await, Ok(vec!["pnpmCatalog:react18".to_string()]));
  }

  #[tokio::test]
  async fn a_name_which_is_no_catalog_of_this_package_manager_is_rejected() {
    for name in ["pnpmCatlog", "pnpmCatalog:default", "bunCatalog", "nonsense"] {
      assert!(
        named(name).await.is_err_and(|error| error.contains("InvalidDependencyType")),
        "{name}"
      );
    }
  }

  #[tokio::test]
  async fn the_project_still_loads_after_fix_removes_the_last_entry() {
    for (yaml, dependency_type) in [
      ("catalog:\n  react: 18.2.0\n", "pnpmCatalog"),
      ("catalogs:\n  react18:\n    react: 18.2.0\n", "pnpmCatalog:react18"),
    ] {
      let new = || {
        TestBuilder::new()
          .with_pnpm_catalogs(yaml)
          .with_packages(vec![json!({"name": "a", "version": "0.0.0"})])
          .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": [dependency_type], "isBanned": true}))
      };
      let mut disk = new().with_subcommand("fix").run_command().await.disk;
      disk.keep_writes();
      let run = new().with_subcommand("lint").run_command_on(disk).await;
      assert!(run.result.is_ok(), "{dependency_type}: {:?}", run.result.as_ref().err());
    }
  }
}
