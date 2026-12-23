use {crate::test::builder::TestBuilder, serde_json::json};

/// The state of `foo` in `package-0`, `package-1` and so on, in a group
/// with this rule. `foo` is developed here only if `packages` says so.
async fn states(rule: serde_json::Value, specifiers: &[&str], developed_here: &[&str]) -> Vec<String> {
  let mut packages: Vec<serde_json::Value> = specifiers
    .iter()
    .enumerate()
    .map(|(n, foo)| json!({"name": format!("package-{n}"), "version": "0.0.0", "dependencies": {"foo": foo}}))
    .collect();
  packages.extend(developed_here.iter().map(|name| json!({"name": name, "version": "1.0.0"})));
  let mut group = json!({"dependencies": ["foo"]});
  group.as_object_mut().unwrap().extend(rule.as_object().unwrap().clone());
  let ctx = TestBuilder::new().with_packages(packages).with_version_group(group).run().await;
  (0..specifiers.len())
    .map(|n| {
      let id = format!("foo in /dependencies of package-{n}");
      ctx.instances.iter().find(|i| i.id == id).unwrap().state.borrow().get_name()
    })
    .collect()
}

#[tokio::test]
async fn a_workspace_specifier_for_no_package_here_is_left_out_by_groups_which_compare_versions() {
  for (rule, others) in [
    (json!({"preferVersion": "highestSemver"}), "IsHighestOrLowestSemver"),
    (json!({"preferVersion": "lowestSemver"}), "IsHighestOrLowestSemver"),
    (json!({"policy": "sameRange"}), "SatisfiesSameRangeGroup"),
    (json!({"policy": "sameMinor"}), "SatisfiesSameMinorGroup"),
    (json!({"snapTo": ["package-1"]}), "IsIdenticalToSnapTarget"),
  ] {
    for missing in ["workspace:*", "workspace:^2.0.0", "workspace:bar@*"] {
      assert_eq!(
        states(rule.clone(), &[missing, "1.0.0"], &[]).await,
        ["DependsOnMissingLocalPackage", others],
        "{missing} under {rule}"
      );
    }
  }
}

#[tokio::test]
async fn a_workspace_specifier_is_judged_as_before_when_its_package_is_here_or_is_a_path() {
  for (specifier, developed_here) in [
    ("workspace:*", vec!["foo"]),
    ("workspace:bar@*", vec!["bar"]),
    ("workspace:../foo", vec![]),
  ] {
    let found = states(json!({"policy": "sameRange"}), &[specifier], &developed_here).await;
    assert_ne!(found, ["DependsOnMissingLocalPackage"], "{specifier}");
  }
}

#[tokio::test]
async fn groups_which_do_not_compare_versions_say_what_they_said_before() {
  for (rule, state) in [
    (json!({"isIgnored": true}), "IsIgnored"),
    (json!({"isBanned": true}), "IsBanned"),
    (json!({"pinVersion": "1.0.0"}), "DiffersToPin"),
    (json!({"policy": "semverRangeOnly"}), "MatchesSemverGroup"),
  ] {
    assert_eq!(states(rule.clone(), &["workspace:*"], &[]).await, [state], "{rule}");
  }
}
