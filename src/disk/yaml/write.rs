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
/// - **Non-empty `raw` AND patches recorded**: build a `yamlpath::Document` from the original text, replay each `PendingYamlOp` onto it,
///   and return the resulting `.source()` text. Comments, blank lines, key order, and indent are preserved.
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
  yamlpath::Document::new(file.raw.clone())
    .map_err(DiskIoError::YamlPatchParse)
    .and_then(|document| {
      file
        .patches
        .iter()
        .try_fold(document, apply_pending_op)
        .map_err(DiskIoError::YamlPatchApply)
    })
    .map(|document| normalise_newlines(document.source(), &file.formatting.newline).into_bytes())
}

/// Replay one `PendingYamlOp` onto `document`, returning the patched document.
fn apply_pending_op(document: yamlpath::Document, op: &PendingYamlOp) -> Result<yamlpath::Document, yamlpatch::Error> {
  match op {
    PendingYamlOp::Replace { segments, value } => {
      let route = route_in(&document, segments);
      replace_value(document, route, value)
    }
    PendingYamlOp::Add { segments, key, value } => apply_patch(
      &document,
      route_in(&document, segments),
      yamlpatch::Op::Add {
        key: yaml_quote_key(key),
        value: value.clone(),
      },
    ),
    PendingYamlOp::Remove { segments } => match apply_patch(&document, route_in(&document, segments), yamlpatch::Op::Remove) {
      // Parent already pruned by the child's removal; nothing left to do.
      Err(yamlpatch::Error::Query(_)) => Ok(document),
      result => result,
    },
  }
}

fn apply_patch(
  document: &yamlpath::Document,
  route: yamlpath::Route<'static>,
  operation: yamlpatch::Op<'static>,
) -> Result<yamlpath::Document, yamlpatch::Error> {
  yamlpatch::apply_yaml_patches(document, &[yamlpatch::Patch { route, operation }])
}

/// Overwrite only the value's own span, leaving its key and any comment untouched.
fn replace_value(
  document: yamlpath::Document,
  route: yamlpath::Route<'static>,
  value: &YamlValue,
) -> Result<yamlpath::Document, yamlpatch::Error> {
  // yamlpatch's `Op::Replace` splits the entry at its first `:`, which corrupts keys such as `zoo:prod`.
  match document.query_exact(&route)? {
    Some(feature) => {
      let value_span = alias_span_at(&document, &route).unwrap_or(feature.location.byte_span.0..feature.location.byte_span.1);
      yaml_serde::to_string(value)
        .map_err(yamlpatch::Error::from)
        .and_then(|replacement| {
          let mut source = document.source().to_string();
          source.replace_range(value_span, replacement.trim_end());
          yamlpath::Document::new(source).map_err(yamlpatch::Error::from)
        })
    }
    None => apply_patch(&document, route, yamlpatch::Op::Replace(value.clone())),
  }
}

/// The span of the `*alias` token written as the value at `route`, which `query_exact` would follow to its anchor.
fn alias_span_at(document: &yamlpath::Document, route: &yamlpath::Route<'static>) -> Option<std::ops::Range<usize>> {
  document.query_key_only(route).ok().and_then(|key| {
    let source = document.source();
    source[key.location.byte_span.1..]
      .trim_start()
      .strip_prefix(':')
      .map(str::trim_start)
      .filter(|value| value.starts_with('*'))
      .map(|value| {
        let start = source.len() - value.len();
        let length = value
          .find(|character: char| character.is_whitespace() || ",[]{}".contains(character))
          .unwrap_or(value.len());
        start..start + length
      })
  })
}

/// Build the route to `segments` as the keys are written in `document`.
fn route_in(document: &yamlpath::Document, segments: &[String]) -> yamlpath::Route<'static> {
  segments.iter().fold(yamlpath::Route::default(), |route, segment| {
    // yamlpath compares a quoted key by the raw text between its quotes, escapes included.
    let written = [
      segment.clone(),
      segment.replace('\'', "''"),
      segment.replace('\\', "\\\\").replace('"', "\\\""),
    ]
    .into_iter()
    .find(|candidate| document.query_exists(&route.with_key(candidate.clone())))
    .unwrap_or_else(|| segment.clone());
    route.with_key(written)
  })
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
