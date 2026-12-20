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

  mod local_target_in_a_semver_group {
    use {
      super::*,
      crate::test::read_only::{consumer, consumer_left_as_is, local, local_at, package},
    };

    /// `app` depends on `ui`, whose local version is 2.0.0, in a semver group
    /// which prefers `range` for `app`
    fn project(specifier: &str, range: &str) -> TestBuilder {
      TestBuilder::new()
        .with_packages(vec![
          json!({"name": "ui", "version": "2.0.0"}),
          package("app", json!({"ui": specifier})),
        ])
        .with_semver_group(json!({"packages": ["app"], "range": range}))
    }

    async fn differs_to_local_as(range: &str, specifier: &'static str, expected: &'static str) {
      let ctx = project(specifier, range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::fixable(DiffersToLocal), "ui", "app", specifier, expected),
      ]);
    }

    #[tokio::test]
    async fn a_caret_group_expects_the_local_version_with_a_caret() {
      differs_to_local_as("^", "^1.0.0", "^2.0.0").await;
    }

    #[tokio::test]
    async fn a_tilde_group_expects_the_local_version_with_a_tilde() {
      differs_to_local_as("~", "1.0.0", "~2.0.0").await;
    }

    #[tokio::test]
    async fn a_gte_group_expects_the_local_version_with_gte() {
      differs_to_local_as(">=", "^1.0.0", ">=2.0.0").await;
    }

    #[tokio::test]
    async fn an_exact_group_expects_the_local_version_as_it_is() {
      differs_to_local_as("", "^1.0.0", "2.0.0").await;
    }

    #[tokio::test]
    async fn a_wildcard_group_expects_a_wildcard() {
      differs_to_local_as("*", "^1.0.0", "*").await;
    }

    #[tokio::test]
    async fn a_wildcard_instance_in_a_wildcard_group_satisfies_the_local_version() {
      let ctx = project("*", "*").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::valid(SatisfiesLocal), "ui", "app", "*", "*"),
      ]);
    }

    #[tokio::test]
    async fn in_strict_mode_a_workspace_specifier_of_the_local_version_in_a_wildcard_group_differs_to_local() {
      let ctx = project("workspace:~2.0.0", "*").with_strict(true).run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::fixable(DiffersToLocal), "ui", "app", "workspace:~2.0.0", "*"),
      ]);
    }

    #[tokio::test]
    async fn a_lowest_group_expects_the_ranged_local_version_too() {
      let ctx = project("^1.0.0", "~")
        .with_version_group(json!({"dependencies": ["ui"], "preferVersion": "lowestSemver"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::fixable(DiffersToLocal), "ui", "app", "^1.0.0", "~2.0.0"),
      ]);
    }

    #[tokio::test]
    async fn an_instance_already_written_as_the_ranged_local_version_satisfies_it() {
      let ctx = project("^2.0.0", "^").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::valid(SatisfiesLocal), "ui", "app", "^2.0.0", "^2.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_less_than_group_which_the_instance_matches_conflicts_with_the_local_version() {
      let ctx = project("<1.0.0", "<").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer_left_as_is(InstanceState::conflict(MatchConflictsWithLocal), "ui", "app", "<1.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_less_than_group_which_the_instance_mismatches_conflicts_with_the_local_version() {
      let ctx = project("^1.0.0", "<").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithLocal), "ui", "app", "^1.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_greater_than_group_which_the_instance_matches_conflicts_with_the_local_version() {
      let ctx = project(">1.0.0", ">").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer_left_as_is(InstanceState::conflict(MatchConflictsWithLocal), "ui", "app", ">1.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_greater_than_group_which_the_instance_mismatches_conflicts_with_the_local_version() {
      let ctx = project("1.0.0", ">").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithLocal), "ui", "app", "1.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_link_to_the_wrong_directory_expects_the_ranged_local_version() {
      differs_to_local_as("^", "link:../../elsewhere/ui", "^2.0.0").await;
    }

    #[tokio::test]
    async fn a_link_to_the_wrong_directory_in_a_less_than_group_conflicts_with_the_local_version() {
      let ctx = project("link:../../elsewhere/ui", "<").run().await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer_left_as_is(
          InstanceState::conflict(MismatchConflictsWithLocal),
          "ui",
          "app",
          "link:../../elsewhere/ui",
        ),
      ]);
    }

    #[tokio::test]
    async fn a_semver_group_which_matches_the_local_version_too_leaves_it_as_it_is() {
      let ctx = TestBuilder::new()
        .with_packages(vec![
          json!({"name": "ui", "version": "2.0.0"}),
          package("app", json!({"ui": "^1.0.0"})),
        ])
        .with_semver_group(json!({"range": "^"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        local_at("ui", "2.0.0"),
        consumer(InstanceState::fixable(DiffersToLocal), "ui", "app", "^1.0.0", "^2.0.0"),
      ]);
    }

    #[tokio::test]
    async fn a_semver_group_which_matches_a_local_version_with_a_range_does_not_make_it_valid() {
      let ctx = TestBuilder::new()
        .with_packages(vec![
          json!({"name": "ui", "version": "^2.0.0"}),
          package("app", json!({"ui": "^1.0.0"})),
        ])
        .with_semver_group(json!({"range": "^"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("app"),
        ExpectedInstance {
          state: InstanceState::suspect(InvalidLocalVersion),
          dependency_name: "ui",
          id: "ui in /version of ui",
          actual: "^2.0.0",
          expected: Some("^2.0.0"),
          overridden: None,
          severity: None,
        },
        consumer_left_as_is(InstanceState::unfixable(DependsOnInvalidLocalPackage), "ui", "app", "^1.0.0"),
      ]);
    }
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

  /// A package's own `/version`, which has no valid version in these fixtures.
  fn invalid_local(name: &'static str, id: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::suspect(InvalidLocalVersion),
      dependency_name: name,
      id,
      actual: "",
      expected: Some(""),
      overridden: None,
      severity: None,
    }
  }

  fn grouped(
    state: InstanceState,
    alias: &'static str,
    id: &'static str,
    actual: &'static str,
    expected: &'static str,
  ) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: alias,
      id,
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  /// The catalog definition is outside the group (wrong dependency type), but
  /// the catalog still defines `react`, so the real name decides.
  #[tokio::test]
  async fn definition_outside_the_group_still_counts_as_defined() {
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
      .with_config(json!({
        "dependencyGroups": [{
          "aliasName": "react-stack",
          "dependencies": ["react"],
          "dependencyTypes": ["prod"]
        }]
      }))
      .with_packages(vec![
        json!({"name": "pkg-a", "dependencies": {"react": "catalog:"}}),
        json!({"name": "pkg-b", "dependencies": {"react": "^17.0.0"}}),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      invalid_local("pkg-a", "pkg-a in /version of pkg-a"),
      invalid_local("pkg-b", "pkg-b in /version of pkg-b"),
      grouped(
        InstanceState::valid(IsCatalog),
        "react-stack",
        "react in /dependencies of pkg-a",
        "catalog:",
        "catalog:",
      ),
      grouped(
        InstanceState::fixable(DiffersToCatalog),
        "react-stack",
        "react in /dependencies of pkg-b",
        "^17.0.0",
        "catalog:",
      ),
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react",
        id: "react in /catalog of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// Each instance is checked against its own dependency name, so a grouped
  /// dependency the catalog does not define stays undefined. The group's
  /// winner is `^17.0.0` for both names, so `react-dom` in pkg-b is defined
  /// into the catalog while `react` in pkg-b follows the existing definition.
  #[tokio::test]
  async fn each_grouped_dependency_is_checked_against_its_own_name() {
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  react: ^18.0.0\n")
      .with_config(json!({
        "dependencyGroups": [{
          "aliasName": "react-stack",
          "dependencies": ["react", "react-dom"]
        }]
      }))
      .with_packages(vec![
        json!({"name": "pkg-a", "dependencies": {"react": "catalog:", "react-dom": "catalog:"}}),
        json!({"name": "pkg-b", "dependencies": {"react": "^17.0.0", "react-dom": "^17.0.0"}}),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      invalid_local("pkg-a", "pkg-a in /version of pkg-a"),
      invalid_local("pkg-b", "pkg-b in /version of pkg-b"),
      grouped(
        InstanceState::valid(IsCatalog),
        "react-stack",
        "react in /dependencies of pkg-a",
        "catalog:",
        "catalog:",
      ),
      grouped(
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "react-stack",
        "react-dom in /dependencies of pkg-a",
        "catalog:",
        "catalog:",
      ),
      grouped(
        InstanceState::fixable(DiffersToCatalog),
        "react-stack",
        "react in /dependencies of pkg-b",
        "^17.0.0",
        "catalog:",
      ),
      grouped(
        InstanceState::fixable(MissingFromCatalog {
          catalog_name: crate::catalog_name::CatalogName::Default,
          winning_specifier: crate::specifier::Specifier::new("^17.0.0"),
        }),
        "react-stack",
        "react-dom in /dependencies of pkg-b",
        "^17.0.0",
        "catalog:",
      ),
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "react-stack",
        id: "react in /catalog of pnpm-workspace.yaml",
        actual: "^18.0.0",
        expected: Some("^18.0.0"),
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
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  mix: 1.2.3\n")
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
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "mix",
        id: "mix in /catalog of pnpm-workspace.yaml",
        actual: "1.2.3",
        expected: Some("1.2.3"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  #[tokio::test]
  async fn catalog_protocol_in_package_that_is_also_a_local_package() {
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  external-dep: 2.0.0\n")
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
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "external-dep",
        id: "external-dep in /catalog of pnpm-workspace.yaml",
        actual: "2.0.0",
        expected: Some("2.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}

/// A `catalog:` instance in a highestSemver/lowestSemver group only decides
/// the group when a catalog defines the dependency. Otherwise the group
/// reports the missing definition and, when it can, defines it.
mod catalog_protocol_decides {
  use {
    super::*,
    crate::{catalog_name::CatalogName, specifier::Specifier},
  };

  const FILLER: &str = "catalog:\n  lodash: ^4.0.0\n";
  const FILLER_NAMED: &str = "catalogs:\n  other:\n    lodash: ^4.0.0\n";
  const FILLER_MANY: &str = "catalog:\n  lodash: ^4.0.0\ncatalogs:\n  a:\n    lodash: ^4.0.0\n  b:\n    lodash: ^4.0.0\n";

  fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
  }

  fn package_name(index: usize) -> String {
    format!("pkg-{}", (b'a' + index as u8) as char)
  }

  /// One local package per specifier, each depending on `foo`.
  fn packages(specifiers: &[&str]) -> Vec<serde_json::Value> {
    specifiers
      .iter()
      .enumerate()
      .map(|(index, specifier)| json!({"name": package_name(index), "version": "0.0.0", "dependencies": {"foo": specifier}}))
      .collect()
  }

  fn local(index: usize) -> ExpectedInstance {
    let name = package_name(index);
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: leak(name.clone()),
      id: leak(format!("{name} in /version of {name}")),
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }
  }

  /// The `foo` instance of the package at `index`.
  fn foo(index: usize, state: InstanceState, actual: &'static str, expected: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: "foo",
      id: leak(format!("foo in /dependencies of {}", package_name(index))),
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  fn definition(name: &'static str, location: &'static str, actual: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: name,
      id: leak(format!("{name} in {location} of pnpm-workspace.yaml")),
      actual,
      expected: Some(actual),
      overridden: None,
      severity: None,
    }
  }

  fn missing(name: CatalogName, winning: &str) -> InstanceState {
    InstanceState::fixable(MissingFromCatalog {
      catalog_name: name,
      winning_specifier: Specifier::new(winning),
    })
  }

  fn locals(count: usize) -> Vec<ExpectedInstance> {
    (0..count).map(local).collect()
  }

  fn named(name: &str) -> CatalogName {
    CatalogName::Named(name.to_string())
  }

  async fn run_pnpm(yaml: Option<&str>, specifiers: &[&str], group: Option<serde_json::Value>) -> crate::context::Context {
    let mut builder = TestBuilder::new().with_pnpm_package_manager().with_packages(packages(specifiers));
    if let Some(yaml) = yaml {
      builder = builder.with_pnpm_catalogs(yaml);
    }
    if let Some(group) = group {
      builder = builder.with_version_group(group);
    }
    builder.run().await
  }

  fn lowest_group() -> serde_json::Value {
    json!({"dependencies": ["foo"], "preferVersion": "lowestSemver"})
  }

  /// Guard: when the referenced catalog defines the dependency, the
  /// `catalog:` instances are valid and everything else follows them.
  #[tokio::test]
  async fn referenced_catalog_defines_the_dependency() {
    let yarn_definition = ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "foo",
      id: "foo in /catalog of .yarnrc.yml",
      actual: "^1.0.0",
      expected: Some("^1.0.0"),
      overridden: None,
      severity: None,
    };
    let cases = [
      (
        TestBuilder::new()
          .with_pnpm_package_manager()
          .with_pnpm_catalogs("catalog:\n  foo: ^1.0.0\n"),
        "catalog:",
        definition("foo", "/catalog", "^1.0.0"),
      ),
      (
        TestBuilder::new()
          .with_pnpm_package_manager()
          .with_pnpm_catalogs("catalogs:\n  x:\n    foo: ^1.0.0\n"),
        "catalog:x",
        definition("foo", "/catalogs/x", "^1.0.0"),
      ),
      (
        TestBuilder::new()
          .with_yarn_package_manager()
          .with_text_file(".yarnrc.yml", "catalog:\n  foo: ^1.0.0\n"),
        "catalog:",
        yarn_definition,
      ),
    ];
    for (builder, reference, definition) in cases {
      let ctx = builder.with_packages(packages(&[reference, "^2.0.0"])).run().await;
      let mut expected = locals(2);
      expected.push(definition);
      expected.push(foo(0, InstanceState::valid(IsCatalog), reference, reference));
      expected.push(foo(1, InstanceState::fixable(DiffersToCatalog), "^2.0.0", reference));
      expect(&ctx).to_have_instances(expected);
    }
  }

  #[tokio::test]
  async fn default_catalog_without_the_dependency_is_defined_from_the_highest_specifier() {
    let cases = [
      (None, vec![]),
      (Some(FILLER), vec![definition("lodash", "/catalog", "^4.0.0")]),
      (Some(FILLER_NAMED), vec![definition("lodash", "/catalogs/other", "^4.0.0")]),
    ];
    for (yaml, extra) in cases {
      let ctx = run_pnpm(yaml, &["catalog:", "^1.0.0", "^2.0.0"], None).await;
      let mut expected = locals(3);
      expected.extend(extra);
      expected.push(foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:",
        "catalog:",
      ));
      expected.push(foo(1, missing(CatalogName::Default, "^2.0.0"), "^1.0.0", "catalog:"));
      expected.push(foo(2, missing(CatalogName::Default, "^2.0.0"), "^2.0.0", "catalog:"));
      expect(&ctx).to_have_instances(expected);
    }
  }

  #[tokio::test]
  async fn lowest_semver_group_defines_the_dependency_from_the_lowest_specifier() {
    let ctx = run_pnpm(Some(FILLER), &["catalog:", "^1.0.0", "^2.0.0"], Some(lowest_group())).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      definition("lodash", "/catalog", "^4.0.0"),
      foo(0, InstanceState::suspect(DependsOnMissingCatalogDefinition), "catalog:", "catalog:"),
      foo(1, missing(CatalogName::Default, "^1.0.0"), "^1.0.0", "catalog:"),
      foo(2, missing(CatalogName::Default, "^1.0.0"), "^2.0.0", "catalog:"),
    ]);
  }

  #[tokio::test]
  async fn named_catalog_that_does_not_exist_is_created_whatever_the_catalog_count() {
    let ctx = run_pnpm(Some(FILLER_MANY), &["catalog:x", "^1.0.0"], None).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      definition("lodash", "/catalog", "^4.0.0"),
      definition("lodash", "/catalogs/a", "^4.0.0"),
      definition("lodash", "/catalogs/b", "^4.0.0"),
      foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:x",
        "catalog:x",
      ),
      foo(1, missing(named("x"), "^1.0.0"), "^1.0.0", "catalog:x"),
    ]);
  }

  /// The dependency is defined in `x`, but the instances reference `y`. The
  /// definition in `x` is not a candidate for the winning specifier.
  #[tokio::test]
  async fn definition_in_another_catalog_does_not_count() {
    let yaml = "catalogs:\n  x:\n    foo: ^9.0.0\n";
    let ctx = run_pnpm(Some(yaml), &["catalog:y", "^1.0.0", "^2.0.0"], None).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      definition("foo", "/catalogs/x", "^9.0.0"),
      foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:y",
        "catalog:y",
      ),
      foo(1, missing(named("y"), "^2.0.0"), "^1.0.0", "catalog:y"),
      foo(2, missing(named("y"), "^2.0.0"), "^2.0.0", "catalog:y"),
    ]);
  }

  #[tokio::test]
  async fn non_semver_mismatch_among_the_others_is_unfixable() {
    let ctx = run_pnpm(None, &["catalog:x", "^1.0.0", "git+https://github.com/a/b.git"], None).await;
    let unfixable = || InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(named("x")));
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:x",
        "catalog:x",
      ),
      foo(1, unfixable(), "^1.0.0", "^1.0.0"),
      foo(2, unfixable(), "git+https://github.com/a/b.git", "git+https://github.com/a/b.git"),
    ]);
  }

  /// Guard: `catalog:` and `catalog:default` agree, so the defined default
  /// catalog decides.
  #[tokio::test]
  async fn pnpm_catalog_and_catalog_default_agree_when_defined() {
    let ctx = run_pnpm(Some("catalog:\n  foo: ^1.0.0\n"), &["catalog:", "catalog:default", "^2.0.0"], None).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      definition("foo", "/catalog", "^1.0.0"),
      foo(0, InstanceState::valid(IsCatalog), "catalog:", "catalog:"),
      foo(1, InstanceState::valid(IsCatalog), "catalog:default", "catalog:default"),
      foo(2, InstanceState::fixable(DiffersToCatalog), "^2.0.0", "catalog:"),
    ]);
  }

  /// The others take the canonical form when the `catalog:` instances write it differently.
  #[tokio::test]
  async fn others_use_the_canonical_reference_when_catalog_instances_write_it_differently() {
    let ctx = run_pnpm(Some("catalog:\n  foo: ^1.0.0\n"), &["catalog:default", "catalog:", "^2.0.0"], None).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      definition("foo", "/catalog", "^1.0.0"),
      foo(0, InstanceState::valid(IsCatalog), "catalog:default", "catalog:default"),
      foo(1, InstanceState::valid(IsCatalog), "catalog:", "catalog:"),
      foo(2, InstanceState::fixable(DiffersToCatalog), "^2.0.0", "catalog:"),
    ]);
  }

  /// The others take the form of `catalog:` reference the project already uses.
  #[tokio::test]
  async fn others_use_the_raw_specifier_the_catalog_instances_share() {
    let ctx = run_pnpm(
      Some("catalog:\n  foo: 1.0.0\n"),
      &["catalog:default", "catalog:default", "1.0.0"],
      None,
    )
    .await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      definition("foo", "/catalog", "1.0.0"),
      foo(0, InstanceState::valid(IsCatalog), "catalog:default", "catalog:default"),
      foo(1, InstanceState::valid(IsCatalog), "catalog:default", "catalog:default"),
      foo(2, InstanceState::fixable(DiffersToCatalog), "1.0.0", "catalog:default"),
    ]);
  }

  /// A dependency missing from the catalog also takes the form the `catalog:` instances share.
  #[tokio::test]
  async fn missing_from_catalog_uses_the_raw_specifier_the_catalog_instances_share() {
    let ctx = run_pnpm(None, &["catalog:default", "catalog:default", "^1.0.0"], None).await;
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      local(2),
      foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:default",
        "catalog:default",
      ),
      foo(
        1,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:default",
        "catalog:default",
      ),
      foo(2, missing(CatalogName::Default, "^1.0.0"), "^1.0.0", "catalog:default"),
    ]);
  }

  /// Every CLI filter leaves the catalog definitions visible to the decision,
  /// though the filtered-out definitions are not reported.
  mod filtered_runs {
    use super::*;

    const YAML: &str = "catalog:\n  foo: ^18.0.0\ncatalogs:\n  r17:\n    foo: ^17.0.0\n";

    async fn run_filtered(types: &str) -> crate::context::Context {
      TestBuilder::new()
        .with_pnpm_package_manager()
        .with_pnpm_catalogs(YAML)
        .with_packages(packages(&["catalog:", "^16.0.0"]))
        .with_flag("--dependency-types")
        .with_flag(types)
        .run()
        .await
    }

    fn expected() -> Vec<ExpectedInstance> {
      vec![
        foo(0, InstanceState::valid(IsCatalog), "catalog:", "catalog:"),
        foo(1, InstanceState::fixable(DiffersToCatalog), "^16.0.0", "catalog:"),
      ]
    }

    #[tokio::test]
    async fn dependency_types_prod_still_sees_the_catalog_definitions() {
      expect(&run_filtered("prod").await).to_have_instances(expected());
    }

    #[tokio::test]
    async fn excluding_the_default_catalog_still_sees_its_definitions() {
      let ctx = run_filtered("!pnpmCatalog").await;
      let mut expected = expected();
      expected.insert(0, local(0));
      expected.insert(1, local(1));
      expected.insert(2, definition("foo", "/catalogs/r17", "^17.0.0"));
      expect(&ctx).to_have_instances(expected);
    }
  }

  #[tokio::test]
  async fn package_manager_without_catalogs_cannot_define_the_dependency() {
    let cases = [
      (TestBuilder::new().with_npm_package_manager(), "catalog:"),
      (
        TestBuilder::new()
          .with_yarn_package_manager()
          .with_text_file(".yarnrc.yml", "nodeLinker: node-modules\n"),
        "catalog:x",
      ),
    ];
    for (builder, reference) in cases {
      let ctx = builder.with_packages(packages(&[reference, "^1.0.0"])).run().await;
      expect(&ctx).to_have_instances(vec![
        local(0),
        local(1),
        foo(0, InstanceState::suspect(DependsOnMissingCatalogDefinition), reference, reference),
        foo(1, InstanceState::unfixable(CannotInferCatalogFile), "^1.0.0", "^1.0.0"),
      ]);
    }
  }

  #[tokio::test]
  async fn yarn_4_10_can_define_the_dependency_in_a_named_catalog() {
    let ctx = TestBuilder::new()
      .with_yarn_package_manager()
      .with_package_manager_field("yarn@4.10.0")
      .with_packages(packages(&["catalog:x", "^1.0.0"]))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "root",
        id: "root in /version of root",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      local(0),
      local(1),
      foo(
        0,
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "catalog:x",
        "catalog:x",
      ),
      foo(1, missing(named("x"), "^1.0.0"), "^1.0.0", "catalog:x"),
    ]);
  }

  /// `MissingFromCatalog` can be given a severity on a highestSemver group.
  #[tokio::test]
  async fn missing_from_catalog_severity_is_configurable() {
    use crate::instance::Severity;
    let group = json!({"dependencies": ["foo"], "severity": {"MissingFromCatalog": "warn"}});
    let ctx = run_pnpm(None, &["catalog:", "^1.0.0"], Some(group)).await;
    let mut other = foo(1, missing(CatalogName::Default, "^1.0.0"), "^1.0.0", "catalog:");
    other.severity = Some(Severity::Warn);
    expect(&ctx).to_have_instances(vec![
      local(0),
      local(1),
      foo(0, InstanceState::suspect(DependsOnMissingCatalogDefinition), "catalog:", "catalog:"),
      other,
    ]);
  }

  // The tests below need `UnfixableInstance::DiffersToCatalogAndCatalogsDisagree`,
  // which does not exist yet. They are compiled out until it does: replace
  // `#[cfg(any())]` with nothing once the variant is added.
  mod catalogs_disagree {
    use super::*;

    fn disagree() -> InstanceState {
      InstanceState::unfixable(DiffersToCatalogAndCatalogsDisagree)
    }

    #[tokio::test]
    async fn defined_and_undefined_catalogs_are_each_reported_and_the_others_are_unfixable() {
      let yaml = "catalogs:\n  x:\n    foo: ^1.0.0\n";
      let ctx = run_pnpm(Some(yaml), &["catalog:x", "catalog:y", "^18.0.0"], None).await;
      expect(&ctx).to_have_instances(vec![
        local(0),
        local(1),
        local(2),
        definition("foo", "/catalogs/x", "^1.0.0"),
        foo(0, InstanceState::valid(IsCatalog), "catalog:x", "catalog:x"),
        foo(
          1,
          InstanceState::suspect(DependsOnMissingCatalogDefinition),
          "catalog:y",
          "catalog:y",
        ),
        foo(2, disagree(), "^18.0.0", "^18.0.0"),
      ]);
    }

    /// Yarn reads `catalog:` from `catalog` and `catalog:default` from
    /// `catalogs.default`, so they are two catalogs.
    #[tokio::test]
    async fn yarn_catalog_and_catalog_default_are_two_catalogs() {
      let yarnrc = "catalog:\n  foo: ^1.0.0\ncatalogs:\n  default:\n    foo: ^2.0.0\n";
      let ctx = TestBuilder::new()
        .with_yarn_package_manager()
        .with_text_file(".yarnrc.yml", yarnrc)
        .with_packages(packages(&["catalog:", "catalog:default", "^3.0.0"]))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local(0),
        local(1),
        local(2),
        ExpectedInstance {
          state: InstanceState::valid(IsCatalogDefinition),
          dependency_name: "foo",
          id: "foo in /catalog of .yarnrc.yml",
          actual: "^1.0.0",
          expected: Some("^1.0.0"),
          overridden: None,
          severity: None,
        },
        ExpectedInstance {
          state: InstanceState::valid(IsCatalogDefinition),
          dependency_name: "foo",
          id: "foo in /catalogs/default of .yarnrc.yml",
          actual: "^2.0.0",
          expected: Some("^2.0.0"),
          overridden: None,
          severity: None,
        },
        foo(0, InstanceState::valid(IsCatalog), "catalog:", "catalog:"),
        foo(1, InstanceState::valid(IsCatalog), "catalog:default", "catalog:default"),
        foo(2, disagree(), "^3.0.0", "^3.0.0"),
      ]);
    }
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
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  mix: 1.2.3\n")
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
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "mix",
        id: "mix in /catalog of pnpm-workspace.yaml",
        actual: "1.2.3",
        expected: Some("1.2.3"),
        overridden: None,
        severity: Some(Severity::None),
      },
    ]);
  }

  /// `severity: { DiffersToCatalog: "error" }` → `Error`.
  #[tokio::test]
  async fn differs_to_catalog_error() {
    let ctx = TestBuilder::new()
      .with_pnpm_package_manager()
      .with_pnpm_catalogs("catalog:\n  mix: 1.2.3\n")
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
      ExpectedInstance {
        state: InstanceState::valid(IsCatalogDefinition),
        dependency_name: "mix",
        id: "mix in /catalog of pnpm-workspace.yaml",
        actual: "1.2.3",
        expected: Some("1.2.3"),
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

/// An alias over several real packages decides the catalog, but the winning
/// specifier is chosen per real package.
mod catalog_protocol_with_alias_over_several_packages {
  use {
    super::*,
    crate::{catalog_name::CatalogName, specifier::Specifier},
  };

  const YAML: &str = "catalogs:\n  other:\n    lodash: ^4.0.0\n";

  fn other() -> CatalogName {
    CatalogName::Named("other".to_string())
  }

  fn missing(winning: &str) -> InstanceState {
    InstanceState::fixable(MissingFromCatalog {
      catalog_name: other(),
      winning_specifier: Specifier::new(winning),
    })
  }

  fn local(name: &'static str) -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsLocalAndValid),
      dependency_name: name,
      id: Box::leak(format!("{name} in /version of {name}").into_boxed_str()),
      actual: "0.0.0",
      expected: Some("0.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn lodash_definition() -> ExpectedInstance {
    ExpectedInstance {
      state: InstanceState::valid(IsCatalogDefinition),
      dependency_name: "lodash",
      id: "lodash in /catalogs/other of pnpm-workspace.yaml",
      actual: "^4.0.0",
      expected: Some("^4.0.0"),
      overridden: None,
      severity: None,
    }
  }

  fn alias_instance(
    state: InstanceState,
    package: &'static str,
    real_name: &'static str,
    actual: &'static str,
    expected: &'static str,
  ) -> ExpectedInstance {
    ExpectedInstance {
      state,
      dependency_name: "r",
      id: Box::leak(format!("{real_name} in /dependencies of {package}").into_boxed_str()),
      actual,
      expected: Some(expected),
      overridden: None,
      severity: None,
    }
  }

  fn catalog_instance(package: &'static str, real_name: &'static str) -> ExpectedInstance {
    alias_instance(
      InstanceState::suspect(DependsOnMissingCatalogDefinition),
      package,
      real_name,
      "catalog:other",
      "catalog:other",
    )
  }

  fn config(prefer_version: &str) -> serde_json::Value {
    json!({
      "dependencyGroups": [{"aliasName": "r", "dependencies": ["react", "react-dom"]}],
      "versionGroups": [{"dependencies": ["r"], "preferVersion": prefer_version}],
    })
  }

  fn packages(react_dom_b: &str, react_dom_c: &str) -> Vec<serde_json::Value> {
    vec![
      json!({"name": "a", "version": "0.0.0", "dependencies": {"react": "catalog:other", "react-dom": "catalog:other"}}),
      json!({"name": "b", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": react_dom_b}}),
      json!({"name": "c", "version": "0.0.0", "dependencies": {"react": "18.0.0", "react-dom": react_dom_c}}),
    ]
  }

  fn locals() -> Vec<ExpectedInstance> {
    vec![local("a"), local("b"), local("c"), lodash_definition()]
  }

  #[tokio::test]
  async fn highest_semver_group_picks_the_winner_per_real_package() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages("18.2.0", "18.2.0"))
      .with_config(config("highestSemver"))
      .run()
      .await;
    let mut expected = locals();
    expected.extend([
      catalog_instance("a", "react"),
      catalog_instance("a", "react-dom"),
      alias_instance(missing("18.0.0"), "b", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "b", "react-dom", "18.2.0", "catalog:other"),
      alias_instance(missing("18.0.0"), "c", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "c", "react-dom", "18.2.0", "catalog:other"),
    ]);
    expect(&ctx).to_have_instances(expected);
  }

  #[tokio::test]
  async fn lowest_semver_group_picks_the_winner_per_real_package() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages("18.2.0", "18.3.0"))
      .with_config(config("lowestSemver"))
      .run()
      .await;
    let mut expected = locals();
    expected.extend([
      catalog_instance("a", "react"),
      catalog_instance("a", "react-dom"),
      alias_instance(missing("18.0.0"), "b", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "b", "react-dom", "18.2.0", "catalog:other"),
      alias_instance(missing("18.0.0"), "c", "react", "18.0.0", "catalog:other"),
      alias_instance(missing("18.2.0"), "c", "react-dom", "18.3.0", "catalog:other"),
    ]);
    expect(&ctx).to_have_instances(expected);
  }

  #[tokio::test]
  async fn only_the_package_whose_specifiers_cannot_be_merged_is_unfixable() {
    let ctx = TestBuilder::new()
      .with_pnpm_catalogs(YAML)
      .with_packages(packages("18.2.0", "github:facebook/react"))
      .with_config(config("highestSemver"))
      .run()
      .await;
    let unfixable = || InstanceState::unfixable(MissingFromCatalogAndNonSemverMismatch(other()));
    let mut expected = locals();
    expected.extend([
      catalog_instance("a", "react"),
      catalog_instance("a", "react-dom"),
      alias_instance(missing("18.0.0"), "b", "react", "18.0.0", "catalog:other"),
      alias_instance(unfixable(), "b", "react-dom", "18.2.0", "18.2.0"),
      alias_instance(missing("18.0.0"), "c", "react", "18.0.0", "catalog:other"),
      alias_instance(unfixable(), "c", "react-dom", "github:facebook/react", "github:facebook/react"),
    ]);
    expect(&ctx).to_have_instances(expected);
  }
}

/// An entry of a catalog owned by a config dependency is never fixed or
/// written. Like the version of a local package it is the target of its
/// group, and the other instances are fixed to match it.
mod read_only_entries {
  use {
    super::*,
    crate::test::read_only::{POLICY, consumer, consumer_left_as_is, entry, local, local_at, package},
  };

  fn valid_entry(specifier: &'static str) -> ExpectedInstance {
    entry(InstanceState::valid(IsReadOnlyAndValid), "react", POLICY, "shared", specifier)
  }

  fn builder(entry_specifier: &str) -> TestBuilder {
    TestBuilder::new().with_config_dependency_catalog(POLICY, "shared", &[("react", entry_specifier)])
  }

  #[tokio::test]
  async fn a_consumer_identical_to_the_entry_is_valid() {
    let ctx = builder("^19.0.0")
      .with_packages(vec![package("pkg-a", json!({"react": "^19.0.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(IsIdenticalToReadOnly), "react", "pkg-a", "^19.0.0", "^19.0.0"),
      valid_entry("^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_highest_semver_group_fixes_consumers_to_the_entry_even_when_it_is_lower() {
    let ctx = builder("^19.0.0")
      .with_packages(vec![
        package("pkg-a", json!({"react": "^18.0.0"})),
        package("pkg-b", json!({"react": "^20.0.0"})),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "^18.0.0", "^19.0.0"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-b", "^20.0.0", "^19.0.0"),
      valid_entry("^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_lowest_semver_group_fixes_consumers_to_the_entry_even_when_it_is_higher() {
    let ctx = builder("^19.0.0")
      .with_packages(vec![
        package("pkg-a", json!({"react": "^18.0.0"})),
        package("pkg-b", json!({"react": "^20.0.0"})),
      ])
      .with_version_group(json!({"dependencies": ["react"], "preferVersion": "lowestSemver"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "^18.0.0", "^19.0.0"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-b", "^20.0.0", "^19.0.0"),
      valid_entry("^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn entries_which_agree_are_one_target() {
    let ctx = builder("^19.0.0")
      .with_config_dependency_catalog("@acme/other", "extra", &[("react", "^19.0.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "^18.0.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "^18.0.0", "^19.0.0"),
      valid_entry("^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn entries_which_mismatch_leave_consumers_unfixable_and_are_themselves_valid() {
    let ctx = builder("^19.0.0")
      .with_config_dependency_catalog("@acme/other", "extra", &[("react", "^19.1.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "^18.0.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "^18.0.0"),
      valid_entry("^19.0.0"),
      entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "^19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn entries_which_overlap_but_are_not_equal_still_mismatch_in_a_highest_or_lowest_group() {
    for prefer in [None, Some("lowestSemver")] {
      let mut builder = builder("^19.1.0")
        .with_config_dependency_catalog("@acme/other", "extra", &[("react", "~19.1.0")])
        .with_packages(vec![package("pkg-a", json!({"react": "^19.1.2"}))]);
      if let Some(prefer) = prefer {
        builder = builder.with_version_group(json!({"dependencies": ["react"], "preferVersion": prefer}));
      }
      let ctx = builder.run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::unfixable(ReadOnlyMismatch), "react", "pkg-a", "^19.1.2"),
        valid_entry("^19.1.0"),
        entry(InstanceState::valid(IsReadOnlyAndValid), "react", "@acme/other", "extra", "~19.1.0"),
      ]);
    }
  }

  /// Runs the scenario in a default group and in a lowestSemver group
  async fn highest_and_lowest(scenario: impl Fn() -> TestBuilder, check: impl Fn(&crate::Context)) {
    for prefer in [None, Some("lowestSemver")] {
      let mut builder = scenario();
      if let Some(prefer) = prefer {
        builder = builder.with_version_group(json!({"dependencies": ["react"], "preferVersion": prefer}));
      }
      check(&builder.run().await);
    }
  }

  #[tokio::test]
  async fn the_version_of_a_local_package_still_decides_first() {
    highest_and_lowest(
      || {
        builder("^19.0.0").with_packages(vec![
          json!({"name": "react", "version": "18.3.1"}),
          package("pkg-a", json!({"react": "17.0.0"})),
          package("pkg-b", json!({"react": "catalog:shared"})),
        ])
      },
      |ctx| {
        expect(ctx).to_have_instances(vec![
          local_at("react", "18.3.1"),
          local("pkg-a"),
          local("pkg-b"),
          consumer(InstanceState::fixable(DiffersToLocal), "react", "pkg-a", "17.0.0", "18.3.1"),
          consumer_left_as_is(
            InstanceState::suspect(DependsOnStaleReadOnlyEntry),
            "react",
            "pkg-b",
            "catalog:shared",
          ),
          ExpectedInstance {
            expected: Some("18.3.1"),
            ..entry(
              InstanceState::unfixable(ReadOnlyDiffersToLocal),
              "react",
              POLICY,
              "shared",
              "^19.0.0",
            )
          },
        ]);
      },
    )
    .await;
  }

  mod local_package_beside_an_entry {
    use super::*;

    #[tokio::test]
    async fn a_catalog_user_of_an_entry_equal_to_the_local_version_is_in_the_catalog() {
      highest_and_lowest(
        || {
          builder("19.0.0").with_packages(vec![
            json!({"name": "react", "version": "19.0.0"}),
            package("pkg-a", json!({"react": "catalog:shared"})),
          ])
        },
        |ctx| {
          expect(ctx).to_have_instances(vec![
            local_at("react", "19.0.0"),
            local("pkg-a"),
            consumer(
              InstanceState::valid(IsCatalog),
              "react",
              "pkg-a",
              "catalog:shared",
              "catalog:shared",
            ),
            valid_entry("19.0.0"),
          ]);
        },
      )
      .await;
    }

    #[tokio::test]
    async fn an_entry_beside_an_invalid_local_version_is_valid_and_other_instances_depend_on_the_invalid_local_package() {
      highest_and_lowest(
        || {
          builder("^19.0.0").with_packages(vec![
            json!({"name": "react", "version": "not-a-version"}),
            package("pkg-a", json!({"react": "^18.0.0"})),
          ])
        },
        |ctx| {
          expect(ctx).to_have_instances(vec![
            ExpectedInstance {
              state: InstanceState::suspect(InvalidLocalVersion),
              dependency_name: "react",
              id: "react in /version of react",
              actual: "not-a-version",
              expected: Some("not-a-version"),
              overridden: None,
              severity: None,
            },
            local("pkg-a"),
            consumer_left_as_is(InstanceState::unfixable(DependsOnInvalidLocalPackage), "react", "pkg-a", "^18.0.0"),
            valid_entry("^19.0.0"),
          ]);
        },
      )
      .await;
    }
  }

  /// Writing the entry in the range of the group would give `19.1.0`, which
  /// the entry `<19.1.0` does not allow
  #[tokio::test]
  async fn an_exact_semver_group_conflicts_with_an_entry_below_a_version_for_an_instance_of_another_range() {
    let ctx = builder("<19.1.0")
      .with_packages(vec![package("pkg-a", json!({"react": "^18.0.0"}))])
      .with_semver_group(json!({"packages": ["pkg-a"], "range": ""}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithReadOnly), "react", "pkg-a", "^18.0.0"),
      valid_entry("<19.1.0"),
    ]);
  }

  #[tokio::test]
  async fn a_semver_group_range_which_satisfies_the_entry_satisfies_it() {
    let ctx = builder("^19.0.0")
      .with_packages(vec![package("pkg-a", json!({"react": "~19.0.0"}))])
      .with_semver_group(json!({"packages": ["pkg-a"], "range": "~"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(SatisfiesReadOnly), "react", "pkg-a", "~19.0.0", "~19.0.0"),
      valid_entry("^19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_matching_semver_group_range_which_cannot_satisfy_the_entry_is_a_conflict() {
    let ctx = builder("19.0.0")
      .with_packages(vec![package("pkg-a", json!({"react": "<19.0.0"}))])
      .with_semver_group(json!({"packages": ["pkg-a"], "range": "<"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::conflict(MatchConflictsWithReadOnly), "react", "pkg-a", "<19.0.0"),
      valid_entry("19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_mismatching_semver_group_range_which_cannot_satisfy_the_entry_is_a_conflict() {
    let ctx = builder("19.0.0")
      .with_packages(vec![package("pkg-a", json!({"react": "~19.0.0"}))])
      .with_semver_group(json!({"packages": ["pkg-a"], "range": ">"}))
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(InstanceState::conflict(MismatchConflictsWithReadOnly), "react", "pkg-a", "~19.0.0"),
      valid_entry("19.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_specifier_which_is_not_semver_is_compared_as_text() {
    let ctx = builder("github:acme/react#v19")
      .with_packages(vec![
        package("pkg-a", json!({"react": "github:acme/react#v19"})),
        package("pkg-b", json!({"react": "github:acme/react#v18"})),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(
        InstanceState::valid(IsIdenticalToReadOnly),
        "react",
        "pkg-a",
        "github:acme/react#v19",
        "github:acme/react#v19",
      ),
      consumer(
        InstanceState::fixable(DiffersToReadOnly),
        "react",
        "pkg-b",
        "github:acme/react#v18",
        "github:acme/react#v19",
      ),
      valid_entry("github:acme/react#v19"),
    ]);
  }

  #[tokio::test]
  async fn a_link_entry_is_never_the_target() {
    let ctx = builder("link:../react")
      .with_packages(vec![
        package("pkg-a", json!({"react": "^18.0.0"})),
        package("pkg-b", json!({"react": "^17.0.0"})),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(
        InstanceState::valid(IsHighestOrLowestSemver),
        "react",
        "pkg-a",
        "^18.0.0",
        "^18.0.0",
      ),
      consumer(
        InstanceState::fixable(DiffersToHighestOrLowestSemver),
        "react",
        "pkg-b",
        "^17.0.0",
        "^18.0.0",
      ),
      valid_entry("link:../react"),
    ]);
  }

  #[tokio::test]
  async fn an_editable_entry_in_another_catalog_is_not_fixed_to_match_the_entry() {
    let ctx = builder("^19.0.0")
      .with_pnpm_catalogs("catalogs:\n  react18:\n    react: ^18.0.0\n")
      .with_packages(vec![package("pkg-a", json!({"react": "^19.0.0"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer(InstanceState::valid(IsIdenticalToReadOnly), "react", "pkg-a", "^19.0.0", "^19.0.0"),
      valid_entry("^19.0.0"),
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
  async fn a_catalog_user_whose_catalog_belongs_to_an_uninstalled_config_dependency_is_suspect() {
    let ctx = TestBuilder::new()
      .with_uninstalled_config_dependency_catalog(POLICY, "react18")
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react18"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(
        InstanceState::suspect(DependsOnUninstalledCatalog),
        "react",
        "pkg-a",
        "catalog:react18",
      ),
    ]);
  }

  #[tokio::test]
  async fn a_catalog_user_of_an_installed_catalog_which_lacks_the_dependency_still_depends_on_a_missing_definition() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "react18", &[("lodash", "^4.0.0")])
      .with_packages(vec![package("pkg-a", json!({"react": "catalog:react18"}))])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      consumer_left_as_is(
        InstanceState::suspect(DependsOnMissingCatalogDefinition),
        "react",
        "pkg-a",
        "catalog:react18",
      ),
      entry(InstanceState::valid(IsReadOnlyAndValid), "lodash", POLICY, "react18", "^4.0.0"),
    ]);
  }

  #[tokio::test]
  async fn a_direct_range_beside_catalog_users_of_the_entry_is_pointed_at_the_catalog_not_at_the_entry_version() {
    let ctx = builder("^19.0.0")
      .with_packages(vec![
        package("pkg-a", json!({"react": "^18.0.0"})),
        package("pkg-b", json!({"react": "catalog:shared"})),
      ])
      .run()
      .await;
    expect(&ctx).to_have_instances(vec![
      local("pkg-a"),
      local("pkg-b"),
      consumer(
        InstanceState::fixable(DiffersToCatalog),
        "react",
        "pkg-a",
        "^18.0.0",
        "catalog:shared",
      ),
      consumer(
        InstanceState::valid(IsCatalog),
        "react",
        "pkg-b",
        "catalog:shared",
        "catalog:shared",
      ),
      valid_entry("^19.0.0"),
    ]);
  }

  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn depends_on_uninstalled_catalog_cannot_be_configured() {
    let _ctx = TestBuilder::new()
      .with_package(json!({"name": "package-a", "version": "1.0.0"}))
      .with_version_group(json!({"dependencies": ["foo"], "severity": {"DependsOnUninstalledCatalog": "fix"}}))
      .run()
      .await;
  }

  #[tokio::test]
  #[should_panic(expected = "InvalidSeverityKey")]
  async fn depends_on_stale_read_only_entry_cannot_be_configured() {
    let _ctx = TestBuilder::new()
      .with_package(json!({"name": "package-a", "version": "1.0.0"}))
      .with_version_group(json!({"dependencies": ["foo"], "severity": {"DependsOnStaleReadOnlyEntry": "fix"}}))
      .run()
      .await;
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

  mod semver_group_range_of_the_entry {
    use {super::*, crate::instance::SemverGroupAndVersionConflict};

    /// `pkg-a` has `consumer_specifier` in a semver group which prefers `range`
    fn grouped(entry_specifier: &str, consumer_specifier: &str, range: &str) -> TestBuilder {
      builder(entry_specifier)
        .with_packages(vec![package("pkg-a", json!({"react": consumer_specifier}))])
        .with_semver_group(json!({"packages": ["pkg-a"], "range": range}))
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

    async fn identical_to_the_entry(entry_specifier: &'static str, range: &str) {
      let ctx = grouped(entry_specifier, entry_specifier, range).run().await;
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

    async fn conflicts_with_the_entry(
      entry_specifier: &'static str,
      range: &str,
      consumer_specifier: &'static str,
      conflict: SemverGroupAndVersionConflict,
    ) {
      let ctx = grouped(entry_specifier, consumer_specifier, range).run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer_left_as_is(InstanceState::conflict(conflict), "react", "pkg-a", consumer_specifier),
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
    async fn a_lowest_group_expects_the_ranged_entry_too() {
      let ctx = grouped("19.1.0", "~18.0.0", "^")
        .with_version_group(json!({"dependencies": ["react"], "preferVersion": "lowestSemver"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "~18.0.0", "^19.1.0"),
        valid_entry("19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn an_instance_already_written_as_the_ranged_entry_satisfies_it() {
      let ctx = grouped("19.1.0", "^19.1.0", "^").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::valid(SatisfiesReadOnly), "react", "pkg-a", "^19.1.0", "^19.1.0"),
        valid_entry("19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn a_wildcard_instance_in_a_wildcard_group_satisfies_the_entry() {
      let ctx = grouped("^19.1.0", "*", "*").run().await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::valid(SatisfiesReadOnly), "react", "pkg-a", "*", "*"),
        valid_entry("^19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn a_less_than_group_which_the_instance_matches_conflicts_with_the_entry() {
      conflicts_with_the_entry("19.1.0", "<", "<18.0.0", MatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_less_than_group_which_the_instance_mismatches_conflicts_with_the_entry() {
      conflicts_with_the_entry("19.1.0", "<", "^18.0.0", MismatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_greater_than_group_which_the_instance_matches_conflicts_with_the_entry() {
      conflicts_with_the_entry("19.1.0", ">", ">18.0.0", MatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_greater_than_group_which_the_instance_mismatches_conflicts_with_the_entry() {
      conflicts_with_the_entry("19.1.0", ">", "^18.0.0", MismatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn an_entry_with_no_version_is_expected_as_written_in_a_group_which_cannot_range_it() {
      for (entry_specifier, range, consumer_specifier) in [
        ("latest", "^", "^18.0.0"),
        ("latest", "^", "~18.0.0"),
        ("latest", "*", "^18.0.0"),
        ("*", "*", "^18.0.0"),
        ("*", "^", "^18.0.0"),
      ] {
        differs_to_the_entry_as(entry_specifier, range, consumer_specifier, entry_specifier).await;
      }
    }

    #[tokio::test]
    async fn a_complex_range_entry_is_expected_as_written_in_any_group() {
      for range in ["^", "~", "", ">=", "*"] {
        differs_to_the_entry_as(">=19.1.0 <20.0.0", range, "^18.0.0", ">=19.1.0 <20.0.0").await;
      }
    }

    #[tokio::test]
    async fn a_tag_entry_is_expected_as_written_in_a_group_which_cannot_range_it() {
      differs_to_the_entry_as("beta", "^", "^18.0.0", "beta").await;
    }

    #[tokio::test]
    async fn an_instance_identical_to_a_latest_entry_is_identical_in_a_group_which_cannot_range_it() {
      identical_to_the_entry("latest", "^").await;
    }

    #[tokio::test]
    async fn an_instance_identical_to_an_entry_with_no_range_to_change_stays_identical() {
      identical_to_the_entry("*", "*").await;
      identical_to_the_entry("beta", "^").await;
      identical_to_the_entry(">=19.1.0 <20.0.0", "^").await;
      identical_to_the_entry(">=19.1.0 <20.0.0", "~").await;
    }

    #[tokio::test]
    async fn a_greater_than_group_conflicts_with_an_entry_below_a_version() {
      conflicts_with_the_entry("<19.1.0", ">", "^18.0.0", MismatchConflictsWithReadOnly).await;
      conflicts_with_the_entry("<19.1.0", ">", ">18.0.0", MatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_less_than_group_conflicts_with_an_entry_above_a_version() {
      conflicts_with_the_entry(">19.1.0", "<", "^18.0.0", MismatchConflictsWithReadOnly).await;
      conflicts_with_the_entry(">19.1.0", "<", "<18.0.0", MatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_workspace_entry_is_not_rewritten_with_the_range_of_the_group() {
      conflicts_with_the_entry("workspace:*", "^", "workspace:*", MismatchConflictsWithReadOnly).await;
    }

    #[tokio::test]
    async fn a_group_which_matches_the_entry_too_leaves_it_as_it_is() {
      let ctx = builder("19.1.0")
        .with_packages(vec![package("pkg-a", json!({"react": "~18.0.0"}))])
        .with_semver_group(json!({"range": "^"}))
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(InstanceState::fixable(DiffersToReadOnly), "react", "pkg-a", "~18.0.0", "^19.1.0"),
        valid_entry("19.1.0"),
      ]);
    }

    #[tokio::test]
    async fn with_no_semver_group_a_workspace_entry_is_copied_as_written() {
      let ctx = builder("workspace:*")
        .with_packages(vec![package("pkg-a", json!({"react": "^18.0.0"}))])
        .run()
        .await;
      expect(&ctx).to_have_instances(vec![
        local("pkg-a"),
        consumer(
          InstanceState::fixable(DiffersToReadOnly),
          "react",
          "pkg-a",
          "^18.0.0",
          "workspace:*",
        ),
        valid_entry("workspace:*"),
      ]);
    }
  }
}

mod read_only_dependency_expected_specifier {
  use {
    super::*,
    crate::test::read_only::{POLICY, package},
  };

  #[tokio::test]
  async fn a_highest_group_expects_the_read_only_entry_specifier_for_the_dependency() {
    let ctx = TestBuilder::new()
      .with_config_dependency_catalog(POLICY, "pol", &[("react", "^19.1.0")])
      .with_packages(vec![
        package("pkg-b", json!({"react": "^19.1.0"})),
        package("pkg-c", json!({"react": "^18.0.0"})),
      ])
      .run()
      .await;
    let expected: Vec<Option<String>> = ctx
      .version_groups
      .iter()
      .flat_map(|group| group.dependencies().values())
      .filter(|dependency| dependency.internal_name == "react")
      .map(|dependency| {
        dependency
          .expected
          .borrow()
          .as_ref()
          .map(|specifier| specifier.get_raw().to_string())
      })
      .collect();
    assert_eq!(expected, vec![Some("^19.1.0".to_string())]);
  }
}
