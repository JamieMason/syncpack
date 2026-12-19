use {
  crate::json_pointer,
  yaml_serde::{Mapping, Value as YamlValue},
};

/// The key a top-level section keeps its packages or rules under when it is
/// written in pnpm's nested form, beside settings such as `mode` or `unused`
fn nested_key(section: &str) -> Option<&'static str> {
  match section {
    "catalog" => Some("entries"),
    "overrides" | "permissions" | "patchedDependencies" => Some("rules"),
    _ => None,
  }
}

/// The pointer to the section whose packages or rules are at `pointer`, which is
/// one level down when the section is written in its nested form
pub fn section_pointer(pointer: &str) -> &str {
  match pointer.strip_prefix('/').and_then(|keys| keys.split_once('/')) {
    Some((section, key)) if nested_key(section) == Some(key) => &pointer[..=section.len()],
    _ => pointer,
  }
}

/// The nested key of `section` when its `value` is written in the nested form
fn nested_key_in_use(section: &str, value: &YamlValue) -> Option<&'static str> {
  nested_key(section).filter(|key| value.get(key).is_some_and(YamlValue::is_mapping))
}

/// Is the top-level `section`, whose value is `value`, written in its nested form?
pub fn is_nested(section: &str, value: &YamlValue) -> bool {
  nested_key_in_use(section, value).is_some()
}

/// The packages or rules of the top-level `section` whose value is `value`
pub fn package_map<'a>(section: &str, value: &'a YamlValue) -> Option<&'a Mapping> {
  nested_key_in_use(section, value)
    .map_or(Some(value), |key| value.get(key))
    .and_then(YamlValue::as_mapping)
}

/// The route from the document root to the packages of the block at
/// `segments`, which is one level down for a section in its nested form
pub fn package_map_segments(contents: &YamlValue, segments: &[String]) -> Vec<String> {
  match segments {
    [section] => contents
      .get(section.as_str())
      .and_then(|value| nested_key_in_use(section, value))
      .map_or_else(|| segments.to_vec(), |key| vec![section.clone(), key.to_string()]),
    _ => segments.to_vec(),
  }
}

/// `package_map_segments` for a JSON pointer
pub fn package_map_pointer(contents: &YamlValue, pointer: &str) -> String {
  let segments: Vec<String> = json_pointer::keys(pointer).collect();
  match package_map_segments(contents, &segments) {
    located if located == segments => pointer.to_string(),
    located => located.iter().fold(String::new(), |parent, key| json_pointer::child(&parent, key)),
  }
}

/// Is `segments` the route to the packages of a section in its nested form,
/// which pnpm needs kept as a mapping even when it is empty?
pub fn is_nested_package_map(contents: &YamlValue, segments: &[String]) -> bool {
  match segments {
    [section, key] => contents
      .get(section.as_str())
      .and_then(|value| nested_key_in_use(section, value))
      .is_some_and(|nested| nested == key),
    _ => false,
  }
}
