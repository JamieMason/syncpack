// Expected instances for projects made of local packages which depend on
// each other.

use {
  crate::{
    instance::{InstanceState, ValidInstance::IsLocalAndValid},
    test::expect::ExpectedInstance,
  },
  serde_json::{Value, json},
};

/// Ids are `&'static str` in `ExpectedInstance`, so a test leaks the few it builds
fn leak(text: String) -> &'static str {
  Box::leak(text.into_boxed_str())
}

/// A workspace package with a version and the given `dependencies`
pub fn package(name: &str, dependencies: Value) -> Value {
  json!({"name": name, "version": "0.0.0", "dependencies": dependencies})
}

/// The version of a package from `package`
pub fn local(name: &'static str) -> ExpectedInstance {
  local_at(name, "0.0.0")
}

pub fn local_at(name: &'static str, version: &'static str) -> ExpectedInstance {
  ExpectedInstance {
    state: InstanceState::valid(IsLocalAndValid),
    dependency_name: name,
    id: leak(format!("{name} in /version of {name}")),
    actual: version,
    expected: Some(version),
    overridden: None,
    severity: None,
  }
}

/// A dependency in `/dependencies` of `package`, with the specifier it should have
pub fn consumer(
  state: InstanceState,
  dependency: &'static str,
  package: &str,
  actual: &'static str,
  expected: &'static str,
) -> ExpectedInstance {
  ExpectedInstance {
    state,
    dependency_name: dependency,
    id: leak(format!("{dependency} in /dependencies of {package}")),
    actual,
    expected: Some(expected),
    overridden: None,
    severity: None,
  }
}

/// A dependency which is wrong in a way which keeps its specifier as it is
pub fn consumer_left_as_is(state: InstanceState, dependency: &'static str, package: &str, actual: &'static str) -> ExpectedInstance {
  consumer(state, dependency, package, actual, actual)
}
