use {
  crate::{
    commands::update::{build_update_rows, filter_rows_for_display},
    instance::{InstanceState, ValidInstance::IsScopedOverride},
    test::{builder::TestBuilder, mock_tui::MockTui},
  },
  serde_json::json,
  std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
  },
};

/// `2024-01-15T00:00:00Z` in Unix seconds — used as the frozen `now`
/// reference across tests in this file.
const FROZEN_NOW: i64 = 1_705_276_800;

/// An absolute home directory on every OS; `/home/u` has no drive so is not absolute on Windows
fn home_dir() -> &'static str {
  static HOME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
  HOME.get_or_init(|| TestBuilder::root().join("home").join("u").display().to_string())
}

fn home_file(name: &str) -> String {
  std::path::Path::new(home_dir()).join(name).display().to_string()
}

fn pnpm_workspace_path() -> String {
  TestBuilder::root().join("pnpm-workspace.yaml").display().to_string()
}

fn times(pairs: &[(&str, &str)]) -> HashMap<String, String> {
  pairs.iter().map(|(v, t)| (v.to_string(), t.to_string())).collect()
}

/// An RFC 3339 timestamp for `minutes_ago`
fn published(minutes_ago: u64) -> String {
  let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
  let seconds = now - (minutes_ago as i64) * 60;
  let days = seconds.div_euclid(86_400);
  let rest = seconds.rem_euclid(86_400);
  // Howard Hinnant's civil-from-days
  let z = days + 719_468;
  let era = z.div_euclid(146_097);
  let doe = z.rem_euclid(146_097);
  let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = doy - (153 * mp + 2) / 5 + 1;
  let month = if mp < 10 { mp + 3 } else { mp - 9 };
  let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
  format!(
    "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
    rest / 3_600,
    rest % 3_600 / 60,
    rest % 60
  )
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
      untimed_hosts: Default::default(),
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
      .filter_map(|group| group.get_update_urls(&ctx.instances, ctx.config.cli.filters.as_ref()))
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
    super::{home_dir, home_file},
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
    let mut failed: Vec<String> = updates
      .expect("update fetches updates")
      .failed
      .into_iter()
      .map(|failure| failure.internal_name)
      .collect();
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
  async fn a_yarn_berry_lockfile_routes_to_the_yarn_registry_and_ignores_the_npmrc() {
    let (requests, _) = run_update(project().with_yarn_berry_package_manager().with_text_file(".npmrc", CORP_NPMRC)).await;

    assert_eq!(
      requests,
      vec![
        request("https://registry.yarnpkg.com/@acme%2fui", None),
        request("https://registry.yarnpkg.com/react", None),
      ]
    );
  }

  #[tokio::test]
  async fn pnpm_routes_by_the_workspace_registries_with_tokens_from_the_npmrc_and_the_env_and_ignores_npm_config_registry() {
    let workspace = "registries:\n  'https://corp.example/npm/':\n    scopes: ['@']\n  'https://acme.example/':\n    scopes: ['@acme']\n";
    let npmrc = "//corp.example/npm/:_authToken=NPMRC-TOKEN\n_authToken=UNSCOPED-TOKEN\n";
    let env = Env::from_pairs(
      "linux",
      [
        ("pnpm_config_//acme.example/:_authToken", "ENV-TOKEN"),
        ("NPM_CONFIG_REGISTRY", "https://npm-env.example/"),
      ],
    );
    let builder = project()
      .with_pnpm_catalogs(workspace)
      .with_env(env)
      .with_text_file(".npmrc", npmrc);
    let requests = builder.request_log();

    let (ctx, updates) = builder.run_with_updates().await;

    assert_eq!(
      requests.sorted(),
      vec![
        request("https://acme.example/@acme%2fui", Some("Bearer ENV-TOKEN")),
        request("https://corp.example/npm/react", Some("Bearer NPMRC-TOKEN")),
      ]
    );
    assert!(updates.expect("update fetches updates").failed.is_empty());
    assert!(!ctx.config_warnings.is_empty(), "the unscoped token is pinned with a warning");
    let warnings = format!("{:?}", ctx.config_warnings);
    for token in ["NPMRC-TOKEN", "UNSCOPED-TOKEN", "ENV-TOKEN"] {
      assert!(!warnings.contains(token), "{token} is in {warnings}");
    }
  }

  #[tokio::test]
  async fn bun_routes_by_bunfig_over_the_npmrc_with_tokens_from_the_env_and_the_env_token_only_for_the_default_registry() {
    let npmrc = "registry=https://npm.example/\n//npm.example/:_authToken=NPMRC\n@acme:registry=https://acme.example/\n";
    let bunfig = "[install]\nregistry = { url = \"https://bun.example/\", token = \"$BUN_T\" }\n\n\
                  [install.scopes]\nacme = { url = \"https://acme.example/\", token = \"$ACME_T\" }\n";
    let rows = [
      ("tokens named by the bunfig", vec![], "Bearer B"),
      ("env token", vec![("NPM_CONFIG_TOKEN", "E")], "Bearer E"),
    ];
    for (label, extra, react_authorization) in rows {
      let mut pairs = vec![("BUN_T", "B"), ("ACME_T", "A"), ("HOME", home_dir())];
      pairs.extend(extra);
      // The global bunfig is the user's own, so it can name variables to send; a project bunfig cannot
      let builder = project()
        .with_bun_package_manager()
        .with_env(Env::from_pairs("linux", pairs))
        .with_text_file(".npmrc", npmrc)
        .with_text_file(home_file(".bunfig.toml"), bunfig);

      let (requests, failed) = run_update(builder).await;

      assert_eq!(
        requests,
        vec![
          request("https://acme.example/@acme%2fui", Some("Bearer A")),
          request("https://bun.example/react", Some(react_authorization)),
        ],
        "{label}"
      );
      assert!(failed.is_empty(), "{label}: {failed:?}");
    }
  }

  #[tokio::test]
  async fn yarn_berry_routes_by_yarnrc_yml_with_scope_tokens_from_the_env_and_ignores_the_npmrc() {
    // The home file is the user's own, so it can name variables to send; a project file cannot
    let home_dir = TestBuilder::root().join("home");
    let yarnrc = "npmRegistryServer: \"https://mirror.example\"\n\
                  npmScopes:\n  acme:\n    npmRegistryServer: \"https://corp.example/npm\"\n    npmAuthToken: \"${CORP_TOKEN}\"\n";
    let builder = project()
      .with_yarn_package_manager()
      .with_env(Env::from_pairs(
        "linux",
        [("CORP_TOKEN", "T".to_string()), ("HOME", home_dir.display().to_string())],
      ))
      .with_text_file(home_dir.join(".yarnrc.yml"), yarnrc)
      .with_text_file(".yarnrc.yml", "nodeLinker: node-modules\n")
      .with_text_file(
        ".npmrc",
        "registry=https://npmrc.example/\n//npmrc.example/:_authToken=NPMRC-TOKEN\n",
      );

    let (requests, failed) = run_update(builder).await;

    assert_eq!(
      requests,
      vec![
        request("https://corp.example/npm/@acme%2fui", Some("Bearer T")),
        request("https://mirror.example/react", None),
      ]
    );
    assert!(failed.is_empty(), "{failed:?}");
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

/// The line `update` prints for each package it could not look up
mod failure_lines {
  use {
    super::{home_dir, home_file},
    crate::{
      commands::update::render_failures,
      env::Env,
      registry::{
        client::TransportKind,
        config::RegistryConfig,
        updates::{Failure, FailureReason, Outcome},
      },
      test::{builder::TestBuilder, registry_client::MockFailure},
    },
    log::Level,
    reqwest::StatusCode,
    serde_json::{Value, json},
  };

  const ACME_NPMRC: &str = "registry=https://npm.acme.com/\n//npm.acme.com/:_authToken=T\n";

  fn npmrc() -> String {
    TestBuilder::root().join(".npmrc").display().to_string()
  }

  fn yarnrc() -> String {
    TestBuilder::root().join(".yarnrc.yml").display().to_string()
  }

  fn project(dependencies: Value) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": dependencies}))
      .with_registry_updates(json!({}))
  }

  /// What `update` prints for the failures of a run, every one an error
  async fn lines(builder: TestBuilder) -> Vec<String> {
    let (ctx, updates) = builder.run_with_updates().await;
    render_failures(
      &updates.expect("update fetches updates").failed,
      &ctx.registry_config,
      ctx.package_manager(),
    )
    .into_iter()
    .map(|(level, line)| {
      assert_eq!(level, Level::Error, "{line}");
      line
    })
    .collect()
  }

  #[tokio::test]
  async fn each_failed_package_gets_one_line_with_its_status_host_and_auth_file_in_name_order() {
    let builder = project(json!({"d-500": "^1.0.0", "b-403": "^1.0.0", "a-401": "^1.0.0", "c-404": "^1.0.0", "ok": "^1.0.0"}))
      .with_registry_updates(json!({"ok": ["1.0.0"]}))
      .with_text_file(".npmrc", ACME_NPMRC)
      .with_registry_failure("d-500", MockFailure::Status(500))
      .with_registry_failure("b-403", MockFailure::Status(403))
      .with_registry_failure("a-401", MockFailure::Status(401))
      .with_registry_failure("c-404", MockFailure::Status(404));
    let auth = format!("(auth from {})", npmrc());

    assert_eq!(
      lines(builder).await,
      vec![
        format!("a-401: 401 from npm.acme.com {auth}"),
        format!("b-403: 403 from npm.acme.com {auth}"),
        format!("c-404: 404 from npm.acme.com {auth}"),
        format!("d-500: 500 from npm.acme.com {auth}"),
      ]
    );
  }

  #[tokio::test]
  async fn the_host_keeps_its_port_and_drops_the_scheme_and_path() {
    let npmrc_text = "registry=https://corp.example:8443/some/path/\n//corp.example:8443/some/path/:_authToken=T\n";
    let builder = project(json!({"react": "^1.0.0"}))
      .with_text_file(".npmrc", npmrc_text)
      .with_registry_failure("react", MockFailure::Status(500));

    assert_eq!(
      lines(builder).await,
      vec![format!("react: 500 from corp.example:8443 (auth from {})", npmrc())]
    );
  }

  #[tokio::test]
  async fn a_request_sent_without_credentials_says_no_auth_was_sent() {
    let builder = project(json!({"@acme/ui": "^1.0.0"}))
      .with_text_file(".npmrc", "@acme:registry=https://npm.pkg.github.com/\n")
      .with_registry_failure("@acme/ui", MockFailure::Status(401));

    assert_eq!(
      lines(builder).await,
      vec!["@acme/ui: 401 from npm.pkg.github.com (no auth sent)".to_string()]
    );
  }

  #[tokio::test]
  async fn credentials_from_an_environment_variable_name_the_variable() {
    let builder = project(json!({"react": "^1.0.0"}))
      .with_bun_package_manager()
      .with_env(Env::from_pairs("linux", [("NPM_CONFIG_TOKEN", "tok-env-2b7")]))
      .with_registry_failure("react", MockFailure::Status(401));

    assert_eq!(
      lines(builder).await,
      vec!["react: 401 from registry.npmjs.org (auth from NPM_CONFIG_TOKEN)".to_string()]
    );
  }

  #[tokio::test]
  async fn a_request_which_fails_before_a_status_arrives_names_the_kind_of_failure_and_the_host() {
    let builder =
      project(json!({"a-connect": "^1.0.0", "b-timeout": "^1.0.0", "c-redirect": "^1.0.0", "d-body": "^1.0.0", "e-other": "^1.0.0"}))
        .with_text_file(".npmrc", ACME_NPMRC)
        .with_registry_failure("a-connect", MockFailure::Transport(TransportKind::Connect))
        .with_registry_failure("b-timeout", MockFailure::Transport(TransportKind::Timeout))
        .with_registry_failure("c-redirect", MockFailure::Transport(TransportKind::RedirectRefused))
        .with_registry_failure("d-body", MockFailure::Transport(TransportKind::BadResponse))
        .with_registry_failure("e-other", MockFailure::Transport(TransportKind::Other));
    let auth = format!("(auth from {})", npmrc());

    assert_eq!(
      lines(builder).await,
      vec![
        format!("a-connect: could not connect to npm.acme.com {auth}"),
        format!("b-timeout: timed out waiting for npm.acme.com {auth}"),
        format!("c-redirect: refused a redirect from npm.acme.com {auth}"),
        format!("d-body: bad response from npm.acme.com {auth}"),
        format!("e-other: request failed for npm.acme.com {auth}"),
      ]
    );
  }

  #[tokio::test]
  async fn a_package_which_was_never_requested_names_the_key_and_file_or_the_cause_and_never_the_host_or_token() {
    let npmrc_text = "@invalid:registry=ftp://host-must-not-print.example/npm\n\
                      @insecure:registry=http://insecure-host.example/npm/\n//insecure-host.example/npm/:_authToken=T-secret-5a1\n";
    let builder =
      project(json!({"@invalid/pkg": "^1.0.0", "@insecure/pkg": "^1.0.0", "node_modules": "^1.0.0"})).with_text_file(".npmrc", npmrc_text);

    let lines = lines(builder).await;

    let npmrc = npmrc();
    assert_eq!(
      lines,
      vec![
        format!("@insecure/pkg: not requested, auth from {npmrc} is never sent over http"),
        format!("@invalid/pkg: not requested, @invalid:registry in {npmrc} is not a valid registry url"),
        "node_modules: not requested, the name cannot be made into a safe registry url".to_string(),
      ]
    );
    let text = lines.join("\n");
    for hidden in ["host-must-not-print", "insecure-host", "T-secret-5a1"] {
      assert!(!text.contains(hidden), "{hidden} was printed:\n{text}");
    }
  }

  #[tokio::test]
  async fn a_default_registry_which_is_not_valid_names_the_variable_which_set_it_and_not_its_host() {
    let env = Env::from_pairs("linux", [("NPM_CONFIG_REGISTRY", "ftp://env-host-must-not-print.example/")]);
    let builder = project(json!({"react": "^1.0.0"})).with_env(env);

    let lines = lines(builder).await;

    assert_eq!(
      lines,
      vec!["react: not requested, registry in NPM_CONFIG_REGISTRY is not a valid registry url".to_string()]
    );
  }

  #[tokio::test]
  async fn an_alias_shows_its_own_name_then_the_package_it_was_requested_as() {
    let builder = project(json!({"@std/fmt": "npm:@jsr/std__fmt@^1.0.3", "react": "^1.0.0"}))
      .with_registry_failure("@std/fmt", MockFailure::Status(404))
      .with_registry_failure("react", MockFailure::Status(404));

    assert_eq!(
      lines(builder).await,
      vec![
        "@std/fmt (@jsr/std__fmt): 404 from npm.jsr.io (no auth sent)".to_string(),
        "react: 404 from registry.npmjs.org (no auth sent)".to_string(),
      ]
    );
  }

  #[tokio::test]
  async fn a_dependency_used_in_many_packages_gets_one_line() {
    let package = |name: &str| json!({"name": name, "version": "1.0.0", "dependencies": {"react": "^1.0.0"}});
    let builder = TestBuilder::new()
      .with_packages(vec![package("a"), package("b"), package("c")])
      .with_registry_updates(json!({}))
      .with_registry_failure("react", MockFailure::Status(500));

    assert_eq!(
      lines(builder).await,
      vec!["react: 500 from registry.npmjs.org (no auth sent)".to_string()]
    );
  }

  #[tokio::test]
  async fn a_package_whose_credentials_cannot_be_a_header_value_names_where_they_came_from_and_never_the_host_or_token() {
    let npmrc_text = |token: &str| format!("@acme:registry=https://corp.example/npm/\n//corp.example/npm/:_authToken={token}\n");
    let yarnrc_text = "npmRegistryServer: \"https://mirror.example\"\nnpmScopes:\n  acme:\n    \
                       npmRegistryServer: \"https://corp.example/npm\"\n    npmAuthToken: \"${NPM_TOKEN}\"\n";
    // The user's own file, as a project file cannot name a variable to send
    let home_dir = TestBuilder::root().join("home");
    let home_yarnrc = home_dir.join(".yarnrc.yml").display().to_string();
    let newline = || {
      Env::from_pairs(
        "linux",
        [
          ("NPM_TOKEN", "tok-secret-5b3\n".to_string()),
          ("HOME", home_dir.display().to_string()),
        ],
      )
    };
    let rows = [
      (
        "an .npmrc token from a variable which ends in a newline",
        // Named as the user file, so that the project file may hold a variable
        project(json!({"@acme/ui": "^1.0.0"}))
          .with_env(Env::from_pairs(
            "linux",
            [("NPM_TOKEN", "tok-secret-5b3\n"), ("NPM_CONFIG_USERCONFIG", ".npmrc")],
          ))
          .with_text_file(".npmrc", &npmrc_text("${NPM_TOKEN}")),
        npmrc(),
      ),
      (
        "an .npmrc token holding a delete character",
        project(json!({"@acme/ui": "^1.0.0"})).with_text_file(".npmrc", &npmrc_text("tok-secret-5b3\u{7f}")),
        npmrc(),
      ),
      (
        "a Yarn Berry scope token from a variable which ends in a newline",
        project(json!({"@acme/ui": "^1.0.0"}))
          .with_yarn_package_manager()
          .with_env(newline())
          .with_text_file(home_dir.join(".yarnrc.yml"), yarnrc_text)
          .with_text_file(".yarnrc.yml", "nodeLinker: node-modules\n"),
        home_yarnrc.clone(),
      ),
    ];
    for (label, builder, source) in rows {
      let requests = builder.request_log();

      let lines = lines(builder).await;

      assert!(requests.sorted().is_empty(), "{label}: a request was sent without its credentials");
      assert_eq!(
        lines,
        vec![format!("@acme/ui: not requested, auth from {source} is not a valid header value")],
        "{label}"
      );
      let text = lines.join("\n");
      for hidden in ["corp.example", "mirror.example", "tok-secret-5b3"] {
        assert!(!text.contains(hidden), "{label}: {hidden} was printed:\n{text}");
      }
    }
  }

  #[test]
  fn failures_for_one_name_requested_as_different_packages_are_in_internal_then_package_name_order_whatever_the_input_order() {
    let failure = |internal_name: &str, package_name: &str, host: &str| Failure {
      internal_name: internal_name.to_string(),
      package_name: package_name.to_string(),
      reason: FailureReason::Sent {
        host: host.to_string(),
        outcome: Outcome::Status(StatusCode::NOT_FOUND),
        auth_source: None,
      },
    };
    // `@std/fmt` is an alias of `@jsr/std__fmt` in one version group and itself in another
    let alias = || failure("@std/fmt", "@jsr/std__fmt", "npm.jsr.io");
    let plain = || failure("@std/fmt", "@std/fmt", "registry.npmjs.org");
    let earlier_name_later_package = || failure("@std/abc", "@zzz/abc", "registry.npmjs.org");
    let expected = vec![
      "@std/abc (@zzz/abc): 404 from registry.npmjs.org (no auth sent)".to_string(),
      "@std/fmt (@jsr/std__fmt): 404 from npm.jsr.io (no auth sent)".to_string(),
      "@std/fmt: 404 from registry.npmjs.org (no auth sent)".to_string(),
    ];
    let inputs = [
      vec![alias(), plain(), earlier_name_later_package()],
      vec![plain(), alias(), earlier_name_later_package()],
      vec![earlier_name_later_package(), plain(), alias()],
      vec![plain(), earlier_name_later_package(), alias()],
    ];
    for failed in inputs {
      let lines: Vec<String> = render_failures(&failed, &RegistryConfig::default(), None)
        .into_iter()
        .map(|(_, line)| line)
        .collect();

      assert_eq!(lines, expected, "{failed:?}");
    }
  }

  // Yarn sends the credentials of its default registry to unscoped names only with `npmAlwaysAuth`:
  // https://github.com/yarnpkg/berry/blob/62edcb0e2f62c93b7b2ec2ef6a79edeaf2e06b3c/packages/plugin-npm/sources/npmHttpUtils.ts
  #[tokio::test]
  async fn an_unscoped_package_refused_without_the_credentials_yarn_keeps_from_it_names_where_they_are_set() {
    let yarnrc = yarnrc();
    let hint = format!("credentials from {yarnrc} are not sent to unscoped packages while npmAlwaysAuth is not true for this registry");
    let auth = format!("(auth from {yarnrc})");
    let https = |extra: &str| format!("npmRegistryServer: \"https://private.example/npm\"\nnpmAuthToken: tok-4c8e\n{extra}");
    let rows = [
      (
        "unscoped 401",
        "react",
        MockFailure::Status(401),
        https(""),
        format!("react: 401 from private.example (no auth sent) - {hint}"),
      ),
      (
        "unscoped 403",
        "react",
        MockFailure::Status(403),
        https(""),
        format!("react: 403 from private.example (no auth sent) - {hint}"),
      ),
      (
        "unscoped 404",
        "react",
        MockFailure::Status(404),
        https(""),
        "react: 404 from private.example (no auth sent)".to_string(),
      ),
      (
        "unscoped 500",
        "react",
        MockFailure::Status(500),
        https(""),
        "react: 500 from private.example (no auth sent)".to_string(),
      ),
      (
        "unscoped connect failure",
        "react",
        MockFailure::Transport(TransportKind::Connect),
        https(""),
        "react: could not connect to private.example (no auth sent)".to_string(),
      ),
      (
        "scoped 401, which got the credentials",
        "@acme/ui",
        MockFailure::Status(401),
        https(""),
        format!("@acme/ui: 401 from private.example {auth}"),
      ),
    ];
    for (label, name, failure, yarnrc_text, expected) in rows {
      let mut dependencies = json!({});
      dependencies[name] = json!("^1.0.0");
      let builder = project(dependencies)
        .with_yarn_package_manager()
        .with_text_file(".yarnrc.yml", &yarnrc_text)
        .with_registry_failure(name, failure);

      assert_eq!(lines(builder).await, vec![expected], "{label}");
    }
  }

  // The flag can sit in another file or in the environment, so the hint names only where the credentials come from
  #[tokio::test]
  async fn the_hint_names_the_file_of_the_credentials_whatever_file_or_variable_turns_always_auth_off() {
    let home_dir = TestBuilder::root().join("home");
    let home_yarnrc = home_dir.join(".yarnrc.yml").display().to_string();
    let home_env = || Env::from_pairs("linux", [("HOME", home_dir.display().to_string())]);
    let with_always_auth = |url: &str| format!("npmRegistryServer: \"{url}\"\nnpmAuthToken: tok-4c8e\nnpmAlwaysAuth: true\n");
    let hint = |source: &str| {
      format!("credentials from {source} are not sent to unscoped packages while npmAlwaysAuth is not true for this registry")
    };
    let rows = [
      (
        "on in the home file and off in the project file, on localhost",
        project(json!({"react": "^1.0.0"}))
          .with_env(home_env())
          .with_text_file(home_dir.join(".yarnrc.yml"), &with_always_auth("http://127.0.0.1:4873"))
          .with_text_file(".yarnrc.yml", "npmAlwaysAuth: false\n"),
        format!("react: 401 from 127.0.0.1:4873 (no auth sent) - {}", hint(&home_yarnrc)),
      ),
      (
        "on in the home file and off in the project file, on https",
        project(json!({"react": "^1.0.0"}))
          .with_env(home_env())
          .with_text_file(home_dir.join(".yarnrc.yml"), &with_always_auth("https://private.example/npm"))
          .with_text_file(".yarnrc.yml", "npmAlwaysAuth: false\n"),
        format!("react: 401 from private.example (no auth sent) - {}", hint(&home_yarnrc)),
      ),
      (
        "on in the project file and off in the environment",
        project(json!({"react": "^1.0.0"}))
          .with_env(Env::from_pairs("linux", [("YARN_NPM_ALWAYS_AUTH", "false")]))
          .with_text_file(".yarnrc.yml", &with_always_auth("https://private.example/npm")),
        format!("react: 401 from private.example (no auth sent) - {}", hint(&yarnrc())),
      ),
    ];
    for (label, builder, expected) in rows {
      let builder = builder
        .with_yarn_package_manager()
        .with_registry_failure("react", MockFailure::Status(401));

      assert_eq!(lines(builder).await, vec![expected], "{label}");
    }
  }

  #[tokio::test]
  async fn no_hint_is_given_when_the_credentials_could_not_be_sent_even_with_always_auth() {
    let yarnrc_text = "npmRegistryServer: \"https://private.example/npm\"\nnpmAuthToken: \"tok-ctl\\x01-9\"\n";
    let builder = project(json!({"react": "^1.0.0"}))
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", yarnrc_text)
      .with_registry_failure("react", MockFailure::Status(401));

    let lines = lines(builder).await;

    assert_eq!(lines, vec!["react: 401 from private.example (no auth sent)".to_string()]);
    assert!(!lines.join("\n").contains("tok-ctl"), "{lines:?}");
  }

  // The hint depends on the package which was requested, not on the name of the group its dependency is aliased as
  #[tokio::test]
  async fn the_hint_follows_the_package_name_not_the_dependency_group_alias_it_was_requested_for() {
    let yarnrc = yarnrc();
    let yarnrc_text = "npmRegistryServer: \"https://private.example/npm\"\nnpmAuthToken: tok-4c8e\n";
    let rows = [
      (
        "a scoped alias of an unscoped package, whose credentials were withheld",
        "@acme/stack",
        "react",
        "@acme/stack (react): 401 from private.example (no auth sent)".to_string(),
        true,
      ),
      (
        "an unscoped alias of a scoped package, which was sent the credentials",
        "stack",
        "@acme/ui",
        format!("stack (@acme/ui): 401 from private.example (auth from {yarnrc})"),
        false,
      ),
    ];
    for (label, alias, package_name, line, hinted) in rows {
      let mut dependencies = json!({});
      dependencies[package_name] = json!("^1.0.0");
      let builder = project(dependencies)
        .with_config(json!({"dependencyGroups": [{"aliasName": alias, "dependencies": [package_name]}]}))
        .with_yarn_package_manager()
        .with_text_file(".yarnrc.yml", yarnrc_text)
        .with_registry_failure(alias, MockFailure::Status(401));

      let lines = lines(builder).await;

      // Only whether there is a hint, and where the credentials are from, matter here; its wording is pinned elsewhere
      match hinted {
        true => assert!(
          lines.len() == 1 && lines[0].starts_with(&format!("{line} - ")) && lines[0].contains(&yarnrc),
          "{label}: {lines:?}"
        ),
        false => assert_eq!(lines, vec![line], "{label}"),
      }
    }
  }

  // pnpm never expands `${}` in the credentials of a project `.npmrc`, so a refused package is told how to get them sent
  #[tokio::test]
  async fn an_unauthorised_package_whose_credentials_pnpm_withheld_from_the_project_npmrc_names_the_fix() {
    let private = "registry=https://private.example/npm/\n";
    let placeholder = |key: &str| format!("{private}{key}:_authToken=${{TOK}}\n");
    // Name, status, project `.npmrc`, whether it is also the user file, host, whether credentials were sent, whether the line has the hint,
    // and the `~/.npmrc` they were sent from, if it has one
    type Row = (&'static str, u16, String, bool, &'static str, bool, bool, &'static str);
    #[rustfmt::skip]
    let rows: Vec<(&str, Row)> = vec![
      ("the default registry", ("react", 401, "//registry.npmjs.org/:_authToken=${TOK}\n".to_string(), false, "registry.npmjs.org", false, true, "")),
      ("a private registry on a path", ("react", 401, placeholder("//private.example/npm/"), false, "private.example", false, true, "")),
      ("403", ("react", 403, placeholder("//private.example/npm/"), false, "private.example", false, true, "")),
      ("a scoped package", ("@acme/ui", 401, "@acme:registry=https://acme.example/\n//acme.example/:_authToken=${TOK}\n".to_string(), false, "acme.example", false, true, "")),
      ("404", ("react", 404, placeholder("//private.example/npm/"), false, "private.example", false, false, "")),
      ("a placeholder credential for another host", ("react", 401, placeholder("//other.example/"), false, "private.example", false, false, "")),
      ("a placeholder credential for another path on the host", ("react", 401, placeholder("//private.example/other/"), false, "private.example", false, false, "")),
      ("no placeholder and no credentials", ("react", 401, private.to_string(), false, "private.example", false, false, "")),
      ("credentials which were sent", ("react", 401, format!("{private}//private.example/npm/:_authToken=tok-4c8e\n"), false, "private.example", true, false, "")),
      ("a project file which is also the user file, so expanded and sent", ("react", 401, placeholder("//private.example/npm/"), true, "private.example", true, false, "")),
      ("a registry with a port, as the credentials are for the host without it", ("react", 401, "registry=https://reg.example:8443/\n//reg.example/:_authToken=${TOK}\n".to_string(), false, "reg.example:8443", false, true, "")),
      ("the default registry, with its credentials under registry.npmjs.com, which is another registry", ("react", 401, "//registry.npmjs.com/:_authToken=${TOK}\n".to_string(), false, "registry.npmjs.org", false, false, "")),
      ("a scoped credential key, for a package in that scope", ("@acme/ui", 401, "//registry.npmjs.org/:@acme:_authToken=${TOK}\n".to_string(), false, "registry.npmjs.org", false, true, "")),
      ("a scoped credential key under a registry path, for a package in that scope", ("@acme/ui", 401, placeholder("//private.example/npm/:@acme"), false, "private.example", false, true, "")),
      ("a scoped credential key at the host root of a registry with a path, for a package in that scope", ("@acme/ui", 401, placeholder("//private.example/:@acme"), false, "private.example", false, true, "")),
      ("a scoped credential key, for a package outside that scope", ("react", 401, "//registry.npmjs.org/:@acme:_authToken=${TOK}\n".to_string(), false, "registry.npmjs.org", false, false, "")),
      ("credentials sent from ~/.npmrc, though the project file withheld its own", ("react", 401, placeholder("//private.example/npm/"), false, "private.example", true, false, "//private.example/npm/:_authToken=tok-4c8e\n")),
      ("an unscoped credential and no registry, so pinned to npmjs", ("react", 401, "_authToken=${TOK}\n".to_string(), false, "registry.npmjs.org", false, true, "")),
      ("an unscoped credential pinned to the registry of its own file", ("react", 401, format!("{private}_authToken=${{TOK}}\n"), false, "private.example", false, true, "")),
      ("an unscoped credential, for a scope routed to another host than the one it is pinned to", ("@acme/ui", 401, "@acme:registry=https://acme.example/\n_authToken=${TOK}\n".to_string(), false, "acme.example", false, false, "")),
    ];
    for (label, (name, status, npmrc_text, trusted, host, sent, hinted, user_npmrc)) in rows {
      let mut dependencies = json!({});
      dependencies[name] = json!("^1.0.0");
      let env = match trusted {
        true => Env::from_pairs("linux", [("PNPM_CONFIG_NPMRC_AUTH_FILE", ".npmrc"), ("TOK", "tok-4c8e")]),
        false => Env::from_pairs("linux", [("TOK", "tok-4c8e"), ("HOME", home_dir())]),
      };
      let builder = project(dependencies)
        .with_pnpm_package_manager()
        .with_env(env)
        .with_text_file(".npmrc", &npmrc_text)
        .with_text_file(home_file(".npmrc"), user_npmrc)
        .with_registry_failure(name, MockFailure::Status(status));

      let lines = lines(builder).await;

      assert_eq!(lines.len(), 1, "{label}: {lines:?}");
      let auth = match sent {
        true if !user_npmrc.is_empty() => format!("(auth from {})", home_file(".npmrc")),
        true => format!("(auth from {})", npmrc()),
        false => "(no auth sent)".to_string(),
      };
      let start = format!("{name}: {status} from {host} {auth}");
      match hinted {
        true => {
          assert!(lines[0].starts_with(&format!("{start} - ")), "{label}: {}", lines[0]);
          assert!(
            lines[0].contains("PNPM_CONFIG_NPMRC_AUTH_FILE") && lines[0].contains("~/.npmrc"),
            "{label}: {}",
            lines[0]
          );
        }
        false => assert_eq!(lines, vec![start], "{label}"),
      }
      assert!(!lines[0].contains("tok-4c8e"), "{label}: {}", lines[0]);
    }
  }

  // The project file never expands `${}` in credentials, so a refused package is told how to get them sent
  #[tokio::test]
  async fn an_unauthorised_package_whose_credentials_were_withheld_from_the_project_npmrc_names_the_user_file_fix() {
    type WithManager = fn(TestBuilder) -> TestBuilder;
    let managers: [(&str, WithManager); 4] = [
      ("npm", TestBuilder::with_npm_package_manager),
      ("unknown", TestBuilder::with_unknown_package_manager),
      ("yarn classic", TestBuilder::with_yarn_package_manager),
      ("bun", TestBuilder::with_bun_package_manager),
    ];
    let private = "registry=https://private.example/npm/\n";
    let placeholder = |key: &str| format!("{private}{key}:_authToken=${{TOK}}\n");
    // Label, status, project `.npmrc`, whether the user file path names it, the user `.npmrc`, whether credentials were sent, and
    // whether the line has the hint
    type Row = (&'static str, u16, String, bool, &'static str, bool, bool);
    #[rustfmt::skip]
    let rows: Vec<Row> = vec![
      ("401", 401, placeholder("//private.example/npm/"), false, "", false, true),
      ("403", 403, placeholder("//private.example/npm/"), false, "", false, true),
      ("404", 404, placeholder("//private.example/npm/"), false, "", false, false),
      ("a placeholder credential for another host", 401, placeholder("//other.example/"), false, "", false, false),
      ("no placeholder and no credentials", 401, private.to_string(), false, "", false, false),
      ("a literal token, which was sent", 401, format!("{private}//private.example/npm/:_authToken=tok-4c8e\n"), false, "", true, false),
      ("a project file the user file path names, so expanded and sent", 401, placeholder("//private.example/npm/"), true, "", true, false),
      ("credentials sent from ~/.npmrc, though the project file withheld its own", 401, placeholder("//private.example/npm/"), false, "//private.example/npm/:_authToken=tok-4c8e\n", true, false),
    ];
    for (manager, with_manager) in managers {
      // Every manager gets the hint once; which rows get one does not depend on the manager, so npm alone runs them all
      let rows = if manager == "npm" { &rows[..] } else { &rows[..1] };
      for (label, status, npmrc_text, trusted, user_npmrc, sent, hinted) in rows {
        let mut pairs = vec![("TOK", "tok-4c8e"), ("HOME", home_dir())];
        if *trusted {
          pairs.push(("NPM_CONFIG_USERCONFIG", ".npmrc"));
        }
        let builder = with_manager(project(json!({"react": "^1.0.0"})))
          .with_env(Env::from_pairs("linux", pairs))
          .with_text_file(".npmrc", npmrc_text)
          .with_text_file(home_file(".npmrc"), user_npmrc)
          .with_registry_failure("react", MockFailure::Status(*status));

        let lines = lines(builder).await;

        assert_eq!(lines.len(), 1, "{manager}, {label}: {lines:?}");
        let auth = match (sent, user_npmrc.is_empty()) {
          (true, false) => format!("(auth from {})", home_file(".npmrc")),
          (true, true) => format!("(auth from {})", npmrc()),
          (false, _) => "(no auth sent)".to_string(),
        };
        let start = format!("react: {status} from private.example {auth}");
        match hinted {
          true => {
            assert!(lines[0].starts_with(&format!("{start} - ")), "{manager}, {label}: {}", lines[0]);
            assert!(
              lines[0].contains("NPM_CONFIG_USERCONFIG") && lines[0].contains(&npmrc()) && !lines[0].contains("PNPM_CONFIG"),
              "{manager}, {label}: {}",
              lines[0]
            );
          }
          false => assert_eq!(lines, vec![start], "{manager}, {label}"),
        }
        assert!(!lines[0].contains("tok-4c8e"), "{manager}, {label}: {}", lines[0]);
      }
    }
  }

  #[tokio::test]
  async fn a_bun_package_refused_after_its_project_bunfig_credentials_were_withheld_names_that_file() {
    let bunfig = "[install]\nregistry = { url = \"https://private.example/npm/\", token = \"$TOK\" }\n";
    let bunfig_path = TestBuilder::root().join("bunfig.toml").display().to_string();
    let builder = project(json!({"react": "^1.0.0"}))
      .with_bun_package_manager()
      .with_env(Env::from_pairs("linux", [("TOK", "tok-4c8e"), ("HOME", home_dir())]))
      .with_text_file("bunfig.toml", bunfig)
      .with_registry_failure("react", MockFailure::Status(401));

    let lines = lines(builder).await;

    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
      lines[0].starts_with("react: 401 from private.example (no auth sent) - ") && lines[0].contains(&bunfig_path),
      "{lines:?}"
    );
    assert!(
      lines[0].contains("move them to the global .bunfig.toml") && !lines[0].contains("NPM_CONFIG_USERCONFIG"),
      "{lines:?}"
    );
    assert!(!lines[0].contains("tok-4c8e"), "{lines:?}");
  }

  #[tokio::test]
  async fn the_pnpm_hint_for_withheld_project_credentials_keeps_its_wording() {
    let builder = project(json!({"react": "^1.0.0"}))
      .with_pnpm_package_manager()
      .with_env(Env::from_pairs("linux", [("TOK", "tok-4c8e"), ("HOME", home_dir())]))
      .with_text_file(
        ".npmrc",
        "registry=https://private.example/npm/\n//private.example/npm/:_authToken=${TOK}\n",
      )
      .with_registry_failure("react", MockFailure::Status(401));

    assert_eq!(
      lines(builder).await,
      vec![
        "react: 401 from private.example (no auth sent) - credentials in the project .npmrc hold ${}, which syncpack does not expand in a project \
         file: move them to ~/.npmrc or point PNPM_CONFIG_NPMRC_AUTH_FILE at that file"
          .to_string()
      ]
    );
  }

  // A project `.yarnrc.yml` never expands `${}` in credentials, so a refused package is told how to get them sent
  #[tokio::test]
  async fn an_unauthorised_package_whose_credentials_were_withheld_from_the_project_yarnrc_names_the_user_file_fix() {
    let server = "npmRegistryServer: \"https://private.example/npm\"\n";
    let top = format!("{server}npmAuthToken: \"${{TOK}}\"\n");
    let top_always = format!("{top}npmAlwaysAuth: true\n");
    let scope = format!("{server}npmScopes:\n  acme:\n    npmAuthToken: \"${{TOK}}\"\n");
    let scope_server = "npmScopes:\n  acme:\n    npmRegistryServer: \"https://private.example/npm\"\n    npmAuthToken: \"${TOK}\"\n";
    let entry = format!("{server}npmRegistries:\n  \"https://private.example/npm\":\n    npmAuthToken: \"${{TOK}}\"\n");
    let literal = format!("{server}npmAuthToken: tok-4c8e\n");
    // Name, status, project `.yarnrc.yml`, `~/.yarnrc.yml`, whether credentials were sent and from which file, and whether the line has the
    // hint
    type Row = (&'static str, u16, String, &'static str, Option<String>, bool);
    let home_yarnrc = home_file(".yarnrc.yml");
    let home_token = "npmRegistryServer: \"https://private.example/npm\"\nnpmAuthToken: \"${TOK}\"\n";
    #[rustfmt::skip]
    let rows: Vec<(&str, Row)> = vec![
      ("a top-level token", ("@acme/ui", 401, top.clone(), "", None, true)),
      ("a top-level token sent to unscoped names by npmAlwaysAuth", ("react", 401, top_always, "", None, true)),
      ("a scope token", ("@acme/ui", 401, scope, "", None, true)),
      ("a scope token and server", ("@acme/ui", 401, scope_server.to_string(), "", None, true)),
      ("an entry token", ("@acme/ui", 401, entry, "", None, true)),
      ("no placeholder and no credentials", ("@acme/ui", 401, server.to_string(), "", None, false)),
      ("a literal token, which was sent", ("@acme/ui", 401, literal, "", Some(yarnrc()), false)),
      ("a home file token, expanded and sent", ("@acme/ui", 401, "nodeLinker: node-modules\n".to_string(), home_token, Some(home_yarnrc), false)),
    ];
    for (label, (name, status, yarnrc_text, home_text, sent_from, hinted)) in rows {
      let mut dependencies = json!({});
      dependencies[name] = json!("^1.0.0");
      let builder = project(dependencies)
        .with_yarn_package_manager()
        .with_env(Env::from_pairs("linux", [("TOK", "tok-4c8e"), ("HOME", home_dir())]))
        .with_text_file(".yarnrc.yml", &yarnrc_text)
        .with_text_file(home_file(".yarnrc.yml"), home_text)
        .with_registry_failure(name, MockFailure::Status(status));

      let lines = lines(builder).await;

      assert_eq!(lines.len(), 1, "{label}: {lines:?}");
      let auth = sent_from.map_or_else(|| "(no auth sent)".to_string(), |file| format!("(auth from {file})"));
      let start = format!("{name}: {status} from private.example {auth}");
      match hinted {
        true => {
          assert!(lines[0].starts_with(&format!("{start} - ")), "{label}: {}", lines[0]);
          // Only the file and where the credentials can go matter here, not the wording
          for part in [yarnrc().as_str(), "npmRegistries", "YARN_NPM_REGISTRY_SERVER"] {
            assert!(lines[0].contains(part), "{label}: {part} missing from {}", lines[0]);
          }
          assert!(!lines[0].contains("NPM_CONFIG_USERCONFIG"), "{label}: {}", lines[0]);
        }
        false => assert_eq!(lines, vec![start], "{label}"),
      }
      assert!(!lines[0].contains("tok-4c8e"), "{label}: {}", lines[0]);
    }
  }

  #[tokio::test]
  async fn no_line_holds_a_token_whatever_kind_of_credentials_were_sent() {
    let npmrc_text = "registry=https://npm.acme.com/\n//npm.acme.com/:_authToken=tok-bearer-9f2\n\
                      @basic:registry=https://basic.example/\n//basic.example/:_auth=Ym9iOnMzY3IzdC1wdw==\n\
                      @userinfo:registry=https://carol:pw-userinfo-77@userinfo.example/\n";
    let builder = project(json!({"react": "^1.0.0", "@basic/pkg": "^1.0.0", "@userinfo/pkg": "^1.0.0"}))
      .with_text_file(".npmrc", npmrc_text)
      .with_registry_failure("react", MockFailure::Status(401))
      .with_registry_failure("@basic/pkg", MockFailure::Status(403))
      .with_registry_failure("@userinfo/pkg", MockFailure::Status(401));

    let lines = lines(builder).await;

    let auth = format!("(auth from {})", npmrc());
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], format!("@basic/pkg: 403 from basic.example {auth}"));
    assert_eq!(lines[2], format!("react: 401 from npm.acme.com {auth}"));
    let text = lines.join("\n");
    let secrets = [
      "tok-bearer-9f2",
      "Ym9iOnMzY3IzdC1wdw==",
      "s3cr3t-pw",
      "carol",
      "pw-userinfo-77",
      "Y2Fyb2w6cHctdXNlcmluZm8tNzc=",
      "Bearer",
      "Basic",
    ];
    for secret in secrets {
      assert!(!text.contains(secret), "{secret} was printed:\n{text}");
    }
  }

  #[tokio::test]
  async fn control_characters_in_names_and_sources_are_replaced_so_each_failure_is_one_printable_line() {
    let user_config = home_file("\u{1b}[31mrc");
    let builder = project(json!({"evil\u{1b}[2J\r\nname": "^1.0.0", "react": "^1.0.0"}))
      .with_env(Env::from_pairs("linux", [("NPM_CONFIG_USERCONFIG", user_config.as_str())]))
      .with_text_file(
        &user_config,
        "registry=https://corp.example/npm/\n//corp.example/npm/:_authToken=T\n",
      )
      .with_registry_failure("react", MockFailure::Status(401));

    let lines = lines(builder).await;

    assert_eq!(
      lines,
      vec![
        "evil?[2J??name: not requested, the name cannot be made into a safe registry url".to_string(),
        format!("react: 401 from corp.example (auth from {})", home_file("?[31mrc")),
      ]
    );
    assert!(lines.iter().all(|line| !line.chars().any(char::is_control)), "{lines:?}");
  }
}

