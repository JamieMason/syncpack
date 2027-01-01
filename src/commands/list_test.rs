use {
  super::run,
  crate::{
    commands::ui::{self, instance::InstanceLine, instance_lines::InstanceLines},
    context::Context,
    errors::SyncpackError,
    test::{
      builder::TestBuilder,
      log_capture::{capture, printed, project_with_issues, run_and_capture, without_colours},
      mock_disk::native_path,
    },
  },
  serde_json::json,
  std::path::PathBuf,
};

#[test]
fn instance_lines_show_the_specifier_and_where_it_was_found() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
    ])
    .build_and_visit_packages();
  // The builder's package.json files live under the file system root
  ctx.disk.cwd = PathBuf::from("/");
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      for idx in &dependency.instances {
        group.resolve_action(&ctx.instances[idx.0], false);
      }
    }
  }
  let render = |id: &str| {
    let instance = ctx.instances.iter().find(|instance| instance.id == id).expect("instance exists");
    without_colours(&InstanceLine::new(&ctx, instance).expect("state is known").render())
  };
  let pkg_a = native_path("packages/pkg-a/package.json").display().to_string();
  let pkg_b = native_path("packages/pkg-b/package.json").display().to_string();
  // The test `Cli` shows neither status codes nor hints and disables ANSI
  assert_eq!(
    render("foo in /dependencies of pkg-a"),
    format!("      \u{2718} 1.0.0 \u{2192} 2.0.0 in {pkg_a} at .dependencies")
  );
  assert_eq!(
    render("foo in /dependencies of pkg-b"),
    format!("      - 2.0.0 in {pkg_b} at .dependencies")
  );
  assert_eq!(
    render("pkg-a in /version of pkg-a"),
    format!("      - 0.0.0 in {pkg_a} at .version")
  );
}

#[test]
fn an_instance_whose_state_was_never_assigned_has_no_line() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({ "name": "pkg-a", "version": "0.0.0" })])
    .build();
  assert!(InstanceLine::new(&ctx, &ctx.instances[0]).is_none());
}

/// Every line `list` prints, made one at a time from nothing but the group,
/// dependency or instance it is about: the report as it is defined.
fn every_line_on_its_own(ctx: &Context) -> Vec<String> {
  let mut lines = Vec::new();
  for group in ctx
    .version_groups
    .iter()
    .filter(|group| !group.is_ignored() || ctx.config.cli.show_ignored)
  {
    lines.push(ui::group::header(group));
    for dependency in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      lines.push(ui::dependency::line(ctx, dependency, group.variant_label()).expect("state is known"));
      if ctx.config.cli.show_instances {
        for (_, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
          lines.push(InstanceLine::new(ctx, instance).expect("state is known").render());
        }
      }
    }
  }
  lines.iter().map(|line| without_colours(line)).collect()
}

/// The lines `list` prints, other than its last when it found no issues
fn report_of(ctx: Context) -> Vec<String> {
  let (_, log) = capture(|| run(ctx).map(|_| ()).map_err(|_| ()));
  printed(log).iter().map(|line| without_colours(line)).collect()
}

/// Packages which use the same dependencies in the same and in different
/// ways, in several version groups, with an alias and a local package.
fn context(show_instances: bool) -> Context {
  let packages: Vec<serde_json::Value> = (0..120)
    .map(|i| {
      let foo = ["1.0.0", "^1.0.0", "1.0.0", "2.0.0", "~1.0.0"][i % 5];
      let dev_foo = ["1.0.0", "2.0.0"][i % 2];
      let aws_b = ["3.0.0", "3.1.0"][i % 2];
      json!({
        "name": format!("pkg-{}", (i * 7) % 120),
        "version": if i % 5 == 0 { "1.0.0" } else { "2.0.0" },
        "dependencies": { "foo": foo, "bar": foo, "@aws-sdk/a": "3.0.0", "pkg-7": if i % 2 == 0 { "2.0.0" } else { "^1.0.0" } },
        "devDependencies": { "foo": dev_foo, "@aws-sdk/b": aws_b, "pinned": "0.1.0" },
        "peerDependencies": { "foo": "*", "banned": "1.0.0" }
      })
    })
    .collect();
  let mut ctx = TestBuilder::new()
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
  // The builder's package.json files live under the file system root
  ctx.disk.cwd = PathBuf::from("/");
  ctx.config.cli.show_instances = show_instances;
  ctx.config.cli.show_status_codes = show_instances;
  ctx.config.cli.show_hints = true;
  ctx
}

