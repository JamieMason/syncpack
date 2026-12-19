use {
  std::{collections::HashSet, ops::Range},
  yaml_serde::{Mapping, Value as YamlValue, value::TaggedValue},
};

/// Text which parses only once its `${...}` placeholders are set aside, such
/// as `{react: ${VERSION}}`, read with them put back, as pnpm reads it
pub(in crate::disk) fn parse_with_placeholders_set_aside(text: &str) -> Option<YamlValue> {
  Placeholders::find(text).and_then(|placeholders| {
    yaml_serde::from_str::<YamlValue>(&placeholders.set_aside())
      .ok()
      .and_then(|value| placeholders.put_back(value))
  })
}

/// `edit` applied to `text` while its placeholders are set aside, which are
/// then put back. `intended` is given to it with the same ones set aside.
/// `None` when they cannot be.
pub(super) fn edit_with_placeholders_set_aside<E>(
  text: &str,
  intended: &YamlValue,
  edit: impl FnOnce(&str, &YamlValue) -> Result<String, E>,
) -> Option<Result<String, E>> {
  let placeholders = Placeholders::find(text)?;
  match edit(&placeholders.set_aside(), &placeholders.set_aside_in(intended.clone())) {
    Ok(edited) => placeholders.put_back_in_text(&edited).map(Ok),
    Err(error) => Some(Err(error)),
  }
}

/// The unescaped, single line `${...}` placeholders of a yaml text, and a
/// prefix for the sentinels which stand in for them, found nowhere in the text
struct Placeholders<'a> {
  text: &'a str,
  prefix: String,
  ranges: Vec<Range<usize>>,
}

impl<'a> Placeholders<'a> {
  fn find(text: &'a str) -> Option<Self> {
    let ranges = placeholder_ranges(text);
    // A quote or backslash in a placeholder would need the quoting of its scalar undone
    let restorable = ranges.iter().all(|range| !text[range.clone()].contains(['\'', '"', '\\']));
    (!ranges.is_empty() && restorable).then(|| Self {
      text,
      prefix: unused_prefix(text),
      ranges,
    })
  }

  /// The text with each placeholder swapped for its sentinel
  fn set_aside(&self) -> String {
    let (mut swapped, copied) = self.ranges.iter().enumerate().fold(
      (String::with_capacity(self.text.len()), 0),
      |(mut swapped, copied), (index, range)| {
        swapped.push_str(&self.text[copied..range.start]);
        swapped.push_str(&self.prefix);
        swapped.push_str(&format!("{}_", self.first_like(index)));
        (swapped, range.end)
      },
    );
    swapped.push_str(&self.text[copied..]);
    swapped
  }

  /// The first placeholder written like the one at `index`. They share a
  /// sentinel, so that a value can be swapped by its text.
  fn first_like(&self, index: usize) -> usize {
    let text_of = |range: &Range<usize>| &self.text[range.clone()];
    let wanted = text_of(&self.ranges[index]);
    self.ranges.iter().position(|range| text_of(range) == wanted).unwrap_or(index)
  }

  /// `value` with every placeholder swapped for its sentinel, as `set_aside`
  /// does for the text
  fn set_aside_in(&self, value: YamlValue) -> YamlValue {
    let swap = |text: String| {
      self.ranges.iter().enumerate().fold(text, |text, (index, range)| {
        text.replace(&self.text[range.clone()], &format!("{}{}_", self.prefix, self.first_like(index)))
      })
    };
    match value {
      YamlValue::String(text) => YamlValue::String(swap(text)),
      YamlValue::Sequence(items) => YamlValue::Sequence(items.into_iter().map(|item| self.set_aside_in(item)).collect()),
      YamlValue::Mapping(mapping) => YamlValue::Mapping(
        mapping
          .into_iter()
          .map(|(key, value)| (self.set_aside_in(key), self.set_aside_in(value)))
          .collect(),
      ),
      YamlValue::Tagged(tagged) => {
        let TaggedValue { tag, value } = *tagged;
        let value = self.set_aside_in(value);
        YamlValue::Tagged(Box::new(TaggedValue { tag, value }))
      }
      scalar => scalar,
    }
  }