/// The line `update` prints for each config warning
mod warning_lines {
  use {
    crate::{commands::update::render_warnings, config_warning::ConfigWarning, env::Env, test::builder::TestBuilder},
    log::Level,
    serde_json::json,
  };

  fn yarnrc() -> String {
    TestBuilder::root().join(".yarnrc.yml").display().to_string()
  }

  /// The warning lines `update` prints for a Yarn Berry project with `builder`'s config files
  async fn yarn_lines(builder: TestBuilder) -> Vec<String> {
    let (ctx, _) = builder
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"react": "^1.0.0"}}))
      .with_registry_updates(json!({}))
      .with_yarn_package_manager()
      .run_with_updates()
      .await;
    render_warnings(&ctx.config_warnings)
      .into_iter()
      .map(|(level, line)| {
        assert_eq!(level, Level::Warn, "{line}");
        line
      })
      .collect()
  }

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

  // Yarn reads `npmAlwaysAuth` from the closest file or the environment:
  // https://github.com/yarnpkg/berry/blob/62edcb0e2f62c93b7b2ec2ef6a79edeaf2e06b3c/packages/plugin-npm/sources/npmConfigUtils.ts
  #[tokio::test]
  async fn a_token_yarn_withholds_from_unscoped_packages_says_where_always_auth_is_false_or_how_to_turn_it_on() {
    let home_dir = TestBuilder::root().join("home");
    let home_yarnrc = home_dir.join(".yarnrc.yml").display().to_string();
    let home_env = || Env::from_pairs("linux", [("HOME", home_dir.display().to_string())]);
    let yarnrc = yarnrc();
    let credentials =
      |always_auth: &str| format!("npmRegistryServer: \"https://private.example/npm\"\nnpmAuthToken: tok-4c8e\n{always_auth}");
    let advice = "npmAuthToken is sent only to scoped packages: set npmAlwaysAuth to true to send it to unscoped packages too";
    let rows = [
      (
        "always auth not set",
        TestBuilder::new().with_text_file(".yarnrc.yml", &credentials("")),
        format!("{yarnrc}: {advice}"),
      ),
      (
        "always auth off in the same file",
        TestBuilder::new().with_text_file(".yarnrc.yml", &credentials("npmAlwaysAuth: false\n")),
        format!("{yarnrc}: npmAuthToken is sent only to scoped packages, as npmAlwaysAuth is false in {yarnrc}"),
      ),
      (
        "always auth on in the home file and off in the project file",
        TestBuilder::new()
          .with_env(home_env())
          .with_text_file(home_dir.join(".yarnrc.yml"), &credentials("npmAlwaysAuth: true\n"))
          .with_text_file(".yarnrc.yml", "npmAlwaysAuth: false\n"),
        format!("{home_yarnrc}: npmAuthToken is sent only to scoped packages, as npmAlwaysAuth is false in {yarnrc}"),
      ),
      (
        "always auth on in the project file and off in the environment",
        TestBuilder::new()
          .with_env(Env::from_pairs("linux", [("YARN_NPM_ALWAYS_AUTH", "false")]))
          .with_text_file(".yarnrc.yml", &credentials("npmAlwaysAuth: true\n")),
        format!("{yarnrc}: npmAuthToken is sent only to scoped packages, as npmAlwaysAuth is false in YARN_NPM_ALWAYS_AUTH"),
      ),
    ];
    for (label, builder, expected) in rows {
      let lines = yarn_lines(builder).await;

      assert_eq!(lines, vec![expected], "{label}");
      assert!(!lines.join("\n").contains("tok-4c8e"), "{label}: {lines:?}");
    }
  }

  // https://github.com/yarnpkg/berry/blob/62edcb0e2f62c93b7b2ec2ef6a79edeaf2e06b3c/packages/plugin-npm/sources/npmHttpUtils.ts
  #[tokio::test]
  async fn always_auth_with_no_credentials_to_send_prints_its_key_once_then_what_is_wrong() {
    let builder = TestBuilder::new().with_text_file(
      ".yarnrc.yml",
      "npmRegistryServer: \"https://private.example/npm\"\nnpmAlwaysAuth: true\n",
    );

    assert_eq!(
      yarn_lines(builder).await,
      vec![format!(
        "{}: npmAlwaysAuth is true, but the default registry has no credentials for npmAlwaysAuth to send",
        yarnrc()
      )]
    );
  }
}

