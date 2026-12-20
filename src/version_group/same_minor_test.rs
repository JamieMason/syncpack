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
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "19.0.5", "~19.1.0"),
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
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.1.0")])
      .with_pnpm_catalogs("catalogs:\n  other:\n    react: 19.0.0\n")
      .with_packages(vec![package("pkg-a", json!({"react": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(SatisfiesSameMinorGroup), "react", "pkg-a", "19.1.0", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.1.0"),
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
      entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "~1.0.0"),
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
      entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "~1.0.0"),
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

  #[tokio::test]
  async fn non_semver_entries_which_mismatch_leave_the_other_instances_unfixable() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("next", "beta")])
      .with_config_dependency_catalog("@acme/other", "extra", &[("next", "canary")])
      .with_packages(vec![package("pkg-a", json!({"next": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["next"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "next", "pkg-a", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", POLICY, "shared", "beta"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", "@acme/other", "extra", "canary"),
    ]);
  }

  #[tokio::test]
  async fn a_single_non_semver_entry_is_the_target() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("next", "beta")])
      .with_packages(vec![package("pkg-a", json!({"next": "19.1.0"}))])
      .with_version_group(json!({"dependencies": ["next"], "policy": "sameMinor"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "next", "pkg-a", "19.1.0", "beta"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "next", POLICY, "shared", "beta"),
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
}
