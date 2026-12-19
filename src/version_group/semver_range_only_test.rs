use {
  crate::{
    instance::{FixableInstance::*, InstanceState, ValidInstance::*},
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

/// No semver group → no range rule applies → MatchesSemverGroup.
#[tokio::test]
async fn no_semver_group_marks_instance_as_matches_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "dependencies": {"foo": "1.2.3"}}),
      json!({"name": "package-b", "dependencies": {"foo": "4.5.6"}}),
    ])
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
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
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "1.2.3",
      expected: Some("1.2.3"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "4.5.6",
      expected: Some("4.5.6"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Specifier range matches semver group's range → MatchesSemverGroup.
#[tokio::test]
async fn matching_semver_group_range_is_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "dependencies": {"foo": "^1.2.3"}
    })])
    .with_semver_group(json!({"packages": ["package-a"], "range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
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
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.2.3",
      expected: Some("^1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Specifier range mismatches semver group → SemverRangeMismatch, fix
/// rewrites the range prefix.
#[tokio::test]
async fn mismatching_semver_group_range_is_fixable() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "dependencies": {"foo": "^1.2.3"}
    })])
    .with_semver_group(json!({"packages": ["package-a"], "range": "~"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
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
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.2.3",
      expected: Some("~1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Cross-instance versions are NOT reconciled — two packages with different
/// versions both pass when their ranges match the semver group.
#[tokio::test]
async fn instances_with_different_versions_are_independent() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "dependencies": {"foo": "^1.0.0"}}),
      json!({"name": "package-b", "dependencies": {"foo": "^2.5.0"}}),
    ])
    .with_semver_group(json!({"range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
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
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "^2.5.0",
      expected: Some("^2.5.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Local instance with a valid exact version → IsLocalAndValid.
#[tokio::test]
async fn local_instance_with_valid_version_is_local_and_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "1.0.0"
    })])
    .with_version_group(json!({
      "dependencies": ["package-a"],
      "policy": "semverRangeOnly"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: "package-a",
    id: "package-a in /version of package-a",
    actual: "1.0.0",
    expected: Some("1.0.0"),
    overridden: None,
    severity: None,
  }]);
}

/// Local instance with a non-exact version specifier is IsLocalAndValid
/// because the built-in exact-local semver group has `range: None` (it
/// doesn't enforce a range), and SemverRangeOnly does not special-case
/// invalid locals the way PreferredSemver does.
#[tokio::test]
async fn local_instance_with_range_prefix_is_local_and_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![json!({
      "name": "package-a",
      "version": "^1.0.0"
    })])
    .with_version_group(json!({
      "dependencies": ["package-a"],
      "policy": "semverRangeOnly"
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: "package-a",
    id: "package-a in /version of package-a",
    actual: "^1.0.0",
    expected: Some("^1.0.0"),
    overridden: None,
    severity: None,
  }]);
}