/// What `update::run` prints and when, and which failures make it return an error
mod failure_output {
  use {
    crate::{
      commands::update::{self, render_failures, render_warnings},
      context::Context,
      errors::SyncpackError,
      registry::client::TransportKind,
      test::{builder::TestBuilder, log_capture::capture, mock_disk::MockDiskIo, mock_tui::MockTui, registry_client::MockFailure},
    },
    log::Level,
    serde_json::json,
    std::path::PathBuf,
  };

  const INSECURE_NPMRC: &str = "@acme:registry=http://insecure.example/npm/\n//insecure.example/npm/:_authToken=T\n";
  const INVALID_NPMRC: &str = "@acme:registry=ftp://host.example/npm\n";
  const INVALID_DEFAULT_NPMRC: &str = "registry=ftp://host.example/npm\n";
  const UNUSABLE_NPMRC: &str = "@acme:registry=https://corp.example/npm/\n//corp.example/npm/:_authToken=T\u{7f}\n";

  #[derive(Clone, Copy)]
  enum Failing {
    Status(u16),
    Transport(TransportKind),
    InsecureAuth,
    UnusableAuth,
    InvalidRoute,
    UnsafeName,
    Nothing,
  }

  /// `react` is outdated when asked, and a second dependency fails the way `failing` says
  fn project(failing: Failing, outdated: bool) -> TestBuilder {
    let failing_name = if matches!(failing, Failing::UnsafeName) {
      "node_modules"
    } else {
      "@acme/ui"
    };
    let mut dependencies = json!({"react": "^1.0.0"});
    dependencies[failing_name] = json!("^1.0.0");
    let react_versions = if outdated { vec!["1.0.0", "1.0.1"] } else { vec!["1.0.0"] };
    let mut registry = json!({"react": react_versions});
    registry[failing_name] = json!(["1.0.0"]);
    let builder = TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": dependencies}))
      .with_registry_updates(registry);
    match failing {
      Failing::Status(code) => builder.with_registry_failure(failing_name, MockFailure::Status(code)),
      Failing::Transport(kind) => builder.with_registry_failure(failing_name, MockFailure::Transport(kind)),
      Failing::InsecureAuth => builder.with_text_file(".npmrc", INSECURE_NPMRC),
      Failing::UnusableAuth => builder.with_text_file(".npmrc", UNUSABLE_NPMRC),
      Failing::InvalidRoute => builder.with_text_file(".npmrc", INVALID_NPMRC),
      Failing::UnsafeName | Failing::Nothing => builder,
    }
  }

