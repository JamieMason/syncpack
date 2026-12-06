use {
  crate::{
    context::Context,
    instance::{FixableInstance::*, InstanceState, ValidInstance::*},
    test::builder::TestBuilder,
  },
  serde_json::{Value, json},
};

const PROD: &str = "zoo in /dependencies of pkg-a";
const OTHER: &str = "zoo in /dependencies of pkg-b";
const FLAT: &str = "zoo in /resolutions of pkg-a";
const GLOB: &str = "**/zoo in /resolutions of pkg-a";
const PARENT: &str = "qar/zoo in /resolutions of pkg-a";
const RANGE: &str = "zoo@^1 in /resolutions of pkg-a";

fn builder(resolutions: Value) -> TestBuilder {
  TestBuilder::new().with_yarn_package_manager().with_packages(vec![
    json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^2.0.0"}, "resolutions": resolutions}),
    json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"zoo": "^2.0.0"}}),
  ])
}

fn state_of(ctx: &Context, id: &str) -> InstanceState {
  ctx
    .instances
    .iter()
    .find(|instance| instance.id == id)
    .unwrap_or_else(|| panic!("instance not found: {id}"))
    .state
    .borrow()
    .clone()
}

fn scoped() -> InstanceState {
  InstanceState::valid(IsScopedOverride)
}

#[tokio::test]
async fn unscoped_keys_join_the_dependency_and_converge_with_it() {
  let ctx = builder(json!({"zoo": "^1.0.0", "**/zoo": "^1.0.0"})).run().await;
  let differs = InstanceState::fixable(DiffersToHighestOrLowestSemver);
  for id in [FLAT, GLOB] {
    assert_eq!(state_of(&ctx, id), differs, "{id}");
  }
  for id in [PROD, OTHER] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn in_yarn_2_a_glob_key_is_its_own_dependency_and_does_not_converge_with_the_name_it_contains() {
  let ctx = builder(json!({"**/zoo": "1.0.0"})).with_yarn_berry_package_manager().run().await;
  for id in [GLOB, PROD, OTHER] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn scoped_keys_are_left_out_and_siblings_converge_without_them() {
  let ctx = builder(json!({"zoo": "^2.0.0", "qar/zoo": "^9.0.0", "zoo@^1": "^8.0.0"}))
    .run()
    .await;
  for id in [PARENT, RANGE] {
    assert_eq!(state_of(&ctx, id), scoped(), "{id}");
  }
  for id in [PROD, OTHER, FLAT] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn banned_pinned_and_ignored_groups_apply_to_every_key_of_the_dependency() {
  let cases = [
    (json!({"isBanned": true}), InstanceState::fixable(IsBanned)),
    (json!({"pinVersion": "3.0.0"}), InstanceState::fixable(DiffersToPin)),
    (json!({"isIgnored": true}), InstanceState::valid(IsIgnored)),
  ];
  for (policy, state) in cases {
    let mut group = json!({"dependencies": ["zoo", "*/zoo"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let ctx = builder(json!({"zoo": "^1.0.0", "**/zoo": "^1.0.0", "qar/zoo": "^3.0.0"}))
      .with_version_group(group.clone())
      .run()
      .await;
    for id in [FLAT, GLOB, PARENT] {
      assert_eq!(state_of(&ctx, id), state, "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn banned_pinned_and_ignored_groups_selecting_by_name_leave_a_scoped_key_alone() {
  let cases = [
    (json!({"isBanned": true}), InstanceState::fixable(IsBanned)),
    (json!({"pinVersion": "3.0.0"}), InstanceState::fixable(DiffersToPin)),
    (json!({"isIgnored": true}), InstanceState::valid(IsIgnored)),
  ];
  for (policy, state) in cases {
    let mut group = json!({"dependencies": ["zoo"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let ctx = builder(json!({"zoo": "^1.0.0", "**/zoo": "^1.0.0", "qar/zoo": "^3.0.0"}))
      .with_version_group(group.clone())
      .run()
      .await;
    for id in [FLAT, GLOB] {
      assert_eq!(state_of(&ctx, id), state, "{id} under {group}");
    }
    assert_eq!(state_of(&ctx, PARENT), scoped(), "{PARENT} under {group}");
  }
}

#[tokio::test]
async fn a_dependency_selector_may_name_a_key_as_written() {
  let ctx = builder(json!({"zoo": "^2.0.0", "qar/zoo": "^3.0.0"}))
    .with_version_group(json!({"dependencies": ["qar/zoo"], "isBanned": true}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(IsBanned));
  for id in [PROD, OTHER, FLAT] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn keys_of_other_dependency_types_are_read_as_written() {
  let ctx = TestBuilder::new()
    .with_yarn_package_manager()
    .with_packages(vec![
      json!({"name": "pkg-a", "version": "0.0.0", "devDependencies": {"qar/zoo": "1.0.0"}}),
    ])
    .run()
    .await;
  assert_eq!(
    state_of(&ctx, "qar/zoo in /devDependencies of pkg-a"),
    InstanceState::valid(IsHighestOrLowestSemver)
  );
}
