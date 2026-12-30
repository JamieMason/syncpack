//! What `update` may offer a catalog entry, given the groups which read it.
//! Whichever group holds the entry, raising it must leave those valid.

use {
  super::same_range,
  crate::{context::Context, instance::Instance, specifier::Specifier},
  std::rc::Rc,
};

pub(super) struct CatalogHold {
  held_against: Vec<Rc<Specifier>>,
}

impl CatalogHold {
  /// An instance which is not a catalog entry is not held.
  pub(super) fn of(instance: &Instance, ctx: &Context) -> Self {
    Self {
      held_against: same_range::held_against(instance, ctx),
    }
  }

  /// May it be written as this?
  pub(super) fn allows(&self, written: &Rc<Specifier>) -> bool {
    self.held_against.is_empty() || written.satisfies_all(&self.held_against)
  }
}
