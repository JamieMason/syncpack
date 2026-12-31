use {
  crate::{
    cli::UpdateTarget,
    test::{after_fix::before_and_after_fix, after_update::update_then_lint, builder::TestBuilder},
  },
  serde_json::{Value, json},
};

/// The state and expected specifier of `foo` in `package-0`, `package-1` and
/// so on, in a group with this rule, `package-0` also in a semver group when
/// given its range. `foo` and `bar` are developed here.
async fn judged(rule: Value, semver_range: Option<&str>, specifiers: &[&str]) -> Vec<String> {
  let mut packages: Vec<Value> = specifiers
    .iter()
    .enumerate()
    .map(|(n, foo)| json!({"name": format!("package-{n}"), "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  packages.extend(["foo", "bar"].map(|name| json!({"name": name, "version": "1.0.0"})));
  let mut group = json!({"dependencies": ["foo"]});
  group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  let mut builder = TestBuilder::new().with_packages(packages).with_version_group(group);
  if let Some(range) = semver_range {
    builder = builder.with_semver_group(json!({"packages": ["package-0"], "range": range}));
  }
  let ctx = builder.run().await;
  (0..specifiers.len())
    .map(|n| {
      let id = format!("foo in /dependencies of package-{n}");
      let instance = ctx.instances.iter().find(|i| i.id == id).unwrap();
      let expected = instance.expected_specifier.borrow();
      let expected = expected.as_ref().map(|specifier| specifier.get_raw().to_string());
      format!("{} {}", instance.state.borrow().get_name(), expected.unwrap_or_default())
    })
    .collect()
}

#[tokio::test]
async fn an_alias_in_place_of_a_local_package_is_never_rewritten() {
  let others = [
    (json!({"preferVersion": "highestSemver"}), "IsIdenticalToLocal 1.0.0"),
    (json!({"preferVersion": "lowestSemver"}), "IsIdenticalToLocal 1.0.0"),
    (json!({"policy": "sameRange"}), "SatisfiesSameRangeGroup 1.0.0"),
    (json!({"policy": "sameMinor"}), "SatisfiesSameMinorGroup 1.0.0"),
    (json!({"snapTo": ["package-1"]}), "IsIdenticalToLocal 1.0.0"),
  ];
  for (rule, other) in others {
    for alias in [
      "npm:bar@1.0.0",
      "npm:bar@2.0.0",
      "npm:bar",
      "npm:@scope/foo@1.0.0",
      "workspace:bar@*",
    ] {
      for range in [None, Some("^"), Some("*"), Some("<")] {
        assert_eq!(
          judged(rule.clone(), range, &[alias, "1.0.0"]).await,
          [format!("AliasPackageMismatch {alias}"), other.to_string()],
          "{alias} in {range:?} under {rule}"
        );
      }
    }
  }
}

#[tokio::test]
async fn an_alias_of_the_local_package_itself_is_judged_as_before() {
  for alias in ["npm:foo@1.0.0", "workspace:foo@*", "workspace:../foo"] {
    let found = judged(json!({"preferVersion": "highestSemver"}), None, &[alias]).await;
    assert!(!found[0].starts_with("AliasPackageMismatch"), "{alias}: {found:?}");
  }
}

/// The state of `foo` in `a`, `b` and so on, with no local package.
async fn without_a_local_package(rule: Value, specifiers: &[&str]) -> Vec<String> {
  let packages = ["a", "b", "c"]
    .iter()
    .zip(specifiers)
    .map(|(name, foo)| json!({"name": name, "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  let mut group = json!({"dependencies": ["foo"]});
  group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  let ctx = TestBuilder::new().with_packages(packages).with_version_group(group).run().await;
  ["a", "b", "c"]
    .iter()
    .take(specifiers.len())
    .map(|name| {
      let id = format!("foo in /dependencies of {name}");
      ctx.instances.iter().find(|i| i.id == id).unwrap().state.borrow().get_name()
    })
    .collect()
}

#[tokio::test]
async fn an_alias_of_another_package_is_left_out_by_groups_which_choose_a_version() {
  for (rule, other) in [
    (json!({"preferVersion": "highestSemver"}), "IsHighestOrLowestSemver"),
    (json!({"preferVersion": "lowestSemver"}), "IsHighestOrLowestSemver"),
    (json!({"policy": "sameRange"}), "SatisfiesSameRangeGroup"),
    (json!({"policy": "sameMinor"}), "SatisfiesSameMinorGroup"),
  ] {
    for alias in ["npm:bar@1.0.0", "npm:bar@2.0.0", "npm:bar"] {
      assert_eq!(
        without_a_local_package(rule.clone(), &[alias, "1.0.0"]).await,
        ["AliasPackageMismatch", other],
        "{alias} under {rule}"
      );
    }
  }
}

#[tokio::test]
async fn aliases_of_two_other_packages_are_both_reported() {
  let found = without_a_local_package(json!({"preferVersion": "highestSemver"}), &["npm:bar@1.0.0", "npm:baz@1.0.0"]).await;
  assert_eq!(found, ["AliasPackageMismatch", "AliasPackageMismatch"]);
}

#[tokio::test]
async fn a_name_which_installs_one_package_is_judged_as_before() {
  for specifiers in [["npm:bar@1.0.0", "npm:bar@2.0.0"], ["npm:foo@1.0.0", "2.0.0"]] {
    let found = without_a_local_package(json!({"preferVersion": "highestSemver"}), &specifiers).await;
    assert_eq!(
      found,
      ["DiffersToHighestOrLowestSemver", "IsHighestOrLowestSemver"],
      "{specifiers:?}"
    );
  }
}

#[tokio::test]
async fn a_specifier_which_does_not_say_what_it_installs_makes_no_alias_a_mismatch() {
  for other in ["file:../foo", "link:../foo", "github:user/foo", "https://example.com/foo.tgz"] {
    let found = without_a_local_package(json!({"preferVersion": "highestSemver"}), &["npm:bar@1.0.0", other]).await;
    assert_ne!(found[0], "AliasPackageMismatch", "{other}");
  }
}

/// The target or the pin was chosen by whoever wrote the config.
#[tokio::test]
async fn an_alias_is_rewritten_to_a_target_or_a_pin_which_was_named() {
  let pinned = without_a_local_package(json!({"pinVersion": "1.0.0"}), &["npm:bar@1.0.0", "1.0.0"]).await;
  assert_eq!(pinned, ["DiffersToPin", "IsIdenticalToPin"]);

  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "npm:bar@1.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}))
    .run()
    .await;
  let follower = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of follower").unwrap();
  assert_eq!(follower.state.borrow().get_name(), "DiffersToSnapTarget");
}

/// The alias has the higher version, and is still not the one added.
#[tokio::test]
async fn an_alias_is_shown_as_moving_to_the_catalog_fix_will_add_its_name_to() {
  let new = || {
    TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  other: ^1.0.0\n")
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"], "policy": "catalog"}))
  };
  let [before, after] = before_and_after_fix(new).await;
  assert_eq!(
    before,
    ["a 1.0.0 MissingFromCatalog catalog:", "b npm:bar@2.0.0 MissingFromCatalog catalog:"]
  );
  assert_eq!(
    after,
    [
      "a catalog: IsCatalog catalog:",
      "b catalog: IsCatalog catalog:",
      "pnpm-workspace.yaml 1.0.0 IsCatalogDefinition 1.0.0",
    ]
  );
  let ctx = new().run().await;
  let added: Vec<String> = ctx.instances.iter().map(|i| format!("{:?}", i.state.borrow())).collect();
  assert!(added.iter().all(|state| !state.contains("npm:bar")), "{added:?}");
}

/// No catalog gains the dependency, so nothing says to replace the alias.
#[tokio::test]
async fn an_alias_is_reported_when_no_catalog_will_gain_its_name() {
  for (catalogs, others) in [
    ("catalog:\n  other: ^1.0.0\n", ["npm:baz@1.0.0", "npm:baz@1.0.0"]),
    (
      "catalog:\n  other: ^1.0.0\ncatalogs:\n  next:\n    other: ^2.0.0\n",
      ["1.0.0", "1.0.0"],
    ),
  ] {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(catalogs)
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": others[0]}}),
        json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"], "policy": "catalog"}))
      .run()
      .await;
    let alias = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of b").unwrap();
    assert_eq!(alias.state.borrow().get_name(), "AliasPackageMismatch", "{catalogs}");
  }
}

#[tokio::test]
async fn an_alias_is_rewritten_to_a_catalog_which_defines_its_name() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  foo: ^1.0.0\n")
    .with_packages(vec![
      json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"], "policy": "catalog"}))
    .run()
    .await;
  let alias = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of b").unwrap();
  assert_eq!(alias.state.borrow().get_name(), "NotUsingCatalog");
}

/// `fix` writes `catalog:` over `1.2.0`, so nothing else would then say which
/// package the name installs.
#[tokio::test]
async fn an_alias_follows_the_catalog_the_others_reference_at_once() {
  for prefer in ["highestSemver", "lowestSemver"] {
    for (catalogs, added) in [("catalog:\n  foo: 1.2.0\n", ""), ("catalog:\n  other: ^1.0.0\n", "foo")] {
      let new = || {
        TestBuilder::new()
          .with_pnpm_catalogs(catalogs)
          .with_packages(vec![
            json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "catalog:"}}),
            json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
            json!({"name": "c", "version": "0.0.0", "dependencies": {"foo": "1.2.0"}}),
          ])
          .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"], "preferVersion": prefer}))
      };
      let [before, after] = before_and_after_fix(new).await;
      assert!(
        before[1].starts_with("b npm:bar@2.0.0 ") && before[1].ends_with(" catalog:"),
        "{before:?} {added}"
      );
      assert_eq!(
        &after[..3],
        [
          "a catalog: IsCatalog catalog:",
          "b catalog: IsCatalog catalog:",
          "c catalog: IsCatalog catalog:"
        ]
      );
    }
  }
}

/// Only the alias is left to say which version the name should have, and the
/// catalog already says it.
#[tokio::test]
async fn an_alias_alone_beside_a_catalog_reference_follows_it() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  foo: 1.0.0\n")
    .with_packages(vec![
      json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "catalog:"}}),
      json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
      json!({"name": "c", "version": "0.0.0", "dependencies": {"foo": "npm:foo@1.0.0"}}),
      json!({"name": "d", "version": "0.0.0", "dependencies": {"foo": "npm:baz@1.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"]}))
    .run()
    .await;
  let alias = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of b").unwrap();
  assert_eq!(alias.state.borrow().get_name(), "DiffersToCatalog");
}

/// The package developed here outranks the catalog.
#[tokio::test]
async fn an_alias_of_a_local_package_is_reported_beside_a_catalog_reference() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  foo: 1.0.0\n")
    .with_packages(vec![
      json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "catalog:"}}),
      json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@2.0.0"}}),
      json!({"name": "foo", "version": "1.0.0"}),
    ])
    .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod", "local"]}))
    .run()
    .await;
  let alias = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of b").unwrap();
  assert_eq!(alias.state.borrow().get_name(), "AliasPackageMismatch");
}

