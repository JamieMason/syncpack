//! Writing pnpm-workspace.yaml: the edits made to it are replayed as patches
//! onto the text it was read from, so that comments, blank lines and
//! indentation survive.

use {
  super::{PendingYamlOp, YamlFile},
  crate::disk::{DetectedFormatting, DiskIo, DiskIoError, normalise_newlines},
  yaml_serde::Value as YamlValue,
};

/// Render a `YamlFile` to bytes for writing.
///
/// Two paths:
///
/// - **Empty `raw` (auto-created file) OR no patches recorded**: serialize `contents` fresh via `yaml_serde::to_string`. Nothing exists to
///   preserve.
/// - **Non-empty `raw` AND patches recorded**: build a `yamlpath::Document` from the original text, replay each `PendingYamlOp` as a
///   `yamlpatch::Patch`, and return the resulting `.source()` text. Comments, blank lines, key order, and indent are preserved.
///
/// Patches apply one at a time against the previous result. A `Remove`
/// whose route no longer resolves is skipped, because `yamlpath` collapses
/// block parents which a removal leaves dangling. Flow parents
/// (`catalog: {}`) are not collapsed, so their prune patch still applies.
///
/// Every other error from the format-preserving path surfaces as
/// `DiskIoError::YamlPatch{Parse,Apply}` so callers refuse the write
/// instead of silently degrading.
pub fn render_yaml_bytes(file: &YamlFile) -> Result<Vec<u8>, DiskIoError> {
  if file.raw.is_empty() || file.patches.is_empty() {
    return yaml_serde::to_string(&file.contents)
      .map_err(DiskIoError::YamlSerialize)
      .map(|yaml| normalise_newlines(&yaml, &file.formatting.newline).into_bytes());
  }
  let mut document = yamlpath::Document::new(file.raw.clone()).map_err(DiskIoError::YamlPatchParse)?;
  for patch in file.patches.iter().map(pending_op_to_patch) {
    match yamlpatch::apply_yaml_patches(&document, std::slice::from_ref(&patch)) {
      Ok(patched) => document = patched,
      // Parent already pruned by the child's removal; nothing left to do.
      Err(yamlpatch::Error::Query(_)) if matches!(patch.operation, yamlpatch::Op::Remove) => {}
      Err(err) => return Err(DiskIoError::YamlPatchApply(err)),
    }
  }
  Ok(normalise_newlines(document.source(), &file.formatting.newline).into_bytes())
}

/// Convert a syncpack-side `PendingYamlOp` into a `yamlpatch::Patch`
/// using owned segment strings (so the resulting `Patch` does not
/// borrow from the source `PendingYamlOp`).
pub(in crate::disk) fn pending_op_to_patch(op: &PendingYamlOp) -> yamlpatch::Patch<'static> {
  match op {
    PendingYamlOp::Replace { segments, value } => yamlpatch::Patch {
      route: route_from_segments(segments),
      operation: yamlpatch::Op::Replace(value.clone()),
    },
    PendingYamlOp::Add { segments, key, value } => yamlpatch::Patch {
      route: route_from_segments(segments),
      operation: yamlpatch::Op::Add {
        key: yaml_quote_key(key),
        value: value.clone(),
      },
    },
    PendingYamlOp::Remove { segments } => yamlpatch::Patch {
      route: route_from_segments(segments),
      operation: yamlpatch::Op::Remove,
    },
  }
}

pub(in crate::disk) fn route_from_segments(segments: &[String]) -> yamlpath::Route<'static> {
  let components: Vec<yamlpath::Component<'static>> = segments.iter().cloned().map(yamlpath::Component::from).collect();
  yamlpath::Route::from(components)
}

/// Render a string as a YAML mapping key, adding quotes when the key
/// starts with a reserved indicator (`@`, `` ` ``) or contains
/// syntactically significant punctuation. yamlpatch's `Op::Add`
/// inserts the key verbatim into the output text, so any quoting must
/// be baked into the string we hand it. Defers to `yaml_serde` for the
/// quote decision so we match standard scalar emission rules.
pub(in crate::disk) fn yaml_quote_key(key: &str) -> String {
  let value = YamlValue::String(key.to_string());
  let serialised = yaml_serde::to_string(&value).expect("string serialisation cannot fail");
  serialised.trim_end().to_string()
}

/// Persist a YAML file when dirty. Returns `Ok(true)` on actual write,
/// `Ok(false)` when no-op. Resets `dirty = false` post-write.
///
/// `indent_override` only takes effect when `file.raw` is empty — i.e.
/// when the file is being serialised fresh because there's no original
/// text to preserve. For existing files the on-disk indent is kept by
/// `yamlpatch`.
pub fn write_yaml_file<D: DiskIo>(file: &mut YamlFile, io: &D, indent_override: Option<&str>) -> Result<bool, DiskIoError> {
  if !file.dirty {
    return Ok(false);
  }
  if file.raw.is_empty() {
    let effective_formatting = match indent_override {
      Some(indent) => DetectedFormatting {
        indent: indent.to_string(),
        newline: file.formatting.newline.clone(),
      },
      None => file.formatting.clone(),
    };
    file.formatting = effective_formatting;
  }
  io.write_yaml_file(file)?;
  file.dirty = false;
  file.patches.clear();
  Ok(true)
}