/// workspace:* has no semver version → range fix is skipped, instance
/// is MatchesSemverGroup. Mirrors HighestSemver, which filters non-semver
/// specifiers out of its range-fix candidates.
#[tokio::test]
async fn workspace_protocol_specifier_is_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "version": "1.0.0"}),
      json!({
        "name": "package-b",
        "dependencies": {"package-a": "workspace:*"}
      }),
    ])
    .with_semver_group(json!({"range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["package-a"], "policy": "semverRangeOnly"}),
    ])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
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
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "package-a",
      id: "package-a in /dependencies of package-b",
      actual: "workspace:*",
      expected: Some("workspace:*"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// A tag like `next` or `*` has no semver range to enforce → MatchesSemverGroup.
#[tokio::test]
async fn tag_and_latest_specifiers_are_valid() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "package-a", "dependencies": {"foo": "next"}}),
      json!({"name": "package-b", "dependencies": {"foo": "*"}}),
    ])
    .with_semver_group(json!({"range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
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
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "next",
      expected: Some("next"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "foo",
      id: "foo in /dependencies of package-b",
      actual: "*",
      expected: Some("*"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Registry update available → DiffersToNpmRegistry, fix applies the
/// semver group's preferred range to the higher version.
#[tokio::test]
async fn registry_update_is_fixable_as_differs_to_npm_registry() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "package-a",
      "version": "0.0.0",
      "dependencies": {"foo": "^1.2.3"}
    }))
    .with_semver_group(json!({"packages": ["package-a"], "range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
    ])
    .with_registry_updates(json!({"foo": ["1.2.3", "1.3.0", "2.0.0"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToNpmRegistry),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "^1.2.3",
      expected: Some("^2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Registry update available AND specifier range mismatches semver group →
/// DiffersToNpmRegistry wins (registry fix carries the preferred range).
#[tokio::test]
async fn registry_update_overrides_range_mismatch() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "package-a",
      "version": "0.0.0",
      "dependencies": {"foo": "~1.2.3"}
    }))
    .with_semver_group(json!({"packages": ["package-a"], "range": "^"}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
    ])
    .with_registry_updates(json!({"foo": ["1.2.3", "1.3.0", "2.0.0"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToNpmRegistry),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "~1.2.3",
      expected: Some("^2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// A package from this monorepo never takes versions from the registry, so a
/// public package of the same name cannot overwrite the specifier.
#[tokio::test]
async fn local_package_name_is_not_updated_from_registry() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "acme-local", "version": "1.0.0"}),
      json!({
        "name": "consumer",
        "version": "1.0.0",
        "dependencies": {"acme-local": "^1.0.0"}
      }),
    ])
    .with_version_group(json!({"dependencies": ["acme-local"], "policy": "semverRangeOnly"}))
    .with_registry_updates(json!({"acme-local": ["1.0.0", "9.9.9"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "acme-local",
      id: "acme-local in /version of acme-local",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "consumer",
      id: "consumer in /version of consumer",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "acme-local",
      id: "acme-local in /dependencies of consumer",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// A dependency group mixing a local package with a public one never takes
/// registry versions, so the public member cannot overwrite the local one.
#[tokio::test]
async fn dependency_group_with_local_package_is_not_updated_from_registry() {
  let ctx = TestBuilder::new()
    .with_config(json!({"dependencyGroups": [{"aliasName": "mix", "dependencies": ["acme-local", "react"]}]}))
    .with_packages(vec![
      json!({"name": "acme-local", "version": "1.0.0"}),
      json!({
        "name": "consumer",
        "version": "1.0.0",
        "dependencies": {"acme-local": "^1.0.0", "react": "^17.0.0"}
      }),
    ])
    .with_version_group(json!({"dependencies": ["**"], "dependencyTypes": ["!local"], "policy": "semverRangeOnly"}))
    .with_registry_updates(json!({"mix": ["17.0.0", "19.3.1"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "mix",
      id: "acme-local in /version of acme-local",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "consumer",
      id: "consumer in /version of consumer",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "mix",
      id: "acme-local in /dependencies of consumer",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "mix",
      id: "react in /dependencies of consumer",
      actual: "^17.0.0",
      expected: Some("^17.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn dependency_group_split_across_version_groups_does_not_leak_registry_data_to_local_package() {
  let ctx = TestBuilder::new()
    .with_config(json!({"dependencyGroups": [{"aliasName": "mix", "dependencies": ["acme-local", "react"]}]}))
    .with_packages(vec![
      json!({"name": "acme-local", "version": "1.0.0"}),
      json!({"name": "consumer-a", "version": "1.0.0", "dependencies": {"acme-local": "^1.0.0", "react": "^17.0.0"}}),
      json!({"name": "consumer-b", "version": "1.0.0", "dependencies": {"react": "^17.0.0"}}),
    ])
    .with_version_groups(vec![
      json!({"packages": ["consumer-a"], "dependencyTypes": ["!local"], "policy": "semverRangeOnly"}),
      json!({"packages": ["consumer-b"], "dependencyTypes": ["!local"], "policy": "semverRangeOnly"}),
    ])
    .with_registry_updates(json!({"mix": ["17.0.0", "19.3.1"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "mix",
      id: "acme-local in /version of acme-local",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "consumer-a",
      id: "consumer-a in /version of consumer-a",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "consumer-b",
      id: "consumer-b in /version of consumer-b",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "mix",
      id: "acme-local in /dependencies of consumer-a",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(MatchesSemverGroup),
      dependency_name: "mix",
      id: "react in /dependencies of consumer-a",
      actual: "^17.0.0",
      expected: Some("^17.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToNpmRegistry),
      dependency_name: "mix",
      id: "react in /dependencies of consumer-b",
      actual: "^17.0.0",
      expected: Some("^19.3.1"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// UpdatePolicy::Skip short-circuits to IsIgnored — matches HighestSemver.
#[tokio::test]
async fn update_policy_skip_short_circuits_to_is_ignored() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "package-a",
      "version": "0.0.0",
      "dependencies": {"foo": "~1.2.3"}
    }))
    .with_semver_group(json!({"packages": ["package-a"], "range": "^"}))
    .with_update_group(json!({"dependencies": ["foo"], "isIgnored": true}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
    ])
    .with_registry_updates(json!({"foo": ["1.2.3", "2.0.0"]}))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "~1.2.3",
      expected: Some("~1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Update groups only apply to `update`; `lint` still checks what they ignore.
#[tokio::test]
async fn update_policy_skip_does_not_stop_lint_reporting_a_range_mismatch() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "name": "package-a",
      "version": "0.0.0",
      "dependencies": {"foo": "~1.2.3"}
    }))
    .with_semver_group(json!({"packages": ["package-a"], "range": "^"}))
    .with_update_group(json!({"dependencies": ["foo"], "isIgnored": true}))
    .with_version_groups(vec![
      json!({"dependencyTypes": ["local"], "isIgnored": true}),
      json!({"dependencies": ["foo"], "policy": "semverRangeOnly"}),
    ])
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsIgnored),
      dependency_name: "package-a",
      id: "package-a in /version of package-a",
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of package-a",
      actual: "~1.2.3",
      expected: Some("^1.2.3"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// SemverRangeOnly permits only `SemverRangeMismatch`.
mod severity {
  use {super::*, crate::instance::Severity};

  #[tokio::test]
  async fn semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {"foo": "^1.2.3"}
      })])
      .with_semver_group(json!({"packages": ["package-a"], "range": "~"}))
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "policy": "semverRangeOnly",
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
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.2.3",
        expected: Some("~1.2.3"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  #[tokio::test]
  async fn semver_range_mismatch_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {"foo": "^1.2.3"}
      })])
      .with_semver_group(json!({"packages": ["package-a"], "range": "~"}))
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "policy": "semverRangeOnly",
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
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.2.3",
        expected: Some("~1.2.3"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// SemverRangeOnly only permits `SemverRangeMismatch`. `DiffersToLocal`
  /// is a PreferredSemver key → `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {"foo": "^1.2.3"}
      })])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "policy": "semverRangeOnly",
        "severity": {"DiffersToLocal": "warn"}
      }))
      .run()
      .await;
  }
}

/// An entry of a catalog owned by a config dependency cannot be rewritten
/// to the range of a semver group, so no semver group applies to it
mod read_only_entries {
  use {
    super::*,
    crate::test::read_only::{POLICY, consumer, entry, local, package},
  };

  #[tokio::test]
  async fn the_entry_is_exempt_from_the_semver_group() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "shared", &[("react", "~19.0.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "~19.0.0"}))])
      .with_semver_group(json!({"dependencies": ["react"], "range": "^"}))
      .with_version_group(json!({"dependencies": ["react"], "policy": "semverRangeOnly"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(SemverRangeMismatch), "react", "pkg-a", "~19.0.0", "^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", "~19.0.0"),
    ]);
  }
}