/// `update` asks the registry for `foo`, so what it sends back are versions of
/// `foo` and of no other package.
#[tokio::test]
async fn update_writes_no_version_of_a_dependency_on_an_alias_of_another_package() {
  for alias_group in [json!({"preferVersion": "highestSemver"}), json!({"policy": "semverRangeOnly"})] {
    let new = || {
      let mut group = json!({"dependencies": ["foo"], "specifierTypes": ["alias"]});
      group.as_object_mut().unwrap().extend(alias_group.as_object().unwrap().clone());
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
          json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@1.0.0"}}),
        ])
        .with_version_group(group)
    };
    let found = update_then_lint(new, json!(["1.0.0", "2.0.0"])).await;
    assert!(found[0].starts_with("a 2.0.0 "), "{alias_group}: {found:?}");
    assert!(found[1].starts_with("b npm:bar@1.0.0 "), "{alias_group}: {found:?}");
  }
}

/// The follower is reported as differing before the update, so does not hold
/// its target back.
#[tokio::test]
async fn an_alias_of_another_package_does_not_hold_back_the_target_it_differs_from() {
  let new = || {
    TestBuilder::new()
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": "npm:bar@1.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "packages": ["b"], "snapTo": ["a"]}))
  };
  let found = update_then_lint(new, json!(["1.0.0", "2.0.0"])).await;
  assert_eq!(found, ["a 2.0.0 IsHighestOrLowestSemver", "b 2.0.0 IsIdenticalToSnapTarget"]);
}

