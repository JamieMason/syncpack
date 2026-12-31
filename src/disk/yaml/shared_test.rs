//! `fix` on a pnpm file which writes some entries once and reads them in more
//! than one place.

use {
  crate::test::builder::TestBuilder,
  serde_json::{Value, json},
  std::path::Path,
};

pub(super) const HEAD: &str = "packages:\n  - packages/*\n";

/// `pnpm-workspace.yaml` after `fix` under `version_groups`, without the
/// `packages` it starts with. `lint` must then pass, unless `fix` wrote
/// nothing because it failed.
pub(super) async fn fixed(yaml: &str, version_groups: Vec<Value>) -> String {
  let new = || {
    version_groups.iter().fold(
      TestBuilder::new()
        .with_pnpm_catalogs(&format!("{HEAD}{yaml}"))
        .with_packages(vec![json!({"name": "a", "version": "0.0.0"})]),
      |builder, group| builder.with_version_group(group.clone()),
    )
  };
  let run = new().with_subcommand("fix").run_command().await;
  assert!(run.result.is_ok(), "fix failed for {yaml:?}: {:?}", run.result.as_ref().err());
  let mut disk = run.disk;
  let path = disk.root().join(Path::new("pnpm-workspace.yaml"));
  let written = disk.written_text(&path);
  disk.keep_writes();
  let lint = new().with_subcommand("lint").run_command_on(disk).await;
  assert!(lint.result.is_ok(), "lint failed after fix of {yaml:?}: {written:?}");
  written.map_or_else(
    || yaml.to_string(),
    |text| text.strip_prefix(HEAD).expect("head is kept").to_string(),
  )
}

/// Pin `react` where `dependency_type` finds it, and leave it alone elsewhere.
fn pin_only(dependency_type: &str) -> Vec<Value> {
  vec![
    json!({"dependencies": ["react"], "dependencyTypes": [dependency_type], "pinVersion": "18.2.0"}),
    json!({"dependencies": ["react"], "isIgnored": true}),
  ]
}

pub(super) fn pin_all() -> Vec<Value> {
  vec![json!({"dependencies": ["react"], "pinVersion": "18.2.0"})]
}

mod an_aliased_map {
  use super::*;

  const YAML: &str = "catalogs:\n  base: &d\n    react: 17.0.0\n    vue: 3.0.0\ncatalog: *d\n";

  #[tokio::test]
  async fn keeps_its_values_when_only_the_anchored_one_changes() {
    assert_eq!(
      fixed(YAML, pin_only("pnpmCatalog:base")).await,
      "catalogs:\n  base: &d\n    react: 18.2.0\n    vue: 3.0.0\ncatalog:\n  react: 17.0.0\n  vue: 3.0.0\n"
    );
  }

  #[tokio::test]
  async fn takes_its_own_values_when_only_it_changes() {
    assert_eq!(
      fixed(YAML, pin_only("pnpmCatalog")).await,
      "catalogs:\n  base: &d\n    react: 17.0.0\n    vue: 3.0.0\ncatalog:\n  react: 18.2.0\n  vue: 3.0.0\n"
    );
  }

  #[tokio::test]
  async fn goes_on_sharing_when_both_change_the_same_way() {
    assert_eq!(
      fixed(YAML, pin_all()).await,
      "catalogs:\n  base: &d\n    react: 18.2.0\n    vue: 3.0.0\ncatalog: *d\n"
    );
  }
}

mod an_aliased_value {
  use super::*;

  const YAML: &str = "catalogs:\n  base:\n    react: &v 17.0.0\ncatalog:\n  react: *v\n";

  #[tokio::test]
  async fn keeps_its_value_when_only_the_anchored_one_changes() {
    assert_eq!(
      fixed(YAML, pin_only("pnpmCatalog:base")).await,
      "catalogs:\n  base:\n    react: &v 18.2.0\ncatalog:\n  react: 17.0.0\n"
    );
  }

