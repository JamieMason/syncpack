//! `fix` on keys written with an escape or a tag.

use {
  super::shared_test::{HEAD, fixed, pin_all},
  crate::test::builder::TestBuilder,
  serde_json::json,
  std::path::Path,
};

#[tokio::test]
async fn an_escaped_or_tagged_key_is_changed_and_stays_as_written() {
  for key in [
    "\"r\\u0065act\"",
    "\"r\\x65act\"",
    "!!str react",
    "!!str \"react\"",
    "!<tag:yaml.org,2002:str> react",
    "&k \"r\\x65act\"",
    "&k !!str react",
    "!!str &k react",
  ] {
    let yaml = format!("catalog:\n  {key}: 17.0.0\n");
    assert_eq!(fixed(&yaml, pin_all()).await, format!("catalog:\n  {key}: 18.2.0\n"), "{key}");
  }
}

#[tokio::test]
async fn an_entry_beside_other_tagged_keys_is_found() {
  for yaml in [
    "catalog:\n  !!str vue: 3.0.0\n  !!str react: 17.0.0\n",
    "catalog: {!!str vue: 3.0.0, !!str react: 17.0.0}\n",
    "catalog:\n  ? !!str react\n  : 17.0.0\n",
    "catalog: &d\n  !!str react: 17.0.0\ncatalogs:\n  next: *d\n",
  ] {
    assert_eq!(fixed(yaml, pin_all()).await, yaml.replace("17.0.0", "18.2.0"), "{yaml:?}");
  }
}

#[tokio::test]
async fn an_escaped_or_tagged_section_name_is_followed() {
  for yaml in [
    "\"catal\\u006fg\":\n  react: 17.0.0\n",
    "!!str catalog:\n  react: 17.0.0\n",
    "catalogs:\n  \"n\\x65xt\":\n    react: 17.0.0\n",
    "overrides:\n  \"r\\u0065act\": 17.0.0\n",
  ] {
    assert_eq!(fixed(yaml, pin_all()).await, yaml.replace("17.0.0", "18.2.0"), "{yaml:?}");
  }
}

#[tokio::test]
async fn an_escaped_or_tagged_key_can_be_removed() {
  let banned = vec![json!({"dependencies": ["react"], "isBanned": true})];
  for key in ["\"r\\u0065act\"", "!!str react"] {
    let yaml = format!("catalog:\n  !!str vue: 3.0.0\n  {key}: 17.0.0\n");
    assert_eq!(fixed(&yaml, banned.clone()).await, "catalog:\n  !!str vue: 3.0.0\n", "{key}");
  }
}

#[tokio::test]
async fn an_entry_is_added_to_an_escaped_or_tagged_catalog() {
  for section in ["\"catal\\u006fg\"", "!!str catalog"] {
    let run = TestBuilder::new()
      .with_pnpm_catalogs(&format!("{HEAD}{section}:\n  vue: 3.0.0\n"))
      .with_packages(vec![json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "18.2.0"}})])
      .with_version_group(json!({"dependencies": ["react"], "policy": "catalog"}))
      .with_subcommand("fix")
      .run_command()
      .await;
    assert!(run.result.is_ok(), "fix failed for {section}: {:?}", run.result.as_ref().err());
    let written = run.disk.written_text(&run.disk.root().join(Path::new("pnpm-workspace.yaml")));
    assert_eq!(
      written,
      Some(format!("{HEAD}{section}:\n  vue: 3.0.0\n  react: 18.2.0\n")),
      "{section}"
    );
  }
}

#[tokio::test]
async fn keys_which_fix_leaves_alone_do_not_change() {
  let unrelated = "k:\n  \"a\\nb\": 1\n  \"tab\\t\": 2\n  !!str 1: 3\n  !custom c: 4\n";
  let yaml = format!("# !!str react: \"r\\x65act\": 1\n{unrelated}catalog:\n  react: 17.0.0\n");
  assert_eq!(fixed(&yaml, pin_all()).await, yaml.replace("17.0.0", "18.2.0"));
}
