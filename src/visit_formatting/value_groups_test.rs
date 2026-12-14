use {
  crate::{
    context::Context,
    errors::SyncpackError,
    instance::Severity,
    source::{FormatMismatchVariant, Source},
    test::builder::{CommandRun, TestBuilder},
  },
  serde_json::{Value, json},
};

/// Every mismatch found in the package named `name`, as its path, variant and
/// expected value.
fn mismatches_of(ctx: &Context, name: &str) -> Vec<(String, FormatMismatchVariant, Value)> {
  ctx
    .sources
    .all
    .iter()
    .find_map(|source| match source {
      Source::Package {
        name: package_name,
        formatting_mismatches,
        ..
      } if package_name == name => Some(
        formatting_mismatches
          .iter()
          .map(|mismatch| (mismatch.property_path.clone(), mismatch.variant.clone(), mismatch.expected.clone()))
          .collect(),
      ),
      _ => None,
    })
    .unwrap_or_else(|| panic!("no package named {name}"))
}

/// A config with `value_groups` and sorting turned off, so that only the value
/// groups produce mismatches.
fn sorting_off(value_groups: Value) -> Value {
  json!({
    "sortAz": [],
    "sortExports": [],
    "sortFirst": [],
    "sortPackages": false,
    "valueGroups": value_groups,
  })
}

/// Build the context for `value_groups` and `packages`, with sorting turned
/// off so that only the value groups produce mismatches.
fn visit(value_groups: Value, packages: Vec<Value>) -> Context {
  TestBuilder::new()
    .with_config(sorting_off(value_groups))
    .with_packages(packages)
    .build_and_visit_formatting()
}

/// Run `syncpack format` with `flags` against `packages`, as the command line
/// does: the config file is read and validated, packages are inspected and
/// fixed, and files are written to a mock disk.
async fn run_format(config: Value, packages: Vec<Value>, flags: &[&str]) -> CommandRun {
  flags
    .iter()
    .fold(
      TestBuilder::new()
        .with_subcommand("format")
        .with_config(config)
        .with_packages(packages),
      |builder, flag| builder.with_flag(flag),
    )
    .run_command()
    .await
}

/// The package named `name` as it was written to the mock disk, if it was.
fn written_package(run: &CommandRun, name: &str) -> Option<Value> {
  let path = run.disk.root().join(format!("packages/{name}/package.json"));
  run
    .disk
    .written_text(&path)
    .map(|text| serde_json::from_str(&text).expect("a package.json is written"))
}

/// Run `syncpack format` with `value_groups` against `packages` and return
/// the package named `name` afterwards.
async fn format(value_groups: Value, packages: Vec<Value>, name: &str) -> Value {
  format_with_config(sorting_off(value_groups), packages, name).await
}

/// Run `syncpack format` with `config` against `packages` and return the
/// package named `name` afterwards, as it was written to disk.
async fn format_with_config(config: Value, packages: Vec<Value>, name: &str) -> Value {
  let run = run_format(config, packages, &[]).await;
  assert!(run.result.is_ok(), "format should succeed: {:?}", run.result.as_ref().err());
  written_package(&run, name).unwrap_or_else(|| panic!("{name} was not written"))
}

#[test]
fn reports_a_missing_property() {
  let ctx = visit(
    json!([{ "values": { "author": "Jo <jo@x.io>" } }]),
    vec![json!({ "name": "pkg-a", "version": "0.0.0" })],
  );
  assert_eq!(
    mismatches_of(&ctx, "pkg-a"),
    vec![(
      "/author".to_string(),
      FormatMismatchVariant::PropertyDiffersFromValueGroup,
      json!("Jo <jo@x.io>")
    )]
  );
}

#[tokio::test]
async fn fix_adds_a_missing_property() {
  let package = format(
    json!([{ "values": { "author": "Jo <jo@x.io>" } }]),
    vec![json!({ "name": "pkg-a", "version": "0.0.0" })],
    "pkg-a",
  )
  .await;
  assert_eq!(package, json!({ "name": "pkg-a", "version": "0.0.0", "author": "Jo <jo@x.io>" }));
}

