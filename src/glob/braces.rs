//! Brace expansion, as the brace-expansion package used by minimatch does
//! it: `{a,b}`, nested braces and `{1..3}` or `{a..c}` ranges.

/// The patterns `pattern` expands to.
pub(super) fn expand_braces(pattern: &str) -> Vec<String> {
  let chars: Vec<char> = pattern.chars().collect();
  let mut search_from = 0;
  while let Some(open) = find_unescaped(&chars, search_from, '{') {
    let Some(close) = find_closing_brace(&chars, open) else {
      search_from = open + 1;
      continue;
    };
    let pre: String = chars[..open].iter().collect();
    let body: String = chars[open + 1..close].iter().collect();
    let post: String = chars[close + 1..].iter().collect();
    let posts = expand_braces(&post);
    let bodies = expand_body(&body);
    let pre = &pre;
    return bodies
      .iter()
      .flat_map(|body| posts.iter().map(move |post| format!("{pre}{body}{post}")))
      .collect();
  }
  vec![pattern.to_string()]
}

/// What the text between a pair of braces expands to.
fn expand_body(body: &str) -> Vec<String> {
  match (split_top_level_commas(body), expand_sequence(body)) {
    (alternatives, _) if alternatives.len() > 1 => alternatives.iter().flat_map(|alternative| expand_braces(alternative)).collect(),
    (_, Some(sequence)) => sequence,
    // Neither a list nor a sequence: the braces are kept as they are
    _ => expand_braces(body).into_iter().map(|body| format!("{{{body}}}")).collect(),
  }
}

fn find_unescaped(chars: &[char], from: usize, wanted: char) -> Option<usize> {
  let mut i = from;
  while i < chars.len() {
    match chars[i] {
      '\\' => i += 2,
      c if c == wanted => return Some(i),
      _ => i += 1,
    }
  }
  None
}

fn find_closing_brace(chars: &[char], open: usize) -> Option<usize> {
  let mut depth = 0;
  let mut i = open;
  while i < chars.len() {
    match chars[i] {
      '\\' => i += 1,
      '{' => depth += 1,
      '}' => {
        depth -= 1;
        if depth == 0 {
          return Some(i);
        }
      }
      _ => {}
    }
    i += 1;
  }
  None
}

fn split_top_level_commas(body: &str) -> Vec<String> {
  let mut parts = vec![String::new()];
  let mut depth = 0;
  let mut chars = body.chars();
  while let Some(c) = chars.next() {
    let current = parts.last_mut().expect("never empty");
    match c {
      '\\' => {
        current.push(c);
        if let Some(next) = chars.next() {
          current.push(next);
        }
      }
      '{' => {
        depth += 1;
        current.push(c);
      }
      '}' => {
        depth -= 1;
        current.push(c);
      }
      ',' if depth == 0 => parts.push(String::new()),
      _ => current.push(c),
    }
  }
  parts
}

/// `1..3`, `01..10`, `1..10..2`, `a..e` or `a..e..2`
fn expand_sequence(body: &str) -> Option<Vec<String>> {
  let bounds: Vec<&str> = body.split("..").collect();
  if !(2..=3).contains(&bounds.len()) {
    return None;
  }
  let step = match bounds.get(2) {
    Some(step) => step.parse::<i64>().ok()?.unsigned_abs().max(1) as usize,
    None => 1,
  };
  letter_sequence(bounds[0], bounds[1], step).or_else(|| number_sequence(bounds[0], bounds[1], step))
}

/// `a..e`: `None` unless both bounds are single letters
fn letter_sequence(from: &str, to: &str, step: usize) -> Option<Vec<String>> {
  let as_letter = |text: &str| {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
      (Some(c), None) if c.is_ascii_alphabetic() => Some(c as u8),
      _ => None,
    }
  };
  let (from, to) = (as_letter(from)?, as_letter(to)?);
  let mut letters: Vec<String> = (from.min(to)..=from.max(to))
    .step_by(step)
    .map(|c| (c as char).to_string())
    .collect();
  if from > to {
    letters.reverse();
  }
  Some(letters)
}

/// `1..3` or `01..10`: `None` unless both bounds are whole numbers. A
/// leading zero pads every number to the width of the wider bound.
fn number_sequence(from_text: &str, to_text: &str, step: usize) -> Option<Vec<String>> {
  let is_number = |text: &str| {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
  };
  if !is_number(from_text) || !is_number(to_text) {
    return None;
  }
  let (from, to): (i64, i64) = (from_text.parse().ok()?, to_text.parse().ok()?);
  let is_padded = |text: &str| {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.len() > 1 && digits.starts_with('0')
  };
  let width = if is_padded(from_text) || is_padded(to_text) {
    from_text.len().max(to_text.len())
  } else {
    0
  };
  let mut numbers: Vec<i64> = (from.min(to)..=from.max(to)).step_by(step).collect();
  if from > to {
    numbers.reverse();
  }
  Some(
    numbers
      .iter()
      .map(|n| match n {
        n if *n < 0 => format!("-{:0>width$}", n.unsigned_abs(), width = width.saturating_sub(1)),
        n => format!("{n:0>width$}"),
      })
      .collect(),
  )
}
