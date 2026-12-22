//! Editing pnpm-workspace.yaml: adding, changing and removing the versions
//! in its catalogs and overrides.

use {
  crate::{
    catalog_name::CatalogName,
    dependency::Strategy,
    disk::yaml::{PendingYamlOp, YamlFile, is_nested_package_map, package_map_segments},
    instance::Instance,
    json_pointer,
    specifier::Specifier,
  },
  std::rc::Rc,
  yaml_serde::{Mapping, Value as YamlValue},
};

/// Insert `dep_name → specifier` under the named catalog block. Idempotent —
/// if the value already matches, no mutation occurs and `dirty` stays as it
/// was. Returns `true` when in-memory state changed.
///
/// The default catalog writes under the bare `catalog:` block; a named one
/// writes under `catalogs.{name}`. Each non-idempotent call also
/// pushes a `PendingYamlOp` describing the edit so the write path can replay
/// it via `yamlpatch` and preserve formatting.
pub fn insert_catalog_definition(file: &mut YamlFile, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  insert_into_target(file, &catalog_segments(catalog_name), dep_name, specifier)
}

/// As `insert_catalog_definition`, for a pnpm file, whose default catalog may
/// keep its packages under `entries`.
pub fn insert_pnpm_catalog_definition(file: &mut YamlFile, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let segments = package_map_segments(&file.contents, &catalog_segments(catalog_name));
  insert_into_target(file, &segments, dep_name, specifier)
}

/// The default catalog is the flat `catalog:` block; a named one nests under
/// `catalogs.<name>:`, kept whole even if it holds a `/`.
fn catalog_segments(catalog_name: &CatalogName) -> Vec<String> {
  match catalog_name {
    CatalogName::Default => vec!["catalog".to_string()],
    CatalogName::Named(name) => vec!["catalogs".to_string(), name.clone()],
  }
}

/// Insert `dep_name → specifier` into the block at `segments`, creating any missing blocks.
/// Idempotent — returns `true` only when in-memory state changed — and records
/// a `PendingYamlOp` so the write path replays the edit via `yamlpatch` and
/// preserves formatting.
pub(in crate::disk) fn insert_into_target(file: &mut YamlFile, segments: &[String], dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let next_value = YamlValue::String(specifier.get_raw().to_string());
  // Choose patch shape from PRE-mutation state; `ensure_block` mutates
  // `file.contents` below.
  let pending = build_insert_patch(file, segments, dep_name, &next_value);
  let block = ensure_block(file, segments);
  let key = key_for(block, dep_name);
  if block.get(&key) == Some(&next_value) {
    return false;
  }
  block.insert(key, next_value);
  if let Some(op) = pending {
    file.patches.push(op);
  }
  file.dirty = true;
  true
}

/// Descend `segments` from `root`, returning the mapping at that path when
/// every segment exists and is itself a mapping. `segments == []` yields
/// `root` unchanged.
pub(in crate::disk) fn descend_to_block<'a>(root: Option<&'a Mapping>, segments: &[String]) -> Option<&'a Mapping> {
  segments.iter().fold(root, |node, seg| {
    node.and_then(|m| m.get(key_for(m, seg))).and_then(|v| v.as_mapping())
  })
}

/// The key of `mapping` written as `text`, or a new string key. Keys are
/// matched by their text, as Yarn reads them, so `1`, `1.10` and `true` match.
/// When `'1'` and `1` are both present the last wins, as it does for Yarn.
fn key_for(mapping: &Mapping, text: &str) -> YamlValue {
  let as_string = YamlValue::String(text.to_string());
  let as_scalar = plain_scalar(text);
  mapping
    .keys()
    .filter(|key| **key == as_string || Some(*key) == as_scalar.as_ref())
    .last()
    .cloned()
    .unwrap_or(as_string)
}

/// `text` read as an unquoted number, boolean or null. Text with whitespace
/// could hold a comment, so is never read.
fn plain_scalar(text: &str) -> Option<YamlValue> {
  (!text.contains(char::is_whitespace))
    .then(|| yaml_serde::from_str::<YamlValue>(text).ok())
    .flatten()
    .filter(|value| matches!(value, YamlValue::Number(_) | YamlValue::Bool(_) | YamlValue::Null))
}

/// Wrap `dep_name → value` in one nested single-key mapping per `suffix`
/// segment, outermost first. `suffix == []` yields just `{ dep_name: value }`.
pub(in crate::disk) fn nest(suffix: &[String], dep_name: &str, value: &YamlValue) -> YamlValue {
  let mut leaf = Mapping::new();
  leaf.insert(YamlValue::String(dep_name.to_string()), value.clone());
  suffix.iter().rev().fold(YamlValue::Mapping(leaf), |acc, seg| {
    let mut wrapper = Mapping::new();
    wrapper.insert(YamlValue::String(seg.clone()), acc);
    YamlValue::Mapping(wrapper)
  })
}

