//! Entries which a YAML file writes once and reads in more than one place,
//! through an alias or a merge key. Each place is left with the value it is
//! meant to have, and goes on sharing where every place means the same.

use {
  super::{alias_span_at, flow_mapping_span, parse_as_written, parse_contents, route_in, yaml_quote_key},
  crate::disk::{DiskIoError, PendingYamlOp},
  yaml_serde::{Mapping, Value as YamlValue},
};

const MERGE_KEY: &str = "<<";

/// The keys from the top of a document to one of its mapping entries
type Path = Vec<String>;

/// Where a document reads what is written elsewhere in it
pub struct Sharing {
  /// The entries written as `*name`, merge keys included, which still read
  /// what they name
  aliases: Vec<Path>,
  /// Every other entry, any of which may be what an alias names
  written: Vec<Path>,
  has_merge_keys: bool,
}

impl Sharing {
  pub fn of(document: &yamlpath::Document) -> Result<Self, DiskIoError> {
    let mut found = Self {
      aliases: Vec::new(),
      written: Vec::new(),
      has_merge_keys: false,
    };
    // Nothing is shared without an anchor or a merge key, and looking is slow
    if !document.source().contains('&') && !document.source().contains(MERGE_KEY) {
      return Ok(found);
    }
    found.walk(document, &parse_as_written(document.source()).map_err(DiskIoError::YamlParse)?, &[]);
    Ok(found)
  }

  fn walk(&mut self, document: &yamlpath::Document, value: &YamlValue, path: &[String]) {
    for (key, value) in entries(value) {
      let entry = child(path, key);
      self.has_merge_keys |= key == MERGE_KEY;
      if alias_span_at(document, &route_in(document, &entry)).is_none() {
        self.written.push(entry.clone());
        self.walk(document, value, &entry);
      } else {
        self.aliases.push(entry);
      }
    }
  }

  pub fn is_none(&self) -> bool {
    self.aliases.is_empty() && !self.has_merge_keys
  }

  /// Is `op` left to other steps? What goes through an alias is written by the
  /// patch to what it names, or by its own copy, and what a merge key brings
  /// has no text to patch.
  pub fn covers(&self, document: &yamlpath::Document, op: &PendingYamlOp) -> bool {
    if self.is_none() {
      return false;
    }
    let (changed, patched) = match op {
      PendingYamlOp::Replace { segments, .. } | PendingYamlOp::Remove { segments } => (segments.clone(), segments),
      PendingYamlOp::Add { segments, key, .. } => (child(segments, key), segments),
    };
    let goes_through_an_alias = self.aliases.iter().any(|alias| changed.starts_with(alias));
    goes_through_an_alias || !(patched.is_empty() || is_written(document, patched))
  }

  /// Write out what each alias reads now, where it is to stop reading what it
  /// names: the two are to differ, or the named entry is to go. The patches
  /// then apply to the copy as to any other entry.
  pub fn give_own_copies(
    &mut self,
    mut document: yamlpath::Document,
    intended: &YamlValue,
    patches: &[PendingYamlOp],
  ) -> Result<yamlpath::Document, DiskIoError> {
    let original = parse_contents(document.source()).map_err(DiskIoError::YamlParse)?;
    let parting: Vec<(Path, YamlValue)> = self
      .aliases
      .iter()
      .filter_map(|alias| {
        let named = self.named_by(&document, alias);
        // A block which is emptied and filled again loses its anchor too
        let named_goes = named.is_some_and(|named| lookup(intended, named).is_none() || is_removed(named, patches));
        // What a merge key brings is restated afterwards, entry by entry.
        let differs = !is_merge_key(alias)
          && match named {
            Some(named) => lookup(intended, named) != lookup(intended, alias),
            None => lookup(&original, alias) != lookup(intended, alias),
          };
        let read_now = lookup(&original, named.map_or(alias, |named| named));
        (named_goes || differs).then(|| read_now.map(|value| (alias.clone(), value.clone())))?
      })
      .collect();
    for (alias, value) in parting {
      document = write_copy(document, &alias, &value)?;
      self.aliases.retain(|kept| *kept != alias);
    }
    Ok(document)
  }

