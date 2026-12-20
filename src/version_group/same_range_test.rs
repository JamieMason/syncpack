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

#[tokio::test]
async fn instance_in_a_same_range_group_satisfies_every_other_and_there_are_no_semver_groups() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "<=2.0.0"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "<=2.0.0",
      expected: Some("<=2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_in_a_same_range_group_satisfies_every_other_and_matches_its_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "^1.2.3"
        }
      }),
    ])
    .with_semver_group(json!({
      "packages": ["package-b"],
      "range": "^"
    }))
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "^1.2.3",
      expected: Some("^1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_in_a_same_range_group_satisfies_every_other_but_mismatches_its_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "^1.2.3"
        }
      }),
    ])
    .with_semver_group(json!({
      "packages": ["package-b"],
      "range": "~"
    }))
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "^1.2.3",
      expected: Some("~1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_in_a_same_range_group_does_not_satisfy_another() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "<1.0.0"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "<1.0.0",
      expected: Some("<1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn caret_and_tilde_ranges_overlap_when_tilde_is_within_caret() {
  // ^1.0.0 covers 1.0.0-1.x.x, ~1.4.2 covers 1.4.2-1.4.x -- they overlap
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": "^1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "~1.4.2"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "~1.4.2",
      expected: Some("~1.4.2"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn tilde_ranges_do_not_overlap_when_minor_versions_differ() {
  // ~1.0.0 covers 1.0.x, ~1.4.2 covers 1.4.x -- no overlap
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": "~1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "~1.4.2"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "~1.0.0",
      expected: Some("~1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "~1.4.2",
      expected: Some("~1.4.2"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn exact_pinned_versions_that_differ_do_not_overlap() {
  // 1.0.0 and 1.0.1 are each a single point -- they don't intersect
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "1.0.1"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "1.0.1",
      expected: Some("1.0.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn three_ranges_all_overlap_pairwise() {
  // >=1.0.0, ^1.2.3, <=2.0.0 -- all three pairwise intersect
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "^1.2.3"
        }
      }),
      json!({
        "name": "package-c",
        "dependencies": {
          "foo": "<=2.0.0"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-c",
      id: "package-c in /version of package-c",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "^1.2.3",
      expected: Some("^1.2.3"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-c",
      actual: "<=2.0.0",
      expected: Some("<=2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn three_ranges_where_one_does_not_overlap_with_others() {
  // ^1.0.0 and ~1.2.0 overlap, but <1.0.0 overlaps with neither
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": "^1.0.0"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "~1.2.0"
        }
      }),
      json!({
        "name": "package-c",
        "dependencies": {
          "foo": "<1.0.0"
        }
      }),
    ])
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-c",
      id: "package-c in /version of package-c",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "~1.2.0",
      expected: Some("~1.2.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::unfixable(SameRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-c",
      actual: "<1.0.0",
      expected: Some("<1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// A specifier such as `*` has no version to apply a range prefix to, so the
/// semver group cannot correct it. It must be left as-is instead of panicking.
#[tokio::test]
async fn instance_whose_specifier_cannot_take_its_semver_group_range_is_left_as_is() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "package-a",
        "dependencies": {
          "foo": "^1.2.3"
        }
      }),
      json!({
        "name": "package-b",
        "dependencies": {
          "foo": "*"
        }
      }),
    ])
    .with_semver_group(json!({
      "range": "^"
    }))
    .with_version_groups(vec![
      json!({
        "dependencyTypes": ["local"],
        "isIgnored": true
      }),
      json!({
        "dependencies": ["foo"],
        "policy": "sameRange"
      }),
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
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.2.3",
      expected: Some("^1.2.3"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "*",
      expected: Some("*"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Issue #345: a `||` union has no single version to apply a range prefix to,
/// so the semver group cannot correct it. It must be left as-is, not panic.
/// (A `*` reaches the same `None` via a different specifier type; see the test
/// above.)
#[tokio::test]
async fn union_specifier_that_cannot_take_its_semver_group_range_is_left_as_is() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "a",
      "version": "1.0.0",
      "peerDependencies": { "typescript": "^6.0.0 || ~7.0.0" }
    }))
    .with_semver_group(json!({ "range": "^", "dependencies": ["**"] }))
    .with_version_groups(vec![
      json!({ "dependencyTypes": ["local"], "isIgnored": true }),
      json!({ "dependencies": ["**"], "dependencyTypes": ["peer"], "policy": "sameRange" }),
    ])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "a",
      id: "a in /version of a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSameRangeGroup),
      dependency_name: "typescript",
      id: "typescript in /peerDependencies of a",
      actual: "^6.0.0 || ~7.0.0",
      expected: Some("^6.0.0 || ~7.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// SameRange only permits `SemverRangeMismatch` (the only Fixable variant it
/// produces). `SameRangeMismatch` itself is Unfixable and not user-tunable.
mod severity {
  use {super::*, crate::instance::Severity};

  /// Scenario: package-a `foo: ">=1.0.0"` is `SatisfiesSameRangeGroup`;
  /// package-b `foo: "^1.2.3"` matches the same range but mismatches the
  /// semver group's tilde range → `SemverRangeMismatch` Fixable. With
  /// `severity: { SemverRangeMismatch: "warn" }`, severity downgrades to
  /// `Warn`.
  #[tokio::test]
  async fn semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "dependencies": {"foo": ">=1.0.0"}}),
        json!({"name": "package-b", "dependencies": {"foo": "^1.2.3"}}),
      ])
      .with_semver_group(json!({"packages": ["package-b"], "range": "~"}))
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "policy": "sameRange",
          "severity": {"SemverRangeMismatch": "warn"}
        }),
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameRangeGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: ">=1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "^1.2.3",
        expected: Some("~1.2.3"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { SemverRangeMismatch: "error" }` → `Error`.
  #[tokio::test]
  async fn semver_range_mismatch_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "dependencies": {"foo": ">=1.0.0"}}),
        json!({"name": "package-b", "dependencies": {"foo": "^1.2.3"}}),
      ])
      .with_semver_group(json!({"packages": ["package-b"], "range": "~"}))
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "policy": "sameRange",
          "severity": {"SemverRangeMismatch": "error"}
        }),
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
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameRangeGroup),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: ">=1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "^1.2.3",
        expected: Some("~1.2.3"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// SameRange only permits `SemverRangeMismatch`. `DiffersToLocal` is a
  /// PreferredSemver key; using it on a SameRange group → `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "dependencies": {"foo": ">=1.0.0"}}),
        json!({"name": "package-b", "dependencies": {"foo": "~1.2.3"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "sameRange",
        "severity": {"DiffersToLocal": "warn"}
      }))
      .run()
      .await;
  }
}

