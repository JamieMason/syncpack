#[cfg(test)]
#[path = "value_group_test.rs"]
mod value_group_test;

use {
  crate::{
    errors::UnsupportedConfigError,
    group_selector::GroupSelector,
    instance::{Severity, severity::SeverityMap},
  },
  serde::Deserialize,
  serde_json::{Map, Value},
  std::collections::HashMap,
};

/// The status of a property a `"replace"` group does not list, and the only
/// key of a value group's `severity`.
pub const NOT_LISTED_STATUS: &str = "PropertyIsNotInValueGroup";

/// Values which every package matched by the group must have.
#[derive(Debug)]
pub struct ValueGroup {
  selector: GroupSelector,
  severity: SeverityMap,
  strategy: Strategy,
  /// Each value, and the path of keys to the property it is given to.
  values: Vec<(Vec<String>, Value)>,
}

impl ValueGroup {
  /// Read the group at `valueGroups[index]` of the config.
  pub fn from_config(group: AnyValueGroup, index: usize) -> Result<ValueGroup, UnsupportedConfigError> {
    if group.values.is_empty() {
      return Err(UnsupportedConfigError::ValueGroupHasNoValues { index });
    }
    if let Some(key) = group.severity.keys().find(|key| *key != NOT_LISTED_STATUS) {
      return Err(UnsupportedConfigError::InvalidSeverityKey {
        path: format!("valueGroups[{index}].severity.{key}"),
        group_type: "value".to_string(),
        key: key.clone(),
        permitted: vec![NOT_LISTED_STATUS],
      });
    }
    let selector = GroupSelector::new(
      /* dependencies: */ vec![],
      /* dependency_types: */ vec![],
      /* label: */ group.label,
      /* packages: */ group.packages,
      /* specifier_types: */ vec![],
    );
    let values = group
      .values
      .into_iter()
      .map(|(key, value)| match parse_path(&key) {
        Ok(_) if has_empty_key(&value) => Err(UnsupportedConfigError::EmptyKeyInValueGroupValue { index, key }),
        Ok(path) => Ok((path, value)),
        Err(reason) => Err(UnsupportedConfigError::InvalidValueGroupKey { index, key, reason }),
      })
      .collect::<Result<_, _>>()?;
    Ok(ValueGroup {
      selector,
      severity: group.severity,
      strategy: group.strategy,
      values,
    })
  }

  /// Does this group give values to the package named `package_name`?
  pub fn applies_to(&self, package_name: &str) -> bool {
    self.selector.matches_packages(package_name)
  }

  /// Give `package` the values of this group.
  pub fn apply_to(&self, package: &mut Value) {
    for (path, value) in &self.values {
      apply_at(as_object(package), path, value, self.strategy);
    }
  }

  /// Why this group removes the property at the path of keys `keys`, if it
  /// does. The last of its values to reach the property decides.
  pub fn removal_of(&self, keys: &[String]) -> Option<Removal> {
    self
      .values
      .iter()
      .rev()
      .find_map(|(path, value)| removal_within(path, value, keys, self.strategy))
  }

  /// How `format --check` treats a property this group does not list.
  pub fn not_listed_severity(&self) -> Severity {
    self.severity.get(NOT_LISTED_STATUS).copied().unwrap_or(Severity::Fix)
  }
}

/// Why a value group leaves a package without a property it has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Removal {
  /// The group gives the property the value `null`.
  SetToNull,
  /// The property is within an object a `"replace"` group gives, which does
  /// not list it.
  NotListed,
}

/// Why `value`, given to `path` by a group with `strategy`, removes the
/// property at `keys`, if it does.
fn removal_within(path: &[String], value: &Value, keys: &[String], strategy: Strategy) -> Option<Removal> {
  let mut node = value;
  for key in keys.strip_prefix(path)? {
    node = match node {
      Value::Null => return Some(Removal::SetToNull),
      Value::Object(properties) => match properties.get(key) {
        Some(child) => child,
        None => return (strategy == Strategy::Replace).then_some(Removal::NotListed),
      },
      _ => return None,
    };
  }
  node.is_null().then_some(Removal::SetToNull)
}

/// Give the property at `path` within `properties` the value `value`.
fn apply_at(properties: &mut Map<String, Value>, path: &[String], value: &Value, strategy: Strategy) {
  let (key, rest) = path.split_first().expect("a path has at least one key");
  if rest.is_empty() {
    return match strategy {
      Strategy::Merge => merge(properties, key, value),
      Strategy::Replace => replace(properties, key, value),
    };
  }
  let child = if sets_anything(value) {
    Some(as_object(properties.entry(key.clone()).or_insert(Value::Null)))
  } else {
    properties.get_mut(key).and_then(Value::as_object_mut)
  };
  if let Some(child) = child {
    let was_empty = child.is_empty();
    apply_at(child, rest, value, strategy);
    remove_if_emptied(properties, key, was_empty);
  }
}

/// Remove `key` when it is an object which has just been emptied, so that a
/// value group never leaves behind an empty object it made empty.
fn remove_if_emptied(properties: &mut Map<String, Value>, key: &str, was_empty: bool) {
  let is_empty = properties.get(key).and_then(Value::as_object).is_some_and(Map::is_empty);
  if is_empty && !was_empty {
    properties.shift_remove(key);
  }
}

