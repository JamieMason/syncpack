//! yamlpath matches a key by the text it is written with, so it cannot find one
//! written with an escape (`"r\x65act"`) or a tag (`!!str react`). While a file
//! is edited, a plainly written key stands in for each of them.

use {super::yaml_quote_key, yaml_serde::Value as YamlValue};

/// `text` as `edit` leaves it, having read each escaped or tagged key as a
/// plain one. Every such key is written afterwards as it was before.
pub(super) fn edit_with_keys_written_plainly<E>(text: &str, edit: impl FnOnce(&str) -> Result<String, E>) -> Result<String, E> {
  let keys = stand_ins_for_odd_keys(text);
  edit(&swapped_for_stand_ins(text, &keys)).map(|edited| with_keys_put_back(edited, &keys))
}

/// An escaped or tagged key, and the text which stands in for it
struct OddKey<'a> {
  at: usize,
  written: &'a str,
  stand_in: String,
}

/// A key and what is written before it, such as `!!str &name "r\x65act"`
struct Token<'a> {
  written: &'a str,
  anchor: Option<&'a str>,
  has_tag: bool,
  scalar: &'a str,
}

fn stand_ins_for_odd_keys(text: &str) -> Vec<OddKey<'_>> {
  let mut keys: Vec<OddKey> = Vec::new();
  let mut read_up_to = 0;
  for (at, _) in text.match_indices(['&', '!', '"']) {
    if at < read_up_to || !can_start_a_key(&text[..at]) {
      continue;
    }
    let Some(token) = token_at(&text[at..]) else {
      continue;
    };
    if !text[at + token.written.len()..].trim_start().starts_with(':') {
      continue;
    }
    read_up_to = at + token.written.len();
    if let Some(stand_in) = stand_in_for(&token, keys.len()) {
      keys.push(OddKey {
        at,
        written: token.written,
        stand_in,
      });
    }
  }
  keys
}

/// Does a key start after `before`? It does at the start of a line, in a flow
/// mapping, and after the `-` of a sequence or the `?` of an explicit key.
fn can_start_a_key(before: &str) -> bool {
  let before = before.trim_end_matches([' ', '\t']);
  before.is_empty() || before.ends_with(['\n', '{', ',', '?', '-'])
}

fn token_at(text: &str) -> Option<Token<'_>> {
  let mut anchor = None;
  let mut has_tag = false;
  let mut rest = text;
  while rest.starts_with(['&', '!']) {
    let end = rest.find([' ', '\t'])?;
    match rest.starts_with('&') {
      true => anchor = Some(&rest[..end]),
      false => has_tag = true,
    }
    rest = rest[end..].trim_start_matches([' ', '\t']);
  }
  let scalar = scalar_at(rest)?;
  Some(Token {
    written: &text[..text.len() - rest.len() + scalar.len()],
    anchor,
    has_tag,
    scalar,
  })
}

/// The single line scalar which `text` starts with
fn scalar_at(text: &str) -> Option<&str> {
  match text.chars().next()? {
    quote @ ('"' | '\'') => quoted_scalar_at(text, quote),
    _ => plain_key_at(text),
  }
}

fn quoted_scalar_at(text: &str, quote: char) -> Option<&str> {
  let mut characters = text.char_indices().skip(1).peekable();
  while let Some((at, character)) = characters.next() {
    let is_escape = match quote {
      '"' => character == '\\',
      _ => character == quote && characters.peek().is_some_and(|(_, next)| *next == quote),
    };
    if is_escape {
      characters.next();
    } else if character == quote {
      return Some(&text[..=at]);
    } else if character == '\n' {
      return None;
    }
  }
  None
}

/// An unquoted key ends before the first `:` which something else follows.
fn plain_key_at(text: &str) -> Option<&str> {
  let line = &text[..text.find(['\n', ',', '[', ']', '{', '}']).unwrap_or(text.len())];
  let end = line
    .match_indices(':')
    .map(|(at, _)| at)
    .find(|&at| !line[at + 1..].starts_with(|next: char| !next.is_whitespace()))
    .unwrap_or(line.len());
  Some(line[..end].trim_end()).filter(|key| !key.is_empty())
}

/// What stands in for the key in `token`, if yamlpath cannot read it. It keeps
/// the key's anchor, or is given one of its own so that it can be found again.
fn stand_in_for(token: &Token, number: usize) -> Option<String> {
  let is_escaped = token.scalar.starts_with('"') && token.scalar.contains('\\');
  if !(token.has_tag || is_escaped) {
    return None;
  }
  let key = match yaml_serde::from_str::<YamlValue>(token.written) {
    Ok(YamlValue::String(key)) if !key.contains('\n') => key,
    _ => return None,
  };
  let anchor = token.anchor.map_or_else(|| format!("&syncpack_key{number}"), str::to_string);
  Some(format!("{anchor} {}", yaml_quote_key(&key)))
}

fn swapped_for_stand_ins(text: &str, keys: &[OddKey]) -> String {
  keys.iter().rev().fold(text.to_string(), |mut swapped, key| {
    swapped.replace_range(key.at..key.at + key.written.len(), &key.stand_in);
    swapped
  })
}

fn with_keys_put_back(edited: String, keys: &[OddKey]) -> String {
  keys.iter().fold(edited, |edited, key| edited.replace(&key.stand_in, key.written))
}
