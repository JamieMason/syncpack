use {
  crate::{
    instance::{FixableInstance::*, InstanceState, SemverGroupAndVersionConflict::*, SuspectInstance::*, ValidInstance::*},
    test::{after_fix::before_and_after_fix, after_update::update_then_lint},
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

#[tokio::test]
async fn instance_identical_to_snapped_to_and_has_no_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_different_version_to_snapped_to_and_has_no_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "1.1.0"
        }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.1.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_same_version_number_as_snapped_to_but_a_different_range_and_has_no_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "^1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "devDependencies": {
          "foo": "~1.0.0"
        }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToSnapTarget),
      dependency_name: "foo",
      id: "foo in /devDependencies of follower",
      actual: "~1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_same_version_number_as_snapped_to_but_matches_a_different_but_compatible_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "^1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "~1.0.0"
        }
      }),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "~"}))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "~1.0.0",
      expected: Some("~1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_same_version_number_as_snapped_to_but_mismatches_a_different_but_compatible_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": ">=1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "~1.0.0"
        }
      }),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "^"}))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: ">=1.0.0",
      expected: Some(">=1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(SemverRangeMismatch),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "~1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_same_version_number_as_snapped_to_but_matches_a_different_but_incompatible_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "<1.0.0"
        }
      }),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "<"}))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::conflict(MatchConflictsWithSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "<1.0.0",
      expected: Some("<1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_has_same_version_number_as_snapped_to_but_mismatches_a_different_but_incompatible_semver_group() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "~1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "<"}))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "~1.0.0",
      expected: Some("~1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::conflict(MismatchConflictsWithSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_cannot_find_a_snapped_to_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "version": "1.0.0"
      }),
      json!({
        "name": "follower",
        "version": "0.1.0",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "0.1.0",
      expected: Some("0.1.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(DependsOnMissingSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn instance_is_in_a_snapped_to_group_and_is_itself_a_snapped_to_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// The state and expected specifier of each instance of `foo`, in the order
/// of `ids`, where every package is in a group which snaps to `leader`.
async fn states_beside_a_local_package(packages: Vec<serde_json::Value>, ids: &[&str]) -> Vec<(String, String)> {
  let ctx = TestBuilder::new()
    .with_packages(packages)
    .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
    .run()
    .await;
  ids
    .iter()
    .map(|id| {
      let instance = ctx.instances.iter().find(|i| i.id == *id).unwrap();
      let expected = instance.expected_specifier.borrow();
      (instance.state.borrow().get_name(), expected.as_ref().unwrap().get_raw().to_string())
    })
    .collect()
}

#[tokio::test]
async fn the_local_version_outranks_the_snap_target() {
  let found = states_beside_a_local_package(
    vec![
      json!({"name": "foo", "version": "2.0.0"}),
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
    ],
    &[
      "foo in /version of foo",
      "foo in /dependencies of leader",
      "foo in /dependencies of follower",
    ],
  )
  .await;
  let found: Vec<(&str, &str)> = found.iter().map(|(state, expected)| (state.as_str(), expected.as_str())).collect();
  assert_eq!(
    found,
    [
      ("IsLocalAndValid", "2.0.0"),
      ("DiffersToLocal", "2.0.0"),
      ("IsIdenticalToLocal", "2.0.0"),
    ]
  );
}

#[tokio::test]
async fn the_local_version_is_followed_when_no_snap_target_uses_the_package() {
  let found = states_beside_a_local_package(
    vec![
      json!({"name": "foo", "version": "2.0.0"}),
      json!({"name": "leader", "version": "0.0.0"}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
    ],
    &["foo in /version of foo", "foo in /dependencies of follower"],
  )
  .await;
  let found: Vec<(&str, &str)> = found.iter().map(|(state, expected)| (state.as_str(), expected.as_str())).collect();
  assert_eq!(found, [("IsLocalAndValid", "2.0.0"), ("DiffersToLocal", "2.0.0")]);
}

#[tokio::test]
async fn a_local_package_with_no_version_still_outranks_the_snap_target() {
  let found = states_beside_a_local_package(
    vec![
      json!({"name": "foo"}),
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
    ],
    &["foo in /version of foo", "foo in /dependencies of leader"],
  )
  .await;
  let states: Vec<&str> = found.iter().map(|(state, _)| state.as_str()).collect();
  assert_eq!(states, ["InvalidLocalVersion", "DependsOnInvalidLocalPackage"]);
}

#[tokio::test]
async fn workspace_star_identical_to_snapped_to_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "localpkg": "workspace:*"
        }
      }),
      json!({
        "name": "follower",
        "peerDependencies": {
          "localpkg": "workspace:*"
        }
      }),
      json!({"name": "localpkg", "version": "1.0.0"}),
    ])
    .with_version_group(json!({
      "dependencies": ["localpkg"],
      "packages": ["follower"],
      "snapTo": ["leader"],
      "dependencyTypes": ["!local"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesLocal),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of leader",
      actual: "workspace:*",
      expected: Some("workspace:*"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "localpkg",
      id: "localpkg in /peerDependencies of follower",
      actual: "workspace:*",
      expected: Some("workspace:*"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "localpkg",
      id: "localpkg in /version of localpkg",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn workspace_star_differs_from_workspace_with_embedded_version() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "localpkg": "workspace:^1.0.0"
        }
      }),
      json!({
        "name": "follower",
        "peerDependencies": {
          "localpkg": "workspace:*"
        }
      }),
      json!({"name": "localpkg", "version": "1.0.0"}),
    ])
    .with_version_group(json!({
      "dependencies": ["localpkg"],
      "packages": ["follower"],
      "snapTo": ["leader"],
      "dependencyTypes": ["!local"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesLocal),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of leader",
      actual: "workspace:^1.0.0",
      expected: Some("workspace:^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToSnapTarget),
      dependency_name: "localpkg",
      id: "localpkg in /peerDependencies of follower",
      actual: "workspace:*",
      expected: Some("workspace:^1.0.0"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "localpkg",
      id: "localpkg in /version of localpkg",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn workspace_caret_identical_to_snapped_to_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "localpkg": "workspace:^"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "localpkg": "workspace:^"
        }
      }),
      json!({"name": "localpkg", "version": "1.0.0"}),
    ])
    .with_version_group(json!({
      "dependencies": ["localpkg"],
      "packages": ["follower"],
      "snapTo": ["leader"],
      "dependencyTypes": ["!local"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesLocal),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of leader",
      actual: "workspace:^",
      expected: Some("workspace:^"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of follower",
      actual: "workspace:^",
      expected: Some("workspace:^"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "localpkg",
      id: "localpkg in /version of localpkg",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

#[tokio::test]
async fn workspace_tilde_identical_to_snapped_to_target() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "localpkg": "workspace:~"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "localpkg": "workspace:~"
        }
      }),
      json!({"name": "localpkg", "version": "1.0.0"}),
    ])
    .with_version_group(json!({
      "dependencies": ["localpkg"],
      "packages": ["follower"],
      "snapTo": ["leader"],
      "dependencyTypes": ["!local"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(SatisfiesLocal),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of leader",
      actual: "workspace:~",
      expected: Some("workspace:~"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsIdenticalToSnapTarget),
      dependency_name: "localpkg",
      id: "localpkg in /dependencies of follower",
      actual: "workspace:~",
      expected: Some("workspace:~"),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: "localpkg",
      id: "localpkg in /version of localpkg",
      actual: "1.0.0",
      expected: Some("1.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Same bug as preferred_semver: when version differs from snap target AND a
/// semver group exists, the fix target should apply the semver group's range
/// instead of inheriting the snap target's range.
#[tokio::test]
async fn differs_to_snap_target_should_apply_semver_group_range() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({
        "name": "leader",
        "dependencies": {
          "foo": "^2.0.0"
        }
      }),
      json!({
        "name": "follower",
        "dependencies": {
          "foo": "1.0.0"
        }
      }),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": ""}))
    .with_version_group(json!({
      "dependencies": ["foo"],
      "packages": ["follower"],
      "snapTo": ["leader"]
    }))
    .run()
    .await;
  expect(&ctx).to_have_instances(vec![
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "leader",
      id: "leader in /version of leader",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: "follower",
      id: "follower in /version of follower",
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    },
    ExpectedInstance {
      state: InstanceState::valid(IsHighestOrLowestSemver),
      dependency_name: "foo",
      id: "foo in /dependencies of leader",
      actual: "^2.0.0",
      expected: Some("^2.0.0"),
      overridden: None,
      severity: None,
    },
    // BUG: currently suggests ^2.0.0 (inherits ^ from snap target)
    ExpectedInstance {
      state: InstanceState::fixable(DiffersToSnapTarget),
      dependency_name: "foo",
      id: "foo in /dependencies of follower",
      actual: "1.0.0",
      expected: Some("2.0.0"),
      overridden: None,
      severity: None,
    },
  ]);
}

/// Severity tests — opt out of auto-fix per status (issue #216). SnappedTo
/// permits `DiffersToSnapTarget`, `DiffersToLocal`, `SemverRangeMismatch`.
mod severity {
  use {super::*, crate::instance::Severity};

  /// Scenario: leader foo 1.0.0, follower foo 1.1.0, follower snaps to
  /// leader. follower's foo → DiffersToSnapTarget Fixable. severity
  /// downgrades to `Warn`.
  #[tokio::test]
  async fn differs_to_snap_target_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "follower", "dependencies": {"foo": "1.1.0"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "packages": ["follower"],
        "snapTo": ["leader"],
        "severity": {"DiffersToSnapTarget": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "leader",
        id: "leader in /version of leader",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "follower",
        id: "follower in /version of follower",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of leader",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToSnapTarget),
        dependency_name: "foo",
        id: "foo in /dependencies of follower",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { DiffersToSnapTarget: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_snap_target_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "follower", "dependencies": {"foo": "1.1.0"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "packages": ["follower"],
        "snapTo": ["leader"],
        "severity": {"DiffersToSnapTarget": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "leader",
        id: "leader in /version of leader",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "follower",
        id: "follower in /version of follower",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of leader",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToSnapTarget),
        dependency_name: "foo",
        id: "foo in /dependencies of follower",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: follower's foo `~1.0.0` mismatches its caret semver group but
  /// satisfies the snap target's `>=1.0.0` → `SemverRangeMismatch` (range
  /// fix to `^`). severity downgrades to `Warn`.
  #[tokio::test]
  async fn semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "dependencies": {"foo": ">=1.0.0"}}),
        json!({"name": "follower", "dependencies": {"foo": "~1.0.0"}}),
      ])
      .with_semver_group(json!({"packages": ["follower"], "range": "^"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "packages": ["follower"],
        "snapTo": ["leader"],
        "severity": {"SemverRangeMismatch": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "leader",
        id: "leader in /version of leader",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "follower",
        id: "follower in /version of follower",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of leader",
        actual: ">=1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of follower",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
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
        json!({"name": "leader", "dependencies": {"foo": ">=1.0.0"}}),
        json!({"name": "follower", "dependencies": {"foo": "~1.0.0"}}),
      ])
      .with_semver_group(json!({"packages": ["follower"], "range": "^"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "packages": ["follower"],
        "snapTo": ["leader"],
        "severity": {"SemverRangeMismatch": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "leader",
        id: "leader in /version of leader",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "follower",
        id: "follower in /version of follower",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of leader",
        actual: ">=1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of follower",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// SnappedTo permits `DiffersToSnapTarget`, `DiffersToLocal`,
  /// `SemverRangeMismatch`. `IsBanned` is a Banned-only key →
  /// `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "follower", "dependencies": {"foo": "1.1.0"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["foo"],
        "packages": ["follower"],
        "snapTo": ["leader"],
        "severity": {"IsBanned": "warn"}
      }))
      .run()
      .await;
  }
}

#[tokio::test]
async fn earlier_packages_in_snap_to_take_precedence_over_later_ones() {
  // "aaa" is read before "zzz", and is only the fallback
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "aaa", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "3.0.0"}}),
      json!({"name": "zzz", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
    ])
    .with_version_group(json!({
      "dependencies": ["foo"],
      "snapTo": ["zzz", "aaa"]
    }))
    .run()
    .await;
  let foo_in = |package: &str| {
    let id = format!("foo in /dependencies of {package}");
    let instance = ctx.instances.iter().find(|instance| instance.id == id).unwrap();
    let expected = instance.expected_specifier.borrow();
    (
      instance.state.borrow().clone(),
      expected.as_ref().map(|specifier| specifier.get_raw().to_string()),
    )
  };
  let move_to_first_choice = (InstanceState::fixable(DiffersToSnapTarget), Some("2.0.0".to_string()));
  assert_eq!(
    foo_in("zzz"),
    (InstanceState::valid(IsIdenticalToSnapTarget), Some("2.0.0".to_string()))
  );
  assert_eq!(foo_in("aaa"), move_to_first_choice);
  assert_eq!(foo_in("follower"), move_to_first_choice);
}

/// The state `lint` gives `foo` in a follower whose semver group prefers `*`,
/// and what it expects `foo` to be.
async fn follower_preferring_any_version(target: &str, follower: &str) -> (InstanceState, Option<String>) {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": target}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": follower}}),
      json!({"name": "foo", "version": "1.1.0"}),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "*"}))
    .with_version_group(json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"], "dependencyTypes": ["!local"]}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of follower").unwrap();
  let expected = instance.expected_specifier.borrow();
  (
    instance.state.borrow().clone(),
    expected.as_ref().map(|specifier| specifier.get_raw().to_string()),
  )
}

