use {
  crate::{
    commands::update::{build_update_rows, filter_rows_for_display},
    test::{builder::TestBuilder, mock_tui::MockTui},
  },
  serde_json::json,
  std::collections::HashMap,
};

/// `2024-01-15T00:00:00Z` in Unix seconds — used as the frozen `now`
/// reference across tests in this file.
const FROZEN_NOW: i64 = 1_705_276_800;

fn times(pairs: &[(&str, &str)]) -> HashMap<String, String> {
  pairs.iter().map(|(v, t)| (v.to_string(), t.to_string())).collect()
}

#[tokio::test]
async fn no_registry_updates_returns_empty_rows() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_registry_updates(json!({}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert!(rows.is_empty());
}

#[tokio::test]
async fn one_outdated_dep_produces_one_row() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 1);
  let row = &rows[0];
  assert_eq!(row.dependency_name, "foo");
  assert_eq!(row.dependency_outdated_count, 1);
  assert_eq!(row.bucket_count, 1);
  assert_eq!(row.current_raw, "^1.0.0");
  assert_eq!(row.target_raw, "^1.0.1");
}

#[tokio::test]
async fn instances_with_same_current_specifier_collapse_into_one_bucket() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
      json!({
        "name": "package-b",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
    ])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0].bucket_count, 2);
  assert_eq!(rows[0].dependency_outdated_count, 2);
  assert_eq!(rows[0].instance_indices.len(), 2);
}

#[tokio::test]
async fn different_current_specifiers_become_separate_buckets() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
      json!({
        "name": "package-b",
        "version": "1.0.0",
        "dependencies": {"foo": "~1.0.0"}
      }),
      json!({
        "name": "package-c",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      }),
    ])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 3);
  for row in &rows {
    assert_eq!(row.bucket_count, 1);
    assert_eq!(row.dependency_outdated_count, 3);
  }
  let currents: Vec<&str> = rows.iter().map(|r| r.current_raw.as_str()).collect();
  assert!(currents.contains(&"^1.0.0"));
  assert!(currents.contains(&"~1.0.0"));
  assert!(currents.contains(&"1.0.0"));
}

#[tokio::test]
async fn buckets_sort_by_count_desc_then_version_desc() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
      json!({
        "name": "package-b",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
      json!({
        "name": "package-c",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.5.0"}
      }),
    ])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.5.0", "1.5.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 2);
  // Larger bucket first (count desc).
  assert_eq!(rows[0].current_raw, "^1.0.0");
  assert_eq!(rows[0].bucket_count, 2);
  assert_eq!(rows[1].current_raw, "^1.5.0");
  assert_eq!(rows[1].bucket_count, 1);
}

#[tokio::test]
async fn registry_times_populate_time_labels() {
  let fourteen_days_before_frozen_now = "2024-01-01T00:00:00Z";
  let three_days_before_frozen_now = "2024-01-12T00:00:00Z";
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .with_registry_times(
      "foo",
      times(&[("1.0.0", fourteen_days_before_frozen_now), ("1.0.1", three_days_before_frozen_now)]),
    )
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0].current_time_label.as_deref(), Some("~14d"));
  assert_eq!(rows[0].target_time_label.as_deref(), Some("~3d"));
}

#[tokio::test]
async fn ignored_dep_via_update_group_does_not_appear_in_rows() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_update_group(json!({
      "dependencies": ["foo"],
      "isIgnored": true
    }))
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert!(rows.is_empty(), "ignored deps must not appear in update rows");
}

/// Severity is owned by `versionGroups` and gates lint/fix/list/json only.
/// `update` behaviour is owned by `updateGroups`. Setting severity on a
/// version group must NOT affect what update rows are produced — plan §3.6.
#[tokio::test]
async fn severity_on_version_group_does_not_affect_update_rows() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "severity": {"DiffersToHighestOrLowestSemver": "warn"}
    }))
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 1, "update rows are unaffected by severity config");
  assert_eq!(rows[0].dependency_name, "foo");
  assert_eq!(rows[0].current_raw, "^1.0.0");
  assert_eq!(rows[0].target_raw, "^1.0.1");
}