#[test]
fn applies_only_to_the_packages_a_group_matches() {
  let ctx = visit(
    json!([{ "packages": ["@app/**"], "values": { "private": true } }]),
    vec![
      json!({ "name": "@app/web", "version": "0.0.0" }),
      json!({ "name": "@lib/utils", "version": "0.0.0" }),
    ],
  );
  assert_eq!(
    mismatches_of(&ctx, "@app/web"),
    vec![(
      "/private".to_string(),
      FormatMismatchVariant::PropertyDiffersFromValueGroup,
      json!(true)
    )]
  );
  assert_eq!(mismatches_of(&ctx, "@lib/utils"), vec![]);
}

#[tokio::test]
async fn merges_into_nested_objects_by_default() {
  let groups = json!([{ "values": { "scripts": { "build": "tsc", "test": "vitest" } } }]);
  let package = json!({
    "name": "pkg-a",
    "scripts": { "build": "babel", "lint": "eslint" }
  });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![
      (
        "/scripts/build".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        json!("tsc")
      ),
      (
        "/scripts/test".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        json!("vitest")
      ),
    ]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({
      "name": "pkg-a",
      "scripts": { "build": "tsc", "lint": "eslint", "test": "vitest" }
    })
  );
}

#[tokio::test]
async fn null_bans_a_property() {
  let groups = json!([{ "values": { "private": null, "scripts": { "prepublish": null }, "unused": null } }]);
  let package = json!({
    "name": "pkg-a",
    "private": true,
    "scripts": { "build": "tsc", "prepublish": "tsc" }
  });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![
      (
        "/private".to_string(),
        FormatMismatchVariant::PropertyIsBannedByValueGroup,
        Value::Null
      ),
      (
        "/scripts/prepublish".to_string(),
        FormatMismatchVariant::PropertyIsBannedByValueGroup,
        Value::Null
      ),
    ]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "scripts": { "build": "tsc" } })
  );
}

#[tokio::test]
async fn replace_strategy_makes_each_value_exact() {
  let groups = json!([{
    "strategy": "replace",
    "values": { "author": "Jo", "scripts": { "build": "tsc", "test": "vitest", "skip": null } }
  }]);
  let package = json!({
    "name": "pkg-a",
    "scripts": { "build": "babel", "lint": "eslint" }
  });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![
      (
        "/scripts/lint".to_string(),
        FormatMismatchVariant::PropertyIsNotInValueGroup,
        Value::Null
      ),
      (
        "/scripts/build".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        json!("tsc")
      ),
      (
        "/scripts/test".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        json!("vitest")
      ),
      (
        "/author".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        json!("Jo")
      ),
    ]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({
      "name": "pkg-a",
      "scripts": { "build": "tsc", "test": "vitest" },
      "author": "Jo"
    })
  );
}

#[tokio::test]
async fn every_matching_group_applies_in_order_and_the_last_one_wins() {
  let groups = json!([
    { "values": { "author": "Jo" } },
    { "strategy": "replace", "values": { "scripts": { "build": "tsc", "test": "vitest" } } },
    { "packages": ["app-*"], "values": { "author": "App Team", "scripts.build": "vite build" } }
  ]);
  let packages = vec![
    json!({ "name": "app-web", "scripts": { "start": "vite" } }),
    json!({ "name": "lib-utils" }),
  ];
  assert_eq!(
    format(groups.clone(), packages.clone(), "app-web").await,
    json!({
      "name": "app-web",
      "scripts": { "build": "vite build", "test": "vitest" },
      "author": "App Team"
    })
  );
  assert_eq!(
    format(groups, packages, "lib-utils").await,
    json!({
      "name": "lib-utils",
      "author": "Jo",
      "scripts": { "build": "tsc", "test": "vitest" }
    })
  );
}