#[tokio::test]
async fn a_follower_allowing_any_version_satisfies_the_target() {
  for (target, follower) in [
    ("1.1.0", "*"),
    ("1.1.0", "latest"),
    ("^1.1.0", "workspace:*"),
    ("npm:bar@^1.1.0", "npm:bar@*"),
  ] {
    assert_eq!(
      follower_preferring_any_version(target, follower).await,
      (InstanceState::valid(SatisfiesSnapTarget), Some(follower.to_string())),
    );
  }
}

/// Writing `*` on a follower of another package would not make it the
/// target's, so it is moved at once, though the version numbers agree.
#[tokio::test]
async fn a_follower_on_the_same_version_of_another_package_is_moved_at_once() {
  for (target, follower, expected) in [
    ("1.1.0", "npm:bar@^1.1.0", "*"),
    ("npm:bar@^1.1.0", "^1.1.0", "npm:bar@*"),
    ("npm:bar@^1.1.0", "workspace:1.1.0", "npm:bar@*"),
  ] {
    assert_eq!(
      follower_preferring_any_version(target, follower).await,
      (InstanceState::fixable(DiffersToSnapTarget), Some(expected.to_string())),
      "{follower} following {target}",
    );
  }
}

/// `*` of one package does not allow a version of another.
#[tokio::test]
async fn a_follower_is_moved_to_any_version_of_the_target_package() {
  for follower in ["1.0.0", "*", "npm:baz@*"] {
    assert_eq!(
      follower_preferring_any_version("npm:bar@^1.1.0", follower).await,
      (InstanceState::fixable(DiffersToSnapTarget), Some("npm:bar@*".to_string())),
    );
  }
}