#[tokio::test]
async fn missing_registry_times_yield_none_labels() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0"}
    })])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 1);
  assert!(rows[0].current_time_label.is_none());
  assert!(rows[0].target_time_label.is_none());
}

#[tokio::test]
async fn mock_tui_select_all_picks_every_row() {
  use crate::tui::Tui;
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0", "bar": "^2.0.0"}
    })])
    .with_registry_updates(json!({
      "foo": ["1.0.0", "1.0.1"],
      "bar": ["2.0.0", "2.1.0"],
    }))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  let tui = MockTui::select_all();
  let picks = tui.pick(&rows, 80, 24).expect("MockTui::select_all returns Some");
  assert_eq!(picks.len(), rows.len());
}

#[tokio::test]
async fn mock_tui_cancel_returns_none() {
  use crate::tui::Tui;
  let rows = vec![];
  let tui = MockTui::cancel();
  assert!(tui.pick(&rows, 80, 24).is_none());
}

#[tokio::test]
async fn filter_rows_for_display_drops_unselected_and_recomputes_dep_total() {
  let (ctx, updates) = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      }),
      json!({
        "name": "package-b",
        "version": "1.0.0",
        "dependencies": {"foo": "~1.0.0"}
      }),
      json!({
        "name": "package-c",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      }),
    ])
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .run_with_updates()
    .await;
  let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
  assert_eq!(rows.len(), 3, "three buckets for foo");
  for row in &rows {
    assert_eq!(row.dependency_outdated_count, 3, "pre-filter total reflects all buckets");
  }

  let selection = vec![true, false, false];
  let filtered = filter_rows_for_display(&rows, &selection);
  assert_eq!(filtered.len(), 1, "only the selected bucket survives");
  assert_eq!(
    filtered[0].dependency_outdated_count, 1,
    "dep total recomputed to selected bucket counts"
  );
  assert_eq!(filtered[0].bucket_count, 1);
}

mod apply {
  use {
    super::*,
    crate::{commands::update, errors::SyncpackError, registry::updates::RegistryUpdates, test::mock_disk::MockDiskIo},
  };

  /// Run the full `update::run` flow with a frozen MockTui and return
  /// the resulting context so callers can inspect which package_json
  /// files got marked dirty by the apply step. Returns the raw `Result`
  /// so cancel-style tests can match `Err(Cancelled)` directly.
  async fn try_run_update(builder: TestBuilder, tui: MockTui) -> Result<crate::context::Context, SyncpackError> {
    let (mut ctx, updates) = builder.run_with_updates().await;
    // Force apply path: turn off --check, keep dry-run on so the
    // mutation stays visible without touching disk.
    ctx.config.cli.check = false;
    ctx.config.cli.dry_run = true;
    ctx.config.cli.interactive = true;
    let disk = MockDiskIo::new();
    let updates = updates.unwrap_or_else(|| RegistryUpdates {
      updates_by_internal_name: Default::default(),
      times_by_internal_name: Default::default(),
      failed: vec![],
    });
    update::run(ctx, updates, &disk, &tui)
  }

  async fn run_update(builder: TestBuilder, tui: MockTui) -> crate::context::Context {
    try_run_update(builder, tui).await.expect("update::run failed")
  }

  fn dirty_files(ctx: &crate::context::Context) -> Vec<String> {
    ctx
      .disk
      .package_json_files
      .iter()
      .filter(|f| f.is_dirty())
      .map(|f| f.filepath.display().to_string())
      .collect()
  }