  /// The entry whose value the alias at `alias` reads, which yamlpath follows
  /// an alias to
  fn named_by(&self, document: &yamlpath::Document, alias: &[String]) -> Option<&Path> {
    let span_of = |path: &[String]| {
      let found = document.query_exact(&route_in(document, path)).ok().flatten();
      found.map(|feature| feature.location.byte_span)
    };
    let named = span_of(alias)?;
    self.written.iter().find(|path| span_of(path) == Some(named))
  }

  /// Where merge keys leave `document` reading other than `intended`, write
  /// the entry out beside them.
  pub fn restate_merged(&self, mut document: yamlpath::Document, intended: &YamlValue) -> Result<yamlpath::Document, DiskIoError> {
    if !self.has_merge_keys {
      return Ok(document);
    }
    // Writing what one merge key brought changes what another, which reads it,
    // brings in turn, so go round once for each link such a chain can have.
    for _ in 0..=self.written.len() {
      let current = parse_contents(document.source()).map_err(DiskIoError::YamlParse)?;
      if current == *intended {
        break;
      }
      document = restate(document, &[], &current, intended)?;
    }
    Ok(document)
  }
}

/// Make the mapping at `path`, which reads as `current`, read as `intended`.
fn restate(
  mut document: yamlpath::Document,
  path: &[String],
  current: &YamlValue,
  intended: &YamlValue,
) -> Result<yamlpath::Document, DiskIoError> {
  // A merge key which brings what is no longer wanted has to go, and all else
  // it brought be written out before it does.
  let drops_the_merge_key = is_written(&document, &child(path, MERGE_KEY)) && entries(current).any(|(key, _)| intended.get(key).is_none());
  for (key, wanted) in entries(intended) {
    let entry = child(path, key);
    let found = current.get(key);
    if found == Some(wanted) && !(drops_the_merge_key && !is_written(&document, &entry)) {
      continue;
    }
    document = if !is_written(&document, &entry) {
      add_entry(&document, path, key, wanted)?
    } else {
      match found {
        Some(found) if found.is_mapping() && wanted.is_mapping() => restate(document, &entry, found, wanted)?,
        _ => document,
      }
    };
  }
  if drops_the_merge_key {
    document = remove_entry(document, &child(path, MERGE_KEY))?;
  }
  Ok(document)
}

/// Add `key` to the mapping at `path`, keeping what it shares. yamlpatch writes
/// a flow mapping afresh, which drops its anchors.
pub fn add_entry(document: &yamlpath::Document, path: &[String], key: &str, value: &YamlValue) -> Result<yamlpath::Document, DiskIoError> {
  let route = route_in(document, path);
  let mapping = document.query_exact(&route).ok().flatten();
  if let Some(span) = mapping.and_then(|feature| flow_mapping_span(document, &feature)) {
    return add_to_flow_mapping(document, span, key, value);
  }
  let add = yamlpatch::Op::Add {
    key: yaml_quote_key(key),
    value: value.clone(),
  };
  apply(document, route, add)
}

fn add_to_flow_mapping(
  document: &yamlpath::Document,
  span: std::ops::Range<usize>,
  key: &str,
  value: &YamlValue,
) -> Result<yamlpath::Document, DiskIoError> {
  let value = match value {
    YamlValue::Mapping(mapping) => in_flow_style(mapping)?,
    scalar => yaml_serde::to_string(scalar)
      .map_err(DiskIoError::YamlSerialize)?
      .trim_end()
      .to_string(),
  };
  let mut source = document.source().to_string();
  let closing_brace = span.start + source[span].rfind('}').unwrap_or_default();
  let entries_end = source[..closing_brace].trim_end().len();
  let separator = if source[..entries_end].ends_with(['{', ',']) { "" } else { ", " };
  source.insert_str(entries_end, &format!("{separator}{}: {value}", yaml_quote_key(key)));
  parsed(source)
}

fn remove_entry(document: yamlpath::Document, path: &[String]) -> Result<yamlpath::Document, DiskIoError> {
  let route = route_in(&document, path);
  // yamlpatch removes what an alias names, so an entry written as one is cut here
  let Some(token) = alias_span_at(&document, &route) else {
    return apply(&document, route, yamlpatch::Op::Remove);
  };
  let key = document.query_key_only(&route).map_err(DiskIoError::YamlPatchParse)?;
  let mut source = document.source().to_string();
  source.replace_range(entry_text(&source, key.location.byte_span.0, token.end), "");
  parsed(source)
}