#[tokio::test]
async fn a_backslash_keeps_a_dot_in_a_key() {
  let groups = json!([{
    "values": {
      "scripts.build\\.esm": "tsc -p esm",
      "dependenciesMeta.lodash\\.merge.injected": true,
      "a\\\\b": 1
    }
  }]);
  let package = json!({ "name": "pkg-a" });
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({
      "name": "pkg-a",
      "scripts": { "build.esm": "tsc -p esm" },
      "dependenciesMeta": { "lodash.merge": { "injected": true } },
      "a\\b": 1
    })
  );
}

#[tokio::test]
async fn keys_with_a_slash_are_reported_and_fixed() {
  let groups = json!([{ "values": { "exports": { "./utils.js": "./dist/utils.js" } } }]);
  let package = json!({ "name": "pkg-a", "exports": { "./utils.js": "./src/utils.js" } });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![(
      "/exports/.~1utils.js".to_string(),
      FormatMismatchVariant::PropertyDiffersFromValueGroup,
      json!("./dist/utils.js")
    )]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "exports": { "./utils.js": "./dist/utils.js" } })
  );
}

#[tokio::test]
async fn arrays_are_replaced_not_merged() {
  let groups = json!([{ "values": { "files": ["dist"] } }]);
  let package = json!({ "name": "pkg-a", "files": ["src", "dist"] });
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "files": ["dist"] })
  );
}

#[test]
fn arrays_are_compared_item_by_item_and_key_by_key() {
  for (given, actual) in [
    (json!(["dist"]), json!(["src"])),
    (json!([{ "name": "Jo" }]), json!([{ "name": "Al" }])),
    (
      json!([{ "name": "Jo", "email": "jo@x.io" }]),
      json!([{ "email": "jo@x.io", "name": "Jo" }]),
    ),
  ] {
    let ctx = visit(
      json!([{ "values": { "files": given } }]),
      vec![json!({ "name": "pkg-a", "files": actual })],
    );
    assert_eq!(
      mismatches_of(&ctx, "pkg-a"),
      vec![(
        "/files".to_string(),
        FormatMismatchVariant::PropertyDiffersFromValueGroup,
        given.clone()
      )],
      "{given} given, {actual} found"
    );
  }
}

#[tokio::test]
async fn added_values_are_sorted_like_everything_else() {
  let package = format_with_config(
    json!({ "valueGroups": [{ "values": { "author": "Jo", "scripts": { "build": "tsc" } } }] }),
    vec![json!({ "name": "pkg-a", "version": "0.0.0", "license": "MIT", "scripts": { "lint": "eslint" } })],
    "pkg-a",
  )
  .await;
  assert_eq!(
    serde_json::to_string(&package).unwrap(),
    r#"{"name":"pkg-a","version":"0.0.0","author":"Jo","license":"MIT","scripts":{"build":"tsc","lint":"eslint"}}"#
  );
}

#[tokio::test]
async fn value_groups_are_read_from_the_config_file() {
  let ctx = TestBuilder::new()
    .with_subcommand("format")
    .with_config(json!({ "valueGroups": [{ "values": { "license": "MIT" } }] }))
    .with_package(json!({ "name": "pkg-a", "license": "ISC" }))
    .run()
    .await;
  assert_eq!(
    mismatches_of(&ctx, "pkg-a"),
    vec![(
      "/license".to_string(),
      FormatMismatchVariant::PropertyDiffersFromValueGroup,
      json!("MIT")
    )]
  );
}

#[tokio::test]
async fn an_invalid_value_group_in_the_config_file_is_an_error() {
  let result = TestBuilder::new()
    .with_subcommand("format")
    .with_config(json!({ "valueGroups": [{ "dependencies": ["react"], "values": { "license": "MIT" } }] }))
    .with_package(json!({ "name": "pkg-a" }))
    .try_run_with_updates()
    .await;
  let error = result.err().expect("the config file is not valid").to_string();
  assert!(error.contains("valueGroups[0].dependencies"), "{error}");
}

