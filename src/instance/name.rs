use std::rc::Rc;

/// The name of a dependency, or the label of a dependency group. A monorepo
/// has far fewer distinct names than instances, so the text of a name is
/// held once and shared by everything which has that name: cloning a `Name`
/// copies no text. It reads, compares and prints as the `str` it holds.
#[derive(Clone, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Name(Rc<str>);

impl Name {
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl std::ops::Deref for Name {
  type Target = str;

  fn deref(&self) -> &str {
    &self.0
  }
}

impl From<&str> for Name {
  fn from(name: &str) -> Self {
    Self(Rc::from(name))
  }
}

impl From<String> for Name {
  fn from(name: String) -> Self {
    Self(Rc::from(name))
  }
}

impl std::fmt::Debug for Name {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    std::fmt::Debug::fmt(&*self.0, f)
  }
}

impl std::fmt::Display for Name {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    std::fmt::Display::fmt(&*self.0, f)
  }
}

impl PartialEq<str> for Name {
  fn eq(&self, other: &str) -> bool {
    *self.0 == *other
  }
}

impl PartialEq<&str> for Name {
  fn eq(&self, other: &&str) -> bool {
    *self.0 == **other
  }
}

impl PartialEq<String> for Name {
  fn eq(&self, other: &String) -> bool {
    *self.0 == **other
  }
}