/// Such a target has no version number, so only its text can be matched. A
/// follower's `^` semver group has nothing it can write on it.
#[tokio::test]
async fn a_specifier_identical_to_a_target_which_is_not_one_version_is_valid() {
  for raw in [">=1.0.1 <3.0.0", "alpha", "*", "file:../foo"] {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": raw}}),
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": raw}}),
      ])
      .with_semver_group(json!({"packages": ["follower"], "range": "^"}))
      .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
      .run()
      .await;
    for package in ["leader", "follower"] {
      let id = format!("foo in /dependencies of {package}");
      let instance = ctx.instances.iter().find(|i| i.id == id).unwrap();
      assert_eq!(*instance.state.borrow(), InstanceState::valid(IsIdenticalToSnapTarget), "{raw}");
    }
  }
}

/// `=2.2.0` is already exact, so it is written as the target writes it.
#[tokio::test]
async fn a_target_with_the_semver_group_range_is_written_as_it_is() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "=2.2.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "2.0"}}),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": ""}))
    .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of follower").unwrap();
  assert_eq!(instance.expected_specifier.borrow().as_ref().unwrap().get_raw(), "=2.2.0");
}

#[tokio::test]
async fn a_target_which_its_semver_group_would_rule_out_is_a_conflict() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": "<"}))
    .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of follower").unwrap();
  assert_eq!(*instance.state.borrow(), InstanceState::conflict(MismatchConflictsWithSnapTarget));
  assert_eq!(instance.expected_specifier.borrow().as_ref().unwrap().get_raw(), "1.0.0");
}

