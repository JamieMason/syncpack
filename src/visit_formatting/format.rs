#[cfg(test)]
#[path = "format_test.rs"]
mod format_test;

use {
  crate::rcfile::Rcfile,
  serde_json::{self, Map, Value},
  std::{cmp::Ordering, collections::HashSet},
};

/// Use a shorthand format for the bugs URL when it is the only property, so
/// that nothing else (such as `email`) is lost
pub fn get_formatted_bugs(contents: &Value) -> Option<Value> {
  contents
    .get("bugs")
    .and_then(Value::as_object)
    .filter(|bugs| bugs.len() == 1)
    .and_then(|bugs| bugs.get("url"))
    .cloned()
}

/// Use a shorthand format for the repository URL when possible
pub fn get_formatted_repository(contents: &Value) -> Option<Value> {
  if contents.pointer("/repository/directory").is_some() {
    return None;
  }
  contents.pointer("/repository/url").and_then(|url| {
    if let Value::String(url) = url {
      // strip everything up to and including the last "github.com/"
      let shorthand = url.rfind("github.com/").map(|i| &url[i + "github.com/".len()..]).unwrap_or(url);
      Some(Value::String(shorthand.to_string()))
    } else {
      None
    }
  })
}

/// Get sorted conditional exports and conditional exports subpaths
pub fn get_sorted_exports(rcfile: &Rcfile, contents: &Value) -> Option<Value> {
  /// Recursively visit and sort nested objects of the exports object
  fn sort_nested_objects(sort_exports: &Vec<String>, value: &mut Value) {
    if let Value::Object(obj) = value {
      sort_keys_with_priority(sort_exports, false, obj);
      // Ensure that the key "default", if present, is always last.
      if let Some(default) = obj.shift_remove("default") {
        obj.insert("default".to_string(), default);
      }
      for next_value in obj.values_mut() {
        sort_nested_objects(sort_exports, next_value);
      }
    }
  }
  if let Some(exports) = contents.pointer("/exports") {
    let mut sorted_exports = exports.clone();
    sort_nested_objects(&rcfile.sort_exports, &mut sorted_exports);
    if !is_identical(exports, &sorted_exports) {
      return Some(sorted_exports);
    }
  }
  None
}

/// Get a sorted version of the given property from package.json
pub fn get_sorted_az(key: &str, contents: &Value) -> Option<Value> {
  if let Some(value) = contents.pointer(format!("/{key}").as_str()) {
    let mut sorted = value.clone();
    sort_alphabetically(&mut sorted);
    if !is_identical(value, &sorted) {
      return Some(sorted);
    }
  }
  None
}

/// Get a new package.json with its keys sorted to match the rcfile
pub fn get_sorted_first(rcfile: &Rcfile, contents: &Value) -> Option<Value> {
  if let Value::Object(value) = contents {
    let mut sorted = value.clone();
    sort_keys_with_priority(&rcfile.sort_first, rcfile.sort_packages, &mut sorted);
    if !has_same_key_order(value, &sorted) {
      return Some(serde_json::Value::Object(sorted));
    }
  }
  None
}

/// Do both of these objects have the same order keys?
fn has_same_key_order(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
  let a_keys = a.keys().collect::<Vec<_>>();
  let b_keys = b.keys().collect::<Vec<_>>();
  a_keys == b_keys
}

/// Are these two values identical including their order?
#[allow(clippy::cmp_owned)]
fn is_identical(a: &Value, b: &Value) -> bool {
  // @TODO: serde_json with feature = "preserve_order" ignores order when compared
  a.to_string() == b.to_string()
}

/// Sort the keys in a JSON object, with the given keys first
///
/// # Parameters
///
/// * `order`: The keys to sort first, in order.
/// * `obj`: The JSON object to sort.
/// * `sort_remaining_keys`: Whether to sort the remaining keys alphabetically.
fn sort_keys_with_priority(order: &[String], sort_remaining_keys: bool, obj: &mut Map<String, Value>) {
  let order_set: HashSet<_> = order.iter().collect();
  let mut sorted_obj: Map<String, Value> = Map::new();
  let mut remaining_keys: Vec<_> = obj.keys().filter(|k| !order_set.contains(*k)).cloned().collect();

  if sort_remaining_keys {
    let collator = get_locale_collator();
    remaining_keys.sort_by(|a, b| collator(a, b));
  }

  for key in order {
    if let Some(val) = obj.shift_remove(key) {
      sorted_obj.insert(key.clone(), val);
    }
  }

  for key in remaining_keys {
    if let Some(val) = obj.shift_remove(&key) {
      sorted_obj.insert(key, val);
    }
  }

  *obj = sorted_obj;
}

/// Sort an array or object alphabetically by EN locale
fn sort_alphabetically(value: &mut Value) {
  let collator = get_locale_collator();
  match value {
    Value::Object(obj) => {
      let mut entries: Vec<_> = obj.clone().into_iter().collect();
      entries.sort_by(|a, b| collator(&a.0, &b.0));
      *value = Value::Object(Map::from_iter(entries));
    }
    Value::Array(arr) => {
      arr.sort_by(|a, b| {
        if let (Some(a), Some(b)) = (a.as_str(), b.as_str()) {
          collator(a, b)
        } else {
          Ordering::Equal
        }
      });
    }
    _ => {}
  }
}

/// Get a collator that mimics JavaScript's localeCompare behavior
/// Expected order: symbols (@), then numbers (1), then letters (A)
fn get_locale_collator() -> impl Fn(&str, &str) -> Ordering {
  |a: &str, b: &str| {
    // Extract the first character to determine sorting priority
    let a_first = a.chars().next().unwrap_or('\0');
    let b_first = b.chars().next().unwrap_or('\0');

    // Classify characters into three categories
    let get_priority = |c: char| -> u8 {
      if c.is_ascii_alphabetic() {
        2 // Letters last
      } else if c.is_ascii_digit() {
        1 // Numbers in middle
      } else {
        0 // Symbols first (@, etc.)
      }
    };

    let a_priority = get_priority(a_first);
    let b_priority = get_priority(b_first);

    match a_priority.cmp(&b_priority) {
      Ordering::Equal => {
        // Same category, use case-insensitive comparison
        a.to_lowercase().cmp(&b.to_lowercase())
      }
      other => other,
    }
  }
}