/// The text to cut to drop the entry written from `start` to `end`: its line,
/// or in a flow mapping itself and the comma beside it.
fn entry_text(source: &str, start: usize, end: usize) -> std::ops::Range<usize> {
  let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
  if !source[line_start..start].contains('{') {
    let line_end = source[end..].find('\n').map_or(source.len(), |at| end + at + 1);
    return line_start..line_end;
  }
  let after = &source[end..];
  if let Some(rest) = after.trim_start().strip_prefix(',') {
    start..source.len() - rest.trim_start().len()
  } else {
    let before = source[..start].trim_end();
    before.strip_suffix(',').map_or(start, str::len)..end
  }
}

fn parsed(source: String) -> Result<yamlpath::Document, DiskIoError> {
  yamlpath::Document::new(source).map_err(|error| DiskIoError::YamlPatchApply(error.into()))
}

fn apply(
  document: &yamlpath::Document,
  route: yamlpath::Route<'static>,
  operation: yamlpatch::Op<'static>,
) -> Result<yamlpath::Document, DiskIoError> {
  yamlpatch::apply_yaml_patches(document, &[yamlpatch::Patch { route, operation }]).map_err(DiskIoError::YamlPatchApply)
}

/// Replace the `*name` written at `alias` with `value`.
fn write_copy(document: yamlpath::Document, alias: &[String], value: &YamlValue) -> Result<yamlpath::Document, DiskIoError> {
  let Some(token) = alias_span_at(&document, &route_in(&document, alias)) else {
    return Ok(document);
  };
  let text = yaml_serde::to_string(value).map_err(DiskIoError::YamlSerialize)?;
  let mut source = document.source().to_string();
  let line_start = source[..token.start].rfind('\n').map_or(0, |at| at + 1);
  let line = &source[line_start..token.start];
  let is_in_a_flow_collection = line.contains(['{', '[']);
  match value {
    // A block copy goes on the lines below the key, indented under it
    YamlValue::Mapping(mapping) if !mapping.is_empty() && !is_in_a_flow_collection => {
      let indent = " ".repeat(line.len() - line.trim_start().len() + 2);
      let block: String = text.lines().map(|line| format!("\n{indent}{line}")).collect();
      let after_colon = source[..token.start].trim_end().len();
      source.replace_range(after_colon..token.end, &block);
    }
    YamlValue::Mapping(mapping) => source.replace_range(token, &in_flow_style(mapping)?),
    _ => source.replace_range(token, text.trim_end()),
  }
  parsed(source)
}

fn in_flow_style(mapping: &Mapping) -> Result<String, DiskIoError> {
  let scalar = |value: &YamlValue| yaml_serde::to_string(value).map(|text| text.trim_end().to_string());
  let written: Result<Vec<String>, _> = mapping
    .iter()
    .map(|(key, value)| Ok(format!("{}: {}", scalar(key)?, scalar(value)?)))
    .collect();
  written
    .map(|entries| format!("{{{}}}", entries.join(", ")))
    .map_err(DiskIoError::YamlSerialize)
}

fn is_written(document: &yamlpath::Document, path: &[String]) -> bool {
  document.query_key_only(&route_in(document, path)).is_ok()
}

fn is_removed(path: &[String], patches: &[PendingYamlOp]) -> bool {
  patches
    .iter()
    .any(|patch| matches!(patch, PendingYamlOp::Remove { segments } if path.starts_with(segments)))
}

fn is_merge_key(path: &[String]) -> bool {
  path.last().is_some_and(|key| key == MERGE_KEY)
}

/// The entries of a mapping which have string keys
fn entries(value: &YamlValue) -> impl Iterator<Item = (&str, &YamlValue)> {
  value
    .as_mapping()
    .into_iter()
    .flat_map(|mapping| mapping.iter())
    .filter_map(|(key, value)| key.as_str().map(|key| (key, value)))
}

fn lookup<'a>(value: &'a YamlValue, path: &[String]) -> Option<&'a YamlValue> {
  path.iter().try_fold(value, |value, key| value.get(key.as_str()))
}

fn child(path: &[String], key: &str) -> Path {
  path.iter().cloned().chain([key.to_string()]).collect()
}