/// The target allows only what is below 1.1.0, so `>=1.1.0` would miss it all.
#[tokio::test]
async fn a_target_range_which_its_semver_group_would_miss_is_a_conflict() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "<1.1.0"}}),
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
    ])
    .with_semver_group(json!({"packages": ["follower"], "range": ">="}))
    .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
    .run()
    .await;
  let instance = ctx.instances.iter().find(|i| i.id == "foo in /dependencies of follower").unwrap();
  assert_eq!(*instance.state.borrow(), InstanceState::conflict(MismatchConflictsWithSnapTarget));
}

/// `leader` and `follower` use `foo` 1.0.0, and `follower` snaps to `leader`.
async fn after_updating_the_target(follower_update_group: Option<serde_json::Value>) -> Vec<String> {
  let new = || {
    let mut builder = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}));
    if let Some(mut group) = follower_update_group.clone() {
      group["packages"] = json!(["follower"]);
      builder = builder.with_update_group(group);
    }
    builder
  };
  update_then_lint(new, json!(["1.0.0", "2.0.0"])).await
}

#[tokio::test]
async fn update_moves_a_follower_along_with_its_target() {
  assert_eq!(
    after_updating_the_target(None).await,
    ["follower 2.0.0 IsIdenticalToSnapTarget", "leader 2.0.0 IsHighestOrLowestSemver"]
  );
}