/// Determine the `PendingYamlOp` for writing `dep_name → next_value` into the
/// block at `segments` (e.g. `["catalog"]`, `["overrides"]`, or
/// `["catalogs", name]`), based on the pre-mutation state of `file.contents`.
/// Returns `None` when the existing value already equals `next_value`.
pub(in crate::disk) fn build_insert_patch(
  file: &YamlFile,
  segments: &[String],
  dep_name: &str,
  next_value: &YamlValue,
) -> Option<PendingYamlOp> {
  let root = file.contents.as_mapping();
  let existing_block = descend_to_block(root, segments);
  let existing_value = existing_block.and_then(|b| b.get(key_for(b, dep_name)));
  if existing_value == Some(next_value) {
    return None;
  }
  if existing_value.is_some() {
    let mut path = segments.to_vec();
    path.push(dep_name.to_string());
    return Some(PendingYamlOp::Replace {
      segments: path,
      value: next_value.clone(),
    });
  }
  if existing_block.is_some() {
    return Some(PendingYamlOp::Add {
      segments: segments.to_vec(),
      key: dep_name.to_string(),
      value: next_value.clone(),
    });
  }
  // No block at `segments` yet: add the missing suffix below the deepest
  // ancestor mapping that does exist.
  let depth = (0..segments.len())
    .rev()
    .find(|&i| descend_to_block(root, &segments[..i]).is_some())
    .unwrap_or(0);
  let value = nest(&segments[depth + 1..], dep_name, next_value);
  // Any other non-mapping value makes the `Add` fail, so nothing is written over it.
  let holds_null = descend_to_block(root, &segments[..depth])
    .and_then(|parent| parent.get(key_for(parent, &segments[depth])))
    .is_some_and(YamlValue::is_null);
  Some(if holds_null {
    PendingYamlOp::Replace {
      segments: segments[..=depth].to_vec(),
      value,
    }
  } else {
    PendingYamlOp::Add {
      segments: segments[..depth].to_vec(),
      key: segments[depth].clone(),
      value,
    }
  })
}

/// Remove `dep_name` from the mapping at `segments`, pruning every ancestor
/// mapping left empty (never the root). The packages of a section in its
/// nested form are left as `{}` instead. Returns `true` when anything was
/// removed.
pub(in crate::disk) fn remove_from_block(file: &mut YamlFile, segments: &[String], dep_name: &str) -> bool {
  let root = file.contents.as_mapping();
  let Some(block) = descend_to_block(root, segments).filter(|block| block.contains_key(key_for(block, dep_name))) else {
    return false;
  };
  if block.len() == 1 && is_nested_package_map(&file.contents, segments) {
    empty_the_block(file, segments);
    return true;
  }
  let mut path = segments.to_vec();
  path.push(dep_name.to_string());
  let mut cut = path.len();
  while cut > 1 && descend_to_block(root, &path[..cut - 1]).is_some_and(|block| block.len() == 1) {
    cut -= 1;
  }
  let YamlValue::Mapping(ref mut root) = file.contents else {
    return false;
  };
  if let Some(parent) = path[..cut - 1].iter().try_fold(root, |node, seg| {
    node.get_mut(key_for(node, seg)).and_then(|value| value.as_mapping_mut())
  }) {
    parent.remove(key_for(parent, &path[cut - 1]));
  }
  file.patches.extend((cut..=path.len()).rev().map(|n| PendingYamlOp::Remove {
    segments: path[..n].to_vec(),
  }));
  file.dirty = true;
  true
}

/// Replace the mapping at `segments` with `{}`.
fn empty_the_block(file: &mut YamlFile, segments: &[String]) {
  ensure_block(file, segments).clear();
  file.patches.push(PendingYamlOp::Replace {
    segments: segments.to_vec(),
    value: YamlValue::Mapping(Mapping::new()),
  });
  file.dirty = true;
}

/// Remove a banned instance from the block at its dep type's `path`, such as
/// a catalog or pnpm `overrides`.
pub fn remove_instance_yaml(file: &mut YamlFile, instance: &Instance) {
  if let Some(segments) = versions_by_name_segments(instance) {
    remove_from_block(file, &segments, &instance.descriptor.key);
  }
}

/// Apply a consumer instance's `expected_specifier` to the block at its dep
/// type's `path`, such as a catalog or pnpm `overrides`. No-op when the
/// instance has no expected specifier.
pub fn copy_expected_specifier_yaml(file: &mut YamlFile, instance: &Instance) {
  if let Some(expected) = instance.expected_specifier.borrow().clone() {
    write_specifier_yaml(file, instance, &expected);
  }
}

/// Write `specifier` for an instance to the block at its dep type's `path`
pub fn write_specifier_yaml(file: &mut YamlFile, instance: &Instance, specifier: &Rc<Specifier>) {
  if let Some(segments) = versions_by_name_segments(instance) {
    insert_into_target(file, &segments, &instance.descriptor.key, specifier);
  }
}

/// The keys from the document root to the `name: version` block holding
/// `instance`, when its dep type has that shape.
fn versions_by_name_segments(instance: &Instance) -> Option<Vec<String>> {
  let dep_type = &instance.descriptor.dependency_type;
  matches!(dep_type.strategy, Strategy::VersionsByName).then(|| json_pointer::keys(&dep_type.path).collect())
}

/// Get-or-create the child mapping at `key`, replacing any non-mapping value
/// already there. The returned reference borrows `map`.
pub(in crate::disk) fn get_or_insert_mapping<'a>(map: &'a mut Mapping, key: &str) -> &'a mut Mapping {
  let map_key = key_for(map, key);
  if !matches!(map.get(&map_key), Some(YamlValue::Mapping(_))) {
    map.insert(map_key.clone(), YamlValue::Mapping(Mapping::new()));
  }
  let YamlValue::Mapping(block) = map.get_mut(&map_key).expect("just inserted") else {
    unreachable!();
  };
  block
}

/// Get-or-create the mapping at `segments`, creating intermediate blocks (and
/// promoting the document root) as needed.
pub(in crate::disk) fn ensure_block<'a>(file: &'a mut YamlFile, segments: &[String]) -> &'a mut Mapping {
  if !matches!(file.contents, YamlValue::Mapping(_)) {
    file.contents = YamlValue::Mapping(Mapping::new());
  }
  let YamlValue::Mapping(ref mut root) = file.contents else {
    unreachable!("just promoted to Mapping");
  };
  segments.iter().fold(root, |map, segment| get_or_insert_mapping(map, segment))
}
