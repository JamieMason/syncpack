//! Reads a pattern, once its braces are expanded, into parts and tokens.

#[derive(Clone, Debug)]
pub(super) enum Part {
  /// `**`: any number of names
  GlobStar,
  /// A name with no glob syntax in it
  Literal(String),
  /// A name with glob syntax in it
  Magic { tokens: Vec<Token>, may_match_dot: bool },
}

#[derive(Clone, Debug)]
pub(super) enum Token {
  Char(char),
  /// `*`
  Star,
  /// `**` next to other characters in a part: `*` in a path, anything
  /// including `/` in a dependency or package name
  DoubleStar,
  /// `?`
  One,
  Class {
    negated: bool,
    items: Vec<ClassItem>,
  },
  Ext(ExtKind, Vec<Vec<Token>>),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ExtKind {
  /// `@(...)`: one of
  One,
  /// `?(...)`: none or one of
  Optional,
  /// `*(...)`: any number of
  Any,
  /// `+(...)`: at least one of
  AtLeastOne,
  /// `!(...)`: anything but
  Not,
}

#[derive(Clone, Debug)]
pub(super) enum ClassItem {
  Char(char),
  Range(char, char),
  Posix(fn(char) -> bool),
}

impl Token {
  /// Can this token be what matches a `.` at the start of a name?
  pub(super) fn may_match_leading_dot(&self) -> bool {
    match self {
      Self::Char(c) => *c == '.',
      Self::Class { negated: false, items } => items.iter().any(|item| matches!(item, ClassItem::Char('.'))),
      Self::Ext(ExtKind::Not, _) => false,
      Self::Ext(_, alternatives) => alternatives
        .iter()
        .any(|tokens| tokens.first().is_none_or(Self::may_match_leading_dot)),
      _ => false,
    }
  }
}

/// The paths `pattern` stands for, split into parts. Usually one, but
/// `<dirs>/**/..` stands for both `<dirs>/..` and `<dirs>/**`, as node-glob
/// finds the parent of every folder `**` matches.
pub(super) fn parse_path(pattern: &str) -> Vec<Vec<Part>> {
  let names: Vec<&str> = pattern.split('/').collect();
  resolve_names(Vec::new(), &names)
    .into_iter()
    .map(|names| names.into_iter().map(parse_part).collect())
    .collect()
}

/// The tokens of the whole of `pattern`, `/` included.
pub(super) fn parse_whole(pattern: &str) -> Vec<Token> {
  let chars: Vec<char> = pattern.chars().collect();
  parse_tokens(&chars, 0, false).0
}

fn resolve_names<'a>(mut resolved: Vec<&'a str>, rest: &[&'a str]) -> Vec<Vec<&'a str>> {
  for (i, name) in rest.iter().enumerate() {
    match *name {
      "" | "." => {}
      ".." if resolved.last() == Some(&"**") => {
        let mut through_parent = resolved.clone();
        through_parent.pop();
        let mut variants = resolve_names(through_parent, &rest[i..]);
        variants.extend(resolve_names(resolved, &rest[i + 1..]));
        return variants;
      }
      // As minimatch does, even after a name with glob syntax in it
      ".." if resolved.last().is_some_and(|last| *last != "..") => {
        resolved.pop();
      }
      name => resolved.push(name),
    }
  }
  vec![resolved]
}

fn parse_part(name: &str) -> Part {
  if name == "**" {
    return Part::GlobStar;
  }
  let tokens = parse_whole(name);
  if let Some(literal) = as_literal(&tokens) {
    return Part::Literal(literal);
  }
  // Anything which may come first, an empty `?(x)` aside, could be what
  // matches the dot
  let may_match_dot = tokens.iter().any(Token::may_match_leading_dot);
  Part::Magic { tokens, may_match_dot }
}

/// The text of `tokens` when every one is a plain character.
fn as_literal(tokens: &[Token]) -> Option<String> {
  tokens
    .iter()
    .map(|token| match token {
      Token::Char(c) => Some(*c),
      _ => None,
    })
    .collect()
}

/// Tokens from `start`, up to the end or, inside an extglob, up to the `|`
/// or `)` which ends the alternative. Returns where it stopped.
fn parse_tokens(chars: &[char], start: usize, in_ext: bool) -> (Vec<Token>, usize) {
  let mut tokens = Vec::new();
  let mut i = start;
  while i < chars.len() {
    let c = chars[i];
    if in_ext && (c == '|' || c == ')') {
      return (tokens, i);
    }
    if let Some(kind) = ext_kind(c)
      && chars.get(i + 1) == Some(&'(')
      && let Some((alternatives, end)) = parse_ext(chars, i + 2)
    {
      tokens.push(Token::Ext(kind, alternatives));
      i = end + 1;
      continue;
    }
    match c {
      '\\' => {
        tokens.push(Token::Char(chars.get(i + 1).copied().unwrap_or('\\')));
        i += 2;
      }
      '*' => {
        match tokens.last_mut() {
          Some(last @ Token::Star) => *last = Token::DoubleStar,
          Some(Token::DoubleStar) => {}
          _ => tokens.push(Token::Star),
        }
        i += 1;
      }
      '?' => {
        tokens.push(Token::One);
        i += 1;
      }
      '[' => match parse_class(chars, i + 1) {
        Some((token, end)) => {
          tokens.push(token);
          i = end + 1;
        }
        None => {
          tokens.push(Token::Char('['));
          i += 1;
        }
      },
      c => {
        tokens.push(Token::Char(c));
        i += 1;
      }
    }
  }
  (tokens, i)
}

fn ext_kind(c: char) -> Option<ExtKind> {
  match c {
    '@' => Some(ExtKind::One),
    '?' => Some(ExtKind::Optional),
    '*' => Some(ExtKind::Any),
    '+' => Some(ExtKind::AtLeastOne),
    '!' => Some(ExtKind::Not),
    _ => None,
  }
}

/// The alternatives of an extglob whose body starts at `start`, and the
/// position of its `)`. `None` when it is never closed.
fn parse_ext(chars: &[char], start: usize) -> Option<(Vec<Vec<Token>>, usize)> {
  let mut alternatives = Vec::new();
  let mut i = start;
  loop {
    let (tokens, end) = parse_tokens(chars, i, true);
    alternatives.push(tokens);
    match chars.get(end) {
      Some('|') => i = end + 1,
      Some(')') => return Some((alternatives, end)),
      _ => return None,
    }
  }
}

/// A `[...]` class whose body starts at `start`, and the position of its
/// `]`. `None` when it is never closed.
fn parse_class(chars: &[char], start: usize) -> Option<(Token, usize)> {
  let mut i = start;
  let negated = matches!(chars.get(i), Some('!' | '^'));
  if negated {
    i += 1;
  }
  let mut items = Vec::new();
  let first = i;
  while i < chars.len() {
    let c = chars[i];
    if c == ']' && i > first {
      return Some((Token::Class { negated, items }, i));
    }
    if c == '[' && chars.get(i + 1) == Some(&':') {
      let rest: String = chars[i + 2..].iter().collect();
      if let Some(end) = rest.find(":]")
        && let Some(test) = posix_class(&rest[..end])
      {
        items.push(ClassItem::Posix(test));
        i += 2 + rest[..end].chars().count() + 2;
        continue;
      }
    }
    let (c, width) = match c {
      '\\' => (*chars.get(i + 1)?, 2),
      c => (c, 1),
    };
    i += width;
    if chars.get(i) == Some(&'-') && chars.get(i + 1).is_some_and(|next| *next != ']') {
      let (to, width) = match chars[i + 1] {
        '\\' => (*chars.get(i + 2)?, 2),
        to => (to, 1),
      };
      items.push(ClassItem::Range(c, to));
      i += 1 + width;
    } else {
      items.push(ClassItem::Char(c));
    }
  }
  None
}

fn posix_class(name: &str) -> Option<fn(char) -> bool> {
  Some(match name {
    "alnum" => |c: char| c.is_alphanumeric(),
    "alpha" => |c: char| c.is_alphabetic(),
    "ascii" => |c: char| c.is_ascii(),
    "blank" => |c: char| c == ' ' || c == '\t',
    "cntrl" => |c: char| c.is_control(),
    "digit" => |c: char| c.is_ascii_digit(),
    "graph" => |c: char| !c.is_control() && !c.is_whitespace(),
    "lower" => |c: char| c.is_lowercase(),
    "print" => |c: char| !c.is_control(),
    "punct" => |c: char| c.is_ascii_punctuation(),
    "space" => |c: char| c.is_whitespace(),
    "upper" => |c: char| c.is_uppercase(),
    "word" => |c: char| c.is_alphanumeric() || c == '_',
    "xdigit" => |c: char| c.is_ascii_hexdigit(),
    _ => return None,
  })
}