#[tokio::test]
async fn update_leaves_a_target_whose_follower_cannot_move() {
  assert_eq!(
    after_updating_the_target(Some(json!({"isIgnored": true}))).await,
    ["follower 1.0.0 IsIdenticalToSnapTarget", "leader 1.0.0 IsHighestOrLowestSemver"]
  );
}

#[tokio::test]
async fn an_override_exempt_from_version_groups_does_not_follow_the_target() {
  let new = || {
    TestBuilder::new()
      .with_yarn_package_manager()
      .with_packages(vec![
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "follower", "version": "0.0.0", "resolutions": {"bar/foo": "1.0.0"}}),
      ])
      .with_version_group(json!({"dependencies": ["**foo"], "packages": ["follower"], "snapTo": ["leader"]}))
      .with_update_group(json!({"dependencies": ["**foo"], "dependencyTypes": ["resolutions"], "isIgnored": true}))
  };
  assert_eq!(
    update_then_lint(new, json!(["1.0.0", "2.0.0"])).await,
    ["follower 1.0.0 IsScopedOverride", "leader 2.0.0 IsHighestOrLowestSemver"]
  );
}

/// `follower` snaps to `leader`, whose `foo` is judged against `other`.
fn a_leader_which_is_outranked(leader_group: serde_json::Value) -> impl Fn() -> TestBuilder {
  move || {
    TestBuilder::new()
      .with_packages(vec![
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "other", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
      ])
      .with_version_groups(vec![
        json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}),
        leader_group.clone(),
      ])
  }
}

#[tokio::test]
async fn a_follower_is_told_at_once_where_fix_will_put_its_target() {
  let [before, after] = before_and_after_fix(a_leader_which_is_outranked(json!({"dependencies": ["**"]}))).await;
  assert_eq!(before[0], "follower 1.0.0 DiffersToSnapTarget 2.0.0");
  assert_eq!(after[0], "follower 2.0.0 IsIdenticalToSnapTarget 2.0.0");
}

#[tokio::test]
async fn a_target_which_severity_leaves_alone_is_followed_as_written() {
  let group = json!({"dependencies": ["**"], "severity": {"DiffersToHighestOrLowestSemver": "warn"}});
  let [before, after] = before_and_after_fix(a_leader_which_is_outranked(group)).await;
  assert_eq!(before[0], "follower 1.0.0 IsIdenticalToSnapTarget 1.0.0");
  assert_eq!(after[0], before[0]);
}

#[tokio::test]
async fn a_target_which_fix_will_remove_is_not_followed() {
  let group = json!({"dependencies": ["**"], "isBanned": true});
  let [before, after] = before_and_after_fix(a_leader_which_is_outranked(group)).await;
  assert_eq!(before[0], "follower 1.0.0 DependsOnMissingSnapTarget 1.0.0");
  assert_eq!(after[0], before[0]);
}

#[tokio::test]
async fn a_chain_of_snap_targets_is_followed_to_its_end_in_either_order() {
  let inner = json!({"dependencies": ["foo"], "packages": ["middle"], "snapTo": ["leader"]});
  let outer = json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["middle"]});
  for groups in [[inner.clone(), outer.clone()], [outer, inner]] {
    let new = || {
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
          json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
          json!({"name": "middle", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
          json!({"name": "other", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
        ])
        .with_version_groups(groups.to_vec())
    };
    let [before, _] = before_and_after_fix(new).await;
    assert_eq!(before[0], "follower 1.0.0 DiffersToSnapTarget 2.0.0");
    assert_eq!(before[2], "middle 1.0.0 DiffersToSnapTarget 2.0.0");
  }
}

#[tokio::test]
async fn a_target_inside_its_own_group_is_followed_where_fix_will_put_it() {
  let new = || {
    TestBuilder::new()
      .with_packages(vec![
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
      ])
      .with_semver_group(json!({"packages": ["leader"], "range": "^"}))
      .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
  };
  let [before, after] = before_and_after_fix(new).await;
  assert_eq!(
    before,
    [
      "follower 1.0.0 DiffersToSnapTarget ^1.0.0",
      "leader 1.0.0 SemverRangeMismatch ^1.0.0"
    ]
  );
  assert_eq!(
    after,
    [
      "follower ^1.0.0 IsIdenticalToSnapTarget ^1.0.0",
      "leader ^1.0.0 IsIdenticalToSnapTarget ^1.0.0"
    ]
  );
}

/// `follower` snaps to `leader`, and nothing else judges `leader`, so its
/// entries stay as they are.
fn following_a_leader_left_alone(leader: serde_json::Value, follower: serde_json::Value) -> impl Fn() -> TestBuilder {
  move || {
    TestBuilder::new()
      .with_packages(vec![follower.clone(), leader.clone()])
      .with_version_groups(vec![
        json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}),
        json!({"dependencies": ["foo"], "isIgnored": true}),
      ])
  }
}

