use {
  crate::{
    context::Context,
    dependency::UpdateName,
    test::{self},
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