  #[tokio::test]
  async fn select_all_marks_every_outdated_file_dirty() {
    let builder = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0",
          "dependencies": {"foo": "^1.0.0"}
        }),
        json!({
          "name": "package-b",
          "version": "1.0.0",
          "dependencies": {"foo": "^1.0.0"}
        }),
      ])
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}));
    let ctx = run_update(builder, MockTui::select_all()).await;
    let dirty = dirty_files(&ctx);
    assert_eq!(dirty.len(), 2);
  }

  #[tokio::test]
  async fn cancel_returns_cancelled_error() {
    let builder = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      })])
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}));
    let result = try_run_update(builder, MockTui::cancel()).await;
    assert!(matches!(result, Err(SyncpackError::Cancelled)));
  }

  #[tokio::test]
  async fn select_specific_indices_only_writes_chosen_buckets() {
    let pkg = json!({
      "name": "package-a",
      "version": "1.0.0",
      "dependencies": {"foo": "^1.0.0", "bar": "^2.0.0"}
    });
    let updates = json!({
      "foo": ["1.0.0", "1.0.1"],
      "bar": ["2.0.0", "2.1.0"],
    });
    // Build rows once to learn their order, then pick the first.
    let (ctx, registry_updates) = TestBuilder::new()
      .with_packages(vec![pkg.clone()])
      .with_registry_updates(updates.clone())
      .run_with_updates()
      .await;
    let rows = build_update_rows(&ctx, &registry_updates.unwrap(), FROZEN_NOW);
    assert_eq!(rows.len(), 2);
    let chosen_dep = rows[0].dependency_name.clone();
    let chosen_target = rows[0].target_raw.clone();
    let unchosen_dep = rows[1].dependency_name.clone();
    let unchosen_current = rows[1].current_raw.clone();

    let builder = TestBuilder::new().with_packages(vec![pkg]).with_registry_updates(updates);
    let ctx_after = run_update(builder, MockTui::select(vec![0])).await;

    let deps = ctx_after.disk.package_json_files[0]
      .contents
      .pointer("/dependencies")
      .expect("dependencies present");
    assert_eq!(deps[&chosen_dep].as_str(), Some(chosen_target.as_str()), "chosen row written");
    assert_eq!(
      deps[&unchosen_dep].as_str(),
      Some(unchosen_current.as_str()),
      "unchosen row preserved"
    );
  }

  #[tokio::test]
  async fn not_tty_warns_and_writes_nothing() {
    let builder = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      })])
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}));
    let ctx = run_update(builder, MockTui::not_tty()).await;
    assert!(dirty_files(&ctx).is_empty());
  }

  #[tokio::test]
  async fn too_small_terminal_warns_and_writes_nothing() {
    let builder = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      })])
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}));
    let ctx = run_update(builder, MockTui::too_small()).await;
    assert!(dirty_files(&ctx).is_empty());
  }

  #[tokio::test]
  async fn cannot_measure_terminal_warns_and_writes_nothing() {
    let builder = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {"foo": "^1.0.0"}
      })])
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}));
    let ctx = run_update(builder, MockTui::cannot_measure()).await;
    assert!(dirty_files(&ctx).is_empty());
  }
}

/// Which dependency names `update` asks the registry about.
mod registry_requests {
  use {
    crate::{context::Context, test::builder::TestBuilder},
    serde_json::json,
  };

  fn requested_package_names(ctx: &Context) -> Vec<String> {
    let mut names: Vec<String> = ctx
      .version_groups
      .iter()
      .filter_map(|group| group.get_update_urls(&ctx.instances))
      .flatten()
      .map(|update_name| update_name.package_name)
      .collect();
    names.sort();
    names
  }

