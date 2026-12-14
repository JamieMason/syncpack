use {
  crate::{instance::Instance, source::Source, test::builder::TestBuilder},
  itertools::Itertools,
  serde_json::{Value, json},
  std::cmp::Ordering,
};

/// The order of instances as it was defined before what it depends on was
/// looked up once per instance: every comparison asks the instances afresh.
fn compare(sources: &[Source], a: &Instance, b: &Instance) -> Ordering {
  if a.is_valid() && !b.is_valid() {
    return Ordering::Less;
  }
  if b.is_valid() && !a.is_valid() {
    return Ordering::Greater;
  }
  if a.has_missing_specifier() {
    return Ordering::Greater;
  }
  if b.has_missing_specifier() {
    return Ordering::Less;
  }
  let specifier_order = b.descriptor.specifier.cmp(&a.descriptor.specifier);
  if matches!(specifier_order, Ordering::Equal) {
    sources[a.source_idx().0].name().cmp(sources[b.source_idx().0].name())
  } else {
    specifier_order
  }
}

/// Packages whose instances of `foo` and `bar` are valid and invalid, share
/// specifiers and differ in them, and are written in ways which have no
/// version to compare. Names are not in alphabetical order.
fn packages() -> Vec<Value> {
  let specifiers = [
    "1.0.0",
    "^1.0.0",
    "~1.0.0",
    "2.0.0",
    "^2.0.0",
    "2.0.0",
    "latest",
    "*",
    "workspace:*",
    "1.x",
    ">=1.0.0 <3",
    "2.0.0",
    "^2.0.0",
  ];
  (0..120)
    .map(|i| {
      let name = format!("pkg-{}", (i * 37) % 120);
      let foo = specifiers[i % specifiers.len()];
      let bar = specifiers[(i * 5) % specifiers.len()];
      if i % 3 == 0 {
        json!({ "name": name, "version": "0.0.0", "dependencies": { "foo": foo }, "devDependencies": { "bar": bar } })
      } else if i % 3 == 1 {
        json!({ "name": name, "dependencies": { "foo": foo, "bar": bar }, "peerDependencies": { "foo": bar } })
      } else {
        json!({ "name": name, "version": "1.2.3", "devDependencies": { "foo": foo }, "dependencies": { "pkg-3": "1.2.3", "pkg-4": foo } })
      }
    })
    .collect()
}

#[test]
fn instances_are_in_the_order_the_comparison_of_each_pair_defines() {
  let ctx = TestBuilder::new().with_packages(packages()).build_and_visit_packages();
  let mut dependencies = 0;
  let mut most_instances = 0;
  for group in &ctx.version_groups {
    for dependency in group.dependencies().values() {
      let expected: Vec<usize> = dependency
        .get_instances(&ctx.instances)
        .sorted_by(|(_, a), (_, b)| compare(&ctx.sources.all, a, b))
        .map(|(idx, _)| idx.0)
        .collect();
      let actual: Vec<usize> = dependency
        .get_sorted_instances(&ctx.instances, &ctx.sources.all)
        .map(|(idx, _)| idx.0)
        .collect();
      assert_eq!(actual, expected, "{}", dependency.internal_name);
      for (idx, instance) in dependency.get_sorted_instances(&ctx.instances, &ctx.sources.all) {
        assert!(std::ptr::eq(instance, &ctx.instances[idx.0]));
      }
      dependencies += 1;
      most_instances = most_instances.max(expected.len());
    }
  }
  assert!(dependencies > 100, "local packages, foo and bar");
  assert!(most_instances >= 120, "a dependency with many instances to put in order");
}

#[test]
fn valid_instances_come_before_invalid_ones() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-c", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
      json!({ "name": "pkg-d", "version": "0.0.0", "dependencies": { "foo": "1.5.0" } }),
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
    ])
    .build_and_visit_packages();
  let foo = ctx
    .version_groups
    .iter()
    .find_map(|group| group.dependencies().get("foo"))
    .expect("foo is a dependency");
  let order: Vec<(bool, &str, &str)> = foo
    .get_sorted_instances(&ctx.instances, &ctx.sources.all)
    .map(|(_, instance)| {
      (
        instance.is_valid(),
        instance.descriptor.specifier.get_raw(),
        ctx.sources.all[instance.source_idx().0].name(),
      )
    })
    .collect();
  assert_eq!(
    order,
    vec![
      (true, "2.0.0", "pkg-a"),
      (true, "2.0.0", "pkg-b"),
      (false, "1.5.0", "pkg-d"),
      (false, "1.0.0", "pkg-c"),
    ]
  );
}

#[test]
fn valid_instances_come_first_even_when_their_version_is_lower() {
  let ctx = TestBuilder::new()
    .with_version_group(json!({ "dependencies": ["foo"], "preferVersion": "lowestSemver" }))
    .with_packages(vec![
      json!({ "name": "pkg-c", "version": "0.0.0", "dependencies": { "foo": "2.0.0" } }),
      json!({ "name": "pkg-b", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
      json!({ "name": "pkg-a", "version": "0.0.0", "dependencies": { "foo": "1.0.0" } }),
    ])
    .build_and_visit_packages();
  let foo = ctx
    .version_groups
    .iter()
    .find_map(|group| group.dependencies().get("foo"))
    .expect("foo is a dependency");
  let order: Vec<(bool, &str)> = foo
    .get_sorted_instances(&ctx.instances, &ctx.sources.all)
    .map(|(_, instance)| (instance.is_valid(), ctx.sources.all[instance.source_idx().0].name()))
    .collect();
  assert_eq!(order, vec![(true, "pkg-a"), (true, "pkg-b"), (false, "pkg-c")]);
}

#[test]
fn an_instance_without_a_specifier_comes_last() {
  let ctx = TestBuilder::new()
    .with_packages(vec![
      json!({ "name": "pkg-a" }),
      json!({ "name": "pkg-z", "version": "0.0.0", "dependencies": { "pkg-a": "github:user/repo" } }),
    ])
    .build_and_visit_packages();
  let pkg_a = ctx
    .version_groups
    .iter()
    .find_map(|group| group.dependencies().get("pkg-a"))
    .expect("pkg-a is a dependency");
  let order: Vec<(bool, &str, &str)> = pkg_a
    .get_sorted_instances(&ctx.instances, &ctx.sources.all)
    .map(|(_, instance)| {
      (
        instance.is_valid(),
        instance.descriptor.specifier.get_raw(),
        ctx.sources.all[instance.source_idx().0].name(),
      )
    })
    .collect();
  assert_eq!(order, vec![(false, "github:user/repo", "pkg-z"), (false, "", "pkg-a")]);
}
