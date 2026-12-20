use {
  crate::{
    instance::{FixableInstance::*, InstanceState, SuspectInstance::*, UnfixableInstance::*, ValidInstance::*},
    test::{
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
      "peerDependencies": { "foo": "21.3.5" }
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
      actual: "21.3.5",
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
        "peerDependencies": { "foo": "21.4.1" }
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
      actual: "21.4.1",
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

/// A specifier such as `*` has no version to apply a range prefix to, so the
/// sameMinor group cannot correct it. It must be left as-is instead of
/// panicking, both when it is in a semver group and when it is not.
#[tokio::test]
async fn instance_whose_specifier_cannot_take_a_range_is_left_as_is() {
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
      state: InstanceState::valid(SatisfiesSameMinorGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "*",
      expected: Some("*"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameMinorGroup),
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
        "peerDependencies": { "foo": "21.3.5" }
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
        actual: "21.3.5",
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
        "peerDependencies": { "foo": "21.3.5" }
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
        actual: "21.3.5",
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

/// An entry of a catalog owned by a config dependency is the target of the
/// instances in its major version, and keeps the major guard
mod read_only_entries {
  use {
    super::*,
    crate::test::read_only::{POLICY, consumer, consumer_left_as_is, entry, local, local_at, package},
  };

  fn project(consumer_specifier: &str) -> TestBuilder {
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
  }

  #[tokio::test]
  async fn another_minor_of_the_same_major_is_fixed_to_the_entry() {
    let ctx = project("19.0.5").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "pkg-a", "19.0.5", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn another_major_is_not_fixed_to_the_entry() {
    let ctx = project("18.3.1").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorHasMajorMismatch), "react", "pkg-a", "18.3.1"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn the_same_specifier_as_the_entry_is_valid() {
    let ctx = project("~19.1.0").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(IsIdenticalToReadOnly), "react", "pkg-a", "~19.1.0", "~19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn read_only_entries_which_mismatch_leave_the_other_instances_unfixable() {
    let ctx = project("19.0.5")
      .with_config_dependency_catalog("@acme/other", "extra", &[("react", "~19.2.0")])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "19.0.5"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "~19.2.0"),
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_the_entry_keeps_its_reference() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "react19", &[("react", "~19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react19"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(
        InstanceState::valid(IsCatalog),
        "react",
        "pkg-a",
        "catalog:react19",
        "catalog:react19",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "react19", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn an_editable_catalog_entry_is_not_rewritten_to_match_the_entry() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.1.0")])
      .with_pnpm_catalogs("catalogs:\n  other:\n    react: 19.0.0\n")
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.0", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
      entry(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "pnpm-workspace.yaml",
        "other",
        "19.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn an_editable_catalog_entry_is_not_rewritten_beside_an_entry_which_allows_other_minors() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.1.0")])
      .with_pnpm_catalogs("catalogs:\n  other:\n    react: 19.0.0\n")
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "shared",
        "^19.1.0",
      ),
      entry(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "pnpm-workspace.yaml",
        "other",
        "19.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn the_version_of_a_local_package_is_not_fixed_to_the_entry() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("ui", "~1.0.0")])
      .with_packages(vec![
        json!({"name": "ui", "version": "1.2.0"}),
        package("pkg-a", json!({"ui": "~1.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["ui"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameMinorMismatch),
        ..local_at("ui", "1.2.0")
      },
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorMismatch), "ui", "pkg-a", "~1.0.0"),
      ExpectedInstance {
        expected: Some("1.2.0"),
        ..entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "~1.0.0")
      },
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_an_entry_which_differs_to_a_local_package_is_stale() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("ui", "~1.0.0")])
      .with_packages(vec![
        json!({"name": "ui", "version": "1.2.0"}),
        package("pkg-b", json!({"ui": "catalog:x"})),
      ])
      .with_version_group(json!({"dependencies": ["ui"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameMinorMismatch),
        ..local_at("ui", "1.2.0")
      },
      local("pkg-b"),
      consumer_left_as_is(InstanceState::suspect(DependsOnStaleReadOnlyEntry), "ui", "pkg-b", "catalog:x"),
      ExpectedInstance {
        expected: Some("1.2.0"),
        ..entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "~1.0.0")
      },
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_a_current_entry_is_compared_by_the_entry_specifier() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "19.1.0")])
      .with_packages(vec![
        json!({"name": "react", "version": "19.1.0"}),
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "19.1.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameMinorGroup),
        ..local_at("react", "19.1.0")
      },
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-b", "19.1.0", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn a_link_entry_is_left_out_of_the_group() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "link:./x")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "19.1.0"})),
        package("pkg-b", json!({"react": "19.1.2"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.0", "19.1.0"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-b", "19.1.2", "19.1.2"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "link:./x"),
    ]);
  }

  /// Entries which name no version, left out like a `link:` entry is
  const ENTRIES_WHICH_NAME_NO_VERSION: [&str; 9] = [
    "beta",
    "https://example.com/react.tgz",
    "github:o/r",
    "workspace:*",
    "workspace:^",
    "npm:react",
    "*",
    "latest",
    "file:../vendor/react",
  ];

  fn project_of(entry_specifier: &str) -> TestBuilder {
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
  }

  #[tokio::test]
  async fn an_entry_which_names_no_version_is_left_out_of_the_group() {
    for entry_specifier in ENTRIES_WHICH_NAME_NO_VERSION {
      for strict in [false, true] {
        let ctx = project_of(entry_specifier)
          .with_strict(strict)
          .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
          .run()
          .await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.0", "19.1.0"),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  #[tokio::test]
  async fn the_instances_beside_an_entry_which_names_no_version_are_judged_among_themselves() {
    for entry_specifier in ENTRIES_WHICH_NAME_NO_VERSION {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![
          package("pkg-a", json!({"react": "19.1.0"})),
          package("pkg-b", json!({"react": "19.2.0"})),
        ])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        local("pkg-b"),
        consumer_left_as_is(InstanceState::unfixable(SameMinorMismatch), "react", "pkg-a", "19.1.0"),
        consumer_left_as_is(InstanceState::unfixable(SameMinorMismatch), "react", "pkg-b", "19.2.0"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn the_instances_beside_an_entry_which_names_no_version_are_fixed_to_each_other() {
    for entry_specifier in ENTRIES_WHICH_NAME_NO_VERSION {
      let ctx = TestBuilder::new()
        .with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
        .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor", "preferVersion": "highestSemver"}))
        .with_packages(vec![
          package("pkg-a", json!({"react": "19.1.0"})),
          package("pkg-b", json!({"react": "19.2.0"})),
        ])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        local("pkg-b"),
        consumer(
          InstanceState::fixable(DiffersToHighestOrLowestSemverMinor),
          "react",
          "pkg-a",
          "19.1.0",
          "19.2.0",
        ),
        consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-b", "19.2.0", "19.2.0"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn entries_which_name_no_version_and_mismatch_leave_the_other_instances_valid() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("next", "beta")])
      .with_config_dependency_catalog("@acme/other", "extra", &[("next", "canary")])
      .with_packages(vec![package("pkg-a", json!({"next": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["next"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "next", "pkg-a", "19.1.0", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", POLICY, "shared", "beta"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", "@acme/other", "extra", "canary"),
    ]);
  }

  #[tokio::test]
  async fn an_entry_which_names_no_version_does_not_mismatch_an_entry_which_does() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("next", "beta")])
      .with_config_dependency_catalog("@acme/other", "extra", &[("next", "~19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"next": "19.0.5"}))])
      .with_version_group(json!({"dependencies": ["next"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "next", "pkg-a", "19.0.5", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", POLICY, "shared", "beta"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", "@acme/other", "extra", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn an_entry_which_names_no_version_leaves_a_catalog_user_of_it_as_it_is() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "tags", &[("next", "beta")])
      .with_packages(vec![package("pkg-a", json!({"next": "catalog:tags"}))])
      .with_version_group(json!({"dependencies": ["next"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(IsCatalog), "next", "pkg-a", "catalog:tags", "catalog:tags"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", POLICY, "tags", "beta"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_catalog_users_of_the_entry_is_pointed_at_the_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "~19.1.0")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "19.0.5"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::fixable(DiffersToCatalog), "react", "pkg-b", "19.0.5", "catalog:pol"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn an_instance_identical_to_the_entry_is_fixed_when_a_semver_group_requires_another_range() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.1.2")])
      .with_packages(vec![package("pkg-a", json!({"react": "~19.1.2"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .with_semver_group(json!({"packages": ["pkg-a"], "range": ""}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(SemverRangeMismatch), "react", "pkg-a", "~19.1.2", "19.1.2"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.2"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_users_of_several_catalogs_is_not_pointed_at_either() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "~19.1.2")])
      .with_config_dependency_catalog("@acme/other", "pol2", &[("react", "~19.1.2")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "catalog:pol2"})),
        package("pkg-c", json!({"react": "19.0.5"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      local("pkg-c"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-b", "catalog:pol2", "catalog:pol2"),
      consumer_left_as_is(
        InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree),
        "react",
        "pkg-c",
        "19.0.5",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "~19.1.2"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "pol2", "~19.1.2"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_users_of_a_read_only_and_an_editable_catalog_is_not_pointed_at_either() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "~19.1.2")])
      .with_pnpm_catalogs("catalogs:\n  mine:\n    react: ~19.1.2\n")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "catalog:mine"})),
        package("pkg-c", json!({"react": "19.0.5"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      local("pkg-c"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-b", "catalog:mine", "catalog:mine"),
      consumer_left_as_is(
        InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree),
        "react",
        "pkg-c",
        "19.0.5",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "~19.1.2"),
      entry(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "pnpm-workspace.yaml",
        "mine",
        "~19.1.2",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_of_another_major_beside_an_uninstalled_catalog_user_and_an_unrelated_entry_depends_on_the_uninstalled_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.1.0")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(
        InstanceState::suspect(DependsOnUninstalledCatalog),
        "react",
        "pkg-a",
        "catalog:miss",
      ),
      consumer_left_as_is(InstanceState::suspect(DependsOnUninstalledCatalog), "react", "pkg-b", "^18.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_of_another_major_beside_an_uninstalled_catalog_user_and_a_file_entry_depends_on_the_uninstalled_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "file:../vendor/react")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(
        InstanceState::suspect(DependsOnUninstalledCatalog),
        "react",
        "pkg-a",
        "catalog:miss",
      ),
      consumer_left_as_is(InstanceState::suspect(DependsOnUninstalledCatalog), "react", "pkg-b", "^18.0.0"),
      entry(
        InstanceState::valid(IsReadOnlyAndValid),
        "react",
        POLICY,
        "shared",
        "file:../vendor/react",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_of_another_major_beside_users_of_an_uninstalled_and_a_read_only_catalog_differs_to_catalogs_which_disagree() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.0.0")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
        package("pkg-c", json!({"react": "catalog:pol"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      local("pkg-c"),
      consumer_left_as_is(
        InstanceState::suspect(DependsOnUninstalledCatalog),
        "react",
        "pkg-a",
        "catalog:miss",
      ),
      consumer_left_as_is(
        InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree),
        "react",
        "pkg-b",
        "^18.0.0",
      ),
      consumer_left_as_is(InstanceState::valid(IsCatalog), "react", "pkg-c", "catalog:pol"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_users_of_two_read_only_catalogs_which_mismatch_differs_to_catalogs_which_disagree() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.0.0")])
      .with_config_dependency_catalog("@acme/other", "pol2", &[("react", "^19.1.0")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
        package("pkg-c", json!({"react": "catalog:pol2"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      local("pkg-c"),
      consumer_left_as_is(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol"),
      consumer_left_as_is(
        InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree),
        "react",
        "pkg-b",
        "^18.0.0",
      ),
      consumer_left_as_is(InstanceState::valid(IsCatalog), "react", "pkg-c", "catalog:pol2"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "pol2", "^19.1.0"),
    ]);
  }

  /// Entries which allow a version of more than one MAJOR.MINOR
  const ENTRIES_WHICH_ALLOW_OTHER_MINORS: [&str; 11] = [
    "^19.1.0",
    ">=19.1.0",
    ">19.1.0",
    "<19.1.0",
    "<=19.1.0",
    "19",
    "~19",
    "^19",
    "19.x",
    "19.1.0 || 19.2.0",
    ">=19.1.0 <20.0.0",
  ];

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_the_entry_and_a_direct_instance() {
    for entry_specifier in ENTRIES_WHICH_ALLOW_OTHER_MINORS {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.1.0"),
        entry(
          InstanceState::unfixable(SameMinorBlockedByReadOnly),
          "react",
          POLICY,
          "shared",
          entry_specifier,
        ),
      ]);
    }
  }

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_a_direct_instance_of_another_major_and_one_at_another_minor() {
    for consumer_specifier in ["^18.0.0", "19.0.5", "~19.2.0", "latest"] {
      let ctx = project_of("^19.1.0")
        .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(
          InstanceState::unfixable(SameMinorBlockedByReadOnly),
          "react",
          "pkg-a",
          consumer_specifier,
        ),
        entry(
          InstanceState::unfixable(SameMinorBlockedByReadOnly),
          "react",
          POLICY,
          "shared",
          "^19.1.0",
        ),
      ]);
    }
  }

  #[tokio::test]
  async fn an_instance_identical_to_an_entry_which_allows_other_minors_is_blocked_not_identical() {
    let ctx = project_of("^19.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "^19.1.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "^19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "shared",
        "^19.1.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_a_catalog_user_of_it() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "react19", &[("react", "^19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react19"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        "pkg-a",
        "catalog:react19",
      ),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "react19",
        "^19.1.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_a_direct_instance_beside_a_catalog_user_of_it() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.1.0")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "19.0.5"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        "pkg-a",
        "catalog:pol",
      ),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-b", "19.0.5"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "pol",
        "^19.1.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_semver_group_makes_no_difference_to_an_entry_which_allows_other_minors() {
    for range in ["", "~", "^", ">=", "*"] {
      let ctx = project_of("^19.1.0")
        .with_packages(vec![package("pkg-a", json!({"react": "19.0.5"}))])
        .with_semver_group(json!({"packages": ["pkg-a"], "range": range}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.0.5"),
        entry(
          InstanceState::unfixable(SameMinorBlockedByReadOnly),
          "react",
          POLICY,
          "shared",
          "^19.1.0",
        ),
      ]);
    }
  }

  #[tokio::test]
  async fn entries_which_mismatch_are_reported_as_a_mismatch_even_when_they_allow_other_minors() {
    let ctx = project_of("^19.1.0")
      .with_config_dependency_catalog("@acme/other", "extra", &[("react", "^19.2.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "^19.2.0"),
    ]);
  }

  const ENTRY_OWNERS: [(&str, &str); 3] = [(POLICY, "shared"), ("@acme/other", "extra"), ("@acme/third", "third")];

  /// One catalog for each of `specifiers`, each owned by another config dependency
  fn entries_of(specifiers: &[&str], group: serde_json::Value, direct: &str) -> TestBuilder {
    let mut builder = TestBuilder::new()
      .with_packages(vec![package("pkg-a", json!({"react": direct}))])
      .with_version_group(group);
    for ((owner, catalog), specifier) in ENTRY_OWNERS.iter().zip(specifiers) {
      builder = builder.with_config_dependency_catalog(owner, catalog, &[("react", specifier)]);
    }
    builder
  }

  fn valid_entries(specifiers: &[&'static str]) -> Vec<ExpectedInstance> {
    ENTRY_OWNERS
      .iter()
      .zip(specifiers)
      .map(|((owner, catalog), specifier)| entry(InstanceState::valid(IsReadOnlyAndValid), "react", owner, catalog, specifier))
      .collect()
  }

  fn same_minor() -> serde_json::Value {
    json!({"dependencies": ["react"], "policy": "sameMinor"})
  }

  fn same_minor_preferring(prefer: &str) -> serde_json::Value {
    json!({"dependencies": ["react"], "policy": "sameMinor", "preferVersion": prefer})
  }

  /// `direct` beside entries which agree on their minor is `state` and should be `expected`
  async fn agreeing_entries_judge(
    specifiers: &[&'static str],
    group: serde_json::Value,
    direct: &'static str,
    state: InstanceState,
    expected: &'static str,
  ) {
    let ctx = entries_of(specifiers, group, direct).run().await;
    let mut instances = vec![local("pkg-a"), consumer(state, "react", "pkg-a", direct, expected)];
    instances.extend(valid_entries(specifiers));
    expect(&ctx).to_have_instances(instances);
  }

  #[tokio::test]
  async fn entries_which_agree_on_the_minor_leave_instances_on_that_minor_valid_whatever_their_patch() {
    for direct in ["19.1.3", "~19.1.9"] {
      agreeing_entries_judge(
        &["19.1.0", "19.1.5"],
        same_minor(),
        direct,
        InstanceState::valid(SatisfiesSameMinorGroup),
        direct,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn an_instance_identical_to_one_of_the_entries_which_agree_on_the_minor_is_identical() {
    agreeing_entries_judge(
      &["19.1.0", "19.1.5"],
      same_minor(),
      "19.1.5",
      InstanceState::valid(IsIdenticalToReadOnly),
      "19.1.5",
    )
    .await;
  }

  #[tokio::test]
  async fn another_minor_is_fixed_to_the_lowest_entry_when_the_group_has_no_preferred_version() {
    agreeing_entries_judge(
      &["19.1.5", "~19.1.0"],
      same_minor(),
      "19.0.3",
      InstanceState::fixable(DiffersToReadOnlyMinor),
      "19.1.0",
    )
    .await;
  }

  #[tokio::test]
  async fn another_minor_is_fixed_to_the_highest_or_lowest_entry_as_the_group_prefers() {
    for (prefer, expected) in [("highestSemver", "19.1.5"), ("lowestSemver", "19.1.0")] {
      agreeing_entries_judge(
        &["19.1.0", "19.1.5"],
        same_minor_preferring(prefer),
        "19.0.3",
        InstanceState::fixable(DiffersToReadOnlyMinor),
        expected,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn the_fix_to_entries_which_agree_on_the_minor_keeps_the_form_of_the_instance() {
    for (direct, expected) in [
      ("19.0.3", "19.1.0"),
      ("~19.0.3", "~19.1.0"),
      ("^19.0.3", "~19.1.0"),
      ("npm:react@19.0.3", "npm:react@19.1.0"),
      ("^19", "~19.1.0"),
      ("19", "19.1.0"),
    ] {
      agreeing_entries_judge(
        &["19.1.0", "19.1.5"],
        same_minor(),
        direct,
        InstanceState::fixable(DiffersToReadOnlyMinor),
        expected,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn the_fix_to_entries_which_agree_on_the_minor_follows_the_range_of_the_semver_group() {
    for (range, expected) in [("", "19.1.0"), ("~", "~19.1.0"), ("^", "~19.1.0")] {
      let ctx = entries_of(&["19.1.0", "19.1.5"], same_minor(), "19.0.3")
        .with_semver_group(json!({"packages": ["pkg-a"], "range": range}))
        .run()
        .await;
      let mut instances = vec![
        local("pkg-a"),
        consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "pkg-a", "19.0.3", expected),
      ];
      instances.extend(valid_entries(&["19.1.0", "19.1.5"]));
      expect(&ctx).to_have_instances(instances);
    }
  }

  #[tokio::test]
  async fn entries_in_different_forms_which_agree_on_the_minor_are_one_target() {
    let specifiers = ["19.1.0", "npm:react@19.1.2", "github:acme/react#v19.1.0"];
    agreeing_entries_judge(
      &specifiers,
      same_minor(),
      "^19.2.0",
      InstanceState::fixable(DiffersToReadOnlyMinor),
      "~19.1.0",
    )
    .await;
    agreeing_entries_judge(
      &specifiers,
      same_minor(),
      "19.1.4",
      InstanceState::valid(SatisfiesSameMinorGroup),
      "19.1.4",
    )
    .await;
  }

  #[tokio::test]
  async fn the_fix_does_not_depend_on_which_config_dependency_holds_which_entry() {
    for specifiers in [["npm:react@19.1.0", "19.1.0"], ["19.1.0", "npm:react@19.1.0"]] {
      agreeing_entries_judge(
        &specifiers,
        same_minor(),
        "19.0.3",
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "19.1.0",
      )
      .await;
    }
    for specifiers in [[">=19.1.0 <19.2.0", "19.1.0"], ["19.1.0", ">=19.1.0 <19.2.0"]] {
      agreeing_entries_judge(
        &specifiers,
        same_minor(),
        "19.0.3",
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "19.1.0",
      )
      .await;
    }
    for specifiers in [["19.1.0", ">=19.1.0 <19.2.0"], [">=19.1.0 <19.2.0", "19.1.0"]] {
      agreeing_entries_judge(
        &specifiers,
        same_minor_preferring("highestSemver"),
        "npm:react@19.0.3",
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "npm:react@19.1.0",
      )
      .await;
    }
  }

  #[tokio::test]
  async fn a_complex_entry_beside_other_entries_is_never_copied_over_the_form_of_the_instance() {
    for (direct, expected) in [("19.0.3", "19.1.0"), ("~19.0.3", "~19.1.0")] {
      agreeing_entries_judge(
        &["19.1.0 || 19.1.3", "19.1.2"],
        same_minor(),
        direct,
        InstanceState::fixable(DiffersToReadOnlyMinor),
        expected,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn a_single_complex_entry_is_fixed_to_its_floor_in_the_form_of_the_instance() {
    for (direct, expected) in [("19.0.3", "19.1.1"), ("npm:react@^19.0.3", "npm:react@~19.1.1")] {
      agreeing_entries_judge(
        &[">=19.1.1 <19.2.0"],
        same_minor(),
        direct,
        InstanceState::fixable(DiffersToReadOnlyMinor),
        expected,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn an_alias_of_another_package_never_agrees_with_entries_for_the_dependency_itself() {
    for specifiers in [["19.1.5", "npm:preact@19.1.9"], ["npm:preact@19.1.9", "19.1.5"]] {
      for group in [
        same_minor(),
        same_minor_preferring("highestSemver"),
        same_minor_preferring("lowestSemver"),
      ] {
        agreeing_entries_judge(&specifiers, group, "19.0.3", InstanceState::unfixable(ReadOnlyMismatch), "19.0.3").await;
      }
    }
  }

  #[tokio::test]
  async fn an_alias_of_the_same_package_agrees_with_entries_for_the_dependency_itself() {
    agreeing_entries_judge(
      &["19.1.5", "npm:react@19.1.9"],
      same_minor_preferring("highestSemver"),
      "19.0.3",
      InstanceState::fixable(DiffersToReadOnlyMinor),
      "19.1.9",
    )
    .await;
  }

  #[tokio::test]
  async fn a_single_ranged_alias_of_another_package_is_fixed_to_with_its_name_kept() {
    agreeing_entries_judge(
      &["npm:preact@>=19.1.0 <19.2.0"],
      same_minor(),
      "19.0.3",
      InstanceState::fixable(DiffersToReadOnlyMinor),
      "npm:preact@19.1.0",
    )
    .await;
  }

  #[tokio::test]
  async fn prereleases_are_skipped_when_choosing_among_entries_unless_every_entry_is_one() {
    let cases: [(&[&str; 2], serde_json::Value, &str); 5] = [
      (&["19.1.0-rc.1", "19.1.4"], same_minor(), "19.1.4"),
      (&["19.1.4", "19.1.0-rc.1"], same_minor_preferring("lowestSemver"), "19.1.4"),
      (&["19.1.4", "19.1.5-rc.0"], same_minor_preferring("highestSemver"), "19.1.4"),
      (&["19.1.0-rc.1", "19.1.0-rc.2"], same_minor(), "19.1.0-rc.1"),
      (
        &["19.1.0-rc.1", "19.1.0-rc.2"],
        same_minor_preferring("highestSemver"),
        "19.1.0-rc.2",
      ),
    ];
    for (specifiers, group, expected) in cases {
      agreeing_entries_judge(
        specifiers,
        group,
        "19.0.3",
        InstanceState::fixable(DiffersToReadOnlyMinor),
        expected,
      )
      .await;
    }
  }

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_the_group_when_listed_after_an_entry_on_the_same_minor() {
    let ctx = entries_of(&["~19.1.0", "^19.1.0"], same_minor(), "19.1.0").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        "@acme/other",
        "extra",
        "^19.1.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn another_major_is_not_fixed_to_entries_which_agree_on_the_minor() {
    let ctx = entries_of(&["19.1.0", "19.1.5"], same_minor(), "18.3.1").run().await;
    let mut instances = vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorHasMajorMismatch), "react", "pkg-a", "18.3.1"),
    ];
    instances.extend(valid_entries(&["19.1.0", "19.1.5"]));
    expect(&ctx).to_have_instances(instances);
  }

  #[tokio::test]
  async fn entries_on_different_minors_leave_the_instance_unfixable() {
    let ctx = entries_of(&["19.1.0", "19.2.0"], same_minor(), "19.0.3").run().await;
    let mut instances = vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "19.0.3"),
    ];
    instances.extend(valid_entries(&["19.1.0", "19.2.0"]));
    expect(&ctx).to_have_instances(instances);
  }

  #[tokio::test]
  async fn an_entry_which_allows_other_minors_beside_several_catalogs_is_left_to_the_catalogs() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.1.0")])
      .with_pnpm_catalogs("catalogs:\n  mine:\n    react: ~19.1.0\n")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "catalog:mine"})),
        package("pkg-c", json!({"react": "19.0.5"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      local("pkg-c"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-b", "catalog:mine", "catalog:mine"),
      consumer_left_as_is(
        InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree),
        "react",
        "pkg-c",
        "19.0.5",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "^19.1.0"),
      entry(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "pnpm-workspace.yaml",
        "mine",
        "~19.1.0",
      ),
    ]);
  }

  /// The local version matches the entry, so the entry does not differ to it
  #[tokio::test]
  async fn an_entry_which_allows_other_minors_blocks_a_local_package_too() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("ui", "^1.0.0")])
      .with_packages(vec![
        json!({"name": "ui", "version": "1.0.0"}),
        package("pkg-a", json!({"ui": "~1.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["ui"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameMinorBlockedByReadOnly),
        ..local_at("ui", "1.0.0")
      },
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "ui", "pkg-a", "~1.0.0"),
      entry(InstanceState::unfixable(SameMinorBlockedByReadOnly), "ui", POLICY, "x", "^1.0.0"),
    ]);
  }

  /// Entries which allow one MAJOR.MINOR, each with the `~` or exact version
  /// at its floor
  #[tokio::test]
  async fn an_entry_which_allows_one_minor_is_the_target_without_padding_its_version() {
    for entry_specifier in ["19.1", "~19.1"] {
      for (consumer_specifier, range, expected) in [
        ("19.0.5", None, "19.1.0"),
        ("~19.0.5", None, "~19.1.0"),
        ("^19.0.5", None, "~19.1.0"),
        ("19.0.5", Some("~"), "~19.1.0"),
        ("19.0.5", Some(""), "19.1.0"),
        ("19.0.5", Some("^"), "~19.1.0"),
      ] {
        let mut builder = project_of(entry_specifier).with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))]);
        if let Some(range) = range {
          builder = builder.with_semver_group(json!({"packages": ["pkg-a"], "range": range}));
        }
        let ctx = builder.run().await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::fixable(DiffersToReadOnlyMinor),
            "react",
            "pkg-a",
            consumer_specifier,
            expected,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  #[tokio::test]
  async fn an_instance_at_the_minor_of_a_shorthand_entry_is_left_to_the_same_minor_policy() {
    for entry_specifier in ["19.1", "~19.1"] {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![package("pkg-a", json!({"react": "19.1.7"}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.7", "19.1.7"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn an_entry_which_allows_one_minor_by_a_complex_range_is_fixed_to_its_floor_in_the_form_of_the_instance() {
    for entry_specifier in [">=19.1.0 <19.2.0", "19.1.0 || 19.1.2", ">=19.1.0 <19.1.5"] {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![package("pkg-a", json!({"react": "19.0.5"}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "pkg-a", "19.0.5", "19.1.0"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  /// Shorthands of one minor, like `19.1` and `19.1.0`, as opposed to complex ranges
  const SHORTHANDS_OF_ONE_MINOR: [(&str, &str, &str); 4] = [
    ("19.1.x", "19.0.5", "19.1.7"),
    ("19.1.*", "19.0.5", "19.1.7"),
    ("v19.1.0", "19.0.5", "19.1.7"),
    ("0.1.x", "0.0.5", "0.1.7"),
  ];

  #[tokio::test]
  async fn a_shorthand_entry_of_one_minor_leaves_an_instance_at_that_minor_alone() {
    for (entry_specifier, _, at_minor) in SHORTHANDS_OF_ONE_MINOR {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![package("pkg-a", json!({"react": at_minor}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", at_minor, at_minor),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn a_shorthand_entry_of_one_minor_is_the_target_at_its_floor_in_the_range_of_the_instance() {
    for (entry_specifier, other_minor, _) in SHORTHANDS_OF_ONE_MINOR {
      let floor: &'static str = if entry_specifier.starts_with('0') { "0.1.0" } else { "19.1.0" };
      let tilde: &'static str = if entry_specifier.starts_with('0') { "~0.1.0" } else { "~19.1.0" };
      for (consumer_specifier, range, expected) in [
        (other_minor, None, floor),
        (other_minor, Some(""), floor),
        (other_minor, Some("~"), tilde),
        (other_minor, Some("^"), tilde),
      ] {
        let mut builder = project_of(entry_specifier).with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))]);
        if let Some(range) = range {
          builder = builder.with_semver_group(json!({"packages": ["pkg-a"], "range": range}));
        }
        let ctx = builder.run().await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::fixable(DiffersToReadOnlyMinor),
            "react",
            "pkg-a",
            consumer_specifier,
            expected,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  #[tokio::test]
  async fn a_shorthand_entry_of_one_minor_pulls_a_range_of_a_higher_minor_down_to_its_floor() {
    for entry_specifier in ["19.1.x", "19.1.*", "v19.1.0"] {
      for (range, expected) in [(Some(""), "19.1.0"), (None, "~19.1.0")] {
        let mut builder = project_of(entry_specifier).with_packages(vec![package("pkg-a", json!({"react": "^19.2.0"}))]);
        if let Some(range) = range {
          builder = builder.with_semver_group(json!({"packages": ["pkg-a"], "range": range}));
        }
        let ctx = builder.run().await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::fixable(DiffersToReadOnlyMinor),
            "react",
            "pkg-a",
            "^19.2.0",
            expected,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  /// Like an entry of `19.1` or `~19.1`, an entry of one minor is never
  /// written across majors
  #[tokio::test]
  async fn an_entry_which_allows_one_minor_by_any_spelling_is_not_written_across_majors() {
    for entry_specifier in [
      ">=19.1.0 <19.2.0",
      "19.1.0 - 19.1.9",
      "19.1.x",
      "19.1.*",
      "v19.1.0",
      ">=19.1.0 <19.1.5",
      "19.1.0 || 19.1.2",
    ] {
      for consumer_specifier in ["^18.0.0", "0.1.5"] {
        let ctx = project_of(entry_specifier)
          .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
          .run()
          .await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer_left_as_is(
            InstanceState::unfixable(SameMinorHasMajorMismatch),
            "react",
            "pkg-a",
            consumer_specifier,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  /// `beta` names no version, so the entry and the users of it are left out
  /// and the other instances are judged among themselves
  #[tokio::test]
  async fn a_catalog_user_of_an_entry_which_names_no_version_does_not_drag_the_other_instances_in() {
    for entry_specifier in ["beta", "*", "workspace:*"] {
      let ctx = project_of(entry_specifier)
        .with_packages(vec![
          package("app", json!({"react": "^19.2.0"})),
          package("b", json!({"react": "19.2.3"})),
          package("c", json!({"react": "catalog:shared"})),
        ])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local("b"),
        local("c"),
        consumer(
          InstanceState::fixable(SameMinorOverridesSemverRange),
          "react",
          "app",
          "^19.2.0",
          "~19.2.0",
        ),
        consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "b", "19.2.3", "19.2.3"),
        consumer(InstanceState::valid(IsCatalog), "react", "c", "catalog:shared", "catalog:shared"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn a_zero_major_caret_entry_is_the_target_of_an_instance_at_another_minor() {
    let ctx = project_of("^0.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "0.0.5"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "pkg-a", "0.0.5", "0.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^0.1.0"),
    ]);
  }

  #[tokio::test]
  async fn a_prerelease_entry_is_the_target_of_an_instance_at_another_minor() {
    let ctx = project_of("19.1.0-rc.1")
      .with_packages(vec![package("pkg-a", json!({"react": "19.0.5"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "react",
        "pkg-a",
        "19.0.5",
        "19.1.0-rc.1",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "19.1.0-rc.1"),
    ]);
  }

  /// Dropping `npm:` would install a different package
  #[tokio::test]
  async fn a_pinned_alias_entry_is_copied_in_the_form_it_is_written() {
    let ctx = project_of("npm:react@19.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "19.0.5"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "react",
        "pkg-a",
        "19.0.5",
        "npm:react@19.1.0",
      ),
      entry(
        InstanceState::valid(IsReadOnlyAndValid),
        "react",
        POLICY,
        "shared",
        "npm:react@19.1.0",
      ),
    ]);
  }

  /// The git source of an entry is never written to an instance
  #[tokio::test]
  async fn a_pinned_git_entry_is_fixed_to_as_a_plain_version() {
    let ctx = project_of("github:o/r#v19.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "19.0.5"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "pkg-a", "19.0.5", "19.1.0"),
      entry(
        InstanceState::valid(IsReadOnlyAndValid),
        "react",
        POLICY,
        "shared",
        "github:o/r#v19.1.0",
      ),
    ]);
  }

  /// Wherever the entry is written, a major-only instance is rewritten to a
  /// full version at the entry's MAJOR.MINOR in the range it keeps
  #[tokio::test]
  async fn a_major_only_instance_is_fixed_to_the_floor_of_a_one_minor_entry() {
    for entry_specifier in ["19.1.0", "19.1.x", "19.1"] {
      for (consumer_specifier, expected) in [("19", "19.1.0"), ("^19", "~19.1.0"), ("~19", "~19.1.0")] {
        let ctx = project_of(entry_specifier)
          .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
          .run()
          .await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::fixable(DiffersToReadOnlyMinor),
            "react",
            "pkg-a",
            consumer_specifier,
            expected,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  /// A `~` group range wins over what is on disk, so lint expects what fix writes
  #[tokio::test]
  async fn an_instance_within_the_entry_minor_is_expected_in_the_range_of_its_semver_group() {
    for consumer_specifier in ["19.1.x", "19.x", "v19.1.3", ">=19.1.0 <19.2.0"] {
      let ctx = project_of("19.1.0")
        .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
        .with_semver_group(json!({"packages": ["pkg-a"], "range": "~"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnlyMinor),
          "react",
          "pkg-a",
          consumer_specifier,
          "~19.1.0",
        ),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "19.1.0"),
      ]);
    }
  }

  /// `latest` names no version, so it and its `catalog:` users decide nothing
  #[tokio::test]
  async fn an_entry_which_names_no_version_and_its_catalog_user_do_not_decide_beside_another_entry() {
    for left_out in ["latest", "workspace:*", "beta"] {
      let ctx = TestBuilder::new()
        .with_config_dependency_catalog(POLICY, "x", &[("react", left_out)])
        .with_config_dependency_catalog("@acme/other", "y", &[("react", "19.1.0")])
        .with_packages(vec![
          package("a", json!({"react": "catalog:x"})),
          package("b", json!({"react": "^19.2.0"})),
        ])
        .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("a"),
        local("b"),
        consumer(InstanceState::valid(IsCatalog), "react", "a", "catalog:x", "catalog:x"),
        consumer(InstanceState::fixable(DiffersToReadOnlyMinor), "react", "b", "^19.2.0", "~19.1.0"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "x", left_out),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "y", "19.1.0"),
      ]);
    }
  }

  /// The entry is the one thing to change, in the config dependency; the
  /// local package and the consumer are held back by it
  #[tokio::test]
  async fn a_blocking_entry_which_differs_to_a_local_package_is_expected_to_be_its_version() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("react", "^19.1.0")])
      .with_packages(vec![
        json!({"name": "react", "version": "20.0.0"}),
        package("pkg-a", json!({"react": "^19.2.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameMinorBlockedByReadOnly),
        ..local_at("react", "20.0.0")
      },
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "^19.2.0"),
      ExpectedInstance {
        expected: Some("20.0.0"),
        ..entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "react", POLICY, "x", "^19.1.0")
      },
    ]);
  }

  /// A read-only entry is judged by its minor, whichever way it is written
  #[tokio::test]
  async fn an_instance_on_the_minor_of_a_complex_range_entry_satisfies_the_group() {
    for entry_specifier in [">=19.1.0 <19.2.0", "19.1.0 - 19.1.5", "19.1.0 || 19.1.2", "~19.1.0"] {
      for consumer_specifier in ["19.1.3", "~19.1.3"] {
        let ctx = project_of(entry_specifier)
          .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
          .run()
          .await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::valid(SatisfiesSameMinorGroup),
            "react",
            "pkg-a",
            consumer_specifier,
            consumer_specifier,
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
        ]);
      }
    }
  }

  /// `left_out` names no version, so it is left out of the group and the
  /// entries and users of it stay as they are, with or without a local package
  #[tokio::test]
  async fn an_entry_left_out_of_the_group_is_not_compared_to_a_local_package() {
    for left_out in ["latest", "github:acme/react", "*", "beta", "workspace:*"] {
      for local_version in ["19.1.0", "20.0.0"] {
        let ctx = project_of(left_out)
          .with_packages(vec![
            json!({"name": "react", "version": local_version}),
            package("pkg-a", json!({"react": "catalog:shared"})),
          ])
          .run()
          .await;
        expect(&ctx).to_have_instances(vec![
          ExpectedInstance {
            state: InstanceState::valid(SatisfiesSameMinorGroup),
            ..local_at("react", local_version)
          },
          local("pkg-a"),
          consumer(
            InstanceState::valid(IsCatalog),
            "react",
            "pkg-a",
            "catalog:shared",
            "catalog:shared",
          ),
          entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", left_out),
        ]);
      }
    }
  }

  /// A range which allows a prerelease of the next minor reaches beyond one minor
  #[tokio::test]
  async fn an_entry_which_allows_a_prerelease_of_the_next_minor_blocks_the_group() {
    let ctx = project_of(">=19.1.0 <=19.2.0-rc.1")
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "shared",
        ">=19.1.0 <=19.2.0-rc.1",
      ),
    ]);
  }

  /// Every `||` alternative of an entry must stay on one minor, and on the same one
  #[tokio::test]
  async fn an_entry_with_alternatives_on_different_minors_blocks_the_group() {
    let ctx = project_of("19.1.0 || 20.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "pkg-a", "19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "shared",
        "19.1.0 || 20.1.0",
      ),
    ]);
  }

  /// A blocked group does not drag a left-out entry into it, though its users are held back like the rest
  #[tokio::test]
  async fn a_left_out_entry_beside_a_blocking_entry_stays_valid() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("react", "^19.1.0")])
      .with_config_dependency_catalog("@acme/other", "y", &[("react", "latest")])
      .with_packages(vec![
        package("a", json!({"react": "catalog:y"})),
        package("c", json!({"react": "19.1.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("a"),
      local("c"),
      consumer(InstanceState::valid(IsCatalog), "react", "a", "catalog:y", "catalog:y"),
      consumer_left_as_is(InstanceState::unfixable(SameMinorBlockedByReadOnly), "react", "c", "19.1.0"),
      entry(
        InstanceState::unfixable(SameMinorBlockedByReadOnly),
        "react",
        POLICY,
        "x",
        "^19.1.0",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "y", "latest"),
    ]);
  }

  /// The git source of an entry is never written to an instance, which gets
  /// the version of the tag in the range priority of its own form
  #[tokio::test]
  async fn a_pinned_git_entry_is_fixed_to_as_a_plain_version_in_the_range_priority_of_the_instance() {
    for (consumer_specifier, range, expected) in [
      ("^19.2.0", None, "~19.1.0"),
      ("~19.2.0", None, "~19.1.0"),
      ("19.2.0", None, "19.1.0"),
      ("19.2.0", Some("~"), "~19.1.0"),
      ("^19.2.0", Some("~"), "~19.1.0"),
      ("^19.2.0", Some(""), "19.1.0"),
    ] {
      let mut builder = project_of("github:acme/react#v19.1.0").with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))]);
      if let Some(range) = range {
        builder = builder.with_semver_group(json!({"packages": ["pkg-a"], "range": range}));
      }
      let ctx = builder.run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnlyMinor),
          "react",
          "pkg-a",
          consumer_specifier,
          expected,
        ),
        entry(
          InstanceState::valid(IsReadOnlyAndValid),
          "react",
          POLICY,
          "shared",
          "github:acme/react#v19.1.0",
        ),
      ]);
    }
  }

  /// An alias keeps following the range priority, with the `npm:` name kept
  #[tokio::test]
  async fn a_pinned_alias_entry_is_copied_in_the_range_priority_of_the_instance() {
    let ctx = project_of("npm:preact@19.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "^19.2.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(
        InstanceState::fixable(DiffersToReadOnlyMinor),
        "react",
        "pkg-a",
        "^19.2.0",
        "npm:preact@~19.1.0",
      ),
      entry(
        InstanceState::valid(IsReadOnlyAndValid),
        "react",
        POLICY,
        "shared",
        "npm:preact@19.1.0",
      ),
    ]);
  }

  mod range_of_the_expected_specifier {
    use super::*;

    fn valid_entry(specifier: &'static str) -> ExpectedInstance {
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", specifier)
    }

    /// `pkg-a` is on another minor than the entry, `consumer_specifier` in
    /// a semver group which prefers `range` when there is one
    fn project(entry_specifier: &str, consumer_specifier: &str, range: Option<&str>) -> TestBuilder {
      let builder = TestBuilder::new()
        .with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
        .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
        .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}));
      match range {
        Some(range) => builder.with_semver_group(json!({"packages": ["pkg-a"], "range": range})),
        None => builder,
      }
    }

    async fn is_expected_as(entry_specifier: &'static str, consumer_specifier: &'static str, range: Option<&str>, expected: &'static str) {
      let ctx = project(entry_specifier, consumer_specifier, range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnlyMinor),
          "react",
          "pkg-a",
          consumer_specifier,
          expected,
        ),
        valid_entry(entry_specifier),
      ]);
    }

    #[tokio::test]
    async fn an_exact_group_expects_the_entry_version_exactly() {
      is_expected_as("~19.1.0", "19.0.5", Some(""), "19.1.0").await;
    }

    #[tokio::test]
    async fn a_tilde_group_expects_the_entry_version_with_a_tilde() {
      is_expected_as("19.1.0", "19.0.5", Some("~"), "~19.1.0").await;
    }

    #[tokio::test]
    async fn a_caret_group_is_unsafe_so_a_tilde_is_expected() {
      is_expected_as("19.1.0", "19.0.5", Some("^"), "~19.1.0").await;
    }

    #[tokio::test]
    async fn a_gte_group_is_unsafe_so_a_tilde_is_expected() {
      is_expected_as("19.1.0", "19.0.5", Some(">="), "~19.1.0").await;
    }

    #[tokio::test]
    async fn with_no_group_an_exact_instance_stays_exact() {
      is_expected_as("~19.1.0", "19.0.5", None, "19.1.0").await;
    }

    #[tokio::test]
    async fn with_no_group_a_tilde_instance_stays_tilde() {
      is_expected_as("19.1.0", "~19.0.5", None, "~19.1.0").await;
    }

    #[tokio::test]
    async fn with_no_group_a_caret_instance_is_unsafe_so_a_tilde_is_expected() {
      is_expected_as("19.1.0", "^19.0.5", None, "~19.1.0").await;
    }

    #[tokio::test]
    async fn a_complex_entry_which_a_group_range_cannot_be_written_onto_expects_its_floor_with_a_tilde() {
      for entry_specifier in [">=19.1.0 <19.2.0", "19.1.0 || 19.1.2"] {
        for consumer_specifier in ["19.0.5", "^19.0.5"] {
          is_expected_as(entry_specifier, consumer_specifier, Some("^"), "~19.1.0").await;
        }
      }
    }

    #[tokio::test]
    async fn an_instance_identical_to_an_entry_the_group_range_cannot_be_written_onto_is_identical() {
      for entry_specifier in [">=19.1.0 <19.2.0", "19.1.0 || 19.1.2"] {
        let ctx = project(entry_specifier, entry_specifier, Some("^")).run().await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(
            InstanceState::valid(IsIdenticalToReadOnly),
            "react",
            "pkg-a",
            entry_specifier,
            entry_specifier,
          ),
          valid_entry(entry_specifier),
        ]);
      }
    }

    #[tokio::test]
    async fn a_workspace_entry_is_left_out_so_the_semver_group_applies_to_the_instance_alone() {
      let ctx = project("workspace:*", "18.0.0", Some("~")).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::fixable(SemverRangeMismatch), "react", "pkg-a", "18.0.0", "~18.0.0"),
        valid_entry("workspace:*"),
      ]);
    }

    #[tokio::test]
    async fn with_no_group_an_entry_which_names_no_version_leaves_the_instance_as_it_is() {
      for entry_specifier in ["beta", "workspace:*"] {
        let ctx = project(entry_specifier, "19.1.0", None).run().await;
        expect(&ctx).to_have_instances(vec![
          local("pkg-a"),
          consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.0", "19.1.0"),
          valid_entry(entry_specifier),
        ]);
      }
    }
  }
}

/// Whether every version a specifier allows is on one MAJOR.MINOR
mod allows_only_one_minor {
  use {super::super::allows_only_one_minor, crate::specifier::Specifier};

  fn answers(specifiers: &[&str], expected: bool) {
    let wrong: Vec<&&str> = specifiers
      .iter()
      .filter(|specifier| allows_only_one_minor(&Specifier::new(specifier)) != expected)
      .collect();
    assert!(wrong.is_empty(), "expected {expected} for {wrong:?}");
  }

  #[test]
  fn an_exact_version_does() {
    answers(&["19.1.0", "19.1.7", "0.1.0", "0.0.1"], true);
  }

  #[test]
  fn a_tilde_range_to_the_patch_does() {
    answers(&["~19.1.0", "~19.1.5", "~0.1.0"], true);
  }

  #[test]
  fn a_range_of_a_minor_does() {
    answers(&["19.1", "~19.1", "19.1.x", "0.1"], true);
  }

  #[test]
  fn a_prerelease_does() {
    answers(&["19.1.0-rc.1", "~19.1.0-rc.1"], true);
  }

  #[test]
  fn a_caret_range_of_a_zero_major_does() {
    answers(&["^0.1.0", "^0.1.5", "^0.0.1", "^0.0.0", "^0.0", "^0.1", "~0.0"], true);
  }

  #[test]
  fn a_range_bounded_inside_one_minor_does() {
    answers(
      &[
        ">=19.1.0 <19.2.0",
        ">=19.1.0 <19.1.5",
        ">=19.1.5 <19.2.0",
        ">19.1.0 <19.2.0",
        ">=19.1.0 <=19.1.9",
      ],
      true,
    );
  }

  #[test]
  fn the_order_of_the_bounds_makes_no_difference() {
    answers(&["<19.2.0 >=19.1.0", "<19.1.5 >=19.1.0", "<19.2.0 >=19.1.5"], true);
    answers(&["<20.0.0 >=19.1.0", "<19.2.0 >19.0.9", "<19.3.0 >=19.1.0"], false);
  }

  #[test]
  fn a_union_inside_one_minor_does() {
    answers(
      &["19.1.0 || 19.1.2", "~19.1.0 || 19.1.9", ">=19.1.0 <19.1.5 || >=19.1.7 <19.2.0"],
      true,
    );
  }

  #[test]
  fn a_range_which_reaches_another_minor_does_not() {
    answers(
      &[
        "^19.1.0",
        "^19.1.5",
        ">=19.1.0",
        ">19.1.0",
        "<19.1.0",
        "<=19.1.0",
        ">=19.1.0 <20.0.0",
        ">19.0.9 <19.2.0",
        ">=19.0.0 <19.2.0",
        "^1.0.0",
      ],
      false,
    );
  }

  #[test]
  fn a_range_of_a_major_does_not() {
    answers(&["19", "~19", "^19", "19.x", "19.*", "~0", "^0", "0", "0.x"], false);
  }

  #[test]
  fn a_union_which_spans_minors_does_not() {
    answers(
      &[
        "19.1.0 || 19.2.0",
        "~19.1.0 || ~19.2.0",
        ">=19.1.0 <19.2.0 || >=19.2.0 <19.3.0",
        "^18.0.0 || ~19.1.0",
      ],
      false,
    );
  }

  #[test]
  fn a_shorthand_range_which_reaches_the_next_minor_does_not() {
    answers(&["^19.1", ">=19.1", "~0.1 || ~0.2"], false);
  }

  #[test]
  fn a_specifier_which_is_not_a_version_does_not() {
    answers(
      &[
        "latest",
        "*",
        "workspace:*",
        "workspace:^",
        "beta",
        "https://example.com/react.tgz",
        "github:o/r",
        "link:../x",
        "file:../x",
        "catalog:",
        "catalog:react19",
      ],
      false,
    );
  }
}
