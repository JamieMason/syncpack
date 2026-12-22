use {
  crate::{
    context::Context,
    dependency::UpdateName,
    instance::Instance,
    specifier::Specifier,
    test::{self, builder::TestBuilder},
  },
  serde_json::json,
};

#[test]
fn returns_the_package_name_to_look_up_in_the_registry() {
  let config = test::mock::config_from_mock(json!({}));
  let (disk, sources) = test::mock::disk_and_sources_from_mocks(vec![json!({
    "name": "local-package",
    "version": "0.0.0",
    "dependencies": {
      "@jsr/luca__cases": "1",
      "@lit-labs/ssr": "npm:@lit-labs/ssr@3.3.0",
      "@luca/cases": "npm:@jsr/luca__cases@1",
      "@std/fmt": "npm:@jsr/std__fmt@^1.0.3",
      "@std/yaml": "npm:@jsr/std__yaml",
      "lit": "npm:lit@3.2.1",
    }
  })]);

  let ctx = Context::create(config, disk, sources, vec![]).unwrap();

  let get_update_name_by_name = |name: &str| {
    ctx
      .instances
      .iter()
      .find(|instance| instance.descriptor.internal_name == name)
      .unwrap()
      .get_update_url()
  };
  let update_name = |internal_name: &str, package_name: &str| {
    Some(UpdateName {
      internal_name: internal_name.to_string(),
      package_name: package_name.to_string(),
    })
  };

  assert_eq!(get_update_name_by_name("local-package"), None);
  assert_eq!(
    get_update_name_by_name("@jsr/luca__cases"),
    update_name("@jsr/luca__cases", "@jsr/luca__cases")
  );
  assert_eq!(
    get_update_name_by_name("@lit-labs/ssr"),
    update_name("@lit-labs/ssr", "@lit-labs/ssr")
  );
  assert_eq!(
    get_update_name_by_name("@luca/cases"),
    update_name("@luca/cases", "@jsr/luca__cases")
  );
  assert_eq!(get_update_name_by_name("@std/fmt"), update_name("@std/fmt", "@jsr/std__fmt"));
  assert_eq!(get_update_name_by_name("@std/yaml"), update_name("@std/yaml", "@jsr/std__yaml"));
  assert_eq!(get_update_name_by_name("lit"), update_name("lit", "lit"));
}

/// One folder, `vendor/x`, named four ways. `manifest` and `root` are read as
/// written, `override` and `entry` are read from files in `config/` as pnpm
/// reads them from the workspace root.
mod path_specifiers {
  use super::*;

  async fn project() -> Context {
    TestBuilder::new()
      .with_pnpm_catalogs(
        "packages: []\ninclude:\n  ./config/ov.yaml: [overrides]\n  ./config/cat.yaml: [catalog]\ncatalogs:\n  r:\n    y: link:vendor/x\n",
      )
      .with_text_file("config/ov.yaml", "overrides:\n  x: link:../vendor/x\n")
      .with_text_file("config/cat.yaml", "catalog:\n  x: link:../vendor/x\n")
      .with_manifest_at(
        "package.json",
        json!({"name": "root", "version": "0.0.0", "dependencies": {"x": "link:./vendor/x", "y": "link:./vendor/x"}}),
      )
      .run()
      .await
  }

  fn instance<'a>(ctx: &'a Context, id: &str) -> &'a Instance {
    ctx
      .instances
      .iter()
      .find(|instance| instance.id == id)
      .unwrap_or_else(|| panic!("instance not found: {id}"))
  }

  const MANIFEST: &str = "x in /dependencies of root";
  const OVERRIDE: &str = "x in /overrides of config/ov.yaml";
  const ENTRY: &str = "x in /catalog of config/cat.yaml";
  const ROOT_CATALOG_ENTRY: &str = "y in /catalogs/r of pnpm-workspace.yaml";
  const MANIFEST_Y: &str = "y in /dependencies of root";

  #[tokio::test]
  async fn an_instance_read_in_root_terms_equals_a_path_which_names_the_same_place() {
    let ctx = project().await;
    for (id, expected, equal) in [
      (OVERRIDE, "link:./vendor/x", true),
      (OVERRIDE, "link:vendor/x", true),
      (OVERRIDE, "link:other/x", false),
      (OVERRIDE, "^1.0.0", false),
      (ENTRY, "link:./vendor/x", true),
      (MANIFEST, "link:./vendor/x", true),
      (MANIFEST, "link:vendor/x", false),
      (ROOT_CATALOG_ENTRY, "link:./vendor/x", false),
      (ROOT_CATALOG_ENTRY, "link:vendor/x", true),
    ] {
      assert_eq!(
        instance(&ctx, id).already_equals(&Specifier::new(expected)),
        equal,
        "{id} equals {expected}"
      );
    }
  }

  #[tokio::test]
  async fn an_override_read_in_root_terms_equals_a_workspace_path_spelled_another_way() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs("packages: []\ninclude:\n  ./config/ov.yaml: [overrides]\n")
      .with_text_file("config/ov.yaml", "overrides:\n  x: workspace:../packages/a\n")
      .with_manifest_at("package.json", json!({"name": "root", "version": "0.0.0"}))
      .run()
      .await;
    for (expected, equal) in [
      ("workspace:./packages/a", true),
      ("workspace:./packages/a/", true),
      ("workspace:./packages/./a", true),
      ("workspace:./packages/b", false),
    ] {
      assert_eq!(
        instance(&ctx, OVERRIDE).already_equals(&Specifier::new(expected)),
        equal,
        "equals {expected}"
      );
    }
  }

  #[tokio::test]
  async fn instances_which_all_hold_the_same_specifier_are_judged_pairwise() {
    let ctx = project().await;
    let all_hold_the_same = |ids: &[&str]| {
      let instances: Vec<&Instance> = ids.iter().map(|id| instance(&ctx, id)).collect();
      Instance::holds_same_specifier_as_all(&instances)
    };
    assert!(all_hold_the_same(&[MANIFEST, OVERRIDE]), "as written and rebased");
    assert!(all_hold_the_same(&[ROOT_CATALOG_ENTRY, OVERRIDE]), "root form and rebased");
    assert!(all_hold_the_same(&[OVERRIDE, ENTRY]), "two rebased");
    assert!(!all_hold_the_same(&[MANIFEST_Y, ROOT_CATALOG_ENTRY]), "as written and root form");
    assert!(
      !all_hold_the_same(&[MANIFEST, ROOT_CATALOG_ENTRY, OVERRIDE]),
      "a rebased instance does not link two others"
    );
    assert!(!all_hold_the_same(&[]), "no instances");
  }
}
