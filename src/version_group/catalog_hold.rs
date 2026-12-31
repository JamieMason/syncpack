//! What `update` may offer a catalog entry, given the groups which read it.
//! Whichever group holds the entry, raising it must leave those valid.

use {
  super::{same_minor, same_range},
  crate::{
    context::Context,
    instance::Instance,
    specifier::{Specifier, update_target::UpdateTarget},
  },
  std::rc::Rc,
};

pub(super) struct CatalogHold {
  stays_on_its_minor: bool,
  held_against: Vec<Rc<Specifier>>,
}

impl CatalogHold {
  /// An instance which is not a catalog entry is not held.
  pub(super) fn of(instance: &Instance, ctx: &Context) -> Self {
    Self {
      stays_on_its_minor: same_minor::holds_to_its_minor(instance, ctx),
      held_against: same_range::held_against(instance, ctx),
    }
  }

  /// How far `update` may move it.
  pub(super) fn limit(&self, target: UpdateTarget) -> UpdateTarget {
    match self.stays_on_its_minor {
      true => target.stricter(UpdateTarget::Patch),
      false => target,
    }
  }

  /// May it be written as this?
  pub(super) fn allows(&self, written: &Rc<Specifier>) -> bool {
    self.held_against.is_empty() || written.satisfies_all(&self.held_against)
  }
}
