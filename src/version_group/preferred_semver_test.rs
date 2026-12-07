use {
  crate::{
    cli::UpdateTarget,
    instance::{
      FixableInstance::*, InstanceState, SemverGroupAndVersionConflict::*, SuspectInstance::*, UnfixableInstance::*, ValidInstance::*,
    },
    test::{
      builder::TestBuilder,
      expect::{ExpectedInstance, expect},
    },
  },
  serde_json::json,
};

mod local {
  use super::*;

  #[tokio::test]
  async fn instance_depends_on_local_version_which_is_missing() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a"}),
        json!({
          "name": "package-b",
          "devDependencies": {
            "package-a": "0.1.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(DependsOnInvalidLocalPackage),
        dependency_name: "package-a",
        id: "package-a in /devDependencies of package-b",
        actual: "0.1.0",
        expected: Some("0.1.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_depends_on_local_version_which_is_not_exact_semver() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "^1.0.0"
        }),
        json!({
          "name": "package-b",
          "devDependencies": {
            "package-a": "0.1.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(DependsOnInvalidLocalPackage),
        dependency_name: "package-a",
        id: "package-a in /devDependencies of package-b",
        actual: "0.1.0",
        expected: Some("0.1.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_higher_version_than_local_package_and_has_no_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "1.1.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_identical_to_local_package_and_has_no_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "1.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIdenticalToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_different_version_to_local_package_and_has_no_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "1.1.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_local_package_but_a_different_range_and_has_no_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "devDependencies": {
            "package-a": "~1.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /devDependencies of package-b",
        actual: "~1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_local_package_but_matches_a_different_but_compatible_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "^1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": "^"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_is_linked_to_local_package() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "version": "2.0.0",
          "dependencies": {
            "package-a": "link:../package-a"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "link:../package-a",
        expected: Some("link:../package-a"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_is_linked_to_wrong_directory() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "version": "2.0.0",
          "dependencies": {
            "package-a": "link:../../elsewhere/package-a"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "link:../../elsewhere/package-a",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_local_package_but_mismatches_a_different_but_compatible_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": "^"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_local_package_but_matches_a_different_but_incompatible_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "<1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": "<"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::conflict(MatchConflictsWithLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "<1.0.0",
        expected: Some("<1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_local_package_but_mismatches_a_different_but_incompatible_semver_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": ">"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::conflict(MismatchConflictsWithLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod highest_or_lowest {
  use super::*;

  #[tokio::test]
  async fn reports_one_highest_version_mismatch_in_one_file() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "1.0.0"
        },
        "devDependencies": {
          "wat": "2.0.0"
        }
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /devDependencies of package-a",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn reports_many_highest_version_mismatches_in_one_file() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "0.1.0"
        },
        "devDependencies": {
          "wat": "0.3.0"
        },
        "peerDependencies": {
          "wat": "0.2.0"
        }
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /devDependencies of package-a",
        actual: "0.3.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "0.1.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /peerDependencies of package-a",
        actual: "0.2.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn reports_highest_version_mismatches_in_many_files() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.0.0"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "wat": "2.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn does_not_report_highest_version_mismatches_when_in_different_version_groups() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "good": "1.0.0"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "good": "2.0.0"
          }
        }),
      ])
      .with_version_groups(vec![json!({"packages": ["package-a"]}), json!({"packages": ["package-b"]})])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "good",
        id: "good in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "good",
        id: "good in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn does_not_confuse_highest_version_matches_and_mismatches_of_the_same_dependency() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "0.0.0",
          "dependencies": {
            "mix": "0.3.0"
          },
          "devDependencies": {
            "mix": "0.1.0"
          },
          "peerDependencies": {
            "mix": "0.2.0"
          }
        }),
        json!({
          "name": "package-b",
          "version": "0.0.0",
          "devDependencies": {
            "mix": "0.3.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /dependencies of package-a",
        actual: "0.3.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-b",
        actual: "0.3.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-a",
        actual: "0.1.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /peerDependencies of package-a",
        actual: "0.2.0",
        expected: Some("0.3.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_identical_to_highest_semver_and_has_no_semver_group() {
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
            "foo": "1.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_different_version_to_highest_semver_and_has_no_semver_group() {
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
            "foo": "1.1.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "1.1.0",
        expected: Some("1.1.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.1.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_highest_semver_but_a_different_range_and_has_no_semver_group() {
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
          "devDependencies": {
            "foo": "~1.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /devDependencies of package-b",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_highest_semver_but_matches_a_different_but_compatible_semver_group() {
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
            "foo": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_highest_semver_but_mismatches_a_different_but_compatible_semver_group() {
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
            "foo": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": "^"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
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
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn instance_has_same_version_number_as_highest_semver_but_matches_a_different_but_incompatible_semver_group() {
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
            "foo": "<1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": "<"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::conflict(MatchConflictsWithHighestOrLowestSemver),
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
  async fn instance_has_same_version_number_as_highest_semver_but_mismatches_a_different_but_incompatible_semver_group() {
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
            "foo": "1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": "<"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "~1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::conflict(MismatchConflictsWithHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn highest_semver_with_prerelease_versions_prefers_most_greedy() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "devDependencies": {
            "@typescript/native-preview": "7.0.0-dev.20260117.1"
          }
        }),
        json!({
          "name": "pkg-b",
          "devDependencies": {
            "@typescript/native-preview": "^7.0.0-dev.20260117.1"
          }
        }),
      ])
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "@typescript/native-preview",
        id: "@typescript/native-preview in /devDependencies of pkg-a",
        actual: "7.0.0-dev.20260117.1",
        expected: Some("^7.0.0-dev.20260117.1"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "@typescript/native-preview",
        id: "@typescript/native-preview in /devDependencies of pkg-b",
        actual: "^7.0.0-dev.20260117.1",
        expected: Some("^7.0.0-dev.20260117.1"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn lowest_semver_prefers_least_greedy_range_when_versions_equal() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "devDependencies": {
            "react": "^18.0.0"
          }
        }),
        json!({
          "name": "pkg-b",
          "devDependencies": {
            "react": "18.0.0"
          }
        }),
        json!({
          "name": "pkg-c",
          "devDependencies": {
            "react": "~18.0.0"
          }
        }),
      ])
      .with_version_group(json!({
        "preferVersion": "lowestSemver"
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-b",
        actual: "18.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-c",
        id: "pkg-c in /version of pkg-c",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-c",
        actual: "~18.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn regression_test_for_issue_314() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "devDependencies": {
            "lodash": "4.17.21",
            "@typescript/native-preview": "7.0.0-dev.20260117.1"
          }
        }),
        json!({
          "name": "pkg-b",
          "devDependencies": {
            "lodash": "^4.17.21",
            "@typescript/native-preview": "^7.0.0-dev.20260117.1"
          }
        }),
      ])
      .with_semver_group(json!({
        "label": "pin all ranges",
        "range": "",
        "packages": ["**"],
        "dependencies": ["**"]
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "@typescript/native-preview",
        id: "@typescript/native-preview in /devDependencies of pkg-a",
        actual: "7.0.0-dev.20260117.1",
        expected: Some("7.0.0-dev.20260117.1"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "lodash",
        id: "lodash in /devDependencies of pkg-a",
        actual: "4.17.21",
        expected: Some("4.17.21"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "@typescript/native-preview",
        id: "@typescript/native-preview in /devDependencies of pkg-b",
        actual: "^7.0.0-dev.20260117.1",
        expected: Some("7.0.0-dev.20260117.1"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "lodash",
        id: "lodash in /devDependencies of pkg-b",
        actual: "^4.17.21",
        expected: Some("4.17.21"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// https://github.com/JamieMason/syncpack/issues/314#issuecomment-3848268945
  /// When versions differ AND a semver group exists, the fix target for
  /// DiffersToHighestOrLowestSemver should apply the semver group's preferred
  /// range — not inherit the range from the highest specifier.
  #[tokio::test]
  async fn differs_to_highest_semver_should_apply_semver_group_range() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "devDependencies": {
            "react": "^18.0.0"
          }
        }),
        json!({
          "name": "pkg-b",
          "devDependencies": {
            "react": "17.0.0"
          }
        }),
        json!({
          "name": "pkg-c",
          "devDependencies": {
            "react": "17.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "label": "pin all ranges",
        "range": "",
        "packages": ["**"],
        "dependencies": ["**"]
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-a has the highest version but wrong range (^ instead of pinned)
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-a",
        actual: "^18.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-b has a lower version — fix should update version AND apply pinned range
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-b",
        actual: "17.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-c",
        id: "pkg-c in /version of pkg-c",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-c same as pkg-b
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /devDependencies of pkg-c",
        actual: "17.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// Exploratory: when a semver group makes one instance greedier (e.g. exact
  /// -> ^), that adjusted specifier becomes the highest via the range tiebreaker.
  /// Other instances (not in a semver group) should follow the new highest.
  #[tokio::test]
  async fn semver_group_greedier_range_becomes_highest() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "dependencies": {
            "react": "1.0.0"
          }
        }),
        json!({
          "name": "pkg-b",
          "dependencies": {
            "react": "~1.0.0"
          }
        }),
        json!({
          "name": "pkg-c",
          "dependencies": {
            "react": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "label": "use caret for pkg-a",
        "range": "^",
        "packages": ["pkg-a"]
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-a has exact 1.0.0 but semver group wants ^ -> adjusted to ^1.0.0
      // ^1.0.0 is greedier than ~1.0.0, making it the highest
      // pkg-a's actual range (exact) doesn't match its preferred range (^)
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-b has ~1.0.0, no semver group — follows adjusted highest ^1.0.0
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /dependencies of pkg-b",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-c",
        id: "pkg-c in /version of pkg-c",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      // pkg-c same as pkg-b
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /dependencies of pkg-c",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn lowest_semver_with_semver_group_applies_preferred_range() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "pkg-a",
          "dependencies": {
            "foo": "^2.0.0"
          }
        }),
        json!({
          "name": "pkg-b",
          "dependencies": {
            "foo": "1.0.0"
          }
        }),
      ])
      .with_version_group(json!({
        "preferVersion": "lowestSemver"
      }))
      .with_semver_group(json!({
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-a",
        id: "pkg-a in /version of pkg-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of pkg-a",
        actual: "^2.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "pkg-b",
        id: "pkg-b in /version of pkg-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of pkg-b",
        actual: "1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn gte_range_in_semver_group_with_local_package() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "^1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": ">="
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "^1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn lte_range_in_semver_group_with_local_package() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0"
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "package-a": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "range": "<="
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("<=1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn gte_range_in_semver_group_with_highest_semver() {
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
            "foo": "^1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": ">="
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "^1.0.0",
        expected: Some(">=1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn lte_range_in_semver_group_with_highest_semver() {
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
            "foo": "~1.0.0"
          }
        }),
      ])
      .with_semver_group(json!({
        "packages": ["package-b"],
        "range": "<="
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("<=1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod x_ranges {
  use super::*;

  #[tokio::test]
  async fn x_range_is_compared_as_the_version_it_is_shorthand_for() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "foo": "18.x"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "foo": "17.0.2"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "18.x",
        expected: Some("18.x"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "17.0.2",
        expected: Some("18.x"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod non_semver {
  use super::*;

  #[tokio::test]
  async fn no_instances_are_semver_but_all_are_identical() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "foo": "workspace:*"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "foo": "workspace:*"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsNonSemverButIdentical),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "workspace:*",
        expected: Some("workspace:*"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsNonSemverButIdentical),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "workspace:*",
        expected: Some("workspace:*"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn no_instances_are_semver_and_they_differ() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "foo": "workspace:*"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "foo": "workspace:^"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(NonSemverMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "workspace:*",
        expected: Some("workspace:*"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(NonSemverMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "workspace:^",
        expected: Some("workspace:^"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn workspace_protocol_version_differs_to_local_version_is_invalid_in_strict_mode() {
    let ctx = TestBuilder::new()
      .with_strict(true)
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "devDependencies": {
          "package-a": "workspace:*"
        }
      })])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /devDependencies of package-a",
        actual: "workspace:*",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn workspace_protocol_version_differs_to_local_version_is_valid_by_default() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "devDependencies": {
          "package-a": "workspace:*"
        }
      })])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesLocal),
        dependency_name: "package-a",
        id: "package-a in /devDependencies of package-a",
        actual: "workspace:*",
        expected: Some("workspace:*"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn link_specifiers_without_local_instance_are_identical() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "external-package": "link:../../external/external-package"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "external-package": "link:../../external/external-package"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsNonSemverButIdentical),
        dependency_name: "external-package",
        id: "external-package in /dependencies of package-a",
        actual: "link:../../external/external-package",
        expected: Some("link:../../external/external-package"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsNonSemverButIdentical),
        dependency_name: "external-package",
        id: "external-package in /dependencies of package-b",
        actual: "link:../../external/external-package",
        expected: Some("link:../../external/external-package"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn link_specifiers_without_local_instance_differ() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "external-package": "link:../../external/external-package"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "external-package": "link:../../elsewhere/external-package"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(NonSemverMismatch),
        dependency_name: "external-package",
        id: "external-package in /dependencies of package-a",
        actual: "link:../../external/external-package",
        expected: Some("link:../../external/external-package"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::unfixable(NonSemverMismatch),
        dependency_name: "external-package",
        id: "external-package in /dependencies of package-b",
        actual: "link:../../elsewhere/external-package",
        expected: Some("link:../../elsewhere/external-package"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn non_semver_and_semver_mismatch() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {
          "mix": "1.2.3"
        },
        "devDependencies": {
          "mix": "file:./mix"
        }
      })])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.2.3"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-a",
        actual: "file:./mix",
        expected: Some("1.2.3"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod dependency_groups {
  use super::*;

  #[tokio::test]
  async fn dependency_group_of_dependency_and_its_types_that_can_be_relied_on_to_be_same_version() {
    let ctx = TestBuilder::new()
      .with_config(json!({
        "dependencyGroups": [{
          "aliasName": "foo-group",
          "dependencies": ["@types/foo", "foo"]
        }]
      }))
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "0.1.0",
        "dependencies": {
          "foo": "4.1.0"
        },
        "devDependencies": {
          "@types/foo": "4.0.5"
        }
      })])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.1.0",
        expected: Some("0.1.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo-group",
        id: "@types/foo in /devDependencies of package-a",
        actual: "4.0.5",
        expected: Some("4.1.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo-group",
        id: "foo in /dependencies of package-a",
        actual: "4.1.0",
        expected: Some("4.1.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn dependency_group_of_dependency_and_its_types_that_track_the_same_major_version() {
    let ctx = TestBuilder::new()
      .with_config(json!({
        "dependencyGroups": [{
          "aliasName": "foo-group",
          "dependencies": ["@types/foo", "foo"]
        }]
      }))
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "0.1.0",
        "dependencies": {
          "foo": "4.1.0"
        },
        "devDependencies": {
          "@types/foo": "^4.0.5"
        }
      })])
      .with_version_group(json!({
        "dependencies": ["foo-group"],
        "policy": "sameRange"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.1.0",
        expected: Some("0.1.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameRangeGroup),
        dependency_name: "foo-group",
        id: "@types/foo in /devDependencies of package-a",
        actual: "^4.0.5",
        expected: Some("^4.0.5"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(SatisfiesSameRangeGroup),
        dependency_name: "foo-group",
        id: "foo in /dependencies of package-a",
        actual: "4.1.0",
        expected: Some("4.1.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod registry_updates {
  use super::*;

  mod latest {
    use super::*;

    #[tokio::test]
    async fn reports_one_latest_exact_semver_update_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.2.3"
          }
        }))
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "1.2.3",
          expected: Some("2.0.0"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_latest_update_with_loose_semver_range_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("^2.0.0"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_latest_update_with_semver_range_mismatch_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_semver_group(json!({
          "dependencies": ["wat"],
          "range": "~"
        }))
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("~2.0.0"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_latest_exact_semver_updates_for_npm_aliases() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "@jsr/luca__cases": "1.2.3",
            "@luca/cases": "npm:@jsr/luca__cases@1.2.3",
            "@std/fmt": "npm:@jsr/std__fmt@1.2.3",
            "@lit-labs/ssr": "npm:@lit-labs/ssr@1.2.3",
            "lit": "npm:lit@1.2.3",
          }
        }))
        .with_registry_updates(json!({
          "@jsr/luca__cases": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
          "@lit-labs/ssr": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
          "@luca/cases": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
          "@std/fmt": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
          "lit": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "@jsr/luca__cases",
          id: "@jsr/luca__cases in /dependencies of package-a",
          actual: "1.2.3",
          expected: Some("2.0.0"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "@lit-labs/ssr",
          id: "@lit-labs/ssr in /dependencies of package-a",
          actual: "npm:@lit-labs/ssr@1.2.3",
          expected: Some("npm:@lit-labs/ssr@2.0.0"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "@luca/cases",
          id: "@luca/cases in /dependencies of package-a",
          actual: "npm:@jsr/luca__cases@1.2.3",
          expected: Some("npm:@jsr/luca__cases@2.0.0"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "@std/fmt",
          id: "@std/fmt in /dependencies of package-a",
          actual: "npm:@jsr/std__fmt@1.2.3",
          expected: Some("npm:@jsr/std__fmt@2.0.0"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "lit",
          id: "lit in /dependencies of package-a",
          actual: "npm:lit@1.2.3",
          expected: Some("npm:lit@2.0.0"),
          overridden: None,
          severity: None,
        },
      ]);
    }
  }

  mod minor {
    use super::*;

    #[tokio::test]
    async fn reports_one_minor_exact_semver_update_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.2.3"
          }
        }))
        .with_update_target(UpdateTarget::Minor)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "1.2.3",
          expected: Some("1.3.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_two_minor_exact_semver_updates_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.0.1"
          },
          "devDependencies": {
            "wat": "2.0.0"
          }
        }))
        .with_update_target(UpdateTarget::Minor)
        .with_registry_updates(json!({
          "wat": ["1.0.1", "1.0.2", "1.1.2", "1.3.3", "2.0.0", "2.2.2"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "1.0.1",
          expected: Some("1.3.3"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /devDependencies of package-a",
          actual: "2.0.0",
          expected: Some("2.2.2"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_minor_update_with_loose_semver_range_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_update_target(UpdateTarget::Minor)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("^1.3.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_minor_update_with_semver_range_mismatch_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_semver_group(json!({
          "dependencies": ["wat"],
          "range": "~"
        }))
        .with_update_target(UpdateTarget::Minor)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("~1.3.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }
  }

  mod patch {
    use super::*;

    #[tokio::test]
    async fn reports_one_patch_exact_semver_update_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.2.3"
          }
        }))
        .with_update_target(UpdateTarget::Patch)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "1.2.3",
          expected: Some("1.2.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_two_patch_exact_semver_updates_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.0.1"
          },
          "devDependencies": {
            "wat": "1.1.1"
          }
        }))
        .with_update_target(UpdateTarget::Patch)
        .with_registry_updates(json!({
          "wat": ["1.0.1", "1.0.2", "1.1.1", "1.1.2", "1.3.3", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "1.0.1",
          expected: Some("1.0.2"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /devDependencies of package-a",
          actual: "1.1.1",
          expected: Some("1.1.2"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_patch_update_with_loose_semver_range_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_update_target(UpdateTarget::Patch)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("^1.2.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }

    #[tokio::test]
    async fn reports_one_patch_update_with_semver_range_mismatch_in_one_file() {
      let ctx = TestBuilder::new()
        .with_package(json!({
          "name": "package-a",
          "dependencies": {
            "wat": "^1.2.3"
          }
        }))
        .with_semver_group(json!({
          "dependencies": ["wat"],
          "range": "~"
        }))
        .with_update_target(UpdateTarget::Patch)
        .with_registry_updates(json!({
          "wat": ["1.2.2", "1.2.3", "1.2.4", "1.3.4", "2.0.0"],
        }))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "package-a",
          id: "package-a in /version of package-a",
          actual: "",
          expected: Some(""),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::fixable(DiffersToNpmRegistry),
          dependency_name: "wat",
          id: "wat in /dependencies of package-a",
          actual: "^1.2.3",
          expected: Some("~1.2.4"),
          overridden: None,
          severity: None,
        },
      ]);
    }
  }

  #[tokio::test]
  async fn registry_fold_keeps_previous_preferred_when_later_version_is_lower() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "1.0.0"
        }
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0", "3.0.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("3.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn registry_update_skips_non_semver_specifier_in_same_dep_group() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "semver-dep": "1.0.0"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "git-dep": "git+ssh://git@github.com/foo/bar.git"
          }
        }),
      ])
      .with_registry_updates(json!({
        "semver-dep": ["1.0.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "semver-dep",
        id: "semver-dep in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsNonSemverButIdentical),
        dependency_name: "git-dep",
        id: "git-dep in /dependencies of package-b",
        actual: "git+ssh://git@github.com/foo/bar.git",
        expected: Some("git+ssh://git@github.com/foo/bar.git"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn same_dep_different_versions_across_packages() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "wat": "1.0.0"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "wat": "2.0.0"
          }
        }),
      ])
      .with_registry_updates(json!({
        "wat": ["1.0.0", "2.0.0", "3.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("3.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("3.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn different_deps_across_packages() {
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
            "bar": "1.0.0"
          }
        }),
      ])
      .with_registry_updates(json!({
        "foo": ["1.0.0", "2.0.0"],
        "bar": ["1.0.0", "3.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "bar",
        id: "bar in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("3.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn lowest_semver_ignores_registry_updates() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "dependencies": {
            "wat": "2.0.0"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "wat": "1.0.0"
          }
        }),
      ])
      .with_version_group(json!({
        "preferVersion": "lowestSemver"
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0", "2.0.0", "3.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "2.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "wat",
        id: "wat in /dependencies of package-b",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn stable_installed_filters_out_prerelease_registry_updates() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "1.0.0"
        }
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0", "2.0.0", "2.0.0-beta.1"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn prerelease_installed_filters_out_stable_registry_updates() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "1.0.0-beta.1"
        }
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0-beta.1", "2.0.0", "2.0.0-beta.2"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0-beta.1",
        expected: Some("2.0.0-beta.2"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn no_eligible_registry_update_when_already_at_latest() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "dependencies": {
          "wat": "2.0.0"
        }
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0", "1.5.0", "2.0.0"],
      }))
      .run()
      .await;
    // When registry data exists but no eligible update, the instance
    // enters the registry branch but no update is applied. With a single
    // instance, it remains in the default state.
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::Unknown,
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "2.0.0",
        expected: None,
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod custom_types {
  use super::*;

  #[tokio::test]
  async fn custom_engines_type_visible_in_catch_all_group_without_cli_filter() {
    let ctx = TestBuilder::new()
      .with_config(json!({
        "customTypes": {
          "engines": {
            "strategy": "versionsByName",
            "path": "engines"
          }
        }
      }))
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "1.0.0",
        "dependencies": {
          "react": "18.0.0"
        },
        "engines": {
          "node": ">=16.0.0",
          "yarn": "^1.22.5"
        }
      })])
      .with_version_group(json!({
        "dependencies": ["react"],
        "dependencyTypes": ["prod", "dev", "peer"]
      }))
      .run()
      .await;

    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "react",
        id: "react in /dependencies of package-a",
        actual: "18.0.0",
        expected: Some("18.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "node",
        id: "node in /engines of package-a",
        actual: ">=16.0.0",
        expected: Some(">=16.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "yarn",
        id: "yarn in /engines of package-a",
        actual: "^1.22.5",
        expected: Some("^1.22.5"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn exact_version_with_equals_prefix_should_be_fixable_when_semver_group_requires_caret() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": {
          "react": "=9.0.0"
        }
      })])
      .with_semver_group(json!({
        "range": "^"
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
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "=9.0.0",
        expected: Some("^9.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn exact_version_without_prefix_should_be_fixable_when_semver_group_requires_caret() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "pkg-a",
        "version": "1.0.0",
        "dependencies": {
          "react": "9.0.0"
        }
      })])
      .with_semver_group(json!({
        "range": "^"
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
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "react",
        id: "react in /dependencies of pkg-a",
        actual: "9.0.0",
        expected: Some("^9.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod catalogs {
  use super::*;

  #[tokio::test]
  async fn catalog_and_semver_mismatch() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {
          "mix": "1.2.3"
        },
        "devDependencies": {
          "mix": "catalog:"
        }
      })])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToCatalog),
        dependency_name: "mix",
        id: "mix in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_protocol_in_package_that_is_also_a_local_package() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({
          "name": "package-a",
          "version": "1.0.0",
          "dependencies": {
            "external-dep": "catalog:"
          }
        }),
        json!({
          "name": "package-b",
          "dependencies": {
            "external-dep": "2.0.0"
          }
        }),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "external-dep",
        id: "external-dep in /dependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToCatalog),
        dependency_name: "external-dep",
        id: "external-dep in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// Catalog definitions should obey semver groups the same way regular