  #[tokio::test]
  async fn goes_on_sharing_when_both_change_the_same_way() {
    assert_eq!(
      fixed(YAML, pin_all()).await,
      "catalogs:\n  base:\n    react: &v 18.2.0\ncatalog:\n  react: *v\n"
    );
  }
}

mod a_merge_key {
  use super::*;

  const YAML: &str = "catalogs:\n  base: &d\n    react: 17.0.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n";

  #[tokio::test]
  async fn overrides_the_merged_entry_when_only_the_anchored_one_changes() {
    assert_eq!(
      fixed(YAML, pin_only("pnpmCatalog:base")).await,
      "catalogs:\n  base: &d\n    react: 18.2.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n  react: 17.0.0\n"
    );
  }

  #[tokio::test]
  async fn overrides_the_merged_entry_when_only_it_changes() {
    assert_eq!(
      fixed(YAML, pin_only("pnpmCatalog")).await,
      "catalogs:\n  base: &d\n    react: 17.0.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n  react: 18.2.0\n"
    );
  }

  #[tokio::test]
  async fn goes_on_sharing_when_both_change_the_same_way() {
    assert_eq!(
      fixed(YAML, pin_all()).await,
      "catalogs:\n  base: &d\n    react: 18.2.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n"
    );
  }

  #[tokio::test]
  async fn at_the_top_of_the_file_brings_a_catalog_which_is_read_and_fixed() {
    let yaml = "<<: {catalog: {react: 17.0.0, vue: 3.0.0}}\n";
    let written = fixed(yaml, pin_all()).await;
    assert!(written.starts_with(yaml), "{written:?}");
    assert!(
      written.contains("react: 18.2.0") && written[yaml.len()..].contains("vue: 3.0.0"),
      "{written:?}"
    );
  }

  #[tokio::test]
  async fn is_written_out_when_a_banned_entry_stays_where_it_was_merged_from() {
    let banned = vec![
      json!({"dependencies": ["react"], "dependencyTypes": ["pnpmCatalog"], "isBanned": true}),
      json!({"dependencies": ["react"], "isIgnored": true}),
    ];
    let yaml = "catalogs:\n  base: &d\n    react: 17.0.0\n    qux: 1.0.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n";
    assert_eq!(
      fixed(yaml, banned).await,
      "catalogs:\n  base: &d\n    react: 17.0.0\n    qux: 1.0.0\ncatalog:\n  vue: 3.0.0\n  qux: 1.0.0\n"
    );
  }
}

/// Removing an entry takes its anchor with it, so what read it is written out.
mod a_removed_anchor {
  use super::*;

  fn banned(dependency_types: Value) -> Vec<Value> {
    vec![
      json!({"dependencies": ["react"], "dependencyTypes": dependency_types, "isBanned": true}),
      json!({"dependencies": ["**"], "isIgnored": true}),
    ]
  }

  #[tokio::test]
  async fn leaves_its_alias_with_the_value_it_read() {
    let yaml = "catalogs:\n  base:\n    react: &v 17.0.0\n    qux: 1.0.0\ncatalog:\n  react: *v\n";
    assert_eq!(
      fixed(yaml, banned(json!(["pnpmCatalog:base"]))).await,
      "catalogs:\n  base:\n    qux: 1.0.0\ncatalog:\n  react: 17.0.0\n"
    );
  }

  #[tokio::test]
  async fn goes_with_its_alias_when_both_are_banned() {
    let yaml = "catalog: &d\n  react: 17.0.0\noverrides: *d\nsaveExact: true\n";
    assert_eq!(
      fixed(yaml, banned(json!(["pnpmCatalog", "pnpmOverrides"]))).await,
      "saveExact: true\n"
    );
  }