  #[derive(Clone, Copy)]
  struct Mode {
    check: bool,
    interactive: bool,
    dry_run: bool,
  }

  const APPLY: Mode = Mode {
    check: false,
    interactive: false,
    dry_run: true,
  };
  const APPLY_AND_WRITE: Mode = Mode {
    check: false,
    interactive: false,
    dry_run: false,
  };
  const CHECK: Mode = Mode {
    check: true,
    interactive: false,
    dry_run: true,
  };
  const PICK: Mode = Mode {
    check: false,
    interactive: true,
    dry_run: true,
  };
  /// `syncpack update --check`, which can write unless the run itself holds it back
  const CHECK_AND_WRITE: Mode = Mode {
    check: true,
    interactive: false,
    dry_run: false,
  };

  struct Output {
    result: Result<Context, SyncpackError>,
    /// Everything `update::run` logged, in order
    log: Vec<(Level, String)>,
    /// What the render functions give for the same warnings and failures
    warnings: Vec<(Level, String)>,
    failures: Vec<(Level, String)>,
    disk: MockDiskIo,
    package_json: PathBuf,
  }

  async fn run(builder: TestBuilder, tui: MockTui, mode: Mode) -> Output {
    run_with(builder, tui, mode, |_| {}).await
  }

  /// `run`, after `prepare` has changed the context
  async fn run_with(builder: TestBuilder, tui: MockTui, mode: Mode, prepare: impl FnOnce(&mut Context)) -> Output {
    let (mut ctx, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    prepare(&mut ctx);
    ctx.config.cli.check = mode.check;
    ctx.config.cli.interactive = mode.interactive;
    ctx.config.cli.dry_run = mode.dry_run;
    let warnings = render_warnings(&ctx.config_warnings);
    let failures = render_failures(&updates.failed, &ctx.registry_config, ctx.package_manager());
    let package_json = ctx.disk.package_json_files[0].filepath.clone();
    let disk = MockDiskIo::new();
    let (result, log) = capture(|| update::run(ctx, updates, &disk, &tui));
    Output {
      result,
      log,
      warnings,
      failures,
      disk,
      package_json,
    }
  }

  fn verdict(result: &Result<Context, SyncpackError>) -> &'static str {
    match result {
      Ok(_) => "ok",
      Err(SyncpackError::RegistryAuthFailed) => "auth failed",
      Err(SyncpackError::IssuesFound) => "issues found",
      Err(SyncpackError::Cancelled) => "cancelled",
      Err(_) => "another error",
    }
  }

  #[tokio::test]
  async fn beside_a_dependency_which_was_found_only_a_401_a_403_or_credentials_which_were_not_sent_make_update_return_an_error() {
    use {Failing::*, TransportKind::*};
    #[rustfmt::skip]
    let rows: &[(&str, Failing, Mode, bool, &str)] = &[
      ("401", Status(401), APPLY, true, "auth failed"),
      ("403", Status(403), APPLY, true, "auth failed"),
      ("http refusal", InsecureAuth, APPLY, true, "auth failed"),
      ("credentials which cannot be a header value", UnusableAuth, APPLY, true, "auth failed"),
      ("credentials which cannot be a header value, nothing outdated", UnusableAuth, APPLY, false, "auth failed"),
      ("401, nothing outdated", Status(401), APPLY, false, "auth failed"),
      ("404", Status(404), APPLY, true, "ok"),
      ("429", Status(429), APPLY, true, "ok"),
      ("500", Status(500), APPLY, true, "ok"),
      ("503", Status(503), APPLY, true, "ok"),
      ("connect failure", Transport(Connect), APPLY, true, "ok"),
      ("timeout", Transport(Timeout), APPLY, true, "ok"),
      ("invalid route", InvalidRoute, APPLY, true, "ok"),
      ("unsafe name", UnsafeName, APPLY, true, "ok"),
      ("no failure", Nothing, APPLY, true, "ok"),
      ("check, 401, outdated", Status(401), CHECK, true, "auth failed"),
      ("check, http refusal, outdated", InsecureAuth, CHECK, true, "auth failed"),
      ("check, unusable credentials, nothing outdated", UnusableAuth, CHECK, false, "auth failed"),
      ("check, 401, nothing outdated", Status(401), CHECK, false, "auth failed"),
      ("check, http refusal, nothing outdated", InsecureAuth, CHECK, false, "auth failed"),
      ("check, 404, outdated", Status(404), CHECK, true, "issues found"),
      ("check, invalid route, outdated", InvalidRoute, CHECK, true, "issues found"),
      ("check, no failure, outdated", Nothing, CHECK, true, "issues found"),
      ("check, 404, nothing outdated", Status(404), CHECK, false, "ok"),
      ("check, no failure, nothing outdated", Nothing, CHECK, false, "ok"),
    ];
    for (label, failing, mode, outdated, expected) in rows {
      let output = run(project(*failing, *outdated), MockTui::select_all(), *mode).await;

      assert_eq!(verdict(&output.result), *expected, "{label}");
    }
  }

  /// `react` and `@acme/ui` are both requested and found, up to date, by the mock registry unless a row makes them fail
  fn two_dependencies() -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"react": "^1.0.0", "@acme/ui": "^1.0.0"}}))
      .with_registry_updates(json!({"react": ["1.0.0"], "@acme/ui": ["1.0.0"]}))
  }

  #[tokio::test]
  async fn check_returns_an_error_when_every_lookup_failed_so_nothing_was_checked() {
    let rows: Vec<(&str, TestBuilder, Mode, &str)> = vec![
      (
        "check, every dependency 500",
        two_dependencies()
          .with_registry_failure("react", MockFailure::Status(500))
          .with_registry_failure("@acme/ui", MockFailure::Status(500)),
        CHECK,
        "issues found",
      ),
      (
        "check, every dependency has an invalid default registry",
        two_dependencies().with_text_file(".npmrc", INVALID_DEFAULT_NPMRC),
        CHECK,
        "issues found",
      ),
      (
        "check, every dependency 401",
        two_dependencies()
          .with_registry_failure("react", MockFailure::Status(401))
          .with_registry_failure("@acme/ui", MockFailure::Status(401)),
        CHECK,
        "auth failed",
      ),
      (
        "check, one dependency 404 and the other found",
        two_dependencies().with_registry_failure("@acme/ui", MockFailure::Status(404)),
        CHECK,
        "ok",
      ),
      (
        "no check, every dependency 500",
        two_dependencies()
          .with_registry_failure("react", MockFailure::Status(500))
          .with_registry_failure("@acme/ui", MockFailure::Status(500)),
        APPLY,
        "ok",
      ),
      (
        "check, no dependencies",
        TestBuilder::new()
          .with_package(json!({"name": "a", "version": "1.0.0"}))
          .with_registry_updates(json!({})),
        CHECK,
        "ok",
      ),
    ];
    for (label, builder, mode, expected) in rows {
      let output = run(builder, MockTui::select_all(), mode).await;

      assert_eq!(verdict(&output.result), expected, "{label}");
    }
  }

  #[test]
  fn the_error_for_an_auth_failure_is_a_short_single_line() {
    let message = SyncpackError::RegistryAuthFailed.to_string();

    assert!(!message.is_empty(), "main prints no error when its message is empty");
    assert!(!message.contains('\n') && message.len() <= 80, "{message:?}");
  }

  #[tokio::test]
  async fn the_other_updates_are_written_before_an_auth_failure_is_returned() {
    for (failing, expected) in [
      (Failing::Status(401), "auth failed"),
      (Failing::UnusableAuth, "auth failed"),
      (Failing::Status(404), "ok"),
    ] {
      let output = run(project(failing, true), MockTui::select_all(), APPLY_AND_WRITE).await;

      assert_eq!(verdict(&output.result), expected);
      let written = output.disk.written_text(&output.package_json).expect("package.json was written");
      assert!(written.contains("\"react\": \"^1.0.1\""), "{written}");
    }
  }

  #[tokio::test]
  async fn nothing_is_written_when_check_or_dry_run_is_on_even_to_a_file_already_changed() {
    use Failing::*;
    // (label, failing, outdated, mode, whether package.json is written)
    #[rustfmt::skip]
    let rows: &[(&str, Failing, bool, Mode, bool)] = &[
      ("check, no failure, outdated", Nothing, true, CHECK_AND_WRITE, false),
      ("check, no failure, nothing outdated", Nothing, false, CHECK_AND_WRITE, false),
      ("check, 401, outdated", Status(401), true, CHECK_AND_WRITE, false),
      ("check, 401, nothing outdated", Status(401), false, CHECK_AND_WRITE, false),
      ("check, 404, outdated", Status(404), true, CHECK_AND_WRITE, false),
      ("check, http refusal, outdated", InsecureAuth, true, CHECK_AND_WRITE, false),
      ("check, unusable credentials, outdated", UnusableAuth, true, CHECK_AND_WRITE, false),
      ("dry run, no failure, outdated", Nothing, true, APPLY, false),
      ("dry run, 401, outdated", Status(401), true, APPLY, false),
      ("write, no failure, nothing outdated", Nothing, false, APPLY_AND_WRITE, true),
      ("write, 401, nothing outdated", Status(401), false, APPLY_AND_WRITE, true),
    ];
    for (label, failing, outdated, mode, written) in rows {
      let output = run_with(project(*failing, *outdated), MockTui::select_all(), *mode, |ctx| {
        ctx.disk.package_json_files[0].dirty = true
      })
      .await;

      assert_eq!(output.disk.written_text(&output.package_json).is_some(), *written, "{label}");
    }
  }

  #[tokio::test]
  async fn no_issues_found_is_printed_only_when_nothing_is_outdated_and_nothing_failed() {
    use Failing::*;
    let rows = [
      ("nothing outdated, no failure", Nothing, false, true),
      ("outdated, no failure", Nothing, true, false),
      ("nothing outdated, a 500", Status(500), false, false),
      ("nothing outdated, a 401", Status(401), false, false),
      ("nothing outdated, an unsafe name", UnsafeName, false, false),
      ("outdated, a 500", Status(500), true, false),
    ];
    for (label, failing, outdated, printed) in rows {
      let output = run(project(failing, outdated), MockTui::select_all(), APPLY).await;

      let found = output.log.iter().any(|(_, line)| line.contains("No issues found"));
      assert_eq!(found, printed, "{label}: {:?}", output.log);
    }
  }

  #[tokio::test]
  async fn config_warnings_are_printed_once_before_anything_else() {
    let builder = project(Failing::Status(404), true).with_text_file(".npmrc", "_authToken=bare-token-4c8e\n");

    let output = run(builder, MockTui::select_all(), APPLY).await;

    assert_eq!(output.warnings.len(), 1, "{:?}", output.warnings);
    assert_eq!(output.log[..1], output.warnings[..]);
    let printed = output.log.iter().filter(|line| **line == output.warnings[0]).count();
    assert_eq!(printed, 1, "{:?}", output.log);
  }

  #[tokio::test]
  async fn a_token_which_was_sent_is_not_printed_beside_the_updates_it_found() {
    let builder = project(Failing::Nothing, true).with_text_file(
      ".npmrc",
      "registry=https://corp.example/npm/\n//corp.example/npm/:_authToken=tok-secret-5e1d\n",
    );
    let requests = builder.request_log();

    let output = run(builder, MockTui::select_all(), APPLY).await;

    assert_eq!(verdict(&output.result), "ok");
    let sent = Some("Bearer tok-secret-5e1d".to_string());
    assert_eq!(
      requests.sorted(),
      vec![
        ("https://corp.example/npm/@acme%2fui".to_string(), sent.clone()),
        ("https://corp.example/npm/react".to_string(), sent),
      ]
    );
    assert!(output.log.iter().any(|(_, line)| line.contains("react")), "{:?}", output.log);
    assert!(
      !output.log.iter().any(|(_, line)| line.contains("tok-secret-5e1d")),
      "{:?}",
      output.log
    );
  }

  #[tokio::test]
  async fn failures_are_printed_as_error_lines_after_the_table() {
    let builder = project(Failing::Status(404), true);

    let output = run(builder, MockTui::select_all(), APPLY).await;

    assert_eq!(output.failures.len(), 1, "{:?}", output.failures);
    let at = output
      .log
      .iter()
      .position(|line| *line == output.failures[0])
      .unwrap_or_else(|| panic!("the failure was not printed: {:?}", output.log));
    assert!(
      output.log[..at]
        .iter()
        .any(|(level, line)| *level == Level::Info && line.contains("react")),
      "the table should come first: {:?}",
      output.log
    );
    assert_eq!(output.log.iter().filter(|line| **line == output.failures[0]).count(), 1);
  }

  #[tokio::test]
  async fn failures_are_printed_when_nothing_is_outdated() {
    let output = run(project(Failing::Status(500), false), MockTui::select_all(), APPLY).await;

    assert_eq!(output.failures.len(), 1, "{:?}", output.failures);
    assert!(output.log.contains(&output.failures[0]), "{:?}", output.log);
  }

  #[tokio::test]
  async fn a_cancelled_pick_prints_the_warnings_and_failures_before_returning() {
    let builder = project(Failing::Status(404), true).with_text_file(".npmrc", "_authToken=bare-token-4c8e\n");

    let output = run(builder, MockTui::cancel(), PICK).await;

    assert_eq!(verdict(&output.result), "cancelled");
    assert_eq!(output.warnings.len(), 1, "{:?}", output.warnings);
    assert_eq!(output.failures.len(), 1, "{:?}", output.failures);
    assert_eq!(output.log[..1], output.warnings[..]);
    assert!(output.log.contains(&output.failures[0]), "{:?}", output.log);
  }
}

