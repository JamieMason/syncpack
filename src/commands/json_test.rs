use {
  super::{JsonInstance, instance_to_json, render},
  crate::{
    context::Context,
    test::{builder::TestBuilder, invalid_release_age::invalid_settings},
  },
  serde_json::json,
};

#[test]
fn keys_are_in_the_documented_order() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
    ])
    .build_and_visit_packages();
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.id == "foo in /dependencies of pkg-a")
    .expect("instance exists");
  let line = serde_json::to_string(&JsonInstance::new(&ctx, instance, "HighestSemver")).unwrap();
  let package = serde_json::to_string(&ctx.disk.package_json_files[0].filepath.to_string_lossy()).unwrap();
  assert_eq!(
    line,
    format!(
      r#"{{"dependency":"foo","key":"foo","dependencyGroup":"foo","dependencyType":"prod","package":{package},"property":["dependencies"],"strategy":"VersionsByName","versionGroup":"HighestSemver","preferredSemverRange":null,"statusCode":"DiffersToHighestOrLowestSemver","statusType":"Fixable","severity":"fix","actual":{{"raw":"1.0.0","type":"exact"}},"expected":{{"raw":"2.0.0","type":"exact"}}}}"#
    )
  );
  // The `Value` used by the JSON reporters has the same content and key order
  assert_eq!(
    serde_json::to_string(&instance_to_json(&ctx, instance, "HighestSemver")).unwrap(),
    line
  );
}

/// What `syncpack json` printed before lines were put together from parts:
/// every instance serialised on its own, in the order instances are reported.
fn every_line_serialised_on_its_own(ctx: &Context) -> String {
  let mut text = String::new();
  for group in ctx
    .version_groups
    .iter()
    .filter(|group| !group.is_ignored() || ctx.config.cli.show_ignored)
  {
    for dependency in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      for (_, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
        group.resolve_action(instance, ctx.config.rcfile.strict);
        text.push_str(&serde_json::to_string(&JsonInstance::new(ctx, instance, group.variant_label())).unwrap());
        text.push('\n');
      }
    }
  }
  text
}

#[test]
fn many_lines_keep_their_order() {
  let packages: Vec<serde_json::Value> = (0..3000)
    .map(|i| {
      json!({
        "name": format!("pkg-{i}"),
        "version": "0.0.0",
        "dependencies": { "foo": format!("1.0.{}", i % 7), "bar": "^2.0.0" }
      })
    })
    .collect();
  let ctx = TestBuilder::new().with_packages(packages).build_and_visit_packages();
  let (text, is_invalid) = render(&ctx);
  assert!(is_invalid, "foo has mismatches");
  assert_eq!(text, every_line_serialised_on_its_own(&ctx));
}

/// Instances which differ in any one thing a line shows must not share the
/// parts of a line: here in name (an alias and a dependency group), kind of
/// dependency, specifier, semver group, state, severity and expected version.
#[test]
fn lines_made_from_shared_parts_are_the_lines_of_each_instance() {
  let packages: Vec<serde_json::Value> = (0..40)
    .map(|i| {
      let foo = ["1.0.0", "^1.0.0", "1.0.0", "2.0.0", "~1.0.0"][i % 5];
      let bar = ["workspace:*", "*", "latest"][i % 3];
      let dev_foo = ["1.0.0", "2.0.0"][i % 2];
      let aws_b = ["3.0.0", "3.1.0"][i % 2];
      json!({
        "name": format!("pkg-{}", (i * 7) % 40),
        "version": if i % 5 == 0 { "1.0.0" } else { "2.0.0" },
        "dependencies": {
          "foo": foo,
          "bar": bar,
          "@aws-sdk/a": "3.0.0",
          "quoted \"name\"": "1.0.0",
          "pkg-7": if i % 2 == 0 { "2.0.0" } else { "^1.0.0" }
        },
        "devDependencies": { "foo": dev_foo, "@aws-sdk/b": aws_b, "pinned": "0.1.0" },
        "peerDependencies": { "foo": "*", "banned": "1.0.0" }
      })
    })
    .collect();
  let ctx = TestBuilder::new()
    .with_config(json!({
      "dependencyGroups": [{ "aliasName": "aws-sdk", "dependencies": ["@aws-sdk/**"] }],
      "semverGroups": [{ "dependencies": ["foo"], "dependencyTypes": ["dev"], "range": "^" }],
      "versionGroups": [
        { "dependencies": ["banned"], "isBanned": true },
        { "dependencies": ["pinned"], "pinVersion": "0.2.0" }
      ]
    }))
    .with_packages(packages)
    .build_and_visit_packages();
  let (text, is_invalid) = render(&ctx);
  let expected = every_line_serialised_on_its_own(&ctx);
  assert!(is_invalid);
  assert!(expected.lines().count() > 300);
  assert!(expected.contains(r#""dependency":"quoted \"name\"""#));
  assert_eq!(text, expected);
}

#[test]
fn nothing_is_written_when_there_are_no_instances() {
  let ctx = TestBuilder::new().build_and_visit_packages();
  let (text, is_invalid) = render(&ctx);
  assert!(text.is_empty());
  assert!(!is_invalid);
}

#[tokio::test]
async fn an_invalid_release_age_setting_leaves_every_instance_listed_and_valid() {
  for (label, builder) in invalid_settings("json") {
    let (ctx, _) = builder
      .try_run_with_updates()
      .await
      .unwrap_or_else(|error| panic!("json with an invalid {label} should not fail: {error}"));
    let (text, is_invalid) = render(&ctx);
    assert!(!is_invalid, "json with an invalid {label} should report no issue: {text}");
    assert!(
      text.contains(r#""dependency":"foo""#),
      "json with an invalid {label} should list foo: {text}"
    );
  }
}

#[test]
fn property_lists_each_part_of_a_nested_path() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "customTypes": { "nested": { "strategy": "versionsByName", "path": "tools.build.requires" } }
    }))
    .with_packages(vec![json!({
      "name": "pkg-a",
      "version": "0.0.0",
      "tools": { "build": { "requires": { "foo": "1.0.0" } } }
    })])
    .build_and_visit_packages();
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.descriptor.name == "foo")
    .expect("instance exists");
  let line = instance_to_json(&ctx, instance, "HighestSemver");
  assert_eq!(line["property"], json!(["tools", "build", "requires"]));
  let local = ctx
    .instances
    .iter()
    .find(|instance| instance.descriptor.name == "pkg-a")
    .expect("instance exists");
  assert_eq!(instance_to_json(&ctx, local, "HighestSemver")["property"], json!(["version"]));
}