#[tokio::test]
async fn a_follower_takes_the_targets_entry_of_its_own_dependency_type() {
  let leader = json!({"name": "leader", "version": "0.0.0",
    "devDependencies": {"foo": "1.2.0"}, "peerDependencies": {"foo": "^1.0.0"}});
  let follower = json!({"name": "follower", "version": "0.0.0",
    "devDependencies": {"foo": "1.0.0"}, "peerDependencies": {"foo": "^0.9.0"}});
  let [before, _] = before_and_after_fix(following_a_leader_left_alone(leader, follower)).await;
  assert_eq!(
    before[..2],
    [
      "follower 1.0.0 DiffersToSnapTarget 1.2.0",
      "follower ^0.9.0 DiffersToSnapTarget ^1.0.0"
    ]
  );
}

#[tokio::test]
async fn a_follower_of_a_type_the_target_lacks_takes_its_one_version() {
  let leader = json!({"name": "leader", "version": "0.0.0", "devDependencies": {"foo": "18.2.0"}});
  let follower = json!({"name": "follower", "version": "0.0.0", "peerDependencies": {"foo": "^18.0.0"}});
  let [before, _] = before_and_after_fix(following_a_leader_left_alone(leader, follower)).await;
  assert_eq!(before[0], "follower ^18.0.0 DiffersToSnapTarget 18.2.0");
}

#[tokio::test]
async fn a_follower_is_not_told_which_of_two_versions_to_take() {
  let leader = json!({"name": "leader", "version": "0.0.0",
    "devDependencies": {"foo": "1.2.0"}, "peerDependencies": {"foo": "^1.0.0"}});
  let follower = json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}});
  let [before, after] = before_and_after_fix(following_a_leader_left_alone(leader, follower)).await;
  assert_eq!(before[0], "follower 1.0.0 DependsOnAmbiguousSnapTarget 1.0.0");
  assert_eq!(after[0], before[0]);
}

#[tokio::test]
async fn update_does_not_move_one_of_two_entries_which_a_follower_takes_as_one() {
  let new = || {
    TestBuilder::new()
      .with_packages(vec![
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "leader", "version": "0.0.0",
          "devDependencies": {"foo": "1.0.0"}, "peerDependencies": {"foo": "1.0.0"}}),
      ])
      .with_version_groups(vec![
        json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}),
        json!({"dependencies": ["foo"], "dependencyTypes": ["peer"], "isIgnored": true}),
        json!({"dependencies": ["foo"], "preferVersion": "highestSemver"}),
      ])
  };
  let after = update_then_lint(new, json!(["1.0.0", "2.0.0"])).await;
  assert!(after.iter().all(|line| line.contains(" 1.0.0 ")), "{after:?}");
}

#[tokio::test]
async fn a_member_of_a_dependency_group_follows_the_targets_entry_of_its_own_name() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({"name": "follower", "version": "0.0.0", "dependencies": {"@sdk/sqs": "3.0.0"}}),
      json!({"name": "leader", "version": "0.0.0", "dependencies": {"@sdk/s3": "3.1.0", "@sdk/sqs": "3.2.0"}}),
    ])
    .with_config(json!({
      "dependencyGroups": [{"aliasName": "sdk", "dependencies": ["@sdk/**"]}],
      "versionGroups": [
        {"dependencies": ["sdk"], "packages": ["follower"], "snapTo": ["leader"]},
        {"dependencies": ["sdk"], "isIgnored": true},
      ],
    }))
    .run()
    .await;
  let follower = ctx.instances.iter().find(|i| i.descriptor.specifier.get_raw() == "3.0.0").unwrap();
  assert_eq!(follower.state.borrow().get_name(), "DiffersToSnapTarget");
  assert_eq!(follower.expected_specifier.borrow().as_ref().unwrap().get_raw(), "3.2.0");
}

