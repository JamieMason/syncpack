use {
  crate::{
    instance::{FixableInstance::*, InstanceState, UnfixableInstance::*, ValidInstance::*},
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

/// The states of `foo` in packages whose semver groups ask for an exact range.
async fn states_in_an_exact_semver_group(specifiers: &[&str]) -> Vec<(String, String)> {
  let packages = specifiers
    .iter()
    .enumerate()
    .map(|(n, foo)| json!({"name": format!("package-{n}"), "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  let ctx = TestBuilder::new()
    .with_packages(packages)
    .with_semver_group(json!({"packages": ["**"], "dependencies": ["foo"], "range": ""}))
    .with_version_group(json!({"dependencies": ["foo"], "policy": "sameRange"}))
    .run()
    .await;
  (0..specifiers.len())
    .map(|n| {
      let id = format!("foo in /dependencies of package-{n}");
      let instance = ctx.instances.iter().find(|i| i.id == id).unwrap();
      let expected = instance.expected_specifier.borrow().as_ref().unwrap().get_raw().to_string();
      (instance.state.borrow().get_name(), expected)
    })
    .collect()
}

fn states(expected: &[(&str, &str)]) -> Vec<(String, String)> {
  expected.iter().map(|(state, raw)| (state.to_string(), raw.to_string())).collect()
}

#[tokio::test]
async fn a_semver_group_range_which_would_stop_an_instance_satisfying_the_others_is_not_written() {
  let found = states_in_an_exact_semver_group(&["^1.0.0", "1.2.0"]).await;
  let expected = states(&[
    ("SatisfiesSameRangeOverSemverRange", "^1.0.0"),
    ("SatisfiesSameRangeGroup", "1.2.0"),
  ]);
  assert_eq!(found, expected);
}

#[tokio::test]
async fn instances_which_can_follow_their_semver_groups_together_all_do() {
  let found = states_in_an_exact_semver_group(&["^1.0.0", "~1.0.0"]).await;
  assert_eq!(found, states(&[("SemverRangeMismatch", "1.0.0"), ("SemverRangeMismatch", "1.0.0")]));
}

#[tokio::test]
async fn an_instance_which_is_already_mismatched_is_not_counted_as_following_its_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "version": "0.0.0", "dependencies": {"foo": ">1.0.0"}}),
      json!({"name": "package-b", "version": "0.0.0", "dependencies": {"foo": ">=1.1.1"}}),
      json!({"name": "package-c", "version": "0.0.0", "dependencies": {"foo": "~1.0"}}),
    ])
    .with_semver_group(json!({"packages": ["package-a"], "dependencies": ["foo"], "range": "<"}))
    .with_semver_group(json!({"packages": ["package-b", "package-c"], "dependencies": ["foo"], "range": "*"}))
    .with_version_group(json!({"dependencies": ["foo"], "policy": "sameRange"}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of package-a").unwrap();
  assert_eq!(instance.state.borrow().get_name(), "SatisfiesSameRangeOverSemverRange");
}

/// With no version among them, instances can only be told to be the same as
/// each other or not, as in every other kind of version group.
mod specifiers_with_no_version {
  use super::*;
  use crate::test::after_fix::before_and_after_fix;

  async fn found(a: &str, b: &str) -> Vec<String> {
    let new = || {
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": a}}),
          json!({"name": "b", "version": "0.0.0", "dependencies": {"foo": b}}),
        ])
        .with_version_group(json!({"dependencies": ["foo"], "policy": "sameRange"}))
    };
    before_and_after_fix(new).await[0].clone()
  }

  #[tokio::test]
  async fn are_valid_when_identical() {
    for specifier in [
      "link:../../vendor/x",
      "file:../x.tgz",
      "github:a/foo",
      "https://example.com/x.tgz",
      "next",
      "1.x || 2.x",
    ] {
      assert_eq!(
        found(specifier, specifier).await,
        [
          format!("a {specifier} IsNonSemverButIdentical {specifier}"),
          format!("b {specifier} IsNonSemverButIdentical {specifier}"),
        ]
      );
    }
  }

  #[tokio::test]
  async fn are_a_non_semver_mismatch_when_they_differ() {
    assert_eq!(
      found("link:../../vendor/x", "link:../../vendor/y").await,
      [
        "a link:../../vendor/x NonSemverMismatch link:../../vendor/x",
        "b link:../../vendor/y NonSemverMismatch link:../../vendor/y",
      ]
    );
  }

  #[tokio::test]
  async fn are_a_same_range_mismatch_beside_a_range_or_when_they_are_ranges() {
    for (a, b) in [("link:../../vendor/x", "^1.0.0"), (">=1.0.0 <2.0.0", ">=3.0.0 <4.0.0")] {
      let found = found(a, b).await;
      assert!(found.iter().all(|row| row.contains("SameRangeMismatch")), "{found:?}");
    }
  }
}
