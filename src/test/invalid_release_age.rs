//! Release age settings which cannot be read.

use {crate::test::builder::TestBuilder, serde_json::json};

/// `foo` has an update, so a registry client exists for every command
fn project(subcommand: &str) -> TestBuilder {
  TestBuilder::new()
    .with_package(json!({"name": "a", "version": "1.0.0", "dependencies": {"foo": "^1.0.0"}}))
    .with_registry_updates(json!({"foo": ["1.0.0", "1.0.1"]}))
    .with_subcommand(subcommand)
}

/// A project for `subcommand` with each invalid release age setting in turn,
/// named by where the setting is
pub fn invalid_settings(subcommand: &str) -> Vec<(&'static str, TestBuilder)> {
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