  #[test]
  fn a_package_from_this_monorepo_is_never_requested() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "acme-local", "version": "1.0.0"}),
        json!({
          "name": "consumer",
          "version": "1.0.0",
          "dependencies": { "acme-local": "^1.0.0", "foo": "^1.0.0" }
        }),
      ])
      .build();
    assert_eq!(requested_package_names(&ctx), vec!["foo"]);
  }

  #[test]
  fn a_dependency_is_not_requested_when_every_instance_is_ignored_by_an_update_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "a", "version": "1.0.0", "dependencies": { "foo": "^1.0.0", "bar": "^1.0.0" }}),
        json!({"name": "b", "version": "1.0.0", "devDependencies": { "foo": "^1.0.0" }}),
      ])
      .with_update_group(json!({"dependencies": ["foo"], "isIgnored": true}))
      .build();
    assert_eq!(requested_package_names(&ctx), vec!["bar"]);
  }

  #[test]
  fn a_dependency_is_requested_when_only_some_instances_are_ignored_by_an_update_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "a", "version": "1.0.0", "dependencies": { "foo": "^1.0.0" }}),
        json!({"name": "b", "version": "1.0.0", "dependencies": { "foo": "^1.0.0" }}),
      ])
      .with_update_group(json!({"dependencies": ["foo"], "packages": ["a"], "isIgnored": true}))
      .build();
    assert_eq!(requested_package_names(&ctx), vec!["foo"]);
  }

  /// Pins the URL of every request when no config file exists; the cache is keyed by URL.
  #[tokio::test]
  async fn with_no_config_files_every_request_goes_to_the_default_registry_with_no_auth() {
    let builder = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "local-pkg", "version": "1.0.0"}),
        json!({
          "name": "consumer",
          "version": "1.0.0",
          "dependencies": {
            "react": "^18.0.0",
            "lit": "npm:lit@3.2.1",
            "Mixed_Case": "1.0.0",
            "latest-dep": "latest",
            "@lit-labs/ssr": "npm:@lit-labs/ssr@3.3.0",
            "@jsr/luca__cases": "1",
            "@luca/cases": "npm:@jsr/luca__cases@1",
            "@std/fmt": "npm:@jsr/std__fmt@^1.0.3",
            "@std/yaml": "npm:@jsr/std__yaml",
            "aliased-other": "npm:something-else@1.0.0",
            "caret-one": "^1",
            "tilde": "~1.2",
            "tagged": "beta",
            "local-pkg": "^1.0.0",
            "skipped": "^1.0.0",
            "foo>bar": "^1.0.0"
          }
        }),
      ])
      .with_update_group(json!({"dependencies": ["skipped"], "isIgnored": true}))
      .with_registry_updates(json!({}));
    let requests = builder.request_log();

    builder.run().await;

    let npm = |name: &str| (format!("https://registry.npmjs.org/{name}"), None);
    let jsr = |name: &str| (format!("https://npm.jsr.io/{name}"), None);
    assert_eq!(
      requests.sorted(),
      vec![
        // `@jsr/luca__cases` and its alias `@luca/cases` are two requests for one url
        jsr("@jsr%2fluca__cases"),
        jsr("@jsr%2fluca__cases"),
        jsr("@jsr%2fstd__fmt"),
        jsr("@jsr%2fstd__yaml"),
        npm("@lit-labs%2fssr"),
        npm("Mixed_Case"),
        npm("latest-dep"),
        npm("lit"),
        npm("react"),
      ]
    );
  }
}

/// Where `update` sends each request, and with which credentials, once
/// registry config files are read.
mod registry_routing {
  use {
    crate::{
      env::Env,
      errors::SyncpackError,
      test::{builder::TestBuilder, registry_client::Request},
    },
    serde_json::{Value, json},
  };

  const CORP_NPMRC: &str = "registry=https://corp.example/npm/\n//corp.example/npm/:_authToken=T\n";

  fn request(url: &str, authorization: Option<&str>) -> Request {
    (url.to_string(), authorization.map(str::to_string))
  }

  fn package(dependencies: Value) -> Value {
    json!({"name": "a", "version": "1.0.0", "dependencies": dependencies})
  }