#[tokio::test]
async fn update_writes_no_version_of_a_dependency_on_a_catalog_alias_of_another_package() {
  let ctx = TestBuilder::new()
    .with_pnpm_catalogs("catalog:\n  foo: npm:bar@1.0.0\n")
    .with_packages(vec![json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}})])
    .with_version_group(json!({"dependencies": ["foo"], "dependencyTypes": ["prod"]}))
    .with_registry_updates(json!({"foo": ["1.0.0", "2.0.0"]}))
    .with_update_target(UpdateTarget::Latest)
    .run()
    .await;
  let definition = ctx
    .instances
    .iter()
    .find(|i| i.id == "foo in /catalog of pnpm-workspace.yaml")
    .unwrap();
  let plain = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of a").unwrap();
  assert_eq!(plain.state.borrow().get_name(), "DiffersToNpmRegistry");
  assert_eq!(definition.state.borrow().get_name(), "IsCatalogDefinition");
}

/// `fix` writes such a URL over registry versions, and the alias must still be
/// reported once it has.
#[tokio::test]
async fn a_git_url_with_a_version_is_taken_to_install_the_package_of_its_name() {
  for others in [
    ["github:user/foo#v3.0.0", "github:user/foo#v3.0.0"],
    ["github:user/foo#v3.0.0", "1.0.0"],
  ] {
    let specifiers = ["npm:bar@1.0.0", others[0], others[1]];
    let found = without_a_local_package(json!({"preferVersion": "highestSemver"}), &specifiers).await;
    assert_eq!(found[0], "AliasPackageMismatch", "{others:?}");
  }
}