#[tokio::test]
async fn formatting_twice_changes_nothing_the_second_time() {
  let groups = json!([
    { "strategy": "replace", "values": { "scripts": { "build": "tsc" }, "private": null } },
    { "values": { "scripts.test": "vitest", "exports": { "./a.js": "./dist/a.js" } } }
  ]);
  let package = json!({ "name": "pkg-a", "private": true, "scripts": { "lint": "eslint" } });
  let formatted = format(groups.clone(), vec![package], "pkg-a").await;
  assert_eq!(mismatches_of(&visit(groups, vec![formatted]), "pkg-a"), vec![]);
}

#[tokio::test]
async fn banning_a_property_keeps_the_order_of_the_others() {
  for strategy in ["merge", "replace"] {
    let groups = json!([{ "strategy": strategy, "values": { "private": null, "publishConfig.tag": null } }]);
    let package = json!({
      "name": "pkg-a",
      "private": true,
      "version": "0.0.0",
      "main": "index.js",
      "publishConfig": { "tag": "next", "access": "public", "registry": "https://r", "provenance": true }
    });
    let ctx = visit(groups.clone(), vec![package.clone()]);
    assert_eq!(mismatches_of(&ctx, "pkg-a").len(), 2, "{strategy}");
    assert_eq!(
      serde_json::to_string(&format(groups, vec![package], "pkg-a").await).unwrap(),
      r#"{"name":"pkg-a","version":"0.0.0","main":"index.js","publishConfig":{"access":"public","registry":"https://r","provenance":true}}"#,
      "{strategy}"
    );
  }
}

#[tokio::test]
async fn banning_a_property_under_a_missing_parent_changes_nothing() {
  for strategy in ["merge", "replace"] {
    for values in [
      json!({ "scripts.prepublish": null }),
      json!({ "scripts": { "prepublish": null } }),
      json!({ "a.b.c": null }),
    ] {
      let groups = json!([{ "strategy": strategy, "values": values }]);
      let ctx = visit(groups, vec![json!({ "name": "pkg-a", "version": "0.0.0" })]);
      assert_eq!(mismatches_of(&ctx, "pkg-a"), vec![], "{strategy} {values}");
    }
  }
}

/// Every mismatch in the package named `name` after `syncpack format` is run
/// on it with `config`.
async fn mismatches_after_format(config: Value, package: Value, name: &str) -> Vec<(String, FormatMismatchVariant, Value)> {
  let run = run_format(config.clone(), vec![package.clone()], &[]).await;
  assert!(run.result.is_ok(), "format should succeed: {:?}", run.result.as_ref().err());
  // A package which needed no changes is not written
  let formatted = written_package(&run, name).unwrap_or(package);
  let ctx = TestBuilder::new()
    .with_config(config)
    .with_package(formatted)
    .build_and_visit_formatting();
  mismatches_of(&ctx, name)
}

#[tokio::test]
async fn formatting_has_the_final_say_over_values() {
  let sorted_keywords = json!({
    "sortAz": ["keywords"],
    "valueGroups": [{ "values": { "keywords": ["b", "a"] } }]
  });
  assert_eq!(
    mismatches_after_format(sorted_keywords, json!({ "name": "pkg-a", "keywords": ["c"] }), "pkg-a").await,
    vec![]
  );
  let shorthand_repository = json!({
    "formatBugs": true,
    "formatRepository": true,
    "valueGroups": [{
      "values": {
        "bugs": { "url": "https://github.com/foo/bar/issues" },
        "repository": { "type": "git", "url": "git://github.com/foo/bar" }
      }
    }]
  });
  assert_eq!(
    mismatches_after_format(shorthand_repository, json!({ "name": "pkg-a" }), "pkg-a").await,
    vec![]
  );
}

