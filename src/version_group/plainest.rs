//! Choosing between specifiers which are neither higher nor lower than each
//! other, such as `1.0.0`, `=1.0.0`, `1` and `workspace:1.0.0`.
//!
//! The one written as a plain exact version is preferred, whatever order
//! they are read in.

use {crate::specifier::Specifier, std::rc::Rc};

/// How plainly a specifier is written, the plainest being the least: the
/// shorter, and of one length the first in the alphabet.
///
/// Whatever is added to a plain exact version makes it longer, so that
/// form is always the shortest, and `=1.0.0` comes before `v1.0.0`.
fn form(specifier: &Specifier) -> (usize, &str) {
  let raw = specifier.get_raw();
  (raw.len(), raw)
}

/// The highest of `specifiers`, and the plainest of those.
pub fn highest(specifiers: impl IntoIterator<Item = Rc<Specifier>>) -> Option<Rc<Specifier>> {
  specifiers.into_iter().max_by(|a, b| a.cmp(b).then_with(|| form(b).cmp(&form(a))))
}

/// The lowest of `specifiers`, and the plainest of those.
pub fn lowest(specifiers: impl IntoIterator<Item = Rc<Specifier>>) -> Option<Rc<Specifier>> {
  specifiers.into_iter().min_by(|a, b| a.cmp(b).then_with(|| form(a).cmp(&form(b))))
}