  /// `value` with every sentinel swapped back for its placeholder, `None`
  /// when that would repeat a mapping key
  fn put_back(&self, value: YamlValue) -> Option<YamlValue> {
    match value {
      YamlValue::String(text) => self.put_back_in_text(&text).map(YamlValue::String),
      YamlValue::Sequence(items) => items
        .into_iter()
        .map(|item| self.put_back(item))
        .collect::<Option<_>>()
        .map(YamlValue::Sequence),
      YamlValue::Mapping(mapping) => mapping
        .into_iter()
        .try_fold(Mapping::new(), |mut restored, (key, value)| {
          let key = self.put_back(key)?;
          let value = self.put_back(value)?;
          restored.insert(key, value).is_none().then_some(restored)
        })
        .map(YamlValue::Mapping),
      YamlValue::Tagged(tagged) => {
        let TaggedValue { tag, value } = *tagged;
        self
          .put_back(value)
          .map(|value| YamlValue::Tagged(Box::new(TaggedValue { tag, value })))
      }
      scalar => Some(scalar),
    }
  }

  fn put_back_in_text(&self, text: &str) -> Option<String> {
    let mut pieces = text.split(self.prefix.as_str());
    let before_first = pieces.next().unwrap_or_default().to_string();
    pieces.try_fold(before_first, |mut restored, piece| {
      let (index, after) = piece.split_once('_')?;
      let range = self.ranges.get(index.parse::<usize>().ok()?)?;
      restored.push_str(&self.text[range.clone()]);
      restored.push_str(after);
      Some(restored)
    })
  }
}

/// Where each `${...}` is which no odd run of backslashes escapes, whose body
/// is not empty and holds no `$`, `{`, `}` or line break
fn placeholder_ranges(text: &str) -> Vec<Range<usize>> {
  text
    .match_indices("${")
    .map(|(start, _)| start)
    .filter(|start| text[..*start].bytes().rev().take_while(|byte| *byte == b'\\').count() % 2 == 0)
    .filter_map(|start| {
      let body = &text[start + 2..];
      body
        .find(['$', '{', '}', '\r', '\n'])
        .filter(|length| *length > 0 && body[*length..].starts_with('}'))
        .map(|length| start..start + 2 + length + 1)
    })
    .collect()
}

/// A prefix found neither in the text nor in it with its escapes decoded, so
/// that no quoted scalar can spell a sentinel
fn unused_prefix(text: &str) -> String {
  let decoded = with_escapes_decoded(text);
  let used: HashSet<usize> = used_counters(text).chain(used_counters(&decoded)).collect();
  (0..)
    .find(|counter| !used.contains(counter))
    .map(|counter: usize| format!("{PREFIX_STEM}{counter}_"))
    .unwrap_or_default()
}

const PREFIX_STEM: &str = "syncpackplaceholder";

/// Every counter `N` which `text` spells as `syncpackplaceholder<N>_`, read in one pass
fn used_counters(text: &str) -> impl Iterator<Item = usize> + '_ {
  text.match_indices(PREFIX_STEM).filter_map(|(start, _)| {
    let after_stem = &text[start + PREFIX_STEM.len()..];
    let digits = after_stem.len() - after_stem.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    after_stem[digits..]
      .starts_with('_')
      .then(|| after_stem[..digits].parse::<usize>().ok())
      .flatten()
  })
}

/// The text read as if it were one double quoted scalar
fn with_escapes_decoded(text: &str) -> String {
  let mut decoded = String::with_capacity(text.len());
  let mut rest = text;
  while let Some((before, after_backslash)) = rest.split_once('\\') {
    decoded.push_str(before);
    let (character, length) = decode_escape(after_backslash);
    decoded.extend(character);
    rest = &after_backslash[length..];
  }
  decoded.push_str(rest);
  decoded
}

/// What an escape decodes to and how much of `after_backslash` it spans. Only
/// hex escapes can spell a letter, digit or `_`, so any other is a space.
fn decode_escape(after_backslash: &str) -> (Option<char>, usize) {
  match after_backslash.chars().next() {
    None => (None, 0),
    Some('\r' | '\n') => (None, after_backslash.len() - after_line_break(after_backslash).len()),
    Some(first) => hex_digits(first)
      .and_then(|digits| decode_hex(after_backslash, digits))
      .map_or((Some(' '), first.len_utf8()), |(character, length)| (Some(character), length)),
  }
}

/// An escaped line break joins the next line, without its indent
fn after_line_break(text: &str) -> &str {
  text
    .strip_prefix("\r\n")
    .or_else(|| text.strip_prefix(['\r', '\n']))
    .unwrap_or(text)
    .trim_start_matches([' ', '\t'])
}

fn hex_digits(escape: char) -> Option<usize> {
  match escape {
    'x' => Some(2),
    'u' => Some(4),
    'U' => Some(8),
    _ => None,
  }
}

fn decode_hex(after_backslash: &str, digits: usize) -> Option<(char, usize)> {
  after_backslash
    .get(1..1 + digits)
    .filter(|hex| hex.chars().all(|digit| digit.is_ascii_hexdigit()))
    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
    .and_then(char::from_u32)
    .map(|character| (character, 1 + digits))
}