#[test]
fn a_value_which_only_differs_by_formatting_is_not_reported() {
  let ctx = TestBuilder::new()
    .with_config(json!({
      "sortAz": ["keywords"],
      "valueGroups": [{ "values": { "keywords": ["b", "a"] } }]
    }))
    .with_package(json!({ "name": "pkg-a", "keywords": ["a", "b"] }))
    .build_and_visit_formatting();
  assert_eq!(mismatches_of(&ctx, "pkg-a"), vec![]);
}

#[test]
fn a_property_which_already_has_its_value_is_left_to_formatting() {
  let mut config = sorting_off(json!([{ "values": { "license": "MIT" } }]));
  config["formatBugs"] = json!(true);
  let ctx = TestBuilder::new()
    .with_config(config)
    .with_package(json!({ "name": "pkg-a", "license": "MIT", "bugs": { "url": "https://github.com/foo/bar/issues" } }))
    .build_and_visit_formatting();
  assert_eq!(
    mismatches_of(&ctx, "pkg-a"),
    vec![(
      "/bugs".to_string(),
      FormatMismatchVariant::BugsPropertyIsNotFormatted,
      json!("https://github.com/foo/bar/issues")
    )]
  );
}

#[tokio::test]
async fn a_bugs_email_survives_format_bugs() {
  let config = json!({
    "formatBugs": true,
    "valueGroups": [{ "values": { "bugs.email": "bugs@example.com" } }]
  });
  let package = json!({ "name": "pkg-a", "bugs": { "url": "https://github.com/foo/bar/issues" } });
  let formatted = format_with_config(config.clone(), vec![package], "pkg-a").await;
  assert_eq!(
    formatted["bugs"],
    json!({ "url": "https://github.com/foo/bar/issues", "email": "bugs@example.com" })
  );
  let ctx = TestBuilder::new()
    .with_config(config)
    .with_package(formatted)
    .build_and_visit_formatting();
  assert_eq!(mismatches_of(&ctx, "pkg-a"), vec![]);
}

#[tokio::test]
async fn merging_an_object_into_a_string_replaces_the_string() {
  let groups = json!([{ "values": { "repository": { "directory": "packages/a" } } }]);
  let package = json!({ "name": "pkg-a", "repository": "foo/bar" });
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "repository": { "directory": "packages/a" } })
  );
}

#[tokio::test]
async fn objects_emptied_by_a_null_are_removed() {
  for strategy in ["merge", "replace"] {
    for values in [
      json!({ "scripts.prepublish": null, "config.a.b": null }),
      json!({ "scripts": { "prepublish": null }, "config": { "a": { "b": null } } }),
    ] {
      let groups = json!([{ "strategy": strategy, "values": values }]);
      let package = json!({
        "name": "pkg-a",
        "scripts": { "prepublish": "tsc" },
        "config": { "a": { "b": 1 } }
      });
      assert_eq!(
        format(groups, vec![package], "pkg-a").await,
        json!({ "name": "pkg-a" }),
        "{strategy} {values}"
      );
    }
  }
}

#[tokio::test]
async fn objects_which_were_already_empty_are_kept() {
  for (strategy, values) in [
    ("merge", json!({ "scripts.prepublish": null, "config.a.b": null })),
    (
      "merge",
      json!({ "scripts": { "prepublish": null }, "config": { "a": { "b": null } } }),
    ),
    ("replace", json!({ "scripts.prepublish": null, "config.a.b": null })),
    // replace makes `config` exactly empty, so only an empty `config` is kept
    ("replace", json!({ "scripts": { "prepublish": null }, "config.a": { "b": null } })),
  ] {
    let groups = json!([{ "strategy": strategy, "values": values }]);
    let package = json!({ "name": "pkg-a", "scripts": {}, "config": { "a": {} } });
    let run = run_format(sorting_off(groups), vec![package], &[]).await;
    assert!(run.result.is_ok(), "{strategy} {values}");
    assert_eq!(written_package(&run, "pkg-a"), None, "{strategy} {values}");
  }
}