#[tokio::test]
async fn a_workspace_target_with_no_version_wins_over_a_semver_group() {
  for (target, range) in [
    ("workspace:*", "^"),
    ("workspace:*", ""),
    ("workspace:^", "~"),
    ("workspace:~", ">="),
  ] {
    let new = || {
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "foo", "version": "1.0.0"}),
          json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "^1.0.0"}}),
          json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": target}}),
        ])
        .with_semver_group(json!({"packages": ["follower"], "range": range}))
        .with_version_groups(vec![
          json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}),
          json!({"dependencies": ["foo"], "isIgnored": true}),
        ])
    };
    let [before, after] = before_and_after_fix(new).await;
    assert_eq!(before[0], format!("follower ^1.0.0 DiffersToSnapTarget {target}"));
    assert_eq!(
      after[0],
      format!("follower {target} IsIdenticalToSnapTargetOverSemverRange {target}")
    );
  }
}

#[tokio::test]
async fn a_workspace_target_which_its_semver_group_allows_is_identical() {
  let new = || {
    TestBuilder::new()
      .with_packages(vec![
        json!({"name": "foo", "version": "1.0.0"}),
        json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "workspace:^"}}),
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "workspace:^"}}),
      ])
      .with_semver_group(json!({"packages": ["follower"], "range": "^"}))
      .with_version_groups(vec![
        json!({"dependencies": ["foo"], "packages": ["follower"], "snapTo": ["leader"]}),
        json!({"dependencies": ["foo"], "isIgnored": true}),
      ])
  };
  let [before, _] = before_and_after_fix(new).await;
  assert_eq!(before[0], "follower workspace:^ IsIdenticalToSnapTarget workspace:^");
}

#[tokio::test]
async fn a_star_semver_group_keeps_a_git_url_on_tagged_versions() {
  for group in [
    json!({"preferVersion": "highestSemver"}),
    json!({"preferVersion": "lowestSemver"}),
    json!({"policy": "semverRangeOnly"}),
    json!({"snapTo": ["leader"]}),
  ] {
    let new = || {
      let mut group = group.clone();
      group["dependencies"] = json!(["foo"]);
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "follower", "version": "0.0.0", "dependencies": {"foo": "github:a/foo#v1.0.0"}}),
          json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "github:a/foo#v1.0.0"}}),
        ])
        .with_semver_group(json!({"packages": ["follower"], "range": "*"}))
        .with_version_group(group)
    };
    let [_, after] = before_and_after_fix(new).await;
    assert!(after[0].starts_with("follower github:a/foo#semver:* "), "{group}: {after:?}");
    assert!(
      after.iter().all(|line| !line.contains("Differs") && !line.contains("Mismatch")),
      "{group}: {after:?}"
    );
  }
}