#[test]
fn key_is_the_key_as_written_while_dependency_stays_the_name() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  let idx = ctx
    .instances
    .iter()
    .position(|instance| instance.descriptor.name == "zoo")
    .expect("instance exists");
  ctx.instances[idx].descriptor.key = "qar@1>zoo".into();
  let line = instance_to_json(&ctx, &ctx.instances[idx], "HighestSemver");
  assert_eq!(line["dependency"], "zoo");
  assert_eq!(line["key"], "qar@1>zoo");
}

#[test]
fn instances_alike_but_for_their_key_have_lines_of_their_own() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  let idx = ctx
    .instances
    .iter()
    .position(|instance| instance.id == "zoo in /dependencies of pkg-b")
    .expect("instance exists");
  ctx.instances[idx].descriptor.key = "qar@1>zoo".into();
  let (text, _) = render(&ctx);
  let mut keys: Vec<String> = text
    .lines()
    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
    .filter(|line| line["dependency"] == "zoo")
    .map(|line| line["key"].as_str().unwrap().to_string())
    .collect();
  keys.sort();
  assert_eq!(keys, vec!["qar@1>zoo", "zoo"]);
}

#[test]
fn property_of_a_nested_catalog_entry_is_the_real_location() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  entries:\n    react: ^18.0.0\n  mode: strict\noverrides:\n  rules:\n    lodash: ^3.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .build_and_visit_packages();
  let property_of = |name: &str| {
    let instance = ctx
      .instances
      .iter()
      .find(|instance| instance.descriptor.name == name)
      .expect("instance exists");
    instance_to_json(&ctx, instance, "HighestSemver")["property"].clone()
  };
  assert_eq!(property_of("react"), json!(["catalog", "entries"]));
  assert_eq!(property_of("lodash"), json!(["overrides", "rules"]));
}

#[test]
fn property_of_a_plain_catalog_entry_is_unchanged() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .build_and_visit_packages();
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.descriptor.name == "react")
    .expect("instance exists");
  assert_eq!(instance_to_json(&ctx, instance, "HighestSemver")["property"], json!(["catalog"]));
}

#[test]
fn a_root_catalog_entry_is_reported_in_pnpm_workspace_yaml() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .build_and_visit_packages();
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.descriptor.name == "react")
    .expect("instance exists");
  assert_eq!(instance.id, "react in /catalog of pnpm-workspace.yaml");
  assert_eq!(
    instance_to_json(&ctx, instance, "HighestSemver")["package"],
    json!("pnpm-workspace.yaml")
  );
}