#[tokio::test]
async fn an_empty_object_given_by_a_group_is_kept() {
  for strategy in ["merge", "replace"] {
    let groups = json!([{ "strategy": strategy, "values": { "config": {} } }]);
    assert_eq!(
      format(groups, vec![json!({ "name": "pkg-a" })], "pkg-a").await,
      json!({ "name": "pkg-a", "config": {} }),
      "{strategy}"
    );
  }
}

#[tokio::test]
async fn replace_gives_keys_the_order_they_have_in_the_config() {
  let groups = json!([{
    "strategy": "replace",
    "values": { "exports": { "require": "./a.cjs", "import": "./a.mjs" } }
  }]);
  let package = json!({ "name": "pkg-a", "exports": { "import": "./a.mjs", "require": "./a.cjs" } });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![(
      "/exports".to_string(),
      FormatMismatchVariant::PropertyDiffersFromValueGroup,
      json!({ "require": "./a.cjs", "import": "./a.mjs" })
    )]
  );
  assert_eq!(
    serde_json::to_string(&format(groups, vec![package], "pkg-a").await).unwrap(),
    r#"{"name":"pkg-a","exports":{"require":"./a.cjs","import":"./a.mjs"}}"#
  );
}

#[tokio::test]
async fn sorting_has_the_final_say_over_the_order_of_keys() {
  let config = json!({
    "valueGroups": [{
      "strategy": "replace",
      "values": { "exports": { "require": "./a.cjs", "import": "./a.mjs" } }
    }]
  });
  let package = json!({ "name": "pkg-a", "exports": { "import": "./a.mjs", "require": "./a.cjs" } });
  let ctx = TestBuilder::new()
    .with_config(config.clone())
    .with_package(package.clone())
    .build_and_visit_formatting();
  assert_eq!(mismatches_of(&ctx, "pkg-a"), vec![]);
  assert_eq!(mismatches_after_format(config, package, "pkg-a").await, vec![]);
}

#[test]
fn a_package_without_a_name_is_skipped() {
  let ctx = visit(
    json!([{ "values": { "license": "MIT", "private": null } }]),
    vec![json!({ "version": "0.0.0", "private": true })],
  );
  assert_eq!(mismatches_of(&ctx, "NAME_IS_MISSING"), vec![]);
}

fn author_group() -> Value {
  json!([{ "values": { "author": "Jo" } }])
}

fn package_missing_author() -> Vec<Value> {
  vec![json!({ "name": "pkg-a", "version": "0.0.0" })]
}

#[tokio::test]
async fn check_fails_with_issues_found_and_writes_nothing() {
  let run = run_format(sorting_off(author_group()), package_missing_author(), &["--check"]).await;
  assert!(matches!(run.result, Err(SyncpackError::IssuesFound)), "{:?}", run.result.err());
  assert_eq!(written_package(&run, "pkg-a"), None);
}

#[tokio::test]
async fn check_passes_when_every_package_matches_its_value_groups() {
  let packages = vec![json!({ "name": "pkg-a", "version": "0.0.0", "author": "Jo" })];
  let run = run_format(sorting_off(author_group()), packages, &["--check"]).await;
  assert!(run.result.is_ok(), "{:?}", run.result.err());
  assert_eq!(written_package(&run, "pkg-a"), None);
}

#[tokio::test]
async fn a_dry_run_succeeds_and_writes_nothing() {
  let run = run_format(sorting_off(author_group()), package_missing_author(), &["--dry-run"]).await;
  assert!(run.result.is_ok(), "{:?}", run.result.err());
  assert_eq!(written_package(&run, "pkg-a"), None);
}

#[tokio::test]
async fn the_file_is_written_with_the_value_added_and_the_rest_untouched() {
  let run = run_format(sorting_off(author_group()), package_missing_author(), &[]).await;
  assert!(run.result.is_ok(), "{:?}", run.result.err());
  let path = run.disk.root().join("packages/pkg-a/package.json");
  assert_eq!(
    run.disk.written_text(&path).as_deref(),
    Some("{\n  \"name\": \"pkg-a\",\n  \"version\": \"0.0.0\",\n  \"author\": \"Jo\"\n}\n")
  );
}

