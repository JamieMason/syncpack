//! Writing pnpm-workspace.yaml: the edits made to it are replayed as patches
//! onto the text it was read from, so that comments, blank lines and
//! indentation survive.

use {
  super::{
    parse_as_pnpm,
    placeholders::edit_with_placeholders_set_aside,
    plain_keys::edit_with_keys_written_plainly,
    shared::{Sharing, add_entry},
  },
  crate::disk::{DetectedFormatting, DiskIo, DiskIoError, PendingYamlOp, YamlFile, normalise_newlines, without_byte_order_mark},
  yaml_serde::Value as YamlValue,
};

/// Render a `YamlFile` to bytes for writing, keeping any byte order mark.
/// Without original text or patches `contents` is serialised fresh, otherwise
/// the patches are replayed onto the original text so its formatting survives.
/// Text which cannot be patched or does not read back as `contents` is an error.
pub fn render_yaml_bytes(file: &YamlFile) -> Result<Vec<u8>, DiskIoError> {
  render_body(file)
    .and_then(|rendered| refuse_unless_it_reads_back(rendered, &file.contents))
    .map(String::into_bytes)
}

fn render_body(file: &YamlFile) -> Result<String, DiskIoError> {
  let (byte_order_mark, body) = without_byte_order_mark(&file.raw);
  let rendered_body = match body.is_empty() || file.patches.is_empty() {
    true => serialise_fresh(&file.contents),
    false => apply_patches(file, body),
  };
  rendered_body.map(|text| format!("{byte_order_mark}{}", normalise_newlines(&text, &file.formatting.newline)))
}

fn serialise_fresh(contents: &YamlValue) -> Result<String, DiskIoError> {
  yaml_serde::to_string(contents).map_err(DiskIoError::YamlSerialize)
}

/// yamlpatch parses the text as written, which for some files only reads with
/// its placeholders set aside.
fn apply_patches(file: &YamlFile, body: &str) -> Result<String, DiskIoError> {
  match file.placeholders_set_aside {
    true => edit_with_placeholders_set_aside(body, &file.contents, |text, intended| patch(text, intended, &file.patches))
      .unwrap_or(Err(DiskIoError::YamlNotReadBack)),
    false => patch(body, &file.contents, &file.patches),
  }
}

fn patch(body: &str, contents: &YamlValue, patches: &[PendingYamlOp]) -> Result<String, DiskIoError> {
  edit_with_keys_written_plainly(body, |body| patch_plain_keys(body, contents, patches))
}

fn patch_plain_keys(body: &str, contents: &YamlValue, patches: &[PendingYamlOp]) -> Result<String, DiskIoError> {
  let document = yamlpath::Document::new(body).map_err(DiskIoError::YamlPatchParse)?;
  let mut sharing = Sharing::of(&document)?;
  let document = sharing.give_own_copies(document, contents, patches)?;
  apply_to_document(contents, patches, &sharing, document)
}

fn apply_to_document(
  contents: &YamlValue,
  patches: &[PendingYamlOp],
  sharing: &Sharing,
  mut document: yamlpath::Document,
) -> Result<String, DiskIoError> {
  for op in patches {
    // yamlpatch cannot add to a document with no node.
    if matches!(op, PendingYamlOp::Add { .. }) && has_no_content(document.source()) {
      return append_fresh(document.source(), contents);
    }
    if sharing.covers(&document, op) {
      continue;
    }
    document = match op {
      PendingYamlOp::Add { segments, key, value } if !sharing.is_none() => add_entry(&document, segments, key, value)?,
      _ => apply_pending_op(document, op).map_err(DiskIoError::YamlPatchApply)?,
    };
  }
  let document = sharing.restate_merged(document, contents)?;
  Ok(document.source().to_string())
}

fn append_fresh(text: &str, contents: &YamlValue) -> Result<String, DiskIoError> {
  serialise_fresh(contents).map(|fresh| format!("{}{fresh}", ending_in_newline(text)))
}

/// True when every line is blank, a comment, a `---` document start or a `%`
/// directive. A `...` document end or a `null` scalar is content.
fn has_no_content(text: &str) -> bool {
  text
    .lines()
    .map(str::trim)
    .all(|line| line.is_empty() || line.starts_with('#') || line.starts_with('%') || line == "---")
}