/// Which `minimumReleaseAge` `update` applies, from the rcfile, `pnpm-workspace.yaml` or the default of one day
mod effective_release_age {
  use {
    super::{pnpm_workspace_path, published},
    crate::test::builder::TestBuilder,
    serde_json::{Value, json},
    std::collections::HashMap,
  };

  /// `foo` is on 1.0.0 and has 1.0.1, which was published `minutes_ago`
  fn project(minutes_ago: u64) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
      .with_registry_times(
        "foo",
        HashMap::from([
          ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
          ("1.0.1".to_string(), published(minutes_ago)),
        ]),
      )
  }

  const TWO_HOURS: u64 = 120;
  const TEN_MINUTES: u64 = 10;

  /// Whether 1.0.1 survived the release age filter
  async fn offers_new_version(builder: TestBuilder) -> bool {
    let (_, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    updates.updates_by_internal_name["foo"].iter().any(|s| s.get_raw() == "1.0.1")
  }

  fn pnpm_workspace(value: Value) -> String {
    format!("minimumReleaseAge: {value}\n")
  }

  #[tokio::test]
  async fn an_enormous_rcfile_age_filters_every_timed_version() {
    let builder = project(2 * 24 * 60).with_config(json!({"minimumReleaseAge": 18446744073709551615u64}));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_enormous_pnpm_workspace_age_filters_every_timed_version() {
    let builder = project(2 * 24 * 60)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_workspace(json!(18446744073709551615u64)));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn pnpm_workspace_value_applies_when_the_rcfile_has_none() {
    let kept = project(TWO_HOURS)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_workspace(json!(60)));
    assert!(offers_new_version(kept).await, "120 minutes old passes a 60 minute age");

    let filtered = project(TEN_MINUTES)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_workspace(json!(60)));
    assert!(!offers_new_version(filtered).await, "10 minutes old fails a 60 minute age");
  }

  #[tokio::test]
  async fn rcfile_zero_beats_the_pnpm_workspace_value() {
    let builder = project(TEN_MINUTES)
      .with_config(json!({"minimumReleaseAge": 0}))
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_workspace(json!(60)));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn rcfile_value_beats_the_pnpm_workspace_value() {
    let builder = project(TWO_HOURS)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_workspace(json!(1440)));
    assert!(
      offers_new_version(builder).await,
      "the rcfile's 60 minutes applies, not pnpm's 1440"
    );
  }

  #[tokio::test]
  async fn a_pnpm_workspace_value_which_is_not_a_whole_number_of_minutes_fails_update() {
    for value in ["\"60\"", "-60", "60.5", "true", "[1]", "1e3"] {
      let builder = project(TWO_HOURS)
        .with_pnpm_package_manager()
        .with_text_file("pnpm-workspace.yaml", &format!("minimumReleaseAge: {value}\n"));
      let Err(error) = builder.try_run_with_updates().await else {
        panic!("{value}: update should fail");
      };
      let message = error.to_string();
      assert!(message.contains("Invalid minimumReleaseAge in"), "{value}: {message}");
      assert!(message.contains(&pnpm_workspace_path()), "{value}: {message}");
      assert!(
        message.contains("must be a whole number of minutes, 0 or more"),
        "{value}: {message}"
      );
      assert!(!message.contains("Failed to parse"), "{value}: {message}");
    }
  }

  #[tokio::test]
  async fn an_invalid_pnpm_workspace_value_is_ignored_when_the_rcfile_sets_the_age() {
    let builder = project(TWO_HOURS)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "minimumReleaseAge: abc\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn a_null_pnpm_workspace_value_is_treated_as_absent() {
    let builder = project(TWO_HOURS)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "minimumReleaseAge: null\n");
    assert!(!offers_new_version(builder).await, "falls back to 1440");
  }

  #[tokio::test]
  async fn pnpm_without_a_release_age_uses_one_day() {
    let builder = project(TWO_HOURS)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "packages:\n  - 'packages/*'\n");
    assert!(!offers_new_version(builder).await);
  }

  const POLICY_ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [minimumReleaseAge]\n";

  fn included(root: &str, path: &str, contents: &str) -> TestBuilder {
    project(TWO_HOURS)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", root)
      .with_text_file(path, contents)
  }

  #[tokio::test]
  async fn an_included_file_which_owns_the_age_sets_it() {
    let kept = included(
      "include:\n  ./age.yaml: [minimumReleaseAge]\n",
      "age.yaml",
      "minimumReleaseAge: 60\n",
    );
    assert!(offers_new_version(kept).await, "120 minutes old passes a 60 minute age");

    let filtered = project(TEN_MINUTES)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "include:\n  ./age.yaml: [minimumReleaseAge]\n")
      .with_text_file("age.yaml", "minimumReleaseAge: 60\n");
    assert!(!offers_new_version(filtered).await, "10 minutes old fails a 60 minute age");
  }

  #[tokio::test]
  async fn an_installed_config_dependency_which_owns_the_age_sets_it() {
    let builder = project(TWO_HOURS)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", POLICY_ROOT)
      .with_config_dependency("@acme/policy", "minimumReleaseAge: 60\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_included_file_which_owns_the_exclude_list_exempts_its_packages() {
    let builder = project(TEN_MINUTES)
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "include:\n  ./age.yaml: [minimumReleaseAgeExclude]\n")
      .with_text_file("age.yaml", "minimumReleaseAgeExclude:\n  - foo\n");
    assert!(offers_new_version(builder).await, "foo is exempt from the default age");
  }

  #[tokio::test]
  async fn an_invalid_age_in_an_included_file_fails_update_naming_that_file() {
    let builder = included(
      "include:\n  ./config/age.yaml: [minimumReleaseAge]\n",
      "config/age.yaml",
      "minimumReleaseAge: abc\n",
    );
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    let message = error.to_string();
    let file = TestBuilder::root().join("config").join("age.yaml").display().to_string();
    assert!(message.contains("Invalid minimumReleaseAge in"), "{message}");
    assert!(message.contains(&file), "{message}");
  }

  #[tokio::test]
  async fn an_invalid_age_error_escapes_control_characters_in_the_file_name() {
    let builder = included(
      "include:\n  \"./x\\ePWNED\\a.yaml\": [minimumReleaseAge]\n",
      "x\u{1b}PWNED\u{7}.yaml",
      "minimumReleaseAge: soon\n",
    );
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    let message = error.to_string();
    assert!(!message.contains('\u{1b}') && !message.contains('\u{7}'), "{message:?}");
    assert!(message.contains("x\\u{1b}PWNED\\u{7}.yaml"), "{message:?}");
  }

  #[tokio::test]
  async fn the_rcfile_age_beats_an_included_owner() {
    let builder = included(
      "include:\n  ./age.yaml: [minimumReleaseAge]\n",
      "age.yaml",
      "minimumReleaseAge: 1440\n",
    )
    .with_config(json!({"minimumReleaseAge": 60}));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn no_release_age_anywhere_uses_one_day() {
    assert!(!offers_new_version(project(TWO_HOURS)).await);
    let old = project(60 * 48);
    assert!(offers_new_version(old).await, "two days old passes the default");
  }
}

/// What `update` says about registries which send no publish times, so `minimumReleaseAge` cannot be applied
mod untimed_host_lines {
  use {
    crate::{
      commands::update::{self, render_untimed_hosts},
      context::Context,
      errors::SyncpackError,
      test::{builder::TestBuilder, log_capture::capture, mock_disk::MockDiskIo, mock_tui::MockTui},
    },
    log::Level,
    serde_json::json,
    std::collections::BTreeSet,
  };

  /// The bare token is a config warning, which the lines must follow
  const ACME_NPMRC: &str = "@acme:registry=https://acme.example:8443/npm/\n_authToken=bare-token-4c8e\n";
  const ACME_HOST: &str = "acme.example:8443";
  const NPM_HOST: &str = "registry.npmjs.org";

  fn warning(host: &str) -> (Level, String) {
    (
      Level::Warn,
      format!("minimumReleaseAge is not enforced for packages from {host}: it sends no publish times"),
    )
  }

  #[test]
  fn control_characters_in_a_host_are_replaced() {
    let hosts = BTreeSet::from(["evil\u{1b}[31m.example\r\n\u{9b}".to_string()]);

    assert_eq!(render_untimed_hosts(&hosts), vec![warning("evil?[31m.example???")]);
  }

  /// `react` is outdated when `react_versions` has a newer one, and `@acme/ui` comes from `ACME_HOST`
  fn project(react_versions: &[&str]) -> TestBuilder {
    TestBuilder::new()
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_package(json!({
        "name": "a",
        "version": "1.0.0",
        "dependencies": {"react": "^1.0.0", "@acme/ui": "^1.0.0"}
      }))
      .with_registry_updates(json!({"react": react_versions, "@acme/ui": ["1.0.0"]}))
      .with_text_file(".npmrc", ACME_NPMRC)
  }

  /// What `update::run` returns and logs, in order
  async fn run(
    builder: TestBuilder,
    tui: MockTui,
    check: bool,
    interactive: bool,
  ) -> (Result<Context, SyncpackError>, Vec<(Level, String)>) {
    let (mut ctx, updates) = builder.run_with_updates().await;
    ctx.config.cli.check = check;
    ctx.config.cli.interactive = interactive;
    ctx.config.cli.dry_run = true;
    let updates = updates.expect("update fetches updates");
    capture(|| update::run(ctx, updates, &MockDiskIo::new(), &tui))
  }

  #[tokio::test]
  async fn the_lines_are_printed_once_straight_after_the_config_warning_whatever_the_mode() {
    // (label, tui, check, interactive, expected outcome)
    let rows = [
      ("apply", MockTui::select_all(), false, false, "ok"),
      ("check", MockTui::select_all(), true, false, "issues found"),
      ("cancelled pick", MockTui::cancel(), false, true, "cancelled"),
    ];
    for (label, tui, check, interactive, expected) in rows {
      let (result, log) = run(project(&["1.0.0", "1.0.1"]), tui, check, interactive).await;

      let outcome = match &result {
        Ok(_) => "ok",
        Err(SyncpackError::IssuesFound) => "issues found",
        Err(SyncpackError::Cancelled) => "cancelled",
        Err(_) => "another error",
      };
      assert_eq!(outcome, expected, "{label}");
      assert_eq!(log[1..3], [warning(ACME_HOST), warning(NPM_HOST)], "{label}: {log:?}");
      assert_eq!(log.iter().filter(|(level, _)| *level == Level::Warn).count(), 3, "{label}: {log:?}");
    }
  }

  #[tokio::test]
  async fn the_lines_are_not_an_issue_so_check_passes_when_nothing_is_outdated() {
    let (result, log) = run(project(&["1.0.0"]), MockTui::select_all(), true, false).await;

    assert!(result.is_ok(), "{:?}", result.err());
    assert!(log.contains(&warning(NPM_HOST)), "{log:?}");
  }
}

mod release_age_exclude {
  use {
    super::{pnpm_workspace_path, published},
    crate::test::builder::TestBuilder,
    serde_json::{Value, json},
    std::collections::HashMap,
  };

  fn recent_times() -> HashMap<String, String> {
    HashMap::from([
      ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
      ("1.0.1".to_string(), published(10)),
      ("1.0.2".to_string(), published(10)),
    ])
  }