/// The severity of each mismatch found in the package named `name`, as its
/// path and severity.
fn severities_of(ctx: &Context, name: &str) -> Vec<(String, Severity)> {
  ctx
    .sources
    .all
    .iter()
    .find_map(|source| match source {
      Source::Package {
        name: package_name,
        formatting_mismatches,
        ..
      } if package_name == name => Some(
        formatting_mismatches
          .iter()
          .map(|mismatch| (mismatch.property_path.clone(), mismatch.severity))
          .collect(),
      ),
      _ => None,
    })
    .unwrap_or_else(|| panic!("no package named {name}"))
}

fn replace_scripts_group() -> Value {
  json!([{ "strategy": "replace", "values": { "scripts": { "build": "tsc" } } }])
}

fn package_with_lint_script() -> Vec<Value> {
  vec![json!({ "name": "pkg-a", "scripts": { "build": "tsc", "lint": "eslint" } })]
}

/// `replace_scripts_group` with `severity` for properties it does not list.
fn replace_scripts_group_with(severity: &str) -> Value {
  json!([{
    "strategy": "replace",
    "severity": { "PropertyIsNotInValueGroup": severity },
    "values": { "scripts": { "build": "tsc" } }
  }])
}

#[test]
fn a_property_a_replace_group_does_not_list_is_fixed_by_default() {
  let ctx = visit(replace_scripts_group(), package_with_lint_script());
  assert_eq!(
    mismatches_of(&ctx, "pkg-a"),
    vec![(
      "/scripts/lint".to_string(),
      FormatMismatchVariant::PropertyIsNotInValueGroup,
      Value::Null
    )]
  );
  assert_eq!(severities_of(&ctx, "pkg-a"), vec![("/scripts/lint".to_string(), Severity::Fix)]);
}

#[tokio::test]
async fn format_removes_a_property_a_replace_group_does_not_list_whatever_its_severity() {
  for severity in ["fix", "warn", "error"] {
    assert_eq!(
      format(replace_scripts_group_with(severity), package_with_lint_script(), "pkg-a").await,
      json!({ "name": "pkg-a", "scripts": { "build": "tsc" } }),
      "{severity}"
    );
  }
}

#[tokio::test]
async fn check_passes_when_the_only_mismatches_are_warnings() {
  let run = run_format(
    sorting_off(replace_scripts_group_with("warn")),
    package_with_lint_script(),
    &["--check"],
  )
  .await;
  assert!(run.result.is_ok(), "{:?}", run.result.err());
}

#[tokio::test]
async fn check_fails_when_a_property_not_listed_is_fixed_or_an_error() {
  for groups in [
    replace_scripts_group(),
    replace_scripts_group_with("fix"),
    replace_scripts_group_with("error"),
  ] {
    let run = run_format(sorting_off(groups.clone()), package_with_lint_script(), &["--check"]).await;
    assert!(
      matches!(run.result, Err(SyncpackError::IssuesFound)),
      "{groups}: {:?}",
      run.result.err()
    );
  }
}

#[test]
fn strict_does_not_change_the_severity_of_a_property_not_listed() {
  let mut config = sorting_off(replace_scripts_group_with("warn"));
  config["strict"] = json!(true);
  let ctx = TestBuilder::new()
    .with_config(config)
    .with_packages(package_with_lint_script())
    .build_and_visit_formatting();
  assert_eq!(severities_of(&ctx, "pkg-a"), vec![("/scripts/lint".to_string(), Severity::Warn)]);
}