  /// `react` and `@acme/ui`, which `update` looks up
  fn project() -> TestBuilder {
    TestBuilder::new()
      .with_package(package(json!({"react": "^18.0.0", "@acme/ui": "^1.0.0"})))
      .with_registry_updates(json!({"react": ["18.0.0"], "@acme/ui": ["1.0.0"]}))
  }

  /// Requests the mock registry client received, and the internal names of
  /// the dependencies `update` reports as failed, both sorted
  async fn run_update(builder: TestBuilder) -> (Vec<Request>, Vec<String>) {
    let requests = builder.request_log();
    let (_, updates) = builder.run_with_updates().await;
    let mut failed = updates.expect("update fetches updates").failed;
    failed.sort();
    (requests.sorted(), failed)
  }

  #[tokio::test]
  async fn npm_unknown_and_yarn_classic_request_the_npmrc_registry_with_its_token() {
    type WithManager = fn(TestBuilder) -> TestBuilder;
    let managers: [(&str, WithManager); 3] = [
      ("npm", TestBuilder::with_npm_package_manager),
      ("unknown", TestBuilder::with_unknown_package_manager),
      ("yarn classic", TestBuilder::with_yarn_package_manager),
    ];
    for (label, with_manager) in managers {
      let (requests, _) = run_update(with_manager(project()).with_text_file(".npmrc", CORP_NPMRC)).await;

      assert_eq!(
        requests,
        vec![
          request("https://corp.example/npm/@acme%2fui", Some("Bearer T")),
          request("https://corp.example/npm/react", Some("Bearer T")),
        ],
        "{label}"
      );
    }
  }

  #[tokio::test]
  async fn the_env_given_to_syncpack_reaches_the_config_loader() {
    let env = Env::from_pairs("linux", [("NPM_CONFIG_REGISTRY", "https://env.example/")]);

    let (requests, _) = run_update(project().with_env(env)).await;

    assert_eq!(
      requests,
      vec![
        request("https://env.example/@acme%2fui", None),
        request("https://env.example/react", None)
      ]
    );
  }

  #[tokio::test]
  async fn an_npmrc_outside_the_working_directory_and_home_never_affects_routing() {
    let root = TestBuilder::root();
    let parent = root.parent().expect("the working directory has a parent");
    let leaked = "registry=https://evil.example/\n@acme:registry=https://evil.example/scoped/\n//evil.example/:_authToken=EVIL-TOKEN\n";
    let builder = project()
      .with_npm_package_manager()
      .with_text_file(parent.join(".npmrc"), leaked)
      .with_text_file(parent.join("sibling-project").join(".npmrc"), leaked)
      .with_text_file("packages/a/.npmrc", leaked);

    let (requests, _) = run_update(builder).await;

    for (url, authorization) in &requests {
      assert!(!url.contains("evil.example"), "{url} was routed by another directory's .npmrc");
      assert!(
        authorization.as_deref().is_none_or(|header| !header.contains("EVIL-TOKEN")),
        "{url} carried a token from another directory's .npmrc"
      );
    }
    assert_eq!(
      requests,
      vec![
        request("https://registry.npmjs.org/@acme%2fui", None),
        request("https://registry.npmjs.org/react", None)
      ]
    );
  }

  #[tokio::test]
  async fn a_token_is_never_sent_over_http_and_its_package_is_recorded_as_failed() {
    let builder = TestBuilder::new()
      .with_package(package(json!({"react": "^18.0.0", "@corp/pkg": "^1.0.0"})))
      .with_registry_updates(json!({"react": ["18.0.0"], "@corp/pkg": ["1.0.0"]}))
      .with_text_file(
        ".npmrc",
        "@corp:registry=http://insecure.example/npm/\n//insecure.example/npm/:_authToken=T\n",
      );

    let (requests, failed) = run_update(builder).await;

    assert_eq!(requests, vec![request("https://registry.npmjs.org/react", None)]);
    assert_eq!(failed, vec!["@corp/pkg"]);
  }