  #[tokio::test]
  async fn leaves_a_merge_key_which_read_it_with_the_entries_it_read() {
    let yaml = "catalogs:\n  base: &d\n    react: 17.0.0\ncatalog:\n  <<: *d\n  vue: 3.0.0\n";
    let written = fixed(yaml, banned(json!(["pnpmCatalog:base"]))).await;
    assert!(written.contains("react: 17.0.0") && !written.contains("*d"), "{written:?}");
  }
}

/// A `${...}` inside `{}` is not valid YAML, so it is set aside while the file
/// is read and edited.
mod a_file_with_flow_style_placeholders {
  use super::*;

  #[tokio::test]
  async fn is_edited_and_keeps_them() {
    let yaml = "catalog:\n  react: 17.0.0\nx: {a: ${A}, b: [${B}/sub]}\n";
    assert_eq!(
      fixed(yaml, pin_all()).await,
      "catalog:\n  react: 18.2.0\nx: {a: ${A}, b: [${B}/sub]}\n"
    );
  }

  #[tokio::test]
  async fn has_its_merged_entries_read_and_fixed() {
    let yaml = "<<: {catalog: {react: 17.0.0}}\nx: {a: ${A}}\n";
    let written = fixed(yaml, pin_all()).await;
    assert!(
      written.starts_with(yaml) && written[yaml.len()..].contains("react: 18.2.0"),
      "{written:?}"
    );
  }

  #[tokio::test]
  async fn writes_only_the_merged_entry_which_changes() {
    let yaml = "catalog: &d {react: 17.0.0, vue: ${V}}\ncatalogs:\n  next:\n    <<: *d\nx: {a: ${V}}\n";
    assert_eq!(
      fixed(yaml, pin_only("pnpmCatalog")).await,
      "catalog: &d {react: 18.2.0, vue: ${V}}\ncatalogs:\n  next:\n    <<: *d\n    react: 17.0.0\nx: {a: ${V}}\n"
    );
  }

  #[tokio::test]
  async fn gives_an_alias_its_own_copy_of_them() {
    let yaml = "catalog: &d {react: 17.0.0, vue: ${V}}\ncatalogs:\n  next: *d\n";
    assert_eq!(
      fixed(yaml, pin_only("pnpmCatalog")).await,
      "catalog: &d {react: 18.2.0, vue: ${V}}\ncatalogs:\n  next:\n    react: 17.0.0\n    vue: ${V}\n"
    );
  }
}

/// Dropping a merge key leaves what it read as it was.
#[tokio::test]
async fn a_dropped_merge_key_does_not_take_the_anchored_entries_with_it() {
  for base in [
    "\n    <<: *d\n    react: 18.2.0",
    " {<<: *d, react: 18.2.0}",
    " {react: 18.2.0, <<: *d}",
  ] {
    let yaml = format!("catalogs:\n  other: &d\n    vue: 17.0.0\n  base:{base}\n");
    let banned = vec![
      json!({"dependencies": ["vue"], "dependencyTypes": ["pnpmCatalog:base"], "isBanned": true}),
      json!({"dependencies": ["**"], "isIgnored": true}),
    ];
    let written = fixed(&yaml, banned).await;
    assert!(
      written.contains("vue: 17.0.0") && !written.contains("*d") && written.contains("react: 18.2.0"),
      "{written:?}"
    );
  }
}

/// pnpm reads through a merge of a mapping which itself merges another.
#[tokio::test]
async fn a_chain_of_merge_keys_is_read_to_its_end() {
  let yaml = "catalogs:\n  first: &a\n    react: 17.0.0\n  second: &b\n    <<: *a\n    qux: 1.0.0\ncatalog:\n  <<: *b\n";
  assert_eq!(
    fixed(yaml, pin_only("pnpmCatalog")).await,
    "catalogs:\n  first: &a\n    react: 17.0.0\n  second: &b\n    <<: *a\n    qux: 1.0.0\ncatalog:\n  <<: *b\n  react: 18.2.0\n"
  );
}