/// dependencies do. Today `CatalogDefsGroup::visit` and the catalog short-
/// circuits inside `PreferredSemverGroup::visit` ignore
/// `instance.preferred_semver_range` and always mark defs as
/// `IsCatalogDefinition`. These tests pin the target behaviour.
mod catalog_defs_with_semver_group {
  use super::*;

  /// RED: the def's range (^) differs from the semver group's preferred range
  /// (~). The def lives in the auto-injected `CatalogDefs` catch-all (no user
  /// version group claims it). It should be `SemverRangeMismatch` fixable to
  /// `~1.0.0`.
  #[tokio::test]
  async fn pnpm_catalog_def_alone_with_semver_group_mismatch() {
    let yaml = "catalog:\n  foo: ^1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({"name": "package-a", "version": "0.0.0"})])
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// GREEN regression: the def's range already matches the semver group's
  /// preferred range. Stays `IsCatalogDefinition`.
  #[tokio::test]
  async fn pnpm_catalog_def_alone_with_semver_group_match() {
    let yaml = "catalog:\n  foo: ~1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({"name": "package-a", "version": "0.0.0"})])
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "foo",
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "~1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// RED on def, GREEN on consumer: catalog def + a `catalog:` consumer. The
  /// def is in `CatalogDefs` (range mismatch → `SemverRangeMismatch`). The
  /// consumer is a regular dep type and falls through `PreferredSemverGroup`'s
  /// catalog-protocol branch unchanged.
  #[tokio::test]
  async fn pnpm_catalog_def_with_semver_group_and_catalog_consumer() {
    let yaml = "catalog:\n  foo: ^1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": {"foo": "catalog:"}
      })])
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// RED on def, GREEN on consumer: catalog def + a literal-version consumer.
  /// The semver group only matches `pnpmCatalog`, so the consumer (in
  /// `dependencies`) is unaffected and stays `IsHighestOrLowestSemver`. The def
  /// flips to `SemverRangeMismatch`.
  #[tokio::test]
  async fn pnpm_catalog_def_with_semver_group_and_literal_consumer() {
    let yaml = "catalog:\n  foo: ^1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": {"foo": "^1.0.0"}
      })])
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// GREEN regression: the def's specifier is non-semver (`latest`), so
  /// `with_range(~)` returns `None`. The new logic must fall through to
  /// `IsCatalogDefinition` rather than panicking or producing junk.
  #[tokio::test]
  async fn pnpm_catalog_def_non_semver_with_semver_group_stays_valid() {
    let yaml = "catalog:\n  foo: latest\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({"name": "package-a", "version": "0.0.0"})])
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "foo",
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "latest",
        expected: Some("latest"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// RED via `PreferredSemverGroup`: a user-defined version group with no
  /// banned/policy/etc claims `pnpmCatalog` defs and routes them through
  /// `PreferredSemverGroup::visit` instead of the auto-injected `CatalogDefs`
  /// catch-all. The catalog short-circuit inside `PreferredSemverGroup` must
  /// also enforce the semver group — covers the duplicated implementation.
  #[tokio::test]
  async fn pnpm_catalog_def_in_preferred_semver_group_with_semver_group_mismatch() {
    let yaml = "catalog:\n  foo: ^1.0.0\n";
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(yaml)
      .with_packages(vec![json!({"name": "package-a", "version": "0.0.0"})])
      .with_version_group(json!({
        "dependencyTypes": ["pnpmCatalog"]
      }))
      .with_semver_group(json!({
        "dependencyTypes": ["pnpmCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of pnpm-workspace.yaml",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// RED: bun parity for the def-alone scenario. Bun catalogs live in the root
  /// package.json under `/catalog`; the dep type name is `bunCatalog`.
  #[tokio::test]
  async fn bun_catalog_def_alone_with_semver_group_mismatch() {
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalog": {"foo": "^1.0.0"}
      }))
      .with_packages(vec![json!({"name": "package-a", "version": "0.0.0"})])
      .with_semver_group(json!({
        "dependencyTypes": ["bunCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of bun-root",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// RED on def, GREEN on consumer: bun parity for the catalog: consumer
  /// scenario.
  #[tokio::test]
  async fn bun_catalog_def_with_semver_group_and_catalog_consumer() {
    let ctx = TestBuilder::new()
      .with_bun_catalogs(json!({
        "name": "bun-root",
        "catalog": {"foo": "^1.0.0"}
      }))
      .with_packages(vec![json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": {"foo": "catalog:"}
      })])
      .with_semver_group(json!({
        "dependencyTypes": ["bunCatalog"],
        "range": "~"
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "bun-root",
        id: "bun-root in /version of bun-root",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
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
        id: "foo in /catalog of bun-root",
        actual: "^1.0.0",
        expected: Some("~1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

mod update_groups {
  use super::*;

  #[tokio::test]
  async fn target_patch_clamps_minor_candidate_to_patch_when_patch_exists() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.2.3" }
      }))
      .with_update_group(json!({
        "dependencies": ["wat"],
        "target": "patch"
      }))
      .with_registry_updates(json!({
        "wat": ["1.2.3", "1.2.4", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.2.4"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn target_minor_allows_minor_blocks_major() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.2.3" }
      }))
      .with_update_group(json!({
        "dependencies": ["wat"],
        "target": "minor"
      }))
      .with_registry_updates(json!({
        "wat": ["1.2.3", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.3.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn is_ignored_marks_instance_valid_when_registry_update_exists() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.0.0" }
      }))
      .with_update_group(json!({
        "dependencies": ["wat"],
        "isIgnored": true
      }))
      .with_registry_updates(json!({
        "wat": ["1.0.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn cli_target_patch_overrides_group_target_latest() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.2.3" }
      }))
      .with_update_group(json!({
        "dependencies": ["wat"],
        "target": "latest"
      }))
      .with_update_target(UpdateTarget::Patch)
      .with_registry_updates(json!({
        "wat": ["1.2.3", "1.2.4", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.2.4"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn group_target_patch_overrides_cli_target_latest() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.2.3" }
      }))
      .with_update_group(json!({
        "dependencies": ["wat"],
        "target": "patch"
      }))
      .with_update_target(UpdateTarget::Latest)
      .with_registry_updates(json!({
        "wat": ["1.2.3", "1.2.4", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.2.4"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn first_match_wins_when_two_groups_match_same_dep() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "storybook": "1.2.3" }
      }))
      .with_update_group(json!({
        "dependencies": ["storybook"],
        "target": "patch"
      }))
      .with_update_group(json!({
        "dependencies": ["storybook"],
        "target": "latest"
      }))
      .with_registry_updates(json!({
        "storybook": ["1.2.3", "1.2.4", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "storybook",
        id: "storybook in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.2.4"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn no_update_group_uses_cli_target_only() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "dependencies": { "wat": "1.2.3" }
      }))
      .with_update_target(UpdateTarget::Minor)
      .with_registry_updates(json!({
        "wat": ["1.2.3", "1.3.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "wat",
        id: "wat in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("1.3.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn dependency_types_peer_is_ignored_skips_update() {
    let ctx = TestBuilder::new()
      .with_package(json!({
        "name": "package-a",
        "version": "0.0.0",
        "peerDependencies": { "react": "17.0.0" }
      }))
      .with_update_group(json!({
        "dependencyTypes": ["peer"],
        "isIgnored": true
      }))
      .with_registry_updates(json!({
        "react": ["17.0.0", "18.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "react",
        id: "react in /peerDependencies of package-a",
        actual: "17.0.0",
        expected: Some("17.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn is_ignored_leaves_its_own_instances_alone_while_others_of_the_same_dependency_are_updated() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "version": "0.0.0", "dependencies": {"foo": "^1.0.0"}}),
        json!({"name": "package-b", "version": "0.0.0", "dependencies": {"foo": "^1.0.0"}}),
      ])
      .with_update_group(json!({
        "dependencies": ["foo"],
        "packages": ["package-a"],
        "isIgnored": true
      }))
      .with_registry_updates(json!({
        "foo": ["1.0.0", "2.0.0"],
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsIgnored),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "^1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToNpmRegistry),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "^1.0.0",
        expected: Some("^2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// Update groups only apply to `update`; `lint` still checks what they ignore.
  #[tokio::test]
  async fn is_ignored_does_not_stop_lint_reporting_a_mismatch() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "version": "0.0.0", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "package-b", "version": "0.0.0", "dependencies": {"foo": "2.0.0"}}),
      ])
      .with_update_group(json!({
        "dependencies": ["foo"],
        "isIgnored": true
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// Severity tests — opt out of auto-fix per status (issue #216).
/// Highest/LowestSemver groups permit `SemverRangeMismatch`, `DiffersToLocal`,
/// `DiffersToCatalog`, `DiffersToHighestOrLowestSemver`.
mod severity {
  use {super::*, crate::instance::Severity};

  /// Scenario: package-a foo 1.0.0, package-b foo 2.0.0. Highest wins.
  /// 1.0.0 → DiffersToHighestOrLowestSemver Fixable, severity `Warn`.
  /// 2.0.0 → IsHighestOrLowestSemver Valid, severity `None`.
  #[tokio::test]
  async fn differs_to_highest_or_lowest_semver_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "package-b", "dependencies": {"foo": "2.0.0"}}),
      ])
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "severity": {"DiffersToHighestOrLowestSemver": "warn"}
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
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { DiffersToHighestOrLowestSemver: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_highest_or_lowest_semver_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "dependencies": {"foo": "1.0.0"}}),
        json!({"name": "package-b", "dependencies": {"foo": "2.0.0"}}),
      ])
      .with_version_groups(vec![
        json!({"dependencyTypes": ["local"], "isIgnored": true}),
        json!({
          "dependencies": ["foo"],
          "severity": {"DiffersToHighestOrLowestSemver": "error"}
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
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-b",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of package-a",
        actual: "1.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: package-a /version 1.0.0; package-b deps package-a `~1.0.0`,
  /// caret semver group → `SemverRangeMismatch`. severity downgrades to
  /// `Warn`.
  #[tokio::test]
  async fn semver_range_mismatch_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "~1.0.0"}}),
      ])
      .with_semver_group(json!({"range": "^"}))
      .with_version_group(json!({
        "dependencies": ["package-a"],
        "severity": {"SemverRangeMismatch": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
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
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "~1.0.0"}}),
      ])
      .with_semver_group(json!({"range": "^"}))
      .with_version_group(json!({
        "dependencies": ["package-a"],
        "severity": {"SemverRangeMismatch": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "~1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: package-a /version 1.0.0; package-b deps package-a `1.1.0`.
  /// Consumer mismatches local → `DiffersToLocal` Fixable. severity
  /// downgrades to `Warn`.
  #[tokio::test]
  async fn differs_to_local_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "1.1.0"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["package-a"],
        "severity": {"DiffersToLocal": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
    ]);
  }

  /// `severity: { DiffersToLocal: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_local_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "package-a", "version": "1.0.0"}),
        json!({"name": "package-b", "dependencies": {"package-a": "1.1.0"}}),
      ])
      .with_version_group(json!({
        "dependencies": ["package-a"],
        "severity": {"DiffersToLocal": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-b",
        id: "package-b in /version of package-b",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::None),
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToLocal),
        dependency_name: "package-a",
        id: "package-a in /dependencies of package-b",
        actual: "1.1.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: Some(Severity::Error),
      },
    ]);
  }

  /// Scenario: package-a deps mix 1.2.3, devDeps mix catalog:. Sibling uses
  /// catalog: → DiffersToCatalog Fixable for the non-catalog instance.
  /// severity downgrades to `Warn`.
  #[tokio::test]
  async fn differs_to_catalog_warn() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {"mix": "1.2.3"},
        "devDependencies": {"mix": "catalog:"}
      })])
      .with_version_group(json!({
        "dependencies": ["mix"],
        "severity": {"DiffersToCatalog": "warn"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToCatalog),
        dependency_name: "mix",
        id: "mix in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Warn),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// `severity: { DiffersToCatalog: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_catalog_error() {
    let ctx = TestBuilder::new()
      .with_packages(vec![json!({
        "name": "package-a",
        "dependencies": {"mix": "1.2.3"},
        "devDependencies": {"mix": "catalog:"}
      })])
      .with_version_group(json!({
        "dependencies": ["mix"],
        "severity": {"DiffersToCatalog": "error"}
      }))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::suspect(InvalidLocalVersion),
        dependency_name: "package-a",
        id: "package-a in /version of package-a",
        actual: "",
        expected: Some(""),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::fixable(DiffersToCatalog),
        dependency_name: "mix",
        id: "mix in /dependencies of package-a",
        actual: "1.2.3",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::Error),
      },
      ExpectedInstance {
        state: InstanceState::valid(IsCatalog),
        dependency_name: "mix",
        id: "mix in /devDependencies of package-a",
        actual: "catalog:",
        expected: Some("catalog:"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// `IsBanned` is a key on Banned groups only — using it on a PreferredSemver
  /// group surfaces `InvalidSeverityKey`.
  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn rejects_invalid_severity_key() {
    let _ctx = TestBuilder::new()
      .with_package(json!({"name": "package-a", "version": "1.0.0"}))
      .with_version_group(json!({
        "dependencies": ["foo"],
        "severity": {"IsBanned": "warn"}
      }))
      .run()
      .await;
  }
}