#[test]
fn a_report_has_every_line_in_its_place() {
  let ctx = context(true);
  let expected = every_line_on_its_own(&ctx);
  // a header for each group, a line for each dependency and for each instance
  assert!(expected.len() > 120 * 9);
  assert!(expected.iter().any(|line| line.contains("of @aws-sdk/a")));
  assert!(expected.iter().any(|line| line.contains("(local)")));
  assert_eq!(report_of(ctx), expected);
}

#[test]
fn a_report_without_instances_has_the_groups_and_dependencies() {
  let ctx = context(false);
  let expected = every_line_on_its_own(&ctx);
  assert!(expected.len() > 120 && expected.len() < 200, "{}", expected.len());
  assert!(expected.iter().all(|line| !line.contains("package.json")));
  assert_eq!(report_of(ctx), expected);
}

#[test]
fn a_line_is_rendered_once_for_the_instances_used_alike() {
  let ctx = context(true);
  let mut lines = InstanceLines::new(&ctx);
  let mut instances = 0;
  let mut kinds = 0;
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      lines.next_dependency();
      for (_, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
        let line = lines.line(instance).expect("state is known");
        let on_its_own = InstanceLine::new(&ctx, instance).expect("state is known").render();
        assert_eq!(without_colours(&line), without_colours(&on_its_own));
        instances += 1;
      }
      kinds += lines.kinds_len();
    }
  }
  assert!(instances > 120 * 8);
  assert!(kinds * 3 < instances, "{kinds} kinds of line for {instances} instances");
}

#[test]
fn an_instance_whose_state_was_never_assigned_has_no_reused_line_either() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![json!({ "name": "pkg-a", "version": "0.0.0" })])
    .build();
  ctx.disk.cwd = PathBuf::from("/");
  assert!(InstanceLines::new(&ctx).line(&ctx.instances[0]).is_none());
}

fn rendered_line_after_setting_key(key: &str, config: serde_json::Value) -> String {
  let mut ctx = TestBuilder::new()
    .with_config(config)
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  ctx.disk.cwd = PathBuf::from("/");
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      for idx in &dependency.instances {
        group.resolve_action(&ctx.instances[idx.0], false);
      }
    }
  }
  let idx = ctx
    .instances
    .iter()
    .position(|instance| instance.descriptor.name == "zoo")
    .expect("instance exists");
  ctx.instances[idx].descriptor.key = key.into();
  without_colours(&InstanceLine::new(&ctx, &ctx.instances[idx]).expect("state is known").render())
}

#[test]
fn an_instance_line_shows_the_key_when_it_differs_from_the_name() {
  let pkg_a = native_path("packages/pkg-a/package.json").display().to_string();
  assert_eq!(
    rendered_line_after_setting_key("qar@1>zoo", json!({})),
    format!("      - 1.0.0 of qar@1>zoo in {pkg_a} at .dependencies")
  );
}

/// The key already contains the name, so when a dependency group also renames
/// the dependency the line shows the key once and not the name as well
#[test]
fn an_instance_line_shows_only_the_key_when_a_dependency_group_alias_also_applies() {
  let line = rendered_line_after_setting_key(
    "qar@1>zoo",
    json!({ "dependencyGroups": [{ "aliasName": "animals", "dependencies": ["zoo"] }] }),
  );
  let pkg_a = native_path("packages/pkg-a/package.json").display().to_string();
  assert_eq!(line, format!("      - 1.0.0 of qar@1>zoo in {pkg_a} at .dependencies"));
}

#[test]
fn instances_alike_but_for_their_key_have_lines_of_their_own() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "zoo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  ctx.disk.cwd = PathBuf::from("/");
  let idx = ctx
    .instances
    .iter()
    .position(|instance| instance.id == "zoo in /dependencies of pkg-b")
    .expect("instance exists");
  ctx.instances[idx].descriptor.key = "qar@1>zoo".into();
  let mut lines = InstanceLines::new(&ctx);
  let mut rendered: Vec<String> = vec![];
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      lines.next_dependency();
      for (_, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
        group.resolve_action(instance, false);
        if instance.descriptor.name == "zoo" {
          rendered.push(without_colours(&lines.line(instance).expect("state is known")));
        }
      }
    }
  }
  rendered.sort();
  let pkg_a = native_path("packages/pkg-a/package.json").display().to_string();
  let pkg_b = native_path("packages/pkg-b/package.json").display().to_string();
  assert_eq!(
    rendered,
    vec![
      format!("      - 1.0.0 in {pkg_a} at .dependencies"),
      format!("      - 1.0.0 of qar@1>zoo in {pkg_b} at .dependencies"),
    ]
  );
}

