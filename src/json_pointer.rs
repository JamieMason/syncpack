//! JSON pointers such as `/exports/.~1utils.js`, as RFC 6901 describes.
//! Syncpack also writes the whole document as `/`.

use serde_json::{Map, Value};

/// The JSON pointer to `key` within the property at `pointer`.
pub fn child(pointer: &str, key: &str) -> String {
  format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// The keys of `pointer`, unescaped.
pub fn keys(pointer: &str) -> impl Iterator<Item = String> + '_ {
  pointer.split('/').skip(1).map(|key| key.replace("~1", "/").replace("~0", "~"))
}

/// Set the property at `pointer` within `target` to `value`, creating it and
/// any missing parent objects along the way. A parent which is not an object
/// is replaced by one.
pub fn set(target: &mut Value, pointer: &str, value: Value) {
  if pointer == "/" {
    *target = value;
    return;
  }
  let property = keys(pointer).fold(target, |parent, key| {
    if !parent.is_object() {
      *parent = Value::Object(Map::new());
    }
    parent
      .as_object_mut()
      .expect("just made an object")
      .entry(key)
      .or_insert(Value::Null)
  });
  *property = value;
}

/// Remove the property at `pointer` within `target`, keeping the order of the
/// properties around it.
pub fn remove(target: &mut Value, pointer: &str) {
  let mut keys: Vec<String> = keys(pointer).collect();
  let Some(key) = keys.pop() else {
    return;
  };
  let parent = keys.iter().try_fold(target, |parent, key| parent.get_mut(key));
  if let Some(Value::Object(properties)) = parent {
    properties.shift_remove(&key);
  }
}

/// `remove`, then remove each parent object which that leaves empty, up to
/// but not including the one at `kept`.
pub fn remove_with_emptied_parents(target: &mut Value, pointer: &str, kept: &str) {
  remove(target, pointer);
  let mut pointer = pointer;
  while let Some((parent, _)) = pointer.rsplit_once('/')
    && parent.len() > kept.len()
    && target.pointer(parent).and_then(Value::as_object).is_some_and(Map::is_empty)
  {
    remove(target, parent);
    pointer = parent;
  }
}