/// How a value group gives its values to a package.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Strategy {
  /// Deeply merge each value into what the package has.
  #[default]
  Merge,
  /// Make each value exactly what the package has.
  Replace,
}

/// The keys of a dotted path such as `scripts.build`. `\.` is a dot within a
/// key and `\\` a backslash.
fn parse_path(path: &str) -> Result<Vec<String>, &'static str> {
  let mut keys = vec![String::new()];
  let mut chars = path.chars();
  while let Some(char) = chars.next() {
    let key = keys.last_mut().expect("there is always a key");
    match char {
      '.' => keys.push(String::new()),
      '\\' => match chars.next() {
        Some(escaped @ ('.' | '\\')) => key.push(escaped),
        _ => return Err("a '\\' must be followed by '.' or '\\'"),
      },
      _ => key.push(char),
    }
  }
  if keys.iter().any(String::is_empty) {
    return Err("it has an empty key: write a dot within a key as '\\.'");
  }
  Ok(keys)
}

/// Does `value` have an object with a key named `""` anywhere within it?
fn has_empty_key(value: &Value) -> bool {
  match value {
    Value::Object(properties) => properties.iter().any(|(key, value)| key.is_empty() || has_empty_key(value)),
    _ => false,
  }
}

/// Make `value` exactly the value of `key`, or remove `key` when `value` is
/// `null` or an object which only has `null` values. An object which was
/// already empty is not removed: the group did not empty it.
fn replace(properties: &mut Map<String, Value>, key: &str, value: &Value) {
  match without_nulls(value) {
    Some(value) => {
      properties.insert(key.to_string(), value);
    }
    None if value.is_object() && properties.get(key).and_then(Value::as_object).is_some_and(Map::is_empty) => {}
    None => {
      properties.shift_remove(key);
    }
  };
}

/// `value` with every key whose value is `null` removed, and every object
/// emptied by that removed too. `None` when nothing is left.
fn without_nulls(value: &Value) -> Option<Value> {
  match value {
    Value::Null => None,
    Value::Object(properties) if !properties.is_empty() => {
      let remaining: Map<String, Value> = properties
        .iter()
        .filter_map(|(key, value)| without_nulls(value).map(|value| (key.clone(), value)))
        .collect();
      (!remaining.is_empty()).then_some(Value::Object(remaining))
    }
    _ => Some(value.clone()),
  }
}

/// Deeply merge `value` into the value of `key`, as RFC 7396 (JSON Merge
/// Patch) describes: objects are merged key by key, `null` removes a key, and
/// any other value replaces what was there.
fn merge(properties: &mut Map<String, Value>, key: &str, value: &Value) {
  match value {
    Value::Null => {
      properties.shift_remove(key);
    }
    Value::Object(nested) => {
      let property = if sets_anything(value) {
        Some(as_object(properties.entry(key.to_string()).or_insert(Value::Null)))
      } else {
        properties.get_mut(key).and_then(Value::as_object_mut)
      };
      if let Some(property) = property {
        let was_empty = property.is_empty();
        for (key, value) in nested {
          merge(property, key, value);
        }
        remove_if_emptied(properties, key, was_empty);
      }
    }
    _ => {
      properties.insert(key.to_string(), value.clone());
    }
  }
}

/// Does `value` give anything a value, rather than only remove things? An
/// empty object does: it makes its property an object.
fn sets_anything(value: &Value) -> bool {
  match value {
    Value::Null => false,
    Value::Object(properties) => properties.is_empty() || properties.values().any(sets_anything),
    _ => true,
  }
}

/// The properties of `target`, which is first made an empty object if it is
/// any other kind of value.
fn as_object(target: &mut Value) -> &mut Map<String, Value> {
  if !target.is_object() {
    *target = Value::Object(Map::new());
  }
  target.as_object_mut().expect("just made an object")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnyValueGroup {
  #[serde(default)]
  pub label: String,
  #[serde(default)]
  pub packages: Vec<String>,
  #[serde(default)]
  pub severity: SeverityMap,
  #[serde(default)]
  pub strategy: Strategy,
  #[serde(default)]
  pub values: Map<String, Value>,
  #[serde(flatten)]
  pub unknown_fields: HashMap<String, Value>,
}

impl AnyValueGroup {
  /// An error for each property of the group at `valueGroups[index]` which
  /// value groups do not have.
  pub fn unknown_field_errors(&self, index: usize) -> impl Iterator<Item = UnsupportedConfigError> + '_ {
    self.unknown_fields.keys().filter(|key| !key.starts_with("//")).map(move |key| {
      let path = format!("valueGroups[{index}].{key}");
      match key.as_str() {
        "dependencies" | "dependencyTypes" | "specifierTypes" => UnsupportedConfigError::UnsupportedValueGroupProperty {
          path,
          hint: "Value groups select packages by their name: use 'packages'".to_string(),
        },
        "isIgnored" => UnsupportedConfigError::UnsupportedValueGroupProperty {
          path,
          hint: "Leave packages out of a value group with a negated pattern in 'packages', eg. [\"!my-package\"]".to_string(),
        },
        _ => UnsupportedConfigError::UnrecognisedProperty { path },
      }
    })
  }
}
