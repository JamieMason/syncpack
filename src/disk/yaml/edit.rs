//! Editing pnpm-workspace.yaml: adding, changing and removing the versions
//! in its catalogs and overrides.

use {
  super::{PendingYamlOp, YamlFile},
  crate::{catalog_name::CatalogName, dependency::Strategy, instance::Instance, specifier::Specifier},
  std::rc::Rc,
  yaml_serde::{Mapping, Value as YamlValue},
};

/// Where in a `pnpm-workspace.yaml` a dependency definition is written: a flat
/// top-level block such as `catalog:` or `overrides:`, or a named catalog
/// nested under `catalogs.<name>:`.
#[derive(Clone, Copy)]
pub(in crate::disk) enum YamlTarget<'a> {
  Block(&'a str),
  NamedCatalog(&'a str),
}

impl<'a> YamlTarget<'a> {
  /// The default catalog is the flat `catalog:` block; a named one nests
  /// under `catalogs.<name>:`.
  fn catalog(catalog_name: &'a CatalogName) -> Self {
    match catalog_name {
      CatalogName::Default => YamlTarget::Block("catalog"),
      CatalogName::Named(name) => YamlTarget::NamedCatalog(name),
    }
  }

  /// The path of mapping keys from the document root down to the block that
  /// holds the `dep_name: specifier` entries.
  fn segments(self) -> Vec<String> {
    match self {
      YamlTarget::Block(key) => vec![key.to_string()],
      YamlTarget::NamedCatalog(name) => vec!["catalogs".to_string(), name.to_string()],
    }
  }
}

/// Insert `dep_name → specifier` under the named catalog block. Idempotent —
/// if the value already matches, no mutation occurs and `dirty` stays as it
/// was. Returns `true` when in-memory state changed.
///
/// The default catalog writes under the bare `catalog:` block; a named one
/// writes under `catalogs.{name}`. Each non-idempotent call also
/// pushes a `PendingYamlOp` describing the edit so the write path can replay
/// it via `yamlpatch` and preserve formatting.
pub fn insert_catalog_definition(file: &mut YamlFile, catalog_name: &CatalogName, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  insert_into_target(file, YamlTarget::catalog(catalog_name), dep_name, specifier)
}

/// Insert `dep_name → specifier` into `target`, creating any missing blocks.
/// Idempotent — returns `true` only when in-memory state changed — and records
/// a `PendingYamlOp` so the write path replays the edit via `yamlpatch` and
/// preserves formatting.
pub(in crate::disk) fn insert_into_target(file: &mut YamlFile, target: YamlTarget, dep_name: &str, specifier: &Rc<Specifier>) -> bool {
  let next_value = YamlValue::String(specifier.get_raw().to_string());
  // Choose patch shape from PRE-mutation state; `ensure_block` mutates
  // `file.contents` below.
  let pending = build_insert_patch(file, &target.segments(), dep_name, &next_value);
  let block = ensure_block(file, target);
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

/// Remove `dep_name` from the named catalog block. If removal empties the
/// block, the block (and `catalogs` parent map when emptied of all named
/// catalogs) is also pruned. Returns `true` when anything was removed.
///
/// Each remove also pushes one or more `PendingYamlOp::Remove` entries:
/// the dep first, then any parent that became empty as a result. This
/// keeps the `yamlpatch` replay aligned with the in-memory state.
pub fn remove_catalog_definition(file: &mut YamlFile, catalog_name: &CatalogName, dep_name: &str) -> bool {
  remove_from_block(file, &YamlTarget::catalog(catalog_name).segments(), dep_name)
}

/// Remove `dep_name` from the mapping at `segments`, pruning every ancestor
/// mapping left empty (never the root). Returns `true` when anything was
/// removed.
pub(in crate::disk) fn remove_from_block(file: &mut YamlFile, segments: &[String], dep_name: &str) -> bool {
  let root = file.contents.as_mapping();
  if !descend_to_block(root, segments).is_some_and(|block| block.contains_key(key_for(block, dep_name))) {
    return false;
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

/// Remove a banned instance from the yaml: catalog instances from their
/// catalog block, `versionsByName` instances (pnpm `overrides`) from the block
/// at the dep type's `path`.
pub fn remove_instance_yaml(file: &mut YamlFile, instance: &Instance) {
  let dep_name = &instance.descriptor.key;
  let dep_type = &instance.descriptor.dependency_type;
  if let Some(catalog_name) = instance.catalog_name() {
    remove_catalog_definition(file, catalog_name, dep_name);
  } else if matches!(dep_type.strategy, Strategy::VersionsByName) {
    let segments: Vec<String> = dep_type.path.trim_start_matches('/').split('/').map(str::to_string).collect();
    remove_from_block(file, &segments, dep_name);
  }
}

/// Apply a consumer instance's `expected_specifier` to the yaml. Catalog
/// instances route through the catalog-definition path; non-catalog
/// `PnpmWorkspace` instances (pnpm `overrides`, which use the
/// `versionsByName` strategy) write into the top-level block named by the
/// dep type's `path` (e.g. `overrides`). No-op when the instance has no
/// expected specifier.
pub fn copy_expected_specifier_yaml(file: &mut YamlFile, instance: &Instance) {
  let Some(expected) = instance.expected_specifier.borrow().clone() else {
    return;
  };
  let dep_name = instance.descriptor.key.clone();
  if let Some(catalog_name) = instance.catalog_name() {
    insert_catalog_definition(file, catalog_name, &dep_name, &expected);
    return;
  }
  // `overrides` is a flat `name: version` block — the same shape as the
  // default `catalog:` block. `path` is its JSON pointer, e.g. `/overrides`.
  if matches!(instance.descriptor.dependency_type.strategy, Strategy::VersionsByName) {
    let block_key = instance.descriptor.dependency_type.path.trim_start_matches('/');
    insert_into_target(file, YamlTarget::Block(block_key), &dep_name, &expected);
  }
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

/// Get-or-create a flat top-level block named `key` as a mapping, promoting
/// the document root if it was not already a mapping. Shared by the default
/// `catalog:` block and pnpm `overrides:`.
pub(in crate::disk) fn ensure_yaml_block<'a>(file: &'a mut YamlFile, key: &str) -> &'a mut Mapping {
  if !matches!(file.contents, YamlValue::Mapping(_)) {
    file.contents = YamlValue::Mapping(Mapping::new());
  }
  let YamlValue::Mapping(ref mut root) = file.contents else {
    unreachable!("just promoted to Mapping");
  };
  get_or_insert_mapping(root, key)
}

/// Get-or-create the mapping that holds a target's `dep_name: specifier`
/// entries, creating intermediate blocks (and promoting the document root)
/// as needed.
pub(in crate::disk) fn ensure_block<'a>(file: &'a mut YamlFile, target: YamlTarget) -> &'a mut Mapping {
  match target {
    YamlTarget::Block(key) => ensure_yaml_block(file, key),
    YamlTarget::NamedCatalog(name) => get_or_insert_mapping(ensure_yaml_block(file, "catalogs"), name),
  }
}