#[tokio::test]
async fn an_instance_defined_in_the_yarnrc_names_it_as_its_file() {
  let ctx = TestBuilder::new()
    .with_yarn_package_manager()
    .with_text_file(".yarnrc.yml", "catalog:\n  react: ^18.3.1\n")
    .with_packages(vec![json!({ "name": "pkg-a", "version": "0.0.0" })])
    .run()
    .await;
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.id == "react in /catalog of .yarnrc.yml")
    .expect("the catalog definition is read from .yarnrc.yml");
  let line = without_colours(&InstanceLine::new(&ctx, instance).expect("state is known").render());
  assert!(line.contains(".yarnrc.yml"), "line should name .yarnrc.yml: {line}");
  assert!(!line.contains("pnpm-workspace.yaml"), "line should not name the pnpm file: {line}");
}

#[tokio::test]
async fn an_instance_defined_in_the_pnpm_workspace_names_it_as_its_file() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  react: ^18.3.1\n")
    .with_packages(vec![json!({ "name": "pkg-a", "version": "0.0.0" })])
    .run()
    .await;
  let instance = ctx
    .instances
    .iter()
    .find(|instance| instance.id == "react in /catalog of pnpm-workspace.yaml")
    .expect("the catalog definition is read from pnpm-workspace.yaml");
  let line = without_colours(&InstanceLine::new(&ctx, instance).expect("state is known").render());
  assert!(line.contains("pnpm-workspace.yaml"), "line should name pnpm-workspace.yaml: {line}");
}

#[test]
fn an_ignored_group_is_not_listed() {
  let ctx = TestBuilder::new()
    .with_version_group(json!({ "dependencies": ["foo"], "isIgnored": true }))
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  let report = report_of(ctx);
  assert!(report.iter().all(|line| !line.contains("foo")), "{report:?}");
}

/// Syncpack adds that group itself, so it says nothing while it is empty.
#[test]
fn a_project_without_catalogs_lists_no_catalog_definitions() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("packages:\n  - packages/*\n")
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  let report = report_of(ctx);
  assert!(report.iter().all(|line| !line.contains("Catalog Definitions")), "{report:?}");
}

#[test]
fn a_dependency_line_names_the_status_of_its_invalid_instances() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
    ])
    .build_and_visit_packages();
  ctx.config.cli.show_status_codes = true;
  let report = report_of(ctx);
  let foo = report.iter().find(|line| line.contains("foo")).expect("foo is listed");
  assert!(foo.ends_with("(DiffersToHighestOrLowestSemver)"), "{foo}");
}

#[test]
fn a_dependency_line_shows_its_worst_instance() {
  let mut ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
    ])
    .build_and_visit_packages();
  ctx.config.cli.show_status_codes = true;
  let foo = ctx
    .version_groups
    .iter()
    .find_map(|group| group.dependencies().get("foo").map(|foo| (group, foo)))
    .expect("foo is a dependency");
  let line = ui::dependency::line(&ctx, foo.1, foo.0.variant_label()).expect("state is known");
  assert_eq!(without_colours(&line), "   2x foo 2.0.0 (DiffersToHighestOrLowestSemver)");
}

/// `fix` writes nothing here, but the line still says what would settle it.
#[tokio::test]
async fn a_line_which_fix_cannot_settle_shows_the_expected_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
      json!({ "name": "foo", "version": "1.0.0" }),
    ])
    .with_version_group(json!({ "dependencies": ["foo"], "policy": "sameMinor" }))
    .run()
    .await;
  let line_of = |raw: &str| {
    let instance = ctx.instances.iter().find(|i| i.descriptor.specifier.get_raw() == raw).unwrap();
    without_colours(&InstanceLine::new(&ctx, instance).expect("state is known").render())
  };
  assert!(line_of("2.0.0").contains("2.0.0 → 1.0.0"), "{}", line_of("2.0.0"));
  assert!(!line_of("1.0.0").contains('→'), "{}", line_of("1.0.0"));
}

#[tokio::test]
async fn list_without_details_shows_each_dependency_and_its_expected_specifier() {
  let list = project_with_issues().with_subcommand("list").with_flag("--show").with_flag("none");
  let (result, lines) = run_and_capture(list).await;
  assert!(matches!(result, Err(SyncpackError::IssuesFound)));
  assert_eq!(
    printed(lines),
    [
      "= Warned =======================================================================",
      "   2x warned 2.0.0",
      "= Pinned =======================================================================",
      "   1x pkg-a 2.0.0",
      "= Default Version Group ========================================================",
      "   2x aliased 1.0.0 (aliased)",
      "   2x foo 2.0.0",
      "   1x pkg-b 1.0.0",
      "   1x root 0.0.0",
      "   2x same 1.0.0",
    ]
  );
}
