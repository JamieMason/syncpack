use {
  crate::{
    instance::Severity,
    json_pointer,
    rcfile::{
      Rcfile,
      value_group::{Removal, ValueGroup},
    },
    source::{FormatMismatch, FormatMismatchVariant},
  },
  serde_json::{Map, Value},
};

/// Every value group which gives values to the package `contents`, in the
/// order they are applied. None for a package without a name.
fn groups_for<'a>(rcfile: &'a Rcfile, contents: &Value) -> Vec<&'a ValueGroup> {
  let Some(package_name) = contents.get("name").and_then(Value::as_str) else {
    return vec![];
  };
  rcfile.value_groups.iter().filter(|group| group.applies_to(package_name)).collect()
}

/// `contents` with the values of every value group which applies to it
/// applied, in order. `None` when no group applies, which is always so for a
/// package without a name.
pub fn with_values(rcfile: &Rcfile, contents: &Value) -> Option<Value> {
  let groups = groups_for(rcfile, contents);
  if groups.is_empty() {
    return None;
  }
  let mut expected = contents.clone();
  for group in groups {
    group.apply_to(&mut expected);
  }
  Some(expected)
}

/// Every property of `actual` which does not have the value it has in
/// `with_values`, as `formatted` (`with_values` once formatted) has it. A
/// property which differs only by its formatting is not a mismatch.
pub fn get_mismatches(rcfile: &Rcfile, actual: &Value, with_values: &Value, formatted: &Value) -> Vec<FormatMismatch> {
  let mut comparison = Comparison {
    groups: groups_for(rcfile, actual),
    mismatches: vec![],
  };
  comparison.collect_differences(String::new(), Some(actual), with_values);
  comparison
    .mismatches
    .into_iter()
    .filter_map(|mismatch| match formatted.pointer(&mismatch.property_path) {
      Some(expected) if mismatch.variant == FormatMismatchVariant::PropertyDiffersFromValueGroup => {
        let is_formatted = actual.pointer(&mismatch.property_path).is_some_and(|actual| same(actual, expected));
        (!is_formatted).then(|| differs(mismatch.property_path, expected))
      }
      _ => Some(mismatch),
    })
    .collect()
}

/// The differences found between a package and the values its groups give it.
struct Comparison<'a> {
  /// The value groups which give the package values, in the order they apply
  groups: Vec<&'a ValueGroup>,
  mismatches: Vec<FormatMismatch>,
}

impl Comparison<'_> {
  /// Add a mismatch for every property under `path` whose `actual` value is
  /// not `expected`. Objects on both sides are compared key by key, so that
  /// each difference is reported at the deepest path it can be, unless their
  /// keys are in a different order.
  fn collect_differences(&mut self, path: String, actual: Option<&Value>, expected: &Value) {
    match (actual, expected) {
      (Some(Value::Object(actual)), Value::Object(expected)) if !same_order(actual, expected) => {
        self.mismatches.push(differs(path, &Value::Object(expected.clone())));
      }
      (Some(Value::Object(actual)), Value::Object(expected)) => {
        for (key, value) in actual.iter().filter(|(key, _)| !expected.contains_key(*key)) {
          self.collect_removed(json_pointer::child(&path, key), value, false);
        }
        for (key, expected) in expected {
          self.collect_differences(json_pointer::child(&path, key), actual.get(key), expected);
        }
      }
      (Some(actual), expected) if same(actual, expected) => {}
      _ => self.mismatches.push(differs(path, expected)),
    }
  }

  /// Add a mismatch for the property at `path`, whose value is `actual`, which
  /// the value groups remove. An object removed only because the properties
  /// within it were is reported as those properties.
  fn collect_removed(&mut self, path: String, actual: &Value, is_within_removed_object: bool) {
    match self.removal_of(&path) {
      Some((Removal::NotListed, group)) => {
        let severity = group.not_listed_severity();
        self.mismatches.push(not_listed(path, severity, is_within_removed_object));
      }
      None if actual.as_object().is_some_and(|children| !children.is_empty()) => {
        for (key, value) in actual.as_object().into_iter().flatten() {
          self.collect_removed(json_pointer::child(&path, key), value, true);
        }
      }
      _ => self.mismatches.push(banned(path, is_within_removed_object)),
    }
  }

  /// Why the property at `path` is removed, and by the last group which
  /// removes it.
  fn removal_of(&self, path: &str) -> Option<(Removal, &ValueGroup)> {
    let keys: Vec<String> = json_pointer::keys(path).collect();
    self
      .groups
      .iter()
      .rev()
      .find_map(|group| group.removal_of(&keys).map(|removal| (removal, *group)))
  }
}

/// Are the keys which `a` and `b` share in the same order?
fn same_order(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
  a.keys()
    .filter(|key| b.contains_key(*key))
    .eq(b.keys().filter(|key| a.contains_key(*key)))
}

/// Are `a` and `b` equal, with the keys of every object in the same order?
fn same(a: &Value, b: &Value) -> bool {
  match (a, b) {
    (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().zip(b).all(|((ka, va), (kb, vb))| ka == kb && same(va, vb)),
    (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
    _ => a == b,
  }
}

/// The property at `path` should be `expected`.
fn differs(path: String, expected: &Value) -> FormatMismatch {
  FormatMismatch {
    expected: expected.clone(),
    property_path: path,
    variant: FormatMismatchVariant::PropertyDiffersFromValueGroup,
    severity: Severity::Fix,
    is_within_removed_object: false,
  }
}

/// The property at `path` should not exist, because a group gives it `null`.
fn banned(path: String, is_within_removed_object: bool) -> FormatMismatch {
  FormatMismatch {
    expected: Value::Null,
    property_path: path,
    variant: FormatMismatchVariant::PropertyIsBannedByValueGroup,
    severity: Severity::Fix,
    is_within_removed_object,
  }
}

/// The property at `path` should not exist, because a `"replace"` group does
/// not list it.
fn not_listed(path: String, severity: Severity, is_within_removed_object: bool) -> FormatMismatch {
  FormatMismatch {
    expected: Value::Null,
    property_path: path,
    variant: FormatMismatchVariant::PropertyIsNotInValueGroup,
    severity,
    is_within_removed_object,
  }
}