/// An entry of a catalog owned by a config dependency is the only range the
/// other instances can be fixed to
mod read_only_entries {
  use {
    super::*,
    crate::test::read_only::{POLICY, consumer, consumer_left_as_is, entry, local, local_at, package},
  };

  fn project(consumer_specifier: &str) -> TestBuilder {
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.0.0")])
      .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
  }

  #[tokio::test]
  async fn a_range_which_does_not_overlap_the_entry_is_fixed_to_it() {
    let ctx = project("^18.0.0").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "^18.0.0", "^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0"),
    ]);
  }

  /// A package `pkg-a`, `pkg-b`, ... depending on `react` at each of `directs`
  fn direct_packages(directs: &[&str]) -> Vec<serde_json::Value> {
    directs
      .iter()
      .enumerate()
      .map(|(index, direct)| package(&format!("pkg-{}", (b'a' + index as u8) as char), json!({"react": direct})))
      .collect()
  }

  /// Directs `^19.0.0` entry beside the given directs, one package each
  fn entry_beside(directs: &[&str]) -> TestBuilder {
    let packages = direct_packages(directs);
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.0.0")])
      .with_packages(packages)
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
  }

  fn valid_shared_entry() -> ExpectedInstance {
    entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0")
  }

  #[tokio::test]
  async fn a_semver_group_range_which_keeps_every_instance_overlapping_the_entry_is_not_fixed_to_it() {
    let ctx = entry_beside(&["^19.5.0", "^19.1.0"])
      .with_semver_group(json!({"packages": ["pkg-a"], "range": "~"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::fixable(SemverRangeMismatch), "react", "pkg-a", "^19.5.0", "~19.5.0"),
      consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-b", "^19.1.0"),
      valid_shared_entry(),
    ]);
  }

  /// `pkg-a` has `consumer_specifier` in a semver group which prefers `range`
  fn grouped_with_entry(entry_specifier: &str, consumer_specifier: &str, range: &str) -> TestBuilder {
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
      .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .with_semver_group(json!({"packages": ["pkg-a"], "range": range}))
  }

  #[tokio::test]
  async fn an_entry_the_group_range_cannot_be_written_onto_is_expected_as_written() {
    for (entry_specifier, range) in [(">=19.1.0 <20.0.0", "^"), (">=19.1.0 <20.0.0", "~"), (">=19.1.0 <20.0.0", "")] {
      let ctx = grouped_with_entry(entry_specifier, "^18.0.0", range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnly),
          "react",
          "pkg-a",
          "^18.0.0",
          entry_specifier,
        ),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn an_instance_identical_to_an_entry_the_group_range_cannot_be_written_onto_is_identical() {
    for (entry_specifier, range) in [("*", "*"), (">=19.1.0 <20.0.0", "^")] {
      let ctx = grouped_with_entry(entry_specifier, entry_specifier, range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::valid(IsIdenticalToReadOnly),
          "react",
          "pkg-a",
          entry_specifier,
          entry_specifier,
        ),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", entry_specifier),
      ]);
    }
  }

  #[tokio::test]
  async fn the_same_range_as_the_entry_is_valid() {
    let ctx = project("^19.0.0").run().await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(IsIdenticalToReadOnly), "react", "pkg-a", "^19.0.0", "^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn read_only_entries_which_mismatch_leave_the_other_instances_unfixable() {
    let ctx = project("^18.0.0")
      .with_config_dependency_catalog("@acme/other", "extra", &[("react", "^20.0.0")])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "^18.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "^20.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_range_which_overlaps_only_one_agreeing_entry_is_unfixable() {
    let ctx = two_entries_beside("^19.0.0", "~19.1.0", &["~19.0.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.0.0", "~19.1.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameRangeMismatch), "react", "pkg-a", "~19.0.0"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn an_instance_identical_to_one_of_the_agreeing_entries_is_identical() {
    let ctx = two_entries_beside("^19.1.0", "~19.1.0", &["~19.1.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.1.0", "~19.1.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::valid(IsIdenticalToReadOnly), "react", "pkg-a", "~19.1.0"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn a_range_beside_entries_which_do_not_all_overlap_is_a_read_only_mismatch() {
    let ctx = two_entries_beside("^19.0.0", "~18.3.0", &["^19.1.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.0.0", "~18.3.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "^19.1.0"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn a_third_entry_which_overlaps_two_entries_that_do_not_overlap_each_other_is_a_read_only_mismatch() {
    let ctx = two_entries_beside("~19.0.0", "~19.1.0", &["^19.0.0"])
      .with_config_dependency_catalog("@acme/third", "third", &[("react", ">=19.0.0 <19.2.0")])
      .run()
      .await;
    let [first, second] = both_pol_entries_valid("~19.0.0", "~19.1.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "^19.0.0"),
      first,
      second,
      entry(
        InstanceState::valid(IsReadOnlyAndValid),
        "react",
        "@acme/third",
        "third",
        ">=19.0.0 <19.2.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_catalog_users_of_one_of_several_agreeing_entries_is_pointed_at_that_catalog() {
    let ctx = two_entries_beside("^19.1.0", "~19.1.0", &["catalog:pol", "^18.0.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.1.0", "~19.1.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::fixable(DiffersToCatalog), "react", "pkg-b", "^18.0.0", "catalog:pol"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_the_entry_keeps_its_reference() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "react19", &[("react", "^19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react19"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "react19", "^19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn an_editable_catalog_entry_and_its_user_are_not_rewritten_to_match_the_entry() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.0.0")])
      .with_pnpm_catalogs("catalogs:\n  react18:\n    react: ^18.0.0\n")
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react18"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(
        InstanceState::valid(IsCatalog),
        "react",
        "pkg-a",
        "catalog:react18",
        "catalog:react18",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0"),
      entry(
        InstanceState::valid(IsCatalogDefinition),
        "react",
        "pnpm-workspace.yaml",
        "react18",
        "^18.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn the_version_of_a_local_package_is_not_fixed_to_the_entry() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("ui", "^1.0.0")])
      .with_packages(vec![
        json!({"name": "ui", "version": "2.0.0"}),
        package("pkg-a", json!({"ui": "^1.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["ui"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameRangeMismatch),
        ..local_at("ui", "2.0.0")
      },
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(SameRangeMismatch), "ui", "pkg-a", "^1.0.0"),
      ExpectedInstance {
        expected: Some("2.0.0"),
        ..entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "^1.0.0")
      },
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_an_entry_which_differs_to_a_local_package_is_stale() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "x", &[("ui", "^1.0.0")])
      .with_packages(vec![
        json!({"name": "ui", "version": "2.0.0"}),
        package("pkg-b", json!({"ui": "catalog:x"})),
      ])
      .with_version_group(json!({"dependencies": ["ui"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::unfixable(SameRangeMismatch),
        ..local_at("ui", "2.0.0")
      },
      local("pkg-b"),
      consumer_left_as_is(InstanceState::suspect(DependsOnStaleReadOnlyEntry), "ui", "pkg-b", "catalog:x"),
      ExpectedInstance {
        expected: Some("2.0.0"),
        ..entry(InstanceState::unfixable(ReadOnlyDiffersToLocal), "ui", POLICY, "x", "^1.0.0")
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
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameRangeGroup),
        ..local_at("react", "19.1.0")
      },
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-b", "19.1.0", "19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_catalog_users_of_the_entry_is_pointed_at_the_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.0.0")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:pol"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::valid(IsCatalog), "react", "pkg-a", "catalog:pol", "catalog:pol"),
      consumer(InstanceState::fixable(DiffersToCatalog), "react", "pkg-b", "^18.0.0", "catalog:pol"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn an_exact_semver_group_and_the_entry_are_fixed_in_one_pass() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "18.3.1")])
      .with_packages(vec![package("pkg-a", json!({"react": "^18.0.0"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .with_semver_group(json!({"packages": ["pkg-a"], "range": ""}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "^18.0.0", "18.3.1"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "18.3.1"),
    ]);
  }

  #[tokio::test]
  async fn an_instance_identical_to_the_entry_is_fixed_when_a_semver_group_requires_another_range() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.1.2")])
      .with_packages(vec![package("pkg-a", json!({"react": "~19.1.2"}))])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
        package("pkg-c", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
        "^18.0.0",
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
        package("pkg-c", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
        "^18.0.0",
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
  async fn a_direct_range_beside_an_uninstalled_catalog_user_and_an_unrelated_entry_depends_on_the_uninstalled_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "^19.0.0")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_an_uninstalled_catalog_user_and_a_file_entry_depends_on_the_uninstalled_catalog() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "file:../vendor/react")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^18.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
  async fn a_direct_range_identical_to_the_entries_beside_users_of_an_uninstalled_and_a_read_only_catalog_differs_to_catalogs_which_disagree()
   {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.0.0")])
      .with_uninstalled_config_dependency_catalog("@acme/missing", "miss")
      .with_packages(vec![
        package("pkg-a", json!({"react": "catalog:miss"})),
        package("pkg-b", json!({"react": "^19.0.0"})),
        package("pkg-c", json!({"react": "catalog:pol"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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
        "^19.0.0",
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
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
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

  /// A catalog of each of two config dependencies with an entry for `react`,
  /// and a package of each of `directs`
  fn two_entries_beside(first: &str, second: &str, directs: &[&str]) -> TestBuilder {
    let packages = direct_packages(directs);
    TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", first)])
      .with_config_dependency_catalog("@acme/other", "pol2", &[("react", second)])
      .with_packages(packages)
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
  }

  fn both_pol_entries_valid(first: &'static str, second: &'static str) -> [ExpectedInstance; 2] {
    [
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", first),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "pol2", second),
    ]
  }

  #[tokio::test]
  async fn directs_which_overlap_every_entry_but_not_each_other_are_a_mismatch() {
    let ctx = two_entries_beside("^19.0.0", ">=19.0.0", &["~19.1.0", "~19.3.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.0.0", ">=19.0.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(InstanceState::unfixable(SameRangeMismatch), "react", "pkg-a", "~19.1.0"),
      consumer_left_as_is(InstanceState::unfixable(SameRangeMismatch), "react", "pkg-b", "~19.3.0"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn directs_which_overlap_every_entry_and_each_other_are_valid() {
    let ctx = two_entries_beside("^19.0.0", ">=19.0.0", &["~19.1.0", "^19.1.0"]).run().await;
    let [first, second] = both_pol_entries_valid("^19.0.0", ">=19.0.0");
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-a", "~19.1.0"),
      consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-b", "^19.1.0"),
      first,
      second,
    ]);
  }

  #[tokio::test]
  async fn directs_which_overlap_a_single_entry_and_each_other_are_valid() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.0.0")])
      .with_packages(vec![
        package("pkg-a", json!({"react": "~19.1.0"})),
        package("pkg-b", json!({"react": "^19.1.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-a", "~19.1.0"),
      consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-b", "^19.1.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "pol", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_semver_group_range_which_breaks_the_overlap_with_one_of_several_entries_conflicts() {
    use crate::instance::SemverGroupAndVersionConflict::MismatchConflictsWithReadOnly;
    // `~` makes ^19.0.0 and >=19.0.0 into ~19.0.0, which leaves ~19.2.0
    for direct in ["^19.0.0", ">=19.0.0"] {
      let ctx = two_entries_beside("^19.0.0", "~19.2.0", &[direct])
        .with_semver_group(json!({"packages": ["pkg-a"], "range": "~"}))
        .run()
        .await;
      let [first, second] = both_pol_entries_valid("^19.0.0", "~19.2.0");
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithReadOnly), "react", "pkg-a", direct),
        first,
        second,
      ]);
    }
  }

  mod semver_group_range_of_the_entry {
    use {super::*, crate::instance::SemverGroupAndVersionConflict::*};

    /// `pkg-a` has `consumer_specifier` in a semver group which prefers `range`
    fn grouped(entry_specifier: &str, consumer_specifier: &str, range: &str) -> TestBuilder {
      TestBuilder::new()
        .with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
        .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
        .with_version_group(json!({"dependencies": ["react"], "policy": "sameRange"}))
        .with_semver_group(json!({"packages": ["pkg-a"], "range": range}))
    }

    fn valid_entry(specifier: &'static str) -> ExpectedInstance {
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", specifier)
    }

    async fn differs_to_the_entry_as(entry_specifier: &'static str, range: &str, consumer_specifier: &'static str, expected: &'static str) {
      let ctx = grouped(entry_specifier, consumer_specifier, range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnly),
          "react",
          "pkg-a",
          consumer_specifier,
          expected,
        ),
        valid_entry(entry_specifier),
      ]);
    }

    #[tokio::test]
    async fn an_exact_entry_is_expected_with_the_range_of_the_group() {
      differs_to_the_entry_as("19.1.0", "^", "~18.0.0", "^19.1.0").await;
    }

    #[tokio::test]
    async fn a_ranged_entry_is_expected_with_the_range_of_the_group() {
      differs_to_the_entry_as("^19.1.0", "~", "^18.0.0", "~19.1.0").await;
    }

    #[tokio::test]
    async fn a_ranged_entry_is_expected_exactly_when_the_group_is_exact() {
      differs_to_the_entry_as("^19.1.0", "", "^18.0.0", "19.1.0").await;
    }

    #[tokio::test]
    async fn a_wildcard_group_expects_a_wildcard() {
      differs_to_the_entry_as("^19.1.0", "*", "^18.0.0", "*").await;
    }

    #[tokio::test]
    async fn a_less_than_group_which_the_instance_matches_conflicts_with_the_entry() {
      let ctx = grouped("19.1.0", "<18.0.0", "<").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::conflict(MatchConflictsWithReadOnly), "react", "pkg-a", "<18.0.0"),
        valid_entry("19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn a_greater_than_group_which_the_instance_mismatches_conflicts_with_the_entry() {
      let ctx = grouped("19.1.0", "^18.0.0", ">").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithReadOnly), "react", "pkg-a", "^18.0.0"),
        valid_entry("19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn an_entry_with_no_version_is_satisfied_by_any_range_of_a_group() {
      let ctx = grouped("latest", "^18.0.0", "^").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::valid(SatisfiesSameRangeGroup), "react", "pkg-a", "^18.0.0"),
        valid_entry("latest"),
      ]);
    }

    #[tokio::test]
    async fn a_workspace_entry_is_not_rewritten_with_the_range_of_the_group() {
      let ctx = grouped("workspace:*", "workspace:*", "^").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(
          InstanceState::conflict(MismatchConflictsWithReadOnly),
          "react",
          "pkg-a",
          "workspace:*",
        ),
        valid_entry("workspace:*"),
      ]);
    }
  }
}
