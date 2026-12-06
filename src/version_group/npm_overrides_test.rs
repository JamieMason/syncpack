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
const FLAT: &str = "zoo in /overrides of pkg-a";
const PARENT: &str = "qar@1>zoo in /overrides of pkg-a";
const DEEP: &str = "a>b>zoo in /overrides of pkg-a";
const DOT: &str = "foo in /overrides of pkg-a";

fn builder(overrides: Value) -> TestBuilder {
  TestBuilder::new().with_packages(vec![
    json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}, "overrides": overrides}),
    json!({"name": "pkg-b", "version": "0.0.0", "dependencies": {"zoo": "^1.0.0"}}),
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

fn expected_of(ctx: &Context, id: &str) -> Option<String> {
  ctx.instances.iter().find(|instance| instance.id == id).and_then(|instance| {
    instance
      .expected_specifier
      .borrow()
      .as_ref()
      .map(|specifier| specifier.get_raw().to_string())
  })
}

fn scoped() -> InstanceState {
  InstanceState::valid(IsScopedOverride)
}

#[tokio::test]
async fn nested_leaves_are_scoped_and_siblings_converge_without_them() {
  let ctx = builder(json!({"zoo": "^1.0.0", "qar@1": {"zoo": "^3.0.0"}, "a": {"b": {"zoo": "^4.0.0"}}}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), scoped());
  assert_eq!(state_of(&ctx, DEEP), scoped());
  for id in [PROD, OTHER, FLAT] {
    assert_eq!(state_of(&ctx, id), InstanceState::valid(IsHighestOrLowestSemver), "{id}");
  }
}

#[tokio::test]
async fn a_range_in_a_leafs_own_key_scopes_it_unless_the_range_matches_every_version() {
  let cases = [
    ("zoo@^1", scoped(), InstanceState::valid(IsHighestOrLowestSemver)),
    (
      "zoo@",
      InstanceState::valid(IsHighestOrLowestSemver),
      InstanceState::fixable(DiffersToHighestOrLowestSemver),
    ),
    (
      "zoo@*",
      InstanceState::valid(IsHighestOrLowestSemver),
      InstanceState::fixable(DiffersToHighestOrLowestSemver),
    ),
  ];
  for (key, own_state, prod_state) in cases {
    let ctx = builder(json!({ key: "^2.0.0" })).run().await;
    assert_eq!(state_of(&ctx, &format!("{key} in /overrides of pkg-a")), own_state, "{key}");
    assert_eq!(state_of(&ctx, PROD), prod_state, "{key}");
  }
}

#[tokio::test]
async fn a_dot_leaf_takes_part_as_its_parent_key_would() {
  let cases = [
    (
      json!({"foo": "1.0.0"}),
      DOT,
      InstanceState::fixable(DiffersToHighestOrLowestSemver),
      Some("^2.0.0"),
    ),
    (
      json!({"foo": {".": "1.0.0"}}),
      DOT,
      InstanceState::fixable(DiffersToHighestOrLowestSemver),
      Some("^2.0.0"),
    ),
    (
      json!({"foo@^1": {".": "1.0.0"}}),
      "foo@^1 in /overrides of pkg-a",
      scoped(),
      Some("1.0.0"),
    ),
  ];
  for (overrides, id, state, expected) in cases {
    let ctx = TestBuilder::new()
      .with_packages(vec![
        json!({"name": "pkg-a", "version": "0.0.0", "dependencies": {"foo": "^2.0.0"}, "overrides": overrides}),
      ])
      .run()
      .await;
    assert_eq!(state_of(&ctx, id), state, "{overrides}");
    assert_eq!(expected_of(&ctx, id).as_deref(), expected, "{overrides}");
  }
}

#[tokio::test]
async fn banned_pinned_and_ignored_groups_apply_to_nested_leaves() {
  let cases = [
    (json!({"isBanned": true}), InstanceState::fixable(IsBanned)),
    (json!({"pinVersion": "3.0.0"}), InstanceState::fixable(DiffersToPin)),
    (json!({"isIgnored": true}), InstanceState::valid(IsIgnored)),
  ];
  for (policy, state) in cases {
    let mut group = json!({"dependencies": ["zoo", "**>zoo"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let ctx = builder(json!({"zoo": "^1.0.0", "qar@1": {"zoo": "^3.0.0"}, "a": {"b": {"zoo": "^4.0.0"}}}))
      .with_version_group(group.clone())
      .run()
      .await;
    for id in [FLAT, PARENT, DEEP] {
      assert_eq!(state_of(&ctx, id), state, "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn banned_pinned_and_ignored_groups_selecting_by_name_leave_nested_leaves_alone() {
  let cases = [
    (json!({"isBanned": true}), InstanceState::fixable(IsBanned)),
    (json!({"pinVersion": "3.0.0"}), InstanceState::fixable(DiffersToPin)),
    (json!({"isIgnored": true}), InstanceState::valid(IsIgnored)),
  ];
  for (policy, state) in cases {
    let mut group = json!({"dependencies": ["zoo"]});
    group.as_object_mut().unwrap().extend(policy.as_object().unwrap().clone());
    let ctx = builder(json!({"zoo": "^1.0.0", "qar@1": {"zoo": "^3.0.0"}, "a": {"b": {"zoo": "^4.0.0"}}}))
      .with_version_group(group.clone())
      .run()
      .await;
    assert_eq!(state_of(&ctx, FLAT), state, "{FLAT} under {group}");
    for (id, actual) in [(PARENT, "^3.0.0"), (DEEP, "^4.0.0")] {
      assert_eq!(state_of(&ctx, id), scoped(), "{id} under {group}");
      assert_eq!(expected_of(&ctx, id).as_deref(), Some(actual), "{id} under {group}");
    }
  }
}

#[tokio::test]
async fn a_nested_reference_stays_scoped_and_an_unscoped_one_is_a_reference() {
  let ctx = builder(json!({"qar@1": {"zoo": "$zoo"}, "zoo@": "$zoo"})).run().await;
  assert_eq!(state_of(&ctx, PARENT), scoped());
  assert_eq!(
    state_of(&ctx, "zoo@ in /overrides of pkg-a"),
    InstanceState::valid(IsOverrideReference)
  );
}

#[tokio::test]
async fn a_group_selects_one_nested_leaf_by_its_joined_key() {
  let ctx = builder(json!({"zoo": "^1.0.0", "qar@1": {"zoo": "^3.0.0"}, "a": {"b": {"zoo": "^4.0.0"}}}))
    .with_version_group(json!({"dependencies": ["qar@1>zoo"], "isBanned": true}))
    .run()
    .await;
  assert_eq!(state_of(&ctx, PARENT), InstanceState::fixable(IsBanned));
  assert_eq!(state_of(&ctx, DEEP), scoped());
  assert_eq!(state_of(&ctx, FLAT), InstanceState::valid(IsHighestOrLowestSemver));
}

#[tokio::test]
async fn ids_are_unique_for_the_same_name_at_several_depths() {
  let ctx = builder(json!({"zoo": "^1.0.0", "qar@1": {"zoo": "^1.0.0"}, "a": {"b": {"zoo": "^1.0.0"}}, "zoo@^1": "^1.0.0"}))
    .run()
    .await;
  let mut ids: Vec<&str> = ctx
    .instances
    .iter()
    .filter(|instance| instance.id.ends_with(" in /overrides of pkg-a"))
    .map(|instance| instance.id.as_str())
    .collect();
  assert_eq!(ids.len(), 4);
  ids.sort_unstable();
  ids.dedup();
  assert_eq!(ids.len(), 4);
}