#[tokio::test]
async fn a_project_with_an_include_reports_a_root_catalog_as_a_project_without_one_does() {
  let packages = vec![json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"react": "catalog:"}})];
  let catalog = "catalog:\n  react: ^18.0.0\n";
  let plain = TestBuilder::new()
    .with_pnpm_catalogs(catalog)
    .with_packages(packages.clone())
    .run()
    .await;
  let with_include = TestBuilder::new()
    .with_pnpm_catalogs(&format!("include:\n  ./settings.yaml: [nodeLinker]\n{catalog}"))
    .with_text_file("settings.yaml", "nodeLinker: hoisted\n")
    .with_packages(packages)
    .run()
    .await;
  let ids = |ctx: &Context| {
    let mut ids: Vec<String> = ctx.instances.iter().map(|instance| instance.id.clone()).collect();
    ids.sort();
    ids
  };
  assert_eq!(ids(&with_include), ids(&plain));
  assert!(ids(&plain).contains(&"react in /catalog of pnpm-workspace.yaml".to_string()));
}

fn package_of_instance(ctx: &Context, id: &str) -> serde_json::Value {
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.id == id)
    .unwrap_or_else(|| panic!("no instance {id}"));
  instance_to_json(ctx, instance, "HighestSemver")["package"].clone()
}

#[tokio::test]
async fn a_yarnrc_definition_is_reported_in_the_yarnrc() {
  let ctx = TestBuilder::new()
    .with_yarn_catalogs("catalog:\n  react: ^18.3.1\n")
    .with_version_group(json!({"dependencies": ["react"], "dependencyTypes": ["yarnCatalog"], "isBanned": true}))
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.descriptor.name == "react")
    .expect("instance exists");
  let line = instance_to_json(&ctx, instance, "Banned");
  assert_eq!(line["package"], ".yarnrc.yml");
  assert_eq!(line["dependencyType"], "yarnCatalog");
  assert_eq!(line["property"], json!(["catalog"]));
  assert_eq!(line["statusType"], "Fixable");
}

#[tokio::test]
async fn an_entry_from_an_included_file_is_reported_in_that_file() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./pnpm-catalogs.yaml: [catalog]\n")
    .with_text_file("pnpm-catalogs.yaml", "catalog:\n  react: ^19.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  assert_eq!(
    package_of_instance(&ctx, "react in /catalog of pnpm-catalogs.yaml"),
    json!("pnpm-catalogs.yaml")
  );
}

#[tokio::test]
async fn a_nested_override_rule_from_an_included_file_is_reported_with_its_path() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./sub/ov.yaml: [overrides]\n")
    .with_text_file("sub/ov.yaml", "overrides:\n  rules:\n    react: ^19.0.0\n")
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  let id = "react in /overrides/rules of sub/ov.yaml";
  assert_eq!(package_of_instance(&ctx, id), json!("sub/ov.yaml"));
  let instance = ctx.instances.iter().find(|instance| instance.id == id).unwrap();
  assert_eq!(
    instance_to_json(&ctx, instance, "HighestSemver")["property"],
    json!(["overrides", "rules"])
  );
}

#[tokio::test]
async fn a_custom_type_entry_from_an_included_file_is_reported_in_that_file() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./sub/c.yaml: [allowedDeprecatedVersions]\n")
    .with_text_file("sub/c.yaml", "allowedDeprecatedVersions:\n  request: '*'\n")
    .with_config(
      json!({"customTypes": {"trusted": {"strategy": "versionsByName", "path": "allowedDeprecatedVersions", "source": "PnpmWorkspace"}}}),
    )
    .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
    .run()
    .await;
  assert_eq!(
    package_of_instance(&ctx, "request in /allowedDeprecatedVersions of sub/c.yaml"),
    json!("sub/c.yaml")
  );
}

/// `--dependencies` patterns are meant to behave as they do in minimatch,
/// which is what JavaScript developers expect. The expected answers here are
/// minimatch 11's own, recorded by running it against the same names, apart
/// from those marked as syncpack's own.
mod like_minimatch {
  use {
    super::render,
    crate::test::builder::TestBuilder,
    serde_json::{Value, json},
    std::collections::BTreeSet,
  };

  const NAMES: &[&str] = &[
    "react",
    "react-dom",
    "@types/node",
    "@types/react",
    "@aws-sdk/a",
    "@aws-sdk/a/b",
    "foo-loader",
    "@x/foo-loader",
    "a",
    "b",
    ".hidden",
    "lodash",
    "lodash.get",
  ];