  /// `name` is a dependency of `a` on 1.0.0 and has 1.0.1 and 1.0.2, both published ten minutes ago
  fn project_of(name: &str, specifier: &str) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {name: specifier}}))
      .with_registry_updates(json!({name: ["1.0.0", "1.0.1", "1.0.2"]}))
      .with_registry_times(name, recent_times())
  }

  fn project() -> TestBuilder {
    project_of("foo", "^1.0.0")
  }

  /// The versions of `name` which survived the release age filter
  async fn offered(builder: TestBuilder, name: &str) -> Vec<String> {
    let (_, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    let mut offered: Vec<String> = updates.updates_by_internal_name[name]
      .iter()
      .map(|s| s.get_raw().to_string())
      .filter(|raw| raw != "1.0.0")
      .collect();
    offered.sort();
    offered
  }

  fn versions(list: &[&str]) -> Vec<String> {
    list.iter().map(|v| v.to_string()).collect()
  }

  fn exclude(entries: Value) -> Value {
    json!({"minimumReleaseAgeExclude": entries})
  }

  fn pnpm_exclude(entries: &str) -> String {
    format!("minimumReleaseAgeExclude:\n{entries}")
  }

  async fn failure_message(builder: TestBuilder) -> String {
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    let message = error.to_string();
    assert!(!message.contains("not recognised"), "the key must be known: {message}");
    message
  }

  #[tokio::test]
  async fn without_an_exclude_recent_versions_are_filtered() {
    assert_eq!(offered(project(), "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn an_excluded_name_skips_the_age_filter() {
    let builder = project().with_config(exclude(json!(["foo"])));
    assert_eq!(offered(builder, "foo").await, versions(&["1.0.1", "1.0.2"]));
  }

  #[tokio::test]
  async fn a_name_which_is_not_excluded_stays_filtered() {
    let builder = project().with_config(exclude(json!(["bar"])));
    assert_eq!(offered(builder, "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn an_exact_version_exempts_only_that_version() {
    let builder = project().with_config(exclude(json!(["foo@1.0.1"])));
    assert_eq!(offered(builder, "foo").await, versions(&["1.0.1"]));
  }

  #[tokio::test]
  async fn an_alias_is_matched_by_the_package_it_is_requested_as() {
    let by_real_name = project_of("foo", "npm:@jsr/real@^1.0.0").with_config(exclude(json!(["@jsr/real"])));
    assert_eq!(offered(by_real_name, "foo").await, versions(&["1.0.1", "1.0.2"]));

    let by_alias = project_of("foo", "npm:@jsr/real@^1.0.0").with_config(exclude(json!(["foo"])));
    assert_eq!(offered(by_alias, "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn pnpm_workspace_list_applies_when_the_rcfile_has_none() {
    let builder = project()
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_exclude("  - foo\n"));
    assert_eq!(offered(builder, "foo").await, versions(&["1.0.1", "1.0.2"]));
  }

  #[tokio::test]
  async fn an_empty_rcfile_list_overrides_the_pnpm_workspace_list() {
    let builder = project()
      .with_config(exclude(json!([])))
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_exclude("  - foo\n"));
    assert_eq!(offered(builder, "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn a_non_empty_rcfile_list_replaces_the_pnpm_workspace_list() {
    let builder = project()
      .with_config(exclude(json!(["bar"])))
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_exclude("  - foo\n"));
    assert_eq!(offered(builder, "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn an_invalid_rcfile_entry_fails_update_naming_the_rcfile_and_key() {
    let message = failure_message(project().with_config(exclude(json!(["["])))).await;
    assert!(message.contains("Invalid minimumReleaseAgeExclude in rcfile"), "{message}");
    assert!(!message.contains("Failed to parse"), "{message}");
  }

  #[tokio::test]
  async fn an_invalid_pnpm_workspace_entry_fails_update_naming_the_file_and_key() {
    let builder = project()
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", &pnpm_exclude("  - '['\n"));
    let message = failure_message(builder).await;
    assert!(message.contains("minimumReleaseAgeExclude"), "{message}");
    assert!(message.contains(&pnpm_workspace_path()), "{message}");
    assert!(!message.contains("Failed to parse"), "{message}");
  }

  #[tokio::test]
  async fn a_null_pnpm_workspace_exclude_is_treated_as_absent() {
    let builder = project()
      .with_pnpm_package_manager()
      .with_text_file("pnpm-workspace.yaml", "minimumReleaseAgeExclude:\n  # - foo\n");
    assert_eq!(offered(builder, "foo").await, versions(&[]));
  }

  #[tokio::test]
  async fn a_pnpm_workspace_exclude_which_is_not_a_list_of_strings_fails_update() {
    for yaml in [
      "minimumReleaseAgeExclude: foo\n",
      "minimumReleaseAgeExclude:\n  - 1\n",
      "minimumReleaseAgeExclude:\n  key: value\n",
    ] {
      let builder = project().with_pnpm_package_manager().with_text_file("pnpm-workspace.yaml", yaml);
      let message = failure_message(builder).await;
      assert!(message.contains("minimumReleaseAgeExclude"), "{yaml:?}: {message}");
      assert!(message.contains(&pnpm_workspace_path()), "{yaml:?}: {message}");
      assert!(message.contains("must be a list of strings"), "{yaml:?}: {message}");
    }
  }
}

/// Only `update` asks the registry, so only `update` fails on a release age setting it cannot use
mod invalid_release_age_outside_update {
  use {crate::test::builder::TestBuilder, serde_json::json};

  /// `foo` has an update, so a registry client exists for every command
  fn project(subcommand: &str) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
      .with_subcommand(subcommand)
  }

  fn invalid_settings(subcommand: &str) -> Vec<(&'static str, TestBuilder)> {
    let pnpm = || project(subcommand).with_pnpm_package_manager();
    vec![
      ("pnpm age", pnpm().with_text_file("pnpm-workspace.yaml", "minimumReleaseAge: abc\n")),
      (
        "pnpm exclude",
        pnpm().with_text_file("pnpm-workspace.yaml", "minimumReleaseAgeExclude:\n  - '['\n"),
      ),
      (
        "rcfile exclude",
        project(subcommand).with_config(json!({"minimumReleaseAgeExclude": ["["]})),
      ),
      (
        "npmrc age",
        project(subcommand)
          .with_npm_package_manager()
          .with_text_file(".npmrc", "min-release-age=abc\n"),
      ),
      (
        "npmrc exclude",
        project(subcommand)
          .with_npm_package_manager()
          .with_text_file(".npmrc", "min-release-age-exclude[]=[\n"),
      ),
      (
        "yarnrc age",
        project(subcommand)
          .with_yarn_package_manager()
          .with_text_file(".yarnrc.yml", "npmMinimalAgeGate: abc\n"),
      ),
      (
        "bunfig age",
        project(subcommand)
          .with_bun_package_manager()
          .with_text_file("bunfig.toml", "[install]\nminimumReleaseAge = \"abc\"\n"),
      ),
    ]
  }

  #[tokio::test]
  async fn commands_which_do_not_ask_the_registry_ignore_an_invalid_release_age_setting() {
    for subcommand in ["lint", "fix", "format", "list", "json"] {
      for (label, builder) in invalid_settings(subcommand) {
        let run = builder.run_command().await;
        if let Err(error) = run.result {
          panic!("{subcommand} with an invalid {label} should not fail: {error}");
        }
      }
    }
  }

  #[tokio::test]
  async fn update_fails_on_every_one_of_those_settings() {
    for (label, builder) in invalid_settings("update") {
      assert!(
        builder.try_run_with_updates().await.is_err(),
        "update with an invalid {label} should fail"
      );
    }
  }
}

/// `min-release-age` and `min-release-age-exclude` in the user and project `.npmrc`, read when the package manager is npm
mod npmrc_release_age {
  use {
    super::{home_dir, home_file, published},
    crate::{env::Env, test::builder::TestBuilder},
    serde_json::json,
    std::collections::HashMap,
  };

  /// `foo` is on 1.0.0 and has 1.0.1, which was published `minutes_ago`; the package manager is npm
  fn project(minutes_ago: u64) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
      .with_registry_times(
        "foo",
        HashMap::from([
          ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
          ("1.0.1".to_string(), published(minutes_ago)),
        ]),
      )
      .with_npm_package_manager()
  }

  fn with_user_npmrc(builder: TestBuilder, contents: &str) -> TestBuilder {
    builder
      .with_env(Env::from_pairs("linux", [("HOME", home_dir())]))
      .with_text_file(home_file(".npmrc"), contents)
  }

  async fn offers_new_version(builder: TestBuilder) -> bool {
    let (_, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    updates.updates_by_internal_name["foo"].iter().any(|s| s.get_raw() == "1.0.1")
  }

  async fn failure_message(builder: TestBuilder) -> String {
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    error.to_string()
  }

  /// About three minutes
  const SHORT: &str = "min-release-age=0.0014\n";

  #[tokio::test]
  async fn project_npmrc_age_is_applied() {
    assert!(offers_new_version(project(10).with_text_file(".npmrc", SHORT)).await);
    let long = project(10).with_text_file(".npmrc", "min-release-age=1\n");
    assert!(!offers_new_version(long).await);
  }

  #[tokio::test]
  async fn user_npmrc_age_is_applied() {
    assert!(offers_new_version(with_user_npmrc(project(10), SHORT)).await);
  }

  #[tokio::test]
  async fn project_npmrc_age_beats_the_user_npmrc_age() {
    let builder = with_user_npmrc(project(120), "min-release-age=1\n").with_text_file(".npmrc", SHORT);
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn rcfile_age_beats_the_npmrc_age() {
    let builder = project(120)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file(".npmrc", "min-release-age=1\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_empty_npmrc_exclude_entry_is_skipped_without_exempting_anything() {
    let builder = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=\n");
    assert!(!offers_new_version(builder).await);
    let with_named = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=\nmin-release-age-exclude[]=foo\n");
    assert!(offers_new_version(with_named).await);
  }

  #[tokio::test]
  async fn only_npm_reads_the_npmrc_release_age() {
    let npmrc = "min-release-age=0\n";
    assert!(offers_new_version(project(10).with_text_file(".npmrc", npmrc)).await);
    let others = [
      project(10).with_unknown_package_manager(),
      project(10).with_bun_package_manager(),
      project(10).with_yarn_package_manager(),
      project(10).with_pnpm_package_manager(),
    ];
    for builder in others {
      assert!(!offers_new_version(builder.with_text_file(".npmrc", npmrc)).await);
    }
    let unknown = with_user_npmrc(project(10).with_unknown_package_manager(), npmrc);
    assert!(!offers_new_version(unknown).await);
  }

  #[tokio::test]
  async fn only_npm_reads_the_npmrc_exclude_list() {
    let npmrc = "min-release-age-exclude[]=foo\n";
    assert!(offers_new_version(project(10).with_text_file(".npmrc", npmrc)).await);
    let others = [
      project(10).with_unknown_package_manager(),
      project(10).with_bun_package_manager(),
      project(10).with_yarn_package_manager(),
    ];
    for builder in others {
      assert!(!offers_new_version(builder.with_text_file(".npmrc", npmrc)).await);
    }
    let unknown = with_user_npmrc(project(10).with_unknown_package_manager(), npmrc);
    assert!(!offers_new_version(unknown).await);
  }

  #[tokio::test]
  async fn a_project_exclude_list_exempts_the_named_package() {
    let builder = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=foo\n");
    assert!(offers_new_version(builder).await);
    let other = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=bar\nmin-release-age-exclude[]=baz\n");
    assert!(!offers_new_version(other).await);
    let second = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=bar\nmin-release-age-exclude[]=foo\n");
    assert!(offers_new_version(second).await);
  }

  #[tokio::test]
  async fn a_plain_exclude_key_names_one_package() {
    let builder = project(10).with_text_file(".npmrc", "min-release-age-exclude=foo\n");
    assert!(offers_new_version(builder).await);
    let other = project(10).with_text_file(".npmrc", "min-release-age-exclude=bar\n");
    assert!(!offers_new_version(other).await);
  }

  #[tokio::test]
  async fn the_user_npmrc_is_read_from_npm_config_userconfig() {
    let with_env = |builder: TestBuilder| {
      builder.with_env(Env::from_pairs(
        "linux",
        [("HOME", home_dir()), ("NPM_CONFIG_USERCONFIG", "elsewhere.npmrc")],
      ))
    };
    let age = with_env(project(10)).with_text_file("elsewhere.npmrc", SHORT);
    assert!(offers_new_version(age).await, "age");
    let exclude = with_env(project(10)).with_text_file("elsewhere.npmrc", "min-release-age-exclude[]=foo\n");
    assert!(offers_new_version(exclude).await, "exclude");
    let decoy = with_env(project(10)).with_text_file(home_file(".npmrc"), "min-release-age=0\n");
    assert!(!offers_new_version(decoy).await, "the home .npmrc is not read");
  }

  #[tokio::test]
  async fn a_user_exclude_list_applies_when_the_project_has_none() {
    let builder = with_user_npmrc(project(10), "min-release-age-exclude[]=foo\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn a_project_exclude_list_replaces_the_user_list() {
    let builder =
      with_user_npmrc(project(10), "min-release-age-exclude[]=foo\n").with_text_file(".npmrc", "min-release-age-exclude[]=bar\n");
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_exclude_list_and_an_age_are_resolved_independently() {
    let builder = project(10)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file(".npmrc", "min-release-age-exclude[]=foo\n");
    assert!(offers_new_version(builder).await, "rcfile age, npmrc exclude");
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": []}))
      .with_text_file(".npmrc", "min-release-age-exclude[]=foo\n");
    assert!(!offers_new_version(builder).await, "rcfile exclude replaces the npmrc list");
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": []}))
      .with_text_file(".npmrc", "min-release-age=0.0014\n");
    assert!(offers_new_version(builder).await, "rcfile exclude leaves the npmrc age alone");
  }

  #[tokio::test]
  async fn an_invalid_npmrc_age_fails_update_naming_the_file_and_key() {
    for value in ["abc", "-1", "", "Infinity", "0x10", "1e30"] {
      let builder = project(10).with_text_file(".npmrc", &format!("min-release-age={value}\n"));
      let message = failure_message(builder).await;
      assert!(message.contains("Invalid min-release-age in"), "{value:?}: {message}");
      assert!(message.contains(".npmrc"), "{value:?}: {message}");
      assert!(!message.contains("Failed to parse"), "{value:?}: {message}");
    }
  }

  #[tokio::test]
  async fn an_invalid_user_npmrc_age_names_the_user_file() {
    let message = failure_message(with_user_npmrc(project(10), "min-release-age=abc\n")).await;
    assert!(message.contains(&home_file(".npmrc")), "{message}");
  }

  #[tokio::test]
  async fn an_invalid_npmrc_age_is_ignored_when_the_rcfile_sets_the_age() {
    let builder = project(120)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file(".npmrc", "min-release-age=abc\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_invalid_npmrc_exclude_entry_fails_update_naming_the_key() {
    let builder = project(10).with_text_file(".npmrc", "min-release-age-exclude[]=[\n");
    let message = failure_message(builder).await;
    assert!(message.contains("Invalid min-release-age-exclude in"), "{message}");
    assert!(message.contains(".npmrc"), "{message}");
    assert!(!message.contains("Failed to parse"), "{message}");
  }

  #[tokio::test]
  async fn an_invalid_npmrc_exclude_is_ignored_when_the_rcfile_sets_the_list() {
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": ["foo"]}))
      .with_text_file(".npmrc", "min-release-age-exclude[]=[\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn env_vars_are_not_expanded_in_the_project_npmrc_age() {
    let builder = project(10)
      .with_env(Env::from_pairs("linux", [("DAYS", "0.0014")]))
      .with_text_file(".npmrc", "min-release-age=${DAYS}\n");
    let message = failure_message(builder).await;
    assert!(message.contains("Invalid min-release-age in"), "{message}");
  }

  #[tokio::test]
  async fn env_vars_are_not_expanded_in_the_project_npmrc_exclude_list() {
    let builder = project(10)
      .with_env(Env::from_pairs("linux", [("PKG", "foo")]))
      .with_text_file(".npmrc", "min-release-age-exclude[]=${PKG}\n");
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn env_vars_are_expanded_in_the_user_npmrc_exclude_list() {
    let builder = project(10)
      .with_env(Env::from_pairs("linux", [("HOME", home_dir()), ("PKG", "foo")]))
      .with_text_file(home_file(".npmrc"), "min-release-age-exclude[]=${PKG}\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn env_vars_are_expanded_in_the_user_npmrc_age() {
    let builder = project(10)
      .with_env(Env::from_pairs("linux", [("HOME", home_dir()), ("DAYS", "0.0014")]))
      .with_text_file(home_file(".npmrc"), "min-release-age=${DAYS}\n");
    assert!(offers_new_version(builder).await);
  }
}

mod yarnrc_release_age {
  use {
    super::{home_dir, home_file, published},
    crate::{env::Env, test::builder::TestBuilder},
    serde_json::json,
    std::collections::HashMap,
  };

  const NO_SETTINGS: &str = "nodeLinker: node-modules\n";

  /// `foo` is on 1.0.0 and has 1.0.1, which was published `minutes_ago`; the package manager is Yarn Berry
  fn project(minutes_ago: u64, project_yarnrc: &str) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
      .with_registry_times(
        "foo",
        HashMap::from([
          ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
          ("1.0.1".to_string(), published(minutes_ago)),
        ]),
      )
      .with_yarn_package_manager()
      .with_text_file(".yarnrc.yml", project_yarnrc)
  }

  fn with_home_yarnrc(builder: TestBuilder, contents: &str) -> TestBuilder {
    builder
      .with_env(Env::from_pairs("linux", [("HOME", home_dir())]))
      .with_text_file(home_file(".yarnrc.yml"), contents)
  }

  fn with_ancestor_yarnrc(builder: TestBuilder, contents: &str) -> TestBuilder {
    let ancestor = TestBuilder::root().parent().expect("root has a parent").join(".yarnrc.yml");
    builder.with_text_file(ancestor, contents)
  }

  async fn offers_new_version(builder: TestBuilder) -> bool {
    let (_, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    updates.updates_by_internal_name["foo"].iter().any(|s| s.get_raw() == "1.0.1")
  }

  async fn failure_message(builder: TestBuilder) -> String {
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    error.to_string()
  }

  #[tokio::test]
  async fn durations_use_yarns_units_and_default_to_minutes() {
    // The new version is ten minutes old
    for (gate, offered) in [("3m", true), ("5", true), ("20", false), ("\"20\"", false), ("1d", false)] {
      let builder = project(10, &format!("npmMinimalAgeGate: {gate}\n"));
      assert_eq!(offers_new_version(builder).await, offered, "{gate}");
    }
  }

  #[tokio::test]
  async fn the_default_age_applies_without_a_yarn_setting() {
    assert!(!offers_new_version(project(10, NO_SETTINGS)).await);
  }

  #[tokio::test]
  async fn the_home_yarnrc_age_applies_on_its_own() {
    let builder = with_home_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: 3m\n");
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn the_project_yarnrc_age_beats_the_home_yarnrc_age() {
    let builder = with_home_yarnrc(project(10, "npmMinimalAgeGate: 3m\n"), "npmMinimalAgeGate: 1d\n");
    assert!(offers_new_version(builder).await);
    let builder = with_home_yarnrc(project(10, "npmMinimalAgeGate: 1d\n"), "npmMinimalAgeGate: 3m\n");
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_ancestor_yarnrc_age_beats_the_home_yarnrc_age() {
    let builder = with_ancestor_yarnrc(
      with_home_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: 1d\n"),
      "npmMinimalAgeGate: 3m\n",
    );
    assert!(offers_new_version(builder).await);
    let builder = with_ancestor_yarnrc(
      with_home_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: 3m\n"),
      "npmMinimalAgeGate: 1d\n",
    );
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn the_project_yarnrc_age_beats_an_ancestor_yarnrc_age() {
    let builder = with_ancestor_yarnrc(project(10, "npmMinimalAgeGate: 3m\n"), "npmMinimalAgeGate: 1d\n");
    assert!(offers_new_version(builder).await);
    let builder = with_ancestor_yarnrc(project(10, "npmMinimalAgeGate: 1d\n"), "npmMinimalAgeGate: 3m\n");
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn rcfile_age_beats_the_yarnrc_age() {
    let builder = project(120, "npmMinimalAgeGate: 1d\n").with_config(json!({"minimumReleaseAge": 60}));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn preapproved_packages_exempt_the_named_package() {
    let builder = project(10, "npmPreapprovedPackages:\n  - foo\n");
    assert!(offers_new_version(builder).await);
    let other = project(10, "npmPreapprovedPackages:\n  - bar\n  - baz\n");
    assert!(!offers_new_version(other).await);
  }

  #[tokio::test]
  async fn preapproved_packages_can_name_versions_and_globs() {
    assert!(offers_new_version(project(10, "npmPreapprovedPackages:\n  - foo@^1.0.0\n")).await);
    assert!(offers_new_version(project(10, "npmPreapprovedPackages:\n  - foo@1.0.1\n")).await);
    assert!(!offers_new_version(project(10, "npmPreapprovedPackages:\n  - foo@^2.0.0\n")).await);
    assert!(offers_new_version(project(10, "npmPreapprovedPackages:\n  - f*\n")).await);
    assert!(!offers_new_version(project(10, "npmPreapprovedPackages:\n  - b*\n")).await);
  }

  #[tokio::test]
  async fn preapproved_packages_are_merged_across_yarnrc_files() {
    let builder = with_home_yarnrc(
      project(10, "npmPreapprovedPackages:\n  - bar\n"),
      "npmPreapprovedPackages:\n  - foo\n",
    );
    assert!(offers_new_version(builder).await, "home entry survives a project list");
    let builder = with_home_yarnrc(
      project(10, "npmPreapprovedPackages:\n  - foo\n"),
      "npmPreapprovedPackages:\n  - bar\n",
    );
    assert!(offers_new_version(builder).await, "project entry joins the home list");
    let builder = with_ancestor_yarnrc(
      with_home_yarnrc(
        project(10, "npmPreapprovedPackages:\n  - bar\n"),
        "npmPreapprovedPackages:\n  - baz\n",
      ),
      "npmPreapprovedPackages:\n  - foo\n",
    );
    assert!(offers_new_version(builder).await, "ancestor entry joins the others");
  }

  #[tokio::test]
  async fn an_empty_preapproved_list_contributes_nothing() {
    let builder = with_home_yarnrc(project(10, "npmPreapprovedPackages: []\n"), "npmPreapprovedPackages:\n  - foo\n");
    assert!(offers_new_version(builder).await);
    assert!(!offers_new_version(project(10, "npmPreapprovedPackages: []\n")).await);
  }

  #[tokio::test]
  async fn rcfile_exclude_list_replaces_the_yarnrc_list() {
    let builder = project(10, "npmPreapprovedPackages:\n  - foo\n").with_config(json!({"minimumReleaseAgeExclude": []}));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn the_yarnrc_age_and_list_are_resolved_independently() {
    let builder = project(10, "npmMinimalAgeGate: 3m\n").with_config(json!({"minimumReleaseAgeExclude": ["bar"]}));
    assert!(offers_new_version(builder).await, "rcfile list, yarnrc age");
    let builder = project(10, "npmPreapprovedPackages:\n  - foo\n").with_config(json!({"minimumReleaseAge": 60}));
    assert!(offers_new_version(builder).await, "rcfile age, yarnrc list");
  }

  #[tokio::test]
  async fn an_invalid_duration_fails_update_naming_the_key_and_file() {
    for value in ["abc"] {
      let message = failure_message(project(10, &format!("npmMinimalAgeGate: {value}\n"))).await;
      assert!(message.contains("npmMinimalAgeGate"), "{value}: {message}");
      assert!(message.contains(".yarnrc.yml"), "{value}: {message}");
    }
  }

  #[tokio::test]
  async fn an_invalid_home_duration_names_the_home_file() {
    let message = failure_message(with_home_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: abc\n")).await;
    assert!(message.contains("Invalid npmMinimalAgeGate in"), "{message}");
    assert!(message.contains(&home_file(".yarnrc.yml")), "{message}");
  }

  #[tokio::test]
  async fn a_null_duration_fails_update() {
    let message = failure_message(project(10, "npmMinimalAgeGate:\n")).await;
    assert!(message.contains("npmMinimalAgeGate"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn an_invalid_duration_is_ignored_when_the_rcfile_sets_the_age() {
    let builder = project(120, "npmMinimalAgeGate: abc\n").with_config(json!({"minimumReleaseAge": 60}));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_npm_protocol_preapproved_entry_fails_update_naming_the_key() {
    let message = failure_message(project(10, "npmPreapprovedPackages:\n  - foo@npm:^1.0.0\n")).await;
    assert!(message.contains("Invalid npmPreapprovedPackages in"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn a_scalar_preapproved_value_fails_update_naming_the_key() {
    let message = failure_message(project(10, "npmPreapprovedPackages: foo\n")).await;
    assert!(message.contains("npmPreapprovedPackages"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn a_non_string_preapproved_element_fails_update_naming_the_key() {
    let message = failure_message(project(10, "npmPreapprovedPackages:\n  - foo\n  - [bar]\n")).await;
    assert!(message.contains("npmPreapprovedPackages"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn an_empty_preapproved_element_fails_update_naming_the_key() {
    let message = failure_message(project(10, "npmPreapprovedPackages:\n  -\n  - foo\n")).await;
    assert!(message.contains("Invalid npmPreapprovedPackages in"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn null_and_tilde_preapproved_elements_are_read_as_text() {
    assert!(offers_new_version(project(10, "npmPreapprovedPackages:\n  - null\n  - ~\n  - foo\n")).await);
  }

  #[tokio::test]
  async fn a_list_or_map_duration_fails_update_naming_the_key_and_file() {
    for value in ["[1d]", "{a: b}", "\n  - 1d"] {
      let message = failure_message(project(10, &format!("npmMinimalAgeGate: {value}\n"))).await;
      assert!(message.contains("Invalid npmMinimalAgeGate in"), "{value:?}: {message}");
      assert!(message.contains(".yarnrc.yml"), "{value:?}: {message}");
    }
  }

  #[tokio::test]
  async fn a_preapproved_entry_which_is_empty_once_expanded_is_skipped() {
    assert!(!offers_new_version(project(10, "npmPreapprovedPackages:\n  - \"\"\n")).await);
    assert!(offers_new_version(project(10, "npmPreapprovedPackages:\n  - \"\"\n  - foo\n")).await);
    let home = |entries: &str| {
      project(10, NO_SETTINGS)
        .with_env(Env::from_pairs("linux", [("HOME", home_dir()), ("EMPTY", ""), ("PKG", "foo")]))
        .with_text_file(home_file(".yarnrc.yml"), &format!("npmPreapprovedPackages:\n{entries}"))
    };
    assert!(!offers_new_version(home("  - ${EMPTY}\n")).await);
    assert!(offers_new_version(home("  - ${EMPTY}\n  - ${PKG}\n")).await);
  }

  #[tokio::test]
  async fn an_on_conflict_marker_fails_update_naming_the_key() {
    let yarnrc = "npmPreapprovedPackages:\n  onConflict: reset\n  value:\n    - foo\n";
    let message = failure_message(project(10, yarnrc)).await;
    assert!(message.contains("npmPreapprovedPackages"), "{message}");
    assert!(message.contains(".yarnrc.yml"), "{message}");
  }

  #[tokio::test]
  async fn a_variable_in_a_project_yarnrc_is_refused() {
    let builder = project(10, "npmMinimalAgeGate: ${GATE}\n").with_env(Env::from_pairs("linux", [("GATE", "3m")]));
    let message = failure_message(builder).await;
    assert!(message.contains("npmMinimalAgeGate"), "{message}");
    let builder = project(10, "npmPreapprovedPackages:\n  - ${PKG}\n").with_env(Env::from_pairs("linux", [("PKG", "foo")]));
    assert!(!failure_message(builder).await.is_empty());
  }

  #[tokio::test]
  async fn a_variable_in_an_ancestor_yarnrc_is_refused() {
    let builder =
      with_ancestor_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: ${GATE}\n").with_env(Env::from_pairs("linux", [("GATE", "3m")]));
    let message = failure_message(builder).await;
    assert!(message.contains("npmMinimalAgeGate"), "{message}");
  }

  #[tokio::test]
  async fn variables_are_expanded_in_the_home_yarnrc() {
    let builder = project(10, NO_SETTINGS)
      .with_env(Env::from_pairs("linux", [("HOME", home_dir()), ("GATE", "3m"), ("PKG", "foo")]))
      .with_text_file(home_file(".yarnrc.yml"), "npmMinimalAgeGate: ${GATE}\n");
    assert!(offers_new_version(builder).await, "age");
    let builder = project(10, NO_SETTINGS)
      .with_env(Env::from_pairs("linux", [("HOME", home_dir()), ("PKG", "foo")]))
      .with_text_file(home_file(".yarnrc.yml"), "npmPreapprovedPackages:\n  - ${PKG}\n");
    assert!(offers_new_version(builder).await, "list");
  }

  #[tokio::test]
  async fn an_unset_variable_in_the_home_yarnrc_fails_update() {
    let builder = with_home_yarnrc(project(10, NO_SETTINGS), "npmMinimalAgeGate: ${GATE}\n");
    let message = failure_message(builder).await;
    assert!(message.contains("npmMinimalAgeGate"), "{message}");
  }

  #[tokio::test]
  async fn yarn_environment_variables_are_not_read() {
    let builder = project(10, NO_SETTINGS).with_env(Env::from_pairs(
      "linux",
      [("YARN_NPM_MINIMAL_AGE_GATE", "0"), ("YARN_NPM_PREAPPROVED_PACKAGES", "foo")],
    ));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn scoped_ages_are_ignored() {
    let yarnrc = "npmScopes:\n  acme:\n    npmMinimalAgeGate: 0\n";
    assert!(!offers_new_version(project(10, yarnrc)).await);
  }

  #[tokio::test]
  async fn yarn_classic_reads_neither_yarnrc_nor_npmrc_release_age() {
    let classic = || {
      TestBuilder::new()
        .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
        .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
        .with_registry_times(
          "foo",
          HashMap::from([
            ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
            ("1.0.1".to_string(), published(10)),
          ]),
        )
        .with_yarn_package_manager()
        .with_text_file("yarn.lock", "# yarn lockfile v1\n\nfoo@^1.0.0:\n  version \"1.0.0\"\n")
    };
    let builder = with_home_yarnrc(classic(), "npmMinimalAgeGate: 0\nnpmPreapprovedPackages:\n  - foo\n");
    assert!(!offers_new_version(builder).await, "home yarnrc");
    let builder = classic().with_text_file(".npmrc", "min-release-age=0\nmin-release-age-exclude[]=foo\n");
    assert!(!offers_new_version(builder).await, ".npmrc");
  }
}

mod bunfig_release_age {
  use {
    super::{home_dir, home_file, published},
    crate::{env::Env, test::builder::TestBuilder},
    serde_json::json,
    std::collections::HashMap,
  };

  /// `foo` is on 1.0.0 and has 1.0.1, which was published `minutes_ago`; the package manager is Bun
  fn project(minutes_ago: u64) -> TestBuilder {
    TestBuilder::new()
      .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
      .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1", "1.0.2"]}))
      .with_registry_times(
        "foo",
        HashMap::from([
          ("1.0.0".to_string(), "2000-01-01T00:00:00Z".to_string()),
          ("1.0.1".to_string(), published(minutes_ago)),
          ("1.0.2".to_string(), published(minutes_ago)),
        ]),
      )
      .with_bun_package_manager()
  }

  fn age(value: &str) -> String {
    format!("[install]\nminimumReleaseAge = {value}\n")
  }

  fn excludes(value: &str) -> String {
    format!("[install]\nminimumReleaseAgeExcludes = {value}\n")
  }

  fn with_global(builder: TestBuilder, contents: &str) -> TestBuilder {
    builder
      .with_env(Env::from_pairs("linux", [("HOME", home_dir())]))
      .with_text_file(home_file(".bunfig.toml"), contents)
  }

  fn xdg_dir() -> String {
    std::path::Path::new(home_dir()).join("xdg").display().to_string()
  }

  async fn offered(builder: TestBuilder) -> Vec<String> {
    let (_, updates) = builder.run_with_updates().await;
    let updates = updates.expect("update fetches updates");
    let mut raws: Vec<String> = updates.updates_by_internal_name["foo"]
      .iter()
      .map(|s| s.get_raw().to_string())
      .filter(|raw| raw == "1.0.1" || raw == "1.0.2")
      .collect();
    raws.sort();
    raws
  }

  async fn offers_new_version(builder: TestBuilder) -> bool {
    offered(builder).await.iter().any(|raw| raw == "1.0.1")
  }

  async fn failure_message(builder: TestBuilder) -> String {
    let Err(error) = builder.try_run_with_updates().await else {
      panic!("update should fail");
    };
    error.to_string()
  }

  #[tokio::test]
  async fn project_numeric_age_is_applied_as_seconds() {
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &age("180"))).await);
    assert!(!offers_new_version(project(10).with_text_file("bunfig.toml", &age("86400"))).await);
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &age("180.5"))).await);
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &age("-0.0"))).await);
  }

  #[tokio::test]
  async fn project_duration_strings_are_applied() {
    let cases = [
      (10, "\"3 minutes\"", true),
      (120, "\"90m\"", true),
      (10, "\"90m\"", false),
      (10, "\"2 weeks\"", false),
      (10, "\"0s\"", true),
      (10, "\"180\"", true),
      (10, "\"86400\"", false),
    ];
    for (minutes_ago, value, expected) in cases {
      let builder = project(minutes_ago).with_text_file("bunfig.toml", &age(value));
      assert_eq!(offers_new_version(builder).await, expected, "{minutes_ago} minutes old, {value}");
    }
  }

  #[tokio::test]
  async fn global_age_is_applied() {
    assert!(offers_new_version(with_global(project(10), &age("180"))).await);
    assert!(!offers_new_version(with_global(project(10), &age("86400"))).await);
  }

  #[tokio::test]
  async fn project_age_beats_global_age() {
    let builder = with_global(project(10), &age("86400")).with_text_file("bunfig.toml", &age("180"));
    assert!(offers_new_version(builder).await);
    let builder = with_global(project(10), &age("180")).with_text_file("bunfig.toml", &age("86400"));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn project_zero_age_beats_global_duration() {
    let builder = with_global(project(10), &age("\"3d\"")).with_text_file("bunfig.toml", &age("0"));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn rcfile_age_beats_bunfig_age() {
    let builder = project(120)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file("bunfig.toml", &age("86400"));
    assert!(offers_new_version(builder).await);
    let builder = project(10)
      .with_config(json!({"minimumReleaseAge": 0}))
      .with_text_file("bunfig.toml", &age("86400"));
    assert!(offers_new_version(builder).await);
    let builder = with_global(project(120).with_config(json!({"minimumReleaseAge": 60})), &age("86400"));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn xdg_global_is_read_and_wins_over_home() {
    let xdg = std::path::Path::new(&xdg_dir()).join(".bunfig.toml");
    let builder = project(10)
      .with_env(Env::from_pairs(
        "linux",
        [("HOME", home_dir().to_string()), ("XDG_CONFIG_HOME", xdg_dir())],
      ))
      .with_text_file(&xdg, &age("180"))
      .with_text_file(home_file(".bunfig.toml"), &age("86400"));
    assert!(offers_new_version(builder).await);
    let builder = project(10)
      .with_env(Env::from_pairs(
        "linux",
        [("HOME", home_dir().to_string()), ("XDG_CONFIG_HOME", xdg_dir())],
      ))
      .with_text_file(&xdg, &age("86400"))
      .with_text_file(home_file(".bunfig.toml"), &age("180"));
    assert!(offered(builder).await.is_empty());
  }

  #[tokio::test]
  async fn an_excluded_name_is_exempt() {
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &excludes("[\"foo\"]"))).await);
    assert!(!offers_new_version(project(10).with_text_file("bunfig.toml", &excludes("[\"bar\", \"baz\"]"))).await);
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &excludes("[\"bar\", \"foo\"]"))).await);
  }

  #[tokio::test]
  async fn a_pinned_exclusion_exempts_only_that_version() {
    let builder = project(10).with_text_file("bunfig.toml", &excludes("[\"foo@1.0.1\"]"));
    assert_eq!(offered(builder).await, vec!["1.0.1"]);
    let builder = project(10).with_text_file("bunfig.toml", &excludes("[\"foo@1.0.1 || 1.0.2\"]"));
    assert_eq!(offered(builder).await, vec!["1.0.1", "1.0.2"]);
  }

  #[tokio::test]
  async fn a_project_exclude_list_replaces_the_global_list() {
    let builder = with_global(project(10), &excludes("[\"foo\"]")).with_text_file("bunfig.toml", &excludes("[\"bar\"]"));
    assert!(!offers_new_version(builder).await);
    let builder = with_global(project(10), &excludes("[\"bar\"]")).with_text_file("bunfig.toml", &excludes("[\"foo\"]"));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_empty_project_exclude_list_leaves_the_global_list_in_force() {
    let builder = with_global(project(10), &excludes("[\"foo\"]")).with_text_file("bunfig.toml", &excludes("[]"));
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn the_global_exclude_list_applies_when_the_project_has_none() {
    assert!(offers_new_version(with_global(project(10), &excludes("[\"foo\"]"))).await);
  }

  #[tokio::test]
  async fn age_and_excludes_are_resolved_independently() {
    let builder = project(10)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file("bunfig.toml", &excludes("[\"foo\"]"));
    assert!(offers_new_version(builder).await, "rcfile age, bunfig excludes");
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": ["bar"]}))
      .with_text_file("bunfig.toml", &age("180"));
    assert!(offers_new_version(builder).await, "rcfile excludes, bunfig age");
    let builder = project(10).with_text_file("bunfig.toml", &age("86400"));
    let builder = with_global(builder, &excludes("[\"foo\"]"));
    assert!(offers_new_version(builder).await, "project age, global excludes");
  }

  #[tokio::test]
  async fn an_empty_rcfile_exclude_list_clears_the_bunfig_list() {
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": []}))
      .with_text_file("bunfig.toml", &excludes("[\"foo\"]"));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn an_invalid_age_fails_update_naming_the_key_and_file() {
    for value in ["\"abc\"", "-1", "\"1D\"", "true", "[1]", "inf", "\"5m \"", "\"1ms\""] {
      let builder = project(10).with_text_file("bunfig.toml", &age(value));
      let message = failure_message(builder).await;
      assert!(message.contains("Invalid minimumReleaseAge in"), "{value}: {message}");
      assert!(message.contains("bunfig.toml"), "{value}: {message}");
      assert!(!message.contains("Failed to parse"), "{value}: {message}");
    }
    let message = failure_message(with_global(project(10), &age("\"abc\""))).await;
    assert!(message.contains("Invalid minimumReleaseAge in"), "{message}");
    assert!(message.contains(&home_file(".bunfig.toml")), "{message}");
  }

  #[tokio::test]
  async fn invalid_excludes_fail_update_naming_the_key_and_file() {
    for value in ["\"foo\"", "[1]", "[\"foo@^1\"]", "[\"@myorg/*\"]", "[\"foo*\"]", "[\"foo@~1.0.0\"]"] {
      let builder = project(10).with_text_file("bunfig.toml", &excludes(value));
      let message = failure_message(builder).await;
      assert!(message.contains("Invalid minimumReleaseAgeExcludes in"), "{value}: {message}");
      assert!(message.contains("bunfig.toml"), "{value}: {message}");
      assert!(!message.contains("Failed to parse"), "{value}: {message}");
    }
    let message = failure_message(with_global(project(10), &excludes("[\"@myorg/*\"]"))).await;
    assert!(message.contains("Invalid minimumReleaseAgeExcludes in"), "{message}");
    assert!(message.contains(&home_file(".bunfig.toml")), "{message}");
  }

  #[tokio::test]
  async fn invalid_bunfig_values_are_ignored_when_the_rcfile_sets_them() {
    let builder = project(120)
      .with_config(json!({"minimumReleaseAge": 60}))
      .with_text_file("bunfig.toml", &age("\"abc\""));
    assert!(offers_new_version(builder).await, "age");
    let builder = project(10)
      .with_config(json!({"minimumReleaseAgeExclude": ["foo"]}))
      .with_text_file("bunfig.toml", &excludes("[\"foo@^1\"]"));
    assert!(offers_new_version(builder).await, "excludes");
  }

  #[tokio::test]
  async fn a_wrong_typed_release_age_key_does_not_break_loading_the_file() {
    let bunfig = "[install]\nminimumReleaseAge = true\nminimumReleaseAgeExcludes = \"foo\"\nregistry = \"https://bun.example/\"\n";
    let builder = project(120)
      .with_config(json!({"minimumReleaseAge": 60, "minimumReleaseAgeExclude": ["foo"]}))
      .with_text_file("bunfig.toml", bunfig);
    assert!(offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn env_vars_are_not_expanded_in_the_age_or_the_excludes() {
    let env = || Env::from_pairs("linux", [("HOME", home_dir()), ("AGE", "180"), ("PKG", "foo")]);
    let builder = project(10).with_env(env()).with_text_file("bunfig.toml", &age("\"$AGE\""));
    let message = failure_message(builder).await;
    assert!(message.contains("Invalid minimumReleaseAge in"), "{message}");
    let builder = project(10)
      .with_env(env())
      .with_text_file(home_file(".bunfig.toml"), &age("\"$AGE\""));
    let message = failure_message(builder).await;
    assert!(message.contains("Invalid minimumReleaseAge in"), "{message}");
    let builder = project(10).with_env(env()).with_text_file("bunfig.toml", &excludes("[\"$PKG\"]"));
    assert!(!offers_new_version(builder).await);
    let builder = project(10)
      .with_env(env())
      .with_text_file(home_file(".bunfig.toml"), &excludes("[\"$PKG\"]"));
    assert!(!offers_new_version(builder).await);
  }

  #[tokio::test]
  async fn only_bun_reads_the_bunfig_release_age_and_excludes() {
    let contents = "[install]\nminimumReleaseAge = 180\nminimumReleaseAgeExcludes = [\"foo\"]\n".to_string();
    assert!(offers_new_version(project(10).with_text_file("bunfig.toml", &contents)).await);
    let others = [
      project(10).with_unknown_package_manager(),
      project(10).with_npm_package_manager(),
      project(10).with_yarn_package_manager(),
      project(10).with_pnpm_package_manager(),
    ];
    for builder in others {
      assert!(!offers_new_version(builder.with_text_file("bunfig.toml", &contents)).await);
    }
    let global = with_global(project(10).with_pnpm_package_manager(), &contents);
    assert!(!offers_new_version(global).await);
  }

  #[tokio::test]
  async fn the_bun_config_env_var_has_no_effect() {
    let builder = project(10).with_env(Env::from_pairs("linux", [("BUN_CONFIG_MINIMUM_RELEASE_AGE", "180")]));
    assert!(!offers_new_version(builder).await);
  }
}

const SCOPED_OVERRIDE: &str = "qar@1>zoo in /overrides of pnpm-workspace.yaml";

fn scoped_pnpm_override() -> TestBuilder {
  TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"qar@1>zoo\": 1.0.0\n")
    .with_packages(vec![json!({"name": "package-a", "version": "1.0.0"})])
    .with_registry_updates(json!({"zoo": ["1.0.0", "2.0.0"]}))
}

#[tokio::test]
async fn a_scoped_pnpm_override_is_offered_an_update_under_the_target_name() {
  let selected_by_key = [
    scoped_pnpm_override().with_flag("--dependencies").with_flag("**>zoo"),
    scoped_pnpm_override().with_update_group(json!({"dependencies": ["**>zoo"], "target": "latest"})),
  ];
  for builder in selected_by_key {
    let requests = builder.request_log();
    let (ctx, updates) = builder.run_with_updates().await;
    assert_eq!(requests.sorted(), vec![("https://registry.npmjs.org/zoo".to_string(), None)]);
    let rows = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].dependency_name, "zoo");
    assert_eq!(rows[0].current_raw, "1.0.0");
    assert_eq!(rows[0].target_raw, "2.0.0");
  }
}

#[tokio::test]
async fn a_scoped_pnpm_override_is_not_offered_an_update_unless_selected_by_its_key() {
  let not_selected_by_key = [
    ("plain update", scoped_pnpm_override()),
    (
      "update group by name",
      scoped_pnpm_override().with_update_group(json!({"dependencies": ["zoo"], "target": "latest"})),
    ),
    (
      "update group with no dependencies",
      scoped_pnpm_override().with_update_group(json!({"dependencyTypes": ["pnpmOverrides"], "target": "latest"})),
    ),
    (
      "--dependency-types",
      scoped_pnpm_override().with_flag("--dependency-types").with_flag("pnpmOverrides"),
    ),
  ];
  for (label, builder) in not_selected_by_key {
    let requests = builder.request_log();
    let (ctx, updates) = builder.run_with_updates().await;
    assert_eq!(requests.sorted(), vec![], "{label}");
    let state = ctx
      .instances
      .iter()
      .find(|instance| instance.id == SCOPED_OVERRIDE)
      .map(|instance| instance.state.borrow().clone());
    assert_eq!(state, Some(InstanceState::valid(IsScopedOverride)), "{label}");
    assert!(build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW).is_empty(), "{label}");
  }
}

#[tokio::test]
async fn a_cli_dependencies_filter_by_name_hides_a_scoped_pnpm_override_from_update() {
  let (ctx, updates) = scoped_pnpm_override()
    .with_flag("--dependencies")
    .with_flag("zoo")
    .run_with_updates()
    .await;
  assert!(ctx.instances.iter().all(|instance| instance.id != SCOPED_OVERRIDE));
  assert!(build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW).is_empty());
}

#[tokio::test]
async fn a_semver_range_only_group_selecting_a_scoped_override_by_key_does_not_offer_it_an_update() {
  let (ctx, updates) = TestBuilder::new()
    .with_pnpm_catalogs("overrides:\n  \"qar@2>zoo\": ^2.0.0\n")
    .with_packages(vec![
      json!({"name": "package-a", "version": "1.0.0", "dependencies": {"zoo": "^4.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["zoo", "**>zoo"], "policy": "semverRangeOnly"}))
    .with_registry_updates(json!({"zoo": ["2.0.0", "4.0.0"]}))
    .run_with_updates()
    .await;
  assert!(build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW).is_empty());
}

#[tokio::test]
async fn an_override_in_an_included_file_is_offered_an_update_and_written_back_to_that_file() {
  let run = TestBuilder::new()
    .with_pnpm_catalogs("include:\n  ./sub/ov.yaml: [overrides]\n")
    .with_text_file("sub/ov.yaml", "overrides:\n  zoo: 1.0.0 # keep\n")
    .with_packages(vec![json!({"name": "package-a", "version": "1.0.0"})])
    .with_registry_updates(json!({"zoo": ["1.0.0", "2.0.0"]}))
    .run_command()
    .await;
  assert!(run.result.is_ok(), "{:?}", run.result.as_ref().err());
  assert_eq!(
    run.disk.written_text(&run.disk.root().join("sub/ov.yaml")).as_deref(),
    Some("overrides:\n  zoo: 2.0.0 # keep\n")
  );
  assert_eq!(run.disk.written_text(&run.disk.root().join("pnpm-workspace.yaml")), None);
}

mod yarn_catalog_update {
  use super::*;

  fn written_yarnrc(run: &crate::test::builder::CommandRun) -> Option<String> {
    run.disk.written_text(&run.disk.root().join(".yarnrc.yml"))
  }

  #[tokio::test]
  async fn update_bumps_an_entry_of_a_named_yarn_catalog_and_changes_only_its_version() {
    let yarnrc = "# project settings\nnodeLinker: node-modules\ncatalogs:\n  react17:\n    react: ^17.0.0 # legacy\n    lodash: ^4.0.0\n";
    let run = TestBuilder::new()
      .with_yarn_catalogs(yarnrc)
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "0.0.0",
        "dependencies": {"react": "catalog:react17"},
      })])
      .with_registry_updates(json!({"react": ["17.0.0", "17.0.1"], "lodash": ["4.0.0"]}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "update should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "# project settings\nnodeLinker: node-modules\ncatalogs:\n  react17:\n    react: ^17.0.1 # legacy\n    lodash: ^4.0.0\n"
    );
    assert_eq!(
      run.disk.written_text(&run.disk.root().join("packages/pkg-a/package.json")),
      None,
      "the consumer still says `catalog:react17`"
    );
  }

  #[tokio::test]
  async fn update_bumps_an_entry_of_the_default_yarn_catalog() {
    let run = TestBuilder::new()
      .with_yarn_catalogs("catalog:\n  react: ^17.0.0\n")
      .with_packages(vec![json!({"name": "pkg-a", "version": "0.0.0"})])
      .with_registry_updates(json!({"react": ["17.0.0", "17.0.1"]}))
      .run_command()
      .await;
    assert!(run.result.is_ok(), "update should succeed: {:?}", run.result.as_ref().err());
    assert_eq!(
      written_yarnrc(&run).expect("the .yarnrc.yml is written"),
      "catalog:\n  react: ^17.0.1\n"
    );
  }
}

#[tokio::test]
async fn update_offers_nothing_to_a_config_dependency_catalog() {
  let (ctx, updates) = TestBuilder::new()
    .with_pnpm_catalogs(
      "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs.shared]\noverrides:\n  \"qar@1>react\": catalog:shared\n",
    )
    .with_config_dependency("@acme/policy", "catalogs:\n  shared:\n    react: ^18.0.0\n")
    .with_packages(vec![
      json!({"name": "package-a", "version": "1.0.0", "dependencies": {"react": "catalog:shared"}}),
      json!({"name": "package-b", "version": "1.0.0", "dependencies": {"react": "^18.0.0"}}),
    ])
    .with_registry_updates(json!({"react": ["18.0.0", "19.0.0"]}))
    .run_with_updates()
    .await;
  assert!(build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW).is_empty());
}

/// What a config dependency holds cannot be written, so `update` lists its
/// newer version, and offers that version to nothing which agrees with it
mod entries_of_config_dependencies {
  use {
    super::*,
    crate::{commands::update::blocked_updates, test::builder::TestBuilder},
  };

  const ENTRY: &str = "react in /overrides of node_modules/.pnpm-config/@acme/policy";
  const PACKAGE: &str = "react in /dependencies of package-a";

  fn project(entry: &str, react: &str) -> TestBuilder {
    TestBuilder::new()
      .with_pnpm_catalogs("configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [overrides]\n")
      .with_config_dependency("@acme/policy", &format!("overrides:\n  react: {entry}\n"))
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0", "dependencies": {"react": react}}),
      ])
      .with_registry_updates(json!({"react": ["17.0.0", "18.0.0", "19.0.0"]}))
  }

  /// The ids of the rows offered, and of the entries listed as held
  async fn offered_and_listed(builder: TestBuilder) -> (Vec<String>, Vec<String>) {
    let (ctx, updates) = builder.run_with_updates().await;
    let offered = build_update_rows(&ctx, &updates.unwrap(), FROZEN_NOW)
      .iter()
      .flat_map(|row| row.instance_indices.iter().map(|idx| ctx.instances[idx.0].id.clone()))
      .collect();
    let listed = blocked_updates(&ctx)
      .iter()
      .flat_map(|blocked| blocked.instances.iter().map(|instance| instance.id.clone()))
      .collect();
    (offered, listed)
  }

  #[tokio::test]
  async fn a_version_an_entry_cannot_take_is_offered_to_nothing_which_agrees_with_it() {
    let (offered, listed) = offered_and_listed(project("18.0.0", "18.0.0")).await;
    assert_eq!(offered, Vec::<String>::new());
    assert_eq!(listed, vec![ENTRY.to_string()]);
  }

  #[tokio::test]
  async fn what_already_differs_from_the_entry_is_still_updated() {
    let (offered, listed) = offered_and_listed(project("17.0.0", "18.0.0")).await;
    assert_eq!(offered, vec![PACKAGE.to_string()]);
    assert_eq!(listed, vec![ENTRY.to_string()]);
  }

  /// A follower of a snap target which cannot be written holds the target back
  #[tokio::test]
  async fn a_follower_in_a_config_dependency_holds_its_target_back() {
    let builder = project("18.0.0", "18.0.0").with_version_group(json!({
      "dependencies": ["react"],
      "packages": ["node_modules/.pnpm-config/@acme/policy"],
      "snapTo": ["package-a"],
    }));
    let (offered, _) = offered_and_listed(builder).await;
    assert_eq!(offered, Vec::<String>::new());
  }

  #[tokio::test]
  async fn check_fails_for_an_entry_alone_and_a_plain_update_does_not() {
    let checked = project("18.0.0", "18.0.0")
      .with_subcommand("update")
      .with_flag("--check")
      .run_command()
      .await;
    assert!(checked.result.is_err(), "an entry has a newer version");
    let updated = project("18.0.0", "18.0.0").with_subcommand("update").run_command().await;
    assert!(updated.result.is_ok(), "{:?}", updated.result.as_ref().err());
    for file in [
      "node_modules/.pnpm-config/@acme/policy/config.yaml",
      "packages/package-a/package.json",
    ] {
      assert_eq!(updated.disk.written_text(&updated.disk.root().join(file)), None, "{file}");
    }
  }
}