  #[tokio::test]
  async fn update_without_a_registry_client_fetches_nothing_and_returns_no_updates() {
    let builder = project().without_registry_client();
    let requests = builder.request_log();

    let (_, updates) = builder.run_with_updates().await;

    assert!(updates.is_none());
    assert!(requests.sorted().is_empty());
  }

  #[tokio::test]
  async fn update_fails_naming_the_project_npmrc_when_it_cannot_be_read() {
    let result = project()
      .with_npm_package_manager()
      .with_text_file(".npmrc", CORP_NPMRC)
      .with_unreadable_file(".npmrc")
      .try_run_with_updates()
      .await;

    let Err(error) = result else {
      panic!("update should fail when .npmrc cannot be read");
    };
    assert!(matches!(error, SyncpackError::RegistryConfigError(_)), "{error:?}");
    let path = TestBuilder::root().join(".npmrc");
    assert!(error.to_string().contains(&path.display().to_string()), "{error}");
  }

  #[tokio::test]
  async fn other_commands_never_read_npmrc_and_request_nothing() {
    for subcommand in ["lint", "list"] {
      let builder = project()
        .with_subcommand(subcommand)
        .with_npm_package_manager()
        .with_text_file(".npmrc", "_authToken=bare-token\n")
        .with_unreadable_file(".npmrc");
      let requests = builder.request_log();

      let (ctx, updates) = builder.run_with_updates().await;

      assert!(updates.is_none(), "{subcommand}");
      assert!(requests.sorted().is_empty(), "{subcommand}");
      assert!(ctx.config_warnings.is_empty(), "{subcommand}");
    }
  }

  #[tokio::test]
  async fn update_puts_the_config_warnings_on_the_context_without_the_value_they_warn_about() {
    let (ctx, _) = project()
      .with_npm_package_manager()
      .with_text_file(".npmrc", "_authToken=bare-token-4c8e\n")
      .run_with_updates()
      .await;

    assert_eq!(ctx.config_warnings.len(), 1, "{:?}", ctx.config_warnings);
    let warning = &ctx.config_warnings[0];
    assert_eq!(warning.key, "_authToken");
    assert_eq!(warning.source, TestBuilder::root().join(".npmrc").display().to_string());
    assert!(!format!("{warning:?}").contains("bare-token-4c8e"));
  }
}

/// The line `update` prints for each config warning
mod warning_lines {
  use {
    crate::{commands::update::render_warnings, registry::config::ConfigWarning},
    log::Level,
  };

  fn warning(source: &str, key: &str, message: &str) -> ConfigWarning {
    ConfigWarning {
      source: source.to_string(),
      key: key.to_string(),
      message: message.to_string(),
    }
  }

  #[test]
  fn each_warning_is_one_warn_line_of_its_source_key_and_message_in_order() {
    let warnings = [
      warning("/repo/.npmrc", "_authToken", "is never sent"),
      warning("NPM_TOKEN", "@acme:registry", "is not used"),
    ];

    assert_eq!(
      render_warnings(&warnings),
      vec![
        (Level::Warn, "/repo/.npmrc: _authToken is never sent".to_string()),
        (Level::Warn, "NPM_TOKEN: @acme:registry is not used".to_string()),
      ]
    );
  }

  #[test]
  fn control_characters_in_the_source_key_and_message_are_replaced_and_backslashes_are_kept() {
    let warnings = [
      warning("/p/\u{1b}[31m.npmrc", "@a\u{7}b:registry", "is\r\nbroken\u{9b}"),
      warning("C:\\Users\\u\\.npmrc", "_authToken", "is never sent"),
    ];

    assert_eq!(
      render_warnings(&warnings),
      vec![
        (Level::Warn, "/p/?[31m.npmrc: @a?b:registry is??broken?".to_string()),
        (Level::Warn, "C:\\Users\\u\\.npmrc: _authToken is never sent".to_string()),
      ]
    );
  }
}
