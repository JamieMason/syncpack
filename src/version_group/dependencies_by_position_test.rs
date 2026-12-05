use {
  super::{DependenciesByPosition, DependencyCore, add_instance_to_dependencies},
  crate::{context::Context, instance::InstanceIdx, test::builder::TestBuilder},
  serde_json::{Value, json},
  std::collections::{BTreeMap, HashMap},
};

/// The key, name, instances, local instance and `has_alias` of a dependency
type Described = (String, String, Vec<usize>, Option<usize>, bool);

/// What tells one dependency from another, in the order of the map.
fn describe(dependencies: &BTreeMap<String, DependencyCore>) -> Vec<Described> {
  dependencies
    .iter()
    .map(|(key, dependency)| {
      (
        key.clone(),
        dependency.internal_name.clone(),
        dependency.instances.iter().map(|idx| idx.0).collect(),
        dependency.local_instance.borrow().map(|idx| idx.0),
        dependency.has_alias,
      )
    })
    .collect()
}

/// Many packages which depend on each other, on dependencies gathered under
/// the label of a dependency group, and on others. Names are not met in
/// alphabetical order.
fn packages() -> Vec<Value> {
  (0..90)
    .map(|i| {
      let n = (i * 41) % 90;
      json!({
        "name": format!("pkg-{n}"),
        "version": format!("1.{}.0", i % 4),
        "dependencies": {
          format!("pkg-{}", (n + 7) % 90): "1.0.0",
          "zeta": format!("^{}.0.0", i % 3),
          "@aws-sdk/client-s3": "3.0.0",
          "alpha": "1.2.3"
        },
        "devDependencies": { "@aws-sdk/core": format!("3.{}.0", i % 2), format!("only-{}", i % 13): "0.1.0" },
        "peerDependencies": { "alpha": "*" }
      })
    })
    .collect()
}

fn context() -> Context {
  TestBuilder::new()
    .with_config(json!({
      "dependencyGroups": [{ "aliasName": "aws-sdk", "dependencies": ["@aws-sdk/**"] }],
      "versionGroups": [
        { "dependencies": ["zeta", "only-*"], "isIgnored": true },
        { "dependencies": ["alpha"], "dependencyTypes": ["peer"], "isBanned": true },
        { "dependencies": ["aws-sdk"], "pinVersion": "3.0.0" }
      ]
    }))
    .with_packages(packages())
    .build_and_visit_packages()
}

/// A `Context` gathers the instances of each group by the position of their
/// name. Adding the same instances one at a time, in the same order, by
/// comparing names, must give every group the same dependencies.
#[test]
fn every_group_holds_what_adding_its_instances_one_at_a_time_gives() {
  let ctx = context();
  let mut groups_with_dependencies = 0;
  let mut aliased = 0;
  let mut local = 0;
  for group in &ctx.version_groups {
    let mut in_order: Vec<InstanceIdx> = group
      .dependencies()
      .values()
      .flat_map(|dependency| dependency.instances.iter().copied())
      .collect();
    in_order.sort_by_key(|idx| idx.0);
    let mut one_at_a_time = BTreeMap::new();
    for idx in in_order {
      add_instance_to_dependencies(&mut one_at_a_time, idx, &ctx.instances[idx.0]);
    }
    assert_eq!(describe(group.dependencies()), describe(&one_at_a_time));
    if !one_at_a_time.is_empty() {
      groups_with_dependencies += 1;
    }
    aliased += one_at_a_time.values().filter(|dependency| dependency.has_alias).count();
    local += one_at_a_time
      .values()
      .filter(|dependency| dependency.local_instance.borrow().is_some())
      .count();
  }
  assert_eq!(groups_with_dependencies, 4, "the three configured groups and the default one");
  assert_eq!(aliased, 1, "the dependency group");
  assert_eq!(local, 90, "every package");
  let in_groups: usize = ctx
    .version_groups
    .iter()
    .flat_map(|group| group.dependencies().values())
    .map(|dependency| dependency.instances.len())
    .sum();
  assert_eq!(in_groups, ctx.instances.len(), "every instance is in exactly one group");
}

#[test]
fn dependencies_are_found_by_position_and_keep_the_order_instances_were_added_in() {
  let ctx = context();
  // positions as sparse as a list of every name in a monorepo makes them
  let mut positions: HashMap<&str, usize> = HashMap::new();
  let mut by_position = DependenciesByPosition::new();
  let mut one_at_a_time = BTreeMap::new();
  for (i, instance) in ctx.instances.iter().enumerate().rev() {
    let next = positions.len() * 3 + 5;
    let position = *positions.entry(instance.descriptor.internal_name.as_str()).or_insert(next);
    by_position.add_instance(position, InstanceIdx(i), instance);
    add_instance_to_dependencies(&mut one_at_a_time, InstanceIdx(i), instance);
  }
  let gathered: BTreeMap<String, DependencyCore> = by_position
    .into_dependencies()
    .into_iter()
    .map(|dependency| (dependency.internal_name.clone(), dependency))
    .collect();
  assert!(gathered.len() > 100);
  assert_eq!(describe(&gathered), describe(&one_at_a_time));
}