#[test]
fn the_last_group_to_remove_a_property_gives_its_severity() {
  let groups = json!([
    { "strategy": "replace", "severity": { "PropertyIsNotInValueGroup": "error" }, "values": { "scripts": { "build": "tsc" } } },
    { "strategy": "replace", "severity": { "PropertyIsNotInValueGroup": "warn" }, "values": { "scripts": { "build": "tsc" } } },
  ]);
  let ctx = visit(groups, package_with_lint_script());
  assert_eq!(severities_of(&ctx, "pkg-a"), vec![("/scripts/lint".to_string(), Severity::Warn)]);
}

#[test]
fn a_property_removed_by_null_is_still_banned_by_a_replace_group() {
  let groups = json!([{ "strategy": "replace", "values": { "scripts": { "build": "tsc", "lint": null } } }]);
  let ctx = visit(groups, package_with_lint_script());
  assert_eq!(
    mismatches_of(&ctx, "pkg-a"),
    vec![(
      "/scripts/lint".to_string(),
      FormatMismatchVariant::PropertyIsBannedByValueGroup,
      Value::Null
    )]
  );
}

#[tokio::test]
async fn an_object_emptied_by_a_null_is_reported_as_the_property_given_null() {
  for strategy in ["merge", "replace"] {
    let groups = json!([{ "strategy": strategy, "values": { "scripts.prepublish": null, "config.a.b": null } }]);
    let package = json!({ "name": "pkg-a", "scripts": { "prepublish": "tsc" }, "config": { "a": { "b": 1 } } });
    assert_eq!(
      mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
      vec![
        (
          "/scripts/prepublish".to_string(),
          FormatMismatchVariant::PropertyIsBannedByValueGroup,
          Value::Null
        ),
        (
          "/config/a/b".to_string(),
          FormatMismatchVariant::PropertyIsBannedByValueGroup,
          Value::Null
        ),
      ],
      "{strategy}"
    );
    assert_eq!(
      format(groups, vec![package], "pkg-a").await,
      json!({ "name": "pkg-a" }),
      "{strategy}"
    );
  }
}

#[tokio::test]
async fn an_object_emptied_by_replace_is_reported_by_each_property() {
  let groups = json!([{ "strategy": "replace", "values": { "scripts": { "prepublish": null } } }]);
  let package = json!({ "name": "pkg-a", "version": "0.0.0", "scripts": { "prepublish": "tsc", "lint": "eslint" } });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![
      (
        "/scripts/prepublish".to_string(),
        FormatMismatchVariant::PropertyIsBannedByValueGroup,
        Value::Null
      ),
      (
        "/scripts/lint".to_string(),
        FormatMismatchVariant::PropertyIsNotInValueGroup,
        Value::Null
      ),
    ]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "version": "0.0.0" })
  );
}

#[tokio::test]
async fn an_empty_object_given_by_replace_is_kept_when_its_properties_are_removed() {
  let groups = json!([{ "strategy": "replace", "values": { "scripts": {} } }]);
  let package = json!({ "name": "pkg-a", "scripts": { "lint": "eslint" } });
  assert_eq!(
    mismatches_of(&visit(groups.clone(), vec![package.clone()]), "pkg-a"),
    vec![(
      "/scripts/lint".to_string(),
      FormatMismatchVariant::PropertyIsNotInValueGroup,
      Value::Null
    )]
  );
  assert_eq!(
    format(groups, vec![package], "pkg-a").await,
    json!({ "name": "pkg-a", "scripts": {} })
  );
}

#[test]
fn a_property_within_an_object_an_earlier_group_set_to_null_is_reported_at_that_object() {
  let groups = json!([
    { "values": { "config": null } },
    { "values": { "config": { "c": 1 } } }
  ]);
  let package = json!({ "name": "pkg-a", "config": { "a": { "b": 1 }, "c": 1 } });
  assert_eq!(
    mismatches_of(&visit(groups, vec![package]), "pkg-a"),
    vec![(
      "/config/a".to_string(),
      FormatMismatchVariant::PropertyIsBannedByValueGroup,
      Value::Null
    )]
  );
}