/// A catalog defines what `catalog:` means, so it can't say `catalog:` itself.
#[tokio::test]
async fn a_target_which_uses_a_catalog_leaves_the_catalog_itself_alone() {
  let new = || {
    TestBuilder::new()
      .with_pnpm_catalogs("catalog:\n  foo: 1.0.0\n")
      .with_packages(vec![
        json!({"name": "a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "leader", "version": "0.0.0", "dependencies": {"foo": "catalog:"}}),
      ])
      .with_version_group(json!({"dependencies": ["foo"], "snapTo": ["leader"]}))
  };
  let [before, after] = before_and_after_fix(new).await;
  assert_eq!(
    before,
    [
      "a 1.0.0 DiffersToSnapTarget catalog:",
      "leader catalog: IsIdenticalToSnapTarget catalog:",
      "pnpm-workspace.yaml 1.0.0 IsCatalogDefinition 1.0.0",
    ]
  );
  assert_eq!(
    after,
    [
      "a catalog: IsIdenticalToSnapTarget catalog:",
      "leader catalog: IsIdenticalToSnapTarget catalog:",
      "pnpm-workspace.yaml 1.0.0 IsCatalogDefinition 1.0.0",
    ]
  );
}

mod targets_which_use_a_catalog_a_config_dependency_owns {
  use super::*;

  const ROOT: &str = "configDependencies:\n  '@acme/policy': 3.1.0\ninclude:\n  '@acme/policy': [catalogs.shared]\n";

  fn package(name: &str, react: Option<&str>) -> serde_json::Value {
    match react {
      Some(react) => json!({"name": name, "version": "0.0.0", "dependencies": {"react": react}}),
      None => json!({"name": name, "version": "0.0.0"}),
    }
  }

  fn react(state: InstanceState, id: &'static str, actual: &'static str, expected: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: "react",
      id,
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  fn local(name: &'static str, id: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: name,
      id,
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn snap_to_leader() -> serde_json::Value {
    json!({"dependencies": ["react"], "packages": ["follower"], "snapTo": ["leader"]})
  }

  #[tokio::test]
  async fn dependents_of_a_target_whose_only_instance_uses_the_catalog_have_no_version_to_snap_to() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ROOT)
      .with_config_dependency("@acme/policy", "catalogs:\n  shared:\n    react: ^19.0.0\n")
      .with_packages(vec![
        package("leader", Some("catalog:shared")),
        package("follower", Some("^18.0.0")),
        package("other", Some("^17.0.0")),
      ])
      .with_version_group(snap_to_leader())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("leader", "leader in /version of leader"),
      local("follower", "follower in /version of follower"),
      local("other", "other in /version of other"),
      react(
        InstanceState::valid(IsConfigDependencyCatalog),
        "react in /dependencies of leader",
        "catalog:shared",
        "catalog:shared",
      ),
      react(
        InstanceState::suspect(SnapTargetUsesConfigDependencyCatalog),
        "react in /dependencies of follower",
        "^18.0.0",
        "^18.0.0",
      ),
      react(
        InstanceState::valid(IsHighestOrLowestSemver),
        "react in /dependencies of other",
        "^17.0.0",
        "^17.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_usable_instance_in_another_snapped_to_package_is_still_the_target() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ROOT)
      .with_config_dependency("@acme/policy", "catalogs:\n  shared:\n    react: ^19.0.0\n")
      .with_packages(vec![
        package("leader-a", Some("catalog:shared")),
        package("leader-b", Some("^19.0.0")),
        package("follower", Some("^18.0.0")),
      ])
      .with_version_group(json!({"dependencies": ["react"], "packages": ["follower"], "snapTo": ["leader-a", "leader-b"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("leader-a", "leader-a in /version of leader-a"),
      local("leader-b", "leader-b in /version of leader-b"),
      local("follower", "follower in /version of follower"),
      react(
        InstanceState::valid(IsConfigDependencyCatalog),
        "react in /dependencies of leader-a",
        "catalog:shared",
        "catalog:shared",
      ),
      react(
        InstanceState::valid(IsHighestOrLowestSemver),
        "react in /dependencies of leader-b",
        "^19.0.0",
        "^19.0.0",
      ),
      react(
        InstanceState::fixable(DiffersToSnapTarget),
        "react in /dependencies of follower",
        "^18.0.0",
        "^19.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_dependency_which_no_snapped_to_package_has_is_still_a_missing_target() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ROOT)
      .with_config_dependency("@acme/policy", "catalogs:\n  shared:\n    react: ^19.0.0\n")
      .with_packages(vec![package("leader", None), package("follower", Some("^18.0.0"))])
      .with_version_group(snap_to_leader())
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("leader", "leader in /version of leader"),
      local("follower", "follower in /version of follower"),
      react(
        InstanceState::suspect(DependsOnMissingSnapTarget),
        "react in /dependencies of follower",
        "^18.0.0",
        "^18.0.0",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_outside_the_snapped_to_packages_does_not_make_the_target_unusable() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(ROOT)
      .with_config_dependency("@acme/policy", "catalogs:\n  shared:\n    react: ^19.0.0\n")
      .with_packages(vec![
        package("leader", None),
        package("follower", Some("^18.0.0")),
        package("outsider", Some("catalog:shared")),
      ])
      .with_version_group(json!({"dependencies": ["react"], "packages": ["follower", "outsider"], "snapTo": ["leader"]}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("leader", "leader in /version of leader"),
      local("follower", "follower in /version of follower"),
      local("outsider", "outsider in /version of outsider"),
      react(
        InstanceState::suspect(DependsOnMissingSnapTarget),
        "react in /dependencies of follower",
        "^18.0.0",
        "^18.0.0",
      ),
      react(
        InstanceState::valid(IsConfigDependencyCatalog),
        "react in /dependencies of outsider",
        "catalog:shared",
        "catalog:shared",
      ),
    ]);
  }
}