fn ending_in_newline(text: &str) -> String {
  match text.ends_with('\n') {
    true => text.to_string(),
    false => format!("{text}\n"),
  }
}

fn refuse_unless_it_reads_back(rendered: String, contents: &YamlValue) -> Result<String, DiskIoError> {
  match parse_as_pnpm(&rendered) {
    Ok((read_back, _)) if holds_the_same(&read_back, contents) => Ok(rendered),
    _ => Err(DiskIoError::YamlNotReadBack),
  }
}

/// A document with no content reads as null, which holds the same as an empty mapping.
fn holds_the_same(read_back: &YamlValue, contents: &YamlValue) -> bool {
  read_back == contents || (is_empty_document(read_back) && is_empty_document(contents))
}

fn is_empty_document(value: &YamlValue) -> bool {
  match value {
    YamlValue::Null => true,
    YamlValue::Mapping(mapping) => mapping.is_empty(),
    _ => false,
  }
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
    Some(feature) => match span_to_overwrite(&document, &route, &feature, value) {
      Some(value_span) => yaml_serde::to_string(value)
        .map_err(yamlpatch::Error::from)
        .and_then(|replacement| {
          let mut source = document.source().to_string();
          source.replace_range(value_span, replacement.trim_end());
          yamlpath::Document::new(source).map_err(yamlpatch::Error::from)
        }),
      None => apply_patch(&document, route, yamlpatch::Op::Replace(value.clone())),
    },
    None => apply_patch(&document, route, yamlpatch::Op::Replace(value.clone())),
  }
}

/// A block mapping or list cannot fill a scalar's span, and yamlpatch's mapping output does not read back inside a flow mapping.
fn span_to_overwrite(
  document: &yamlpath::Document,
  route: &yamlpath::Route<'static>,
  feature: &yamlpath::Feature,
  value: &YamlValue,
) -> Option<std::ops::Range<usize>> {
  let alias_span = alias_span_at(document, route);
  match value {
    YamlValue::Mapping(mapping) if mapping.is_empty() && alias_span.is_none() => flow_mapping_span(document, feature),
    YamlValue::Mapping(_) | YamlValue::Sequence(_) => None,
    _ => Some(alias_span.unwrap_or(feature.location.byte_span.0..feature.location.byte_span.1)),
  }
}

/// The span from the `{` of a flow mapping feature, keeping any tag or anchor written before it.
pub(super) fn flow_mapping_span(document: &yamlpath::Document, feature: &yamlpath::Feature) -> Option<std::ops::Range<usize>> {
  // Read from the source text because yamlpath's `Feature::kind` panics on a tagged node.
  let (start, end) = feature.location.byte_span;
  let text = &document.source()[start..end];
  let value = std::iter::successors(Some(text.trim_start()), |rest| {
    rest
      .starts_with(['!', '&'])
      .then(|| rest.find(char::is_whitespace).map_or("", |at| rest[at..].trim_start()))
  })
  .last()
  .unwrap_or(text);
  value.starts_with('{').then(|| end - value.len()..end)
}

/// The span of the `*alias` token written as the value at `route`, which `query_exact` would follow to its anchor.
pub(super) fn alias_span_at(document: &yamlpath::Document, route: &yamlpath::Route<'static>) -> Option<std::ops::Range<usize>> {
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
pub(super) fn route_in(document: &yamlpath::Document, segments: &[String]) -> yamlpath::Route<'static> {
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

/// `indent_override` only takes effect when `file.raw` is empty.
pub fn write_rendered_yaml_file<D: DiskIo>(
  file: &mut YamlFile,
  io: &D,
  indent_override: Option<&str>,
  bytes: &[u8],
) -> Result<(), DiskIoError> {
  apply_indent_override(file, indent_override);
  io.write_bytes(&file.filepath, bytes).map(|()| {
    file.dirty = false;
    file.patches.clear();
  })
}

fn apply_indent_override(file: &mut YamlFile, indent_override: Option<&str>) {
  if let (true, Some(indent)) = (file.raw.is_empty(), indent_override) {
    file.formatting = DetectedFormatting {
      indent: indent.to_string(),
      newline: file.formatting.newline.clone(),
    };
  }
}
