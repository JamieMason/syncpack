use {
  crate::{json_pointer, pnpm_override_key::parse_wanted_dependency},
  itertools::Itertools,
  log::debug,
  serde_json::{Map, Value},
  std::borrow::Cow,
};

/// One string value of npm's `overrides`, at any depth.
pub struct NpmOverride<'a> {
  /// The dependency it overrides
  pub name: &'a str,
  /// Its keys from the top of `overrides`, joined with `>`, without `.`
  pub key: Cow<'a, str>,
  /// Where it is written, when it is not a key of `overrides` itself
  pub write_pointer: Option<String>,
  /// Whether it applies only under a parent or to a range of the dependency
  pub is_scoped: bool,
  pub value: &'a str,
}

/// A key of npm's `overrides`, such as `zoo` or `zoo@^1`.
struct NpmOverrideKey<'a> {
  name: &'a str,
  range: Option<&'a str>,
}

impl<'a> NpmOverrideKey<'a> {
  /// A key which names no valid package is kept as the name.
  fn of(raw: &'a str) -> Self {
    parse_wanted_dependency(raw)
      .map(|(name, range)| Self { name, range })
      .unwrap_or_else(|| {
        debug!("npm override '{raw}' names no valid package, keeping the key as its name");
        Self { name: raw, range: None }
      })
  }

  /// `zoo@` and `zoo@*` apply to every version, as `zoo` does.
  fn has_range(&self) -> bool {
    self.range.is_some_and(|range| !range.is_empty() && range != "*")
  }
}

/// Call `found` with every string value of the `overrides` at `path`, in
/// the order they are written.
pub fn visit_overrides<'a>(overrides: &'a Map<String, Value>, path: &str, found: &mut impl FnMut(NpmOverride<'a>)) {
  for (key, value) in overrides.iter().filter(|(key, _)| *key != ".") {
    match value {
      Value::String(value) => found(flat_override(key, value)),
      Value::Object(children) => visit_nested(children, &mut vec![key.as_str()], &json_pointer::child(path, key), found),
      _ => {}
    }
  }
}

/// npm reads only a string under `.`, as its parent's own version.
fn visit_nested<'a>(object: &'a Map<String, Value>, keys: &mut Vec<&'a str>, pointer: &str, found: &mut impl FnMut(NpmOverride<'a>)) {
  for (key, value) in object {
    keys.push(key);
    match value {
      Value::String(value) => {
        if let Some(npm_override) = nested_override(keys, json_pointer::child(pointer, key), value) {
          found(npm_override);
        }
      }
      Value::Object(children) if key != "." => visit_nested(children, keys, &json_pointer::child(pointer, key), found),
      _ => {}
    }
    keys.pop();
  }
}

fn flat_override<'a>(key: &'a str, value: &'a str) -> NpmOverride<'a> {
  let parsed = NpmOverrideKey::of(key);
  NpmOverride {
    name: parsed.name,
    key: Cow::Borrowed(key),
    write_pointer: None,
    is_scoped: parsed.has_range(),
    value,
  }
}

/// A `.` value overrides the dependency named by its parent's key.
fn nested_override<'a>(keys: &[&'a str], write_pointer: String, value: &'a str) -> Option<NpmOverride<'a>> {
  let named = || keys.iter().copied().filter(|key| *key != ".");
  let parsed = NpmOverrideKey::of(keys.iter().rev().find(|key| **key != ".")?);
  let is_under_a_parent = named().nth(1).is_some();
  Some(NpmOverride {
    name: parsed.name,
    key: Cow::Owned(named().join(">")),
    write_pointer: Some(write_pointer),
    is_scoped: is_under_a_parent || parsed.has_range(),
    value,
  })
}
