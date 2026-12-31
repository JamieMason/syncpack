use {
  crate::{
    instance::{FixableInstance::*, InstanceState, UnfixableInstance::*, ValidInstance::*},
    test::{
      after_fix::before_and_after_fix,
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

// ═══════════════════════════════════════════════════════════════════════
// Non-semver gate
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn non_semver_all_identical() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "alpha" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "alpha" }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsNonSemverButIdentical),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "alpha",
      expected: Some("alpha"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsNonSemverButIdentical),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "alpha",
      expected: Some("alpha"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn non_semver_differing() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "alpha" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "beta" }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(NonSemverMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "alpha",
      expected: Some("alpha"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(NonSemverMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "beta",
      expected: Some("beta"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Major mismatch gate
// ═══════════════════════════════════════════════════════════════════════

/// The state and expected specifier of `foo` in `package-b`, whose semver
/// group prefers `^`, beside `package-a` which has `other`.
async fn in_a_caret_semver_group(specifier: &str, other: &str) -> (InstanceState, String) {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "version": "0.0.0", "dependencies": {"foo": other}}),
      json!({"name": "package-b", "version": "0.0.0", "dependencies": {"foo": specifier}}),
    ])
    .with_semver_group(json!({"packages": ["package-b"], "range": "^"}))
    .with_version_group(json!({"dependencies": ["foo"], "policy": "sameMinor", "preferVersion": "highestSemver"}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of package-b").unwrap();
  let expected = instance.expected_specifier.borrow();
  (instance.state.borrow().clone(), expected.as_ref().unwrap().get_raw().to_string())
}

#[tokio::test]
async fn a_safe_range_is_left_alone_despite_a_wider_semver_group() {
  for specifier in ["2.0.0", "~2.0.0"] {
    assert_eq!(
      in_a_caret_semver_group(specifier, "2.0.0").await,
      (InstanceState::valid(SatisfiesSameMinorOverSemverRange), specifier.to_string()),
    );
  }
}

#[tokio::test]
async fn a_safe_range_is_kept_when_moved_to_another_minor() {
  assert_eq!(
    in_a_caret_semver_group("2.0.0", "2.1.0").await,
    (InstanceState::fixable(DiffersToHighestOrLowestSemverMinor), "2.1.0".to_string()),
  );
}

/// The state and expected specifier of each `foo`, in the order given.
async fn under_same_minor(prefer: Option<&str>, specifiers: &[&str]) -> Vec<(InstanceState, String)> {
  let packages = specifiers
    .iter()
    .enumerate()
    .map(|(n, foo)| json!({"name": format!("package-{n}"), "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  let mut group = json!({"dependencies": ["foo"], "policy": "sameMinor"});
  if let Some(prefer) = prefer {
    group["preferVersion"] = json!(prefer);
  }
  let ctx = TestBuilder::new().with_packages(packages).with_version_group(group).run().await;
  (0..specifiers.len())
    .map(|n| {
      let id = format!("foo in /dependencies of package-{n}");
      let instance = ctx.instances.iter().find(|i| i.id == id).unwrap();
      let expected = instance.expected_specifier.borrow();
      (instance.state.borrow().clone(), expected.as_ref().unwrap().get_raw().to_string())
    })
    .collect()
}

#[tokio::test]
async fn a_version_with_no_minor_is_written_as_the_others_are() {
  for (short, other, expected) in [
    ("^1", "^1.1.0", "~1.1.0"),
    ("1", "1.2.0", "1.2.0"),
    ("1", "1.2", "1.2"),
    ("*", "1.2.0", "~1.2.0"),
    ("npm:foo@^1", "1.2.0", "npm:foo@~1.2.0"),
  ] {
    for prefer in [None, Some("highestSemver"), Some("lowestSemver")] {
      assert_eq!(
        under_same_minor(prefer, &[short, other]).await[0],
        (InstanceState::fixable(SameMinorMissingMinorNumber), expected.to_string()),
        "{short} beside {other}, preferring {prefer:?}"
      );
    }
  }
}

#[tokio::test]
async fn a_version_with_no_minor_and_none_to_follow_is_unfixable() {
  for specifiers in [vec!["^1"], vec!["1", "~1"], vec!["latest"]] {
    for (state, expected) in under_same_minor(Some("highestSemver"), &specifiers).await {
      assert_eq!(state, InstanceState::unfixable(SameMinorNeedsMinorNumber), "{expected}");
    }
  }
}

#[tokio::test]
async fn a_version_with_no_minor_is_unfixable_when_the_others_disagree_without_a_preference() {
  let found = under_same_minor(None, &["^1", "1.1.0", "1.2.0"]).await;
  let states: Vec<InstanceState> = found.into_iter().map(|(state, _)| state).collect();
  assert_eq!(
    states,
    vec![
      InstanceState::unfixable(SameMinorNeedsMinorNumber),
      InstanceState::unfixable(SameMinorMismatch),
      InstanceState::unfixable(SameMinorMismatch),
    ]
  );
}

/// The target's patch is left out, so none is made up for the others.
#[tokio::test]
async fn a_target_with_no_patch_is_not_padded() {
  assert_eq!(
    under_same_minor(Some("highestSemver"), &["1.1.0", "1.2"]).await[0],
    (InstanceState::fixable(DiffersToHighestOrLowestSemverMinor), "1.2".to_string()),
  );
}

#[tokio::test]
async fn a_specifier_with_no_version_is_reported_and_the_others_are_still_judged() {
  for unversioned in ["alpha", "file:../x", "1.0.0 || 2.0.0"] {
    let found = under_same_minor(Some("highestSemver"), &["1.1.0", "1.2.0", unversioned]).await;
    let states: Vec<InstanceState> = found.into_iter().map(|(state, _)| state).collect();
    assert_eq!(
      states,
      vec![
        InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
        InstanceState::valid(SatisfiesSameMinorGroup),
        InstanceState::unfixable(SameMinorNonSemverMismatch),
      ],
      "{unversioned}"
    );
  }
}

#[tokio::test]
async fn a_specifier_with_no_version_is_not_counted_among_differing_majors() {
  let found = under_same_minor(None, &["1.0.0", "2.0.0", "alpha"]).await;
  let states: Vec<InstanceState> = found.into_iter().map(|(state, _)| state).collect();
  assert_eq!(
    states,
    vec![
      InstanceState::unfixable(SameMinorHasMajorMismatch),
      InstanceState::unfixable(SameMinorHasMajorMismatch),
      InstanceState::unfixable(SameMinorNonSemverMismatch),
    ]
  );
}

/// The state and expected specifier of the local `foo` 1.1.0, then of each
/// dependant in the order given.
async fn beside_a_local_package(prefer: Option<&str>, specifiers: &[&str]) -> Vec<(InstanceState, String)> {
  let mut packages: Vec<serde_json::Value> = specifiers
    .iter()
    .enumerate()
    .map(|(n, foo)| json!({"name": format!("package-{n}"), "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  packages.push(json!({"name": "foo", "version": "1.1.0"}));
  let mut group = json!({"dependencies": ["foo"], "policy": "sameMinor"});
  if let Some(prefer) = prefer {
    group["preferVersion"] = json!(prefer);
  }
  let ctx = TestBuilder::new().with_packages(packages).with_version_group(group).run().await;
  let dependants = (0..specifiers.len()).map(|n| format!("foo in /dependencies of package-{n}"));
  std::iter::once("foo in /version of foo".to_string())
    .chain(dependants)
    .map(|id| {
      let instance = ctx.instances.iter().find(|i| i.id == id).unwrap();
      let expected = instance.expected_specifier.borrow();
      (instance.state.borrow().clone(), expected.as_ref().unwrap().get_raw().to_string())
    })
    .collect()
}

#[tokio::test]
async fn the_local_package_decides_the_minor() {
  for prefer in [None, Some("highestSemver"), Some("lowestSemver")] {
    assert_eq!(
      beside_a_local_package(prefer, &["1.2.0", "^1.0.0", "^1", "workspace:*", "alpha"]).await,
      vec![
        (InstanceState::valid(IsLocalAndValid), "1.1.0".to_string()),
        (InstanceState::fixable(DiffersToLocalMinor), "1.1.0".to_string()),
        (InstanceState::fixable(DiffersToLocalMinor), "~1.1.0".to_string()),
        (InstanceState::fixable(SameMinorMissingMinorNumber), "~1.1.0".to_string()),
        (InstanceState::valid(SatisfiesLocal), "workspace:*".to_string()),
        (InstanceState::unfixable(SameMinorNonSemverMismatch), "alpha".to_string()),
      ],
      "preferring {prefer:?}"
    );
  }
}

#[tokio::test]
async fn another_major_than_the_local_package_is_left_for_you_to_choose() {
  let found = beside_a_local_package(Some("highestSemver"), &["2.0.0", "1.2.0"]).await;
  let mismatched = |expected: &str| (InstanceState::unfixable(SameMinorHasMajorMismatch), expected.to_string());
  // Nothing moves across a major, but the local version is what is expected
  assert_eq!(found, vec![mismatched("1.1.0"); 3]);
}

#[tokio::test]
async fn a_link_to_somewhere_other_than_the_local_package_cannot_be_compared() {
  let found = beside_a_local_package(Some("highestSemver"), &["link:../elsewhere"]).await;
  assert_eq!(found[1].0, InstanceState::unfixable(SameMinorNonSemverMismatch));
}

#[tokio::test]
async fn a_local_package_with_no_version_leaves_its_dependants_unfixable() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "foo"}),
      json!({"name": "package-a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
    ])
    .with_version_group(json!({"dependencies": ["foo"], "policy": "sameMinor"}))
    .run()
    .await;
  let state_of = |id: &str| ctx.instances.iter().find(|i| i.id == id).unwrap().state.borrow().get_name();
  assert_eq!(state_of("foo in /version of foo"), "InvalidLocalVersion");
  assert_eq!(state_of("foo in /dependencies of package-a"), "DependsOnInvalidLocalPackage");
}

#[tokio::test]
async fn major_mismatch_marks_all_unfixable() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "1.2.0" },
      "devDependencies": { "foo": "2.1.0" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "1.2.0",
      expected: Some("1.2.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "2.1.0",
      expected: Some("2.1.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn major_mismatch_with_ranges_marks_all_unfixable() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "^22.3.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "^22.3.1",
      expected: Some("^22.3.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn major_mismatch_even_with_prefer_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "1.2.0" },
      "devDependencies": { "foo": "2.1.0" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "1.2.0",
      expected: Some("1.2.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorHasMajorMismatch),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "2.1.0",
      expected: Some("2.1.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// All same MAJOR.MINOR — no semver group
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn satisfies_every_other_and_has_no_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "21.3.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.3.1",
      expected: Some("21.3.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn has_same_minor_and_compatible_semver_range_and_no_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "~21.3.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "~21.3.1",
      expected: Some("~21.3.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn same_minor_no_semver_group_unsafe_caret_range_on_disk() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "^21.3.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRange),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "^21.3.1",
      expected: Some("~21.3.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// All same MAJOR.MINOR — with semver group — safe preferred range
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn satisfies_every_other_and_matches_compatible_tilde_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "peerDependencies": { "foo": "~21.3.5" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: "~21.3.5",
      expected: Some("~21.3.5"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn satisfies_every_other_but_mismatches_compatible_tilde_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "peerDependencies": { "foo": "21.3.5" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: "21.3.5",
      expected: Some("~21.3.5"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn satisfies_every_other_and_matches_compatible_exact_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "~21.3.0" },
      "peerDependencies": { "foo": "21.3.5" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": ""
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "~21.3.0",
      expected: Some("~21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: "21.3.5",
      expected: Some("21.3.5"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// All same MAJOR.MINOR — with semver group — unsafe preferred range
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn has_semver_number_which_satisfies_every_other_but_range_matches_incompatible_caret_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "peerDependencies": { "foo": "^21.3.5" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "^"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRange),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: "^21.3.5",
      expected: Some("~21.3.5"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn has_semver_number_which_satisfies_every_other_but_range_mismatches_incompatible_caret_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "peerDependencies": { "foo": ">=21.3.5" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "^"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: ">=21.3.5",
      expected: Some("~21.3.5"),
      overridden: Some("^21.3.5"),
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Minor mismatch — preferVersion NOT set
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn has_different_minor_and_no_prefer_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "21.4.0" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorMismatch),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.0",
      expected: Some("21.4.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Minor mismatch — preferVersion: highestSemver — no semver group
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minor_mismatch_highest_no_semver_group_safe_range() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_no_semver_group_tilde_range_preserved() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "~21.3.0" },
      "devDependencies": { "foo": "21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "~21.3.0",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_no_semver_group_unsafe_caret_range_forced_to_tilde() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "^21.3.0" },
      "devDependencies": { "foo": "21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "^21.3.0",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Minor mismatch — preferVersion: highestSemver — with semver group
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minor_mismatch_highest_safe_tilde_semver_group_applied_to_fix_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "peerDependencies": { "foo": "21.4.1" }
    })])
    .with_semver_group(json!({
      "dependencyTypes": ["dev"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /peerDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_safe_tilde_semver_group_on_below_target_instance() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "packages": ["pkg-a"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_unsafe_caret_semver_group_forced_to_tilde_on_fix_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "^21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "packages": ["pkg-a"],
      "range": "^"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "^21.3.0",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Minor mismatch — preferVersion: lowestSemver
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minor_mismatch_lowest_no_semver_group_safe_range() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "lowestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_lowest_no_semver_group_unsafe_range_forced_to_tilde() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "^21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "lowestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "^21.4.1",
      expected: Some("~21.3.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Minor mismatch — preferVersion: highestSemver — at target minor,
// semver group interaction (same subtree as "all same MAJOR.MINOR")
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minor_mismatch_highest_at_target_no_semver_group_safe() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "my-project",
      "version": "1.0.0",
      "dependencies": { "foo": "21.3.0" },
      "devDependencies": { "foo": "21.4.1" }
    })])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  // Instance at 21.4.1 is at target minor — should be valid
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "my-project",
      id: "my-project in /version of my-project",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of my-project",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /devDependencies of my-project",
      actual: "21.4.1",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_at_target_unsafe_range_overridden() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "^21.4.1" }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRange),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "^21.4.1",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_at_target_matches_safe_tilde_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "peerDependencies": { "foo": "~21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /peerDependencies of pkg-b",
      actual: "~21.4.1",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_at_target_mismatches_safe_tilde_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "peerDependencies": { "foo": "21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "~"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /peerDependencies of pkg-b",
      actual: "21.4.1",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_at_target_matches_unsafe_caret_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "peerDependencies": { "foo": "^21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "^"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRange),
      dependency_name: "foo",
      id: "foo in /peerDependencies of pkg-b",
      actual: "^21.4.1",
      expected: Some("~21.4.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn minor_mismatch_highest_at_target_mismatches_unsafe_caret_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "peerDependencies": { "foo": ">=21.4.1" }
      }),
    ])
    .with_semver_group(json!({
      "dependencyTypes": ["peer"],
      "range": "^"
    }))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "21.3.0",
      expected: Some("21.4.1"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SameMinorOverridesSemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /peerDependencies of pkg-b",
      actual: ">=21.4.1",
      expected: Some("~21.4.1"),
      overridden: Some("^21.4.1"),
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// Three instances — one at target, two below — verifies multiple
// instances all get DiffersToHighestOrLowestSemverMinor
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minor_mismatch_highest_multiple_below_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "5.1.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "5.2.0" }
      }),
      json!({
        "name": "pkg-c",
        "version": "1.0.0",
        "dependencies": { "foo": "5.3.0" }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor",
      "preferVersion": "highestSemver"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-c",
      id: "pkg-c in /version of pkg-c",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "5.1.0",
      expected: Some("5.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "5.2.0",
      expected: Some("5.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-c",
      actual: "5.3.0",
      expected: Some("5.3.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

// ═══════════════════════════════════════════════════════════════════════
// All same minor — all valid — all patches differ (patch has no policy
// meaning)
// ═══════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn all_same_minor_different_patches_all_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": { "foo": "5.3.0" }
      }),
      json!({
        "name": "pkg-b",
        "version": "1.0.0",
        "dependencies": { "foo": "5.3.7" }
      }),
      json!({
        "name": "pkg-c",
        "version": "1.0.0",
        "dependencies": { "foo": "5.3.99" }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "policy": "sameMinor"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-a",
      id: "pkg-a in /version of pkg-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-b",
      id: "pkg-b in /version of pkg-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "pkg-c",
      id: "pkg-c in /version of pkg-c",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-a",
      actual: "5.3.0",
      expected: Some("5.3.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-b",
      actual: "5.3.7",
      expected: Some("5.3.7"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of pkg-c",
      actual: "5.3.99",
      expected: Some("5.3.99"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// `*` allows every minor, and here nothing names one to write instead. It
/// must be left as it is, in a semver group or not.
#[tokio::test]
async fn any_version_with_no_minor_to_follow_is_left_for_you_to_choose() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "package-a", "dependencies": { "foo": "*" } }),
      json!({ "name": "package-b", "dependencies": { "foo": "*" } }),
    ])
    .with_semver_group(json!({ "range": "~" }))
    .with_version_groups(vec![
      json!({ "dependencyTypes": ["local"], "isIgnored": true }),
      json!({ "dependencies": ["foo"], "policy": "sameMinor" }),
    ])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-b",
      id: "package-b in /version of package-b",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorNeedsMinorNumber),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "*",
      expected: Some("*"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameMinorNeedsMinorNumber),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "*",
      expected: Some("*"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// SameMinor permits `DiffersToHighestOrLowestSemverMinor`,
/// `SemverRangeMismatch`, `SameMinorOverridesSemverRange`,
/// `SameMinorOverridesSemverRangeMismatch`.
mod severity {
  use {super::*, crate::instance::Severity};

  /// Scenario: dependencies foo 21.3.0 vs devDependencies foo 21.4.1, same
  /// major different minor, preferVersion highestSemver. `21.3.0` →
  /// `DiffersToHighestOrLowestSemverMinor` Fixable, severity downgrades to
  /// `Warn`. `21.4.1` is `SatisfiesSameMinorGroup`.
  #[tokio::test]
  async fn differs_to_highest_or_lowest_semver_minor_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "devDependencies": { "foo": "21.4.1" }
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "preferVersion": "highestSemver",
        "severity": {"DiffersToHighestOrLowestSemverMinor": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.4.1"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /devDependencies of my-project",
        actual: "21.4.1",
        expected: Some("21.4.1"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// `severity: { DiffersToHighestOrLowestSemverMinor: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_highest_or_lowest_semver_minor_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "devDependencies": { "foo": "21.4.1" }
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "preferVersion": "highestSemver",
        "severity": {"DiffersToHighestOrLowestSemverMinor": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.4.1"),
        overridden: None,
        severity: Some(Severity::Error),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /devDependencies of my-project",
        actual: "21.4.1",
        expected: Some("21.4.1"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// Scenario: dependencies and peer both `21.3.5`; semver group on peer
  /// requires tilde. peer becomes `SemverRangeMismatch` (range fix). severity
  /// downgrades to `Warn`.
  #[tokio::test]
  async fn semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.5" },
        "peerDependencies": { "foo": "21.3.5" }
      })])
      .with_semver_group(json!({"dependencyTypes": ["peer"], "range": "~"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SemverRangeMismatch": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.5",
        expected: Some("21.3.5"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /peerDependencies of my-project",
        actual: "21.3.5",
        expected: Some("~21.3.5"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { SemverRangeMismatch: "error" }` → `Error`.
  #[tokio::test]
  async fn semver_range_mismatch_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.5" },
        "peerDependencies": { "foo": "21.3.5" }
      })])
      .with_semver_group(json!({"dependencyTypes": ["peer"], "range": "~"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SemverRangeMismatch": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.5",
        expected: Some("21.3.5"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /peerDependencies of my-project",
        actual: "21.3.5",
        expected: Some("~21.3.5"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: caret on disk is unsafe under sameMinor policy → no semver
  /// group, on-disk range `^21.3.1` is replaced with `~21.3.1`. State is
  /// `SameMinorOverridesSemverRange`. severity downgrades to `Warn`.
  #[tokio::test]
  async fn same_minor_overrides_semver_range_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "devDependencies": { "foo": "^21.3.1" }
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SameMinorOverridesSemverRange": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.3.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SameMinorOverridesSemverRange),
        dependency_name: "foo",
        id: "foo in /devDependencies of my-project",
        actual: "^21.3.1",
        expected: Some("~21.3.1"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { SameMinorOverridesSemverRange: "error" }` → `Error`.
  #[tokio::test]
  async fn same_minor_overrides_semver_range_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "devDependencies": { "foo": "^21.3.1" }
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SameMinorOverridesSemverRange": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.3.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SameMinorOverridesSemverRange),
        dependency_name: "foo",
        id: "foo in /devDependencies of my-project",
        actual: "^21.3.1",
        expected: Some("~21.3.1"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: exact `21.3.5` in peer mismatches caret semver group; under
  /// sameMinor policy `~` wins (~21.3.5) over caret. State is
  /// `SameMinorOverridesSemverRangeMismatch`. severity downgrades to `Warn`.
  #[tokio::test]
  async fn same_minor_overrides_semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "peerDependencies": { "foo": ">=21.3.5" }
      })])
      .with_semver_group(json!({"dependencyTypes": ["peer"], "range": "^"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SameMinorOverridesSemverRangeMismatch": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.3.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SameMinorOverridesSemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /peerDependencies of my-project",
        actual: ">=21.3.5",
        expected: Some("~21.3.5"),
        overridden: Some("^21.3.5"),
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { SameMinorOverridesSemverRangeMismatch: "error" }` → `Error`.
  #[tokio::test]
  async fn same_minor_overrides_semver_range_mismatch_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": { "foo": "21.3.0" },
        "peerDependencies": { "foo": ">=21.3.5" }
      })])
      .with_semver_group(json!({"dependencyTypes": ["peer"], "range": "^"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"SameMinorOverridesSemverRangeMismatch": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "my-project",
        id: "my-project in /version of my-project",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of my-project",
        actual: "21.3.0",
        expected: Some("21.3.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SameMinorOverridesSemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /peerDependencies of my-project",
        actual: ">=21.3.5",
        expected: Some("~21.3.5"),
        overridden: Some("^21.3.5"),
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// `IsBanned` is a Banned-only key; using it on a SameMinor group →
  /// `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_package(json!({
        "name": "my-project",
        "version": "1.0.0",
        "dependencies": {"foo": "1.0.0"}
      }))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameMinor",
        "severity": {"IsBanned": "warn"}
      }))
      .run()
      .await;
  }
}

/// What `foo` is left as beside `1.1` or `1.1.0`, once fixed and settled.
#[tokio::test]
async fn a_git_url_is_moved_to_a_minor_it_can_be_read_back_at() {
  for (written, other, expected) in [
    ("github:a/foo#semver:~1.0.0", "1.1.0", "github:a/foo#semver:~1.1.0"),
    ("github:a/foo#semver:~1.0.0", "1.1", "github:a/foo#semver:~1.1.0"),
    ("github:a/foo#semver:1.0.0", "1.1", "github:a/foo#semver:1.1.0"),
    ("github:a/foo#v1.0.0", "1.1", "1.1"),
    // The tag takes the target's specifier, but not a range which lets it move on
    ("github:a/foo#v1.0.0", "^1.1.0", "~1.1.0"),
  ] {
    let new = || {
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": written}}),
          json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": other}}),
        ])
        .with_version_group(json!({"dependencies": ["foo"], "policy": "sameMinor", "preferVersion": "highestSemver"}))
    };
    let [_, after] = before_and_after_fix(new).await;
    assert!(
      after[0].starts_with(&format!("a {expected} SatisfiesSameMinorGroup")),
      "{written} beside {other}: {after:?}"
    );
  }
}