  /// Each `--dependencies` pattern and the names in `NAMES` it selects.
  const NAME_PATTERNS: &[(&str, &[&str])] = &[
    ("react", &["react"]),
    ("REACT", &[]),
    ("react*", &["react", "react-dom"]),
    ("react-*", &["react-dom"]),
    ("*react*", &["react", "react-dom"]),
    ("react?(-dom)", &["react", "react-dom"]),
    ("react-{dom,native}", &["react-dom"]),
    ("react\\-dom", &["react-dom"]),
    ("lodash?get", &["lodash.get"]),
    ("*.get", &["lodash.get"]),
    ("[ab]", &["a", "b"]),
    ("@(a|b)", &["a", "b"]),
    ("+(a|b)", &["a", "b"]),
    ("{react,lodash}", &["lodash", "react"]),
    // `*` does not match a `/`, so not a scoped name
    ("*", &["a", "b", "foo-loader", "lodash", "lodash.get", "react", "react-dom"]),
    ("*-loader", &["foo-loader"]),
    ("*/react", &["@types/react"]),
    ("@types/*", &["@types/node", "@types/react"]),
    ("@types/[nr]*", &["@types/node", "@types/react"]),
    ("@types/@(node|react)", &["@types/node", "@types/react"]),
    ("@types/!(node)", &["@types/react"]),
    ("@aws-sdk/*", &["@aws-sdk/a"]),
    ("@*/*", &["@aws-sdk/a", "@types/node", "@types/react", "@x/foo-loader"]),
    (
      "@{types,aws-sdk}/**",
      &["@aws-sdk/a", "@aws-sdk/a/b", "@types/node", "@types/react"],
    ),
    // `**` on its own between slashes matches any number of parts
    ("@types/**", &["@types/node", "@types/react"]),
    (
      "@*/**",
      &["@aws-sdk/a", "@aws-sdk/a/b", "@types/node", "@types/react", "@x/foo-loader"],
    ),
    ("@aws-sdk/**/b", &["@aws-sdk/a/b"]),
    ("**/node", &["@types/node"]),
    ("**/*react*", &["@types/react", "react", "react-dom"]),
    // Syncpack's own: `**` next to other characters matches anything, `/`
    // included, where minimatch reads it as `*`. So `**react**` selects every
    // name containing `react`, as the docs have always said.
    ("**react**", &["@types/react", "react", "react-dom"]),
    ("**-loader", &["@x/foo-loader", "foo-loader"]),
    (
      "**{react,lodash}**",
      &["@types/react", "lodash", "lodash.get", "react", "react-dom"],
    ),
    ("@aws**", &["@aws-sdk/a", "@aws-sdk/a/b"]),
    // Syncpack's own: `**` alone selects every name, as a group with no
    // `dependencies` does. minimatch would leave out `.hidden`.
    (
      "**",
      &[
        ".hidden",
        "@aws-sdk/a",
        "@aws-sdk/a/b",
        "@types/node",
        "@types/react",
        "@x/foo-loader",
        "a",
        "b",
        "foo-loader",
        "lodash",
        "lodash.get",
        "react",
        "react-dom",
      ],
    ),
    // A leading `!` excludes what the rest of the pattern matches
    (
      "!react",
      &[
        ".hidden",
        "@aws-sdk/a",
        "@aws-sdk/a/b",
        "@types/node",
        "@types/react",
        "@x/foo-loader",
        "a",
        "b",
        "foo-loader",
        "lodash",
        "lodash.get",
        "react-dom",
      ],
    ),
    (
      "!@*/**",
      &[".hidden", "a", "b", "foo-loader", "lodash", "lodash.get", "react", "react-dom"],
    ),
    (".*", &[".hidden"]),
  ];

  /// The names `json` reports a dependency of when `--dependencies` is `pattern`
  async fn names_selected(pattern: &str) -> Vec<String> {
    let dependencies: serde_json::Map<String, Value> = NAMES.iter().map(|name| (name.to_string(), json!("1.0.0"))).collect();
    let ctx = TestBuilder::new()
      .with_manifest_at("package.json", json!({ "name": "root", "dependencies": dependencies }))
      .with_subcommand("json")
      .with_flag("--dependencies")
      .with_flag(pattern)
      .with_flag("--dependency-types")
      .with_flag("prod")
      .run()
      .await;
    let found: BTreeSet<String> = render(&ctx)
      .0
      .lines()
      .map(|line| {
        let line: Value = serde_json::from_str(line).expect("a JSON object per line");
        line["dependency"].as_str().expect("dependency is a string").to_string()
      })
      .collect();
    found.into_iter().collect()
  }

  #[tokio::test]
  async fn dependency_patterns_select_what_minimatch_matches() {
    let mut failures = vec![];
    for (pattern, expected) in NAME_PATTERNS {
      let actual = names_selected(pattern).await;
      if actual != *expected {
        failures.push(format!("{pattern:<24} expected {expected:?}\n{:<24} actual   {actual:?}", ""));
      }
    }
    assert!(
      failures.is_empty(),
      "{} of {} patterns differ:\n{}",
      failures.len(),
      NAME_PATTERNS.len(),
      failures.join("\n")
    );
  }
}
