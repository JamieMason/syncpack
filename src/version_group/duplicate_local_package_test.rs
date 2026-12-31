use {crate::test::builder::TestBuilder, serde_json::json};

/// Each instance of `name` in `packages`, when its group is as `group` says.
async fn found(name: &str, packages: Vec<serde_json::Value>, group: serde_json::Value) -> Vec<String> {
  // Packages are stored by name, so give each its own directory.
  let mut builder = TestBuilder::new().with_version_group(group);
  for (idx, package) in packages.into_iter().enumerate() {
    builder = builder.with_manifest_at(&format!("packages/{idx}/package.json"), package);
  }
  let ctx = builder.run().await;
  let mut found: Vec<String> = ctx
    .instances
    .iter()
    .filter(|instance| &*instance.descriptor.internal_name == name)
    .map(|instance| {
      let status = instance.state.borrow().get_name();
      format!("{} {status}", instance.descriptor.specifier.get_raw())
    })
    .collect();
  found.sort();
  found
}

fn two_called_foo_and_a_consumer() -> Vec<serde_json::Value> {
  vec![
    json!({"name": "app", "version": "0.0.0", "dependencies": {"foo": "^1.0.0"}}),
    json!({"name": "foo", "version": "1.0.0"}),
    json!({"name": "foo", "version": "2.0.0"}),
  ]
}

#[tokio::test]
async fn two_packages_of_one_name_leave_nothing_to_follow() {
  for group in [
    json!({"preferVersion": "highestSemver"}),
    json!({"preferVersion": "lowestSemver"}),
    json!({"policy": "sameRange"}),
    json!({"policy": "sameMinor"}),
    json!({"snapTo": ["app"]}),
  ] {
    assert_eq!(
      found("foo", two_called_foo_and_a_consumer(), group.clone()).await,
      [
        "1.0.0 DuplicateLocalPackage",
        "2.0.0 DuplicateLocalPackage",
        "^1.0.0 DependsOnDuplicateLocalPackage"
      ],
      "{group}"
    );
  }
}

#[tokio::test]
async fn a_pin_does_not_ask_which_local_package_is_meant() {
  let statuses = found("foo", two_called_foo_and_a_consumer(), json!({"pinVersion": "1.0.0"})).await;
  assert!(statuses.iter().all(|line| !line.contains("Duplicate")), "{statuses:?}");
}

#[tokio::test]
async fn packages_with_no_name_are_not_two_of_one_name() {
  let packages = vec![json!({"version": "1.0.0"}), json!({"version": "2.0.0"})];
  let statuses = found("NAME_IS_MISSING", packages, json!({"preferVersion": "highestSemver"})).await;
  assert!(statuses.iter().all(|line| !line.contains("Duplicate")), "{statuses:?}");
}

#[tokio::test]
async fn an_alias_of_another_package_depends_on_neither() {
  let mut packages = two_called_foo_and_a_consumer();
  packages[0] = json!({"name": "app", "version": "0.0.0", "dependencies": {"foo": "npm:bar@3.0.0"}});
  let statuses = found("foo", packages, json!({"preferVersion": "highestSemver"})).await;
  assert_eq!(statuses[2], "npm:bar@3.0.0 AliasPackageMismatch");
}

#[tokio::test]
async fn a_catalog_definition_is_not_judged_against_either() {
  for (group, status) in [
    (json!({"preferVersion": "highestSemver"}), "IsCatalogDefinition"),
    (json!({"policy": "sameMinor"}), "SatisfiesSameMinorGroup"),
  ] {
    let ctx = TestBuilder::new()
      .with_manifest_at("packages/a/package.json", json!({"name": "foo", "version": "1.0.0"}))
      .with_manifest_at("packages/b/package.json", json!({"name": "foo", "version": "2.0.0"}))
      .with_manifest_at(
        "packages/c/package.json",
        json!({"name": "c", "version": "0.0.0", "devDependencies": {"foo": "catalog:"}}),
      )
      .with_pnpm_catalogs("catalog:\n  foo: 1.5.0\n")
      .with_version_group(group)
      .run()
      .await;
    let definition = ctx.instances.iter().find(|i| i.descriptor.specifier.get_raw() == "1.5.0").unwrap();
    assert_eq!(definition.state.borrow().get_name(), status);
  }
}
