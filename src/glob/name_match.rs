//! Matches one name against the tokens of a pattern.

use {
  super::parse::{ClassItem, ExtKind, Token},
  std::{cell::RefCell, collections::HashMap},
};

/// Do `tokens` match the whole of `name`? With `double_star_crosses`, `**`
/// next to other characters matches a `/`.
pub(super) fn tokens_match(tokens: &[Token], name: &str, nocase: bool, double_star_crosses: bool) -> bool {
  let chars: Vec<char> = name.chars().collect();
  NameMatch {
    name: &chars,
    nocase,
    double_star_crosses,
    memo: RefCell::new(HashMap::new()),
  }
  .tokens(tokens, 0, chars.len())
}

/// The address and length of a slice of tokens or alternatives, whether it
/// repeats, and the start and end of the span of the name
type MemoKey = (usize, usize, bool, usize, usize);

/// One name being matched against the tokens of one part. Every answer is
/// remembered, so nested extglobs and stars take polynomial time.
struct NameMatch<'a> {
  name: &'a [char],
  nocase: bool,
  /// Whether `**` next to other characters matches a `/`
  double_star_crosses: bool,
  memo: RefCell<HashMap<MemoKey, bool>>,
}

impl NameMatch<'_> {
  fn remembered(&self, key: MemoKey, work: impl FnOnce() -> bool) -> bool {
    if let Some(answer) = self.memo.borrow().get(&key) {
      return *answer;
    }
    let answer = work();
    self.memo.borrow_mut().insert(key, answer);
    answer
  }

  /// Do `tokens` match the name from `start` to `end`?
  fn tokens(&self, tokens: &[Token], start: usize, end: usize) -> bool {
    let key = (tokens.as_ptr() as usize, tokens.len(), false, start, end);
    self.remembered(key, || {
      let Some(token) = tokens.first() else {
        return start == end;
      };
      // As in minimatch, a name starting with `.` must be matched by a `.`
      // the pattern spells out, never by a wildcard
      if start == 0 && self.name.first() == Some(&'.') && !token.may_match_leading_dot() {
        return false;
      }
      let rest = &tokens[1..];
      match token {
        Token::DoubleStar if self.double_star_crosses => (start..=end).any(|middle| self.tokens(rest, middle, end)),
        // Never past a `/`
        Token::Star | Token::DoubleStar => (start..=end)
          .take_while(|middle| *middle == start || self.name[middle - 1] != '/')
          .any(|middle| self.tokens(rest, middle, end)),
        Token::Ext(kind, alternatives) => {
          (start..=end).any(|middle| self.ext(*kind, alternatives, start, middle) && self.tokens(rest, middle, end))
        }
        single => start < end && self.char(single, self.name[start]) && self.tokens(rest, start + 1, end),
      }
    })
  }

  fn char(&self, token: &Token, c: char) -> bool {
    match token {
      Token::Char(expected) => *expected == c || (self.nocase && same_ignoring_case(*expected, c)),
      Token::One => c != '/',
      Token::Class { .. } if c == '/' => false,
      Token::Class { negated, items } => self.in_class(items, c) != *negated,
      Token::Star | Token::DoubleStar | Token::Ext(..) => false,
    }
  }

  fn in_class(&self, items: &[ClassItem], c: char) -> bool {
    items.iter().any(|item| {
      let is = |c: char| match item {
        ClassItem::Char(expected) => *expected == c,
        ClassItem::Range(from, to) => (*from..=*to).contains(&c),
        ClassItem::Posix(test) => test(c),
      };
      is(c) || (self.nocase && (c.to_lowercase().any(is) || c.to_uppercase().any(is)))
    })
  }

  fn ext(&self, kind: ExtKind, alternatives: &[Vec<Token>], start: usize, end: usize) -> bool {
    let one_of = || alternatives.iter().any(|tokens| self.tokens(tokens, start, end));
    match kind {
      ExtKind::One => one_of(),
      ExtKind::Optional => start == end || one_of(),
      ExtKind::Any => self.repeated(alternatives, start, end),
      ExtKind::AtLeastOne => start < end && self.repeated(alternatives, start, end),
      ExtKind::Not => !one_of(),
    }
  }

  /// Is the name from `start` to `end` none or more of the alternatives,
  /// one after another?
  fn repeated(&self, alternatives: &[Vec<Token>], start: usize, end: usize) -> bool {
    let key = (alternatives.as_ptr() as usize, alternatives.len(), true, start, end);
    self.remembered(key, || {
      start == end
        || (start + 1..=end)
          .any(|middle| alternatives.iter().any(|tokens| self.tokens(tokens, start, middle)) && self.repeated(alternatives, middle, end))
    })
  }
}

fn same_ignoring_case(a: char, b: char) -> bool {
  a.to_lowercase().eq(b.to_lowercase())
}
