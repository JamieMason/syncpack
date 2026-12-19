use {
  crate::disk::pnpm_workspace::{
    PnpmWorkspaceError,
    index::{Delegation, Include},
    selector::{SettingSlot, defined_slots},
  },
  std::collections::BTreeMap,
  yaml_serde::Mapping,
};

/// Which source owns each setting of a workspace
#[derive(Debug, Default)]
pub struct Ownership {
  /// Slots a delegation list reserves, by the position of its include
  reserved: BTreeMap<SettingSlot, usize>,
  /// Slots a file defines without a reservation
  defined: BTreeMap<SettingSlot, Claimant>,
}

/// The root, or an include by its position in the index
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claimant {
  Root,
  Include(usize),
}

impl Ownership {
  /// Check every reservation, then what the root and each local file
  /// defines, and record the owner of each slot. `locals` pairs each local
  /// file's settings with the position of its include.
  pub fn build<'a>(
    root: &Mapping,
    includes: &[Include],
    locals: impl Iterator<Item = (usize, &'a Mapping)>,
  ) -> Result<Self, PnpmWorkspaceError> {
    let mut ownership = Self::default();
    includes
      .iter()
      .enumerate()
      .filter_map(|(position, include)| match &include.delegation {
        Delegation::Listed(slots) => Some(slots.iter().map(move |slot| (position, slot))),
        Delegation::Unrestricted => None,
      })
      .flatten()
      .try_for_each(|(position, slot)| ownership.reserve(position, slot, includes))
      .and_then(|()| ownership.define(Claimant::Root, root, includes))
      .and_then(|()| {
        locals
          .into_iter()
          .try_for_each(|(position, settings)| ownership.define(Claimant::Include(position), settings, includes))
      })
      .map(|()| ownership)
  }

  /// Check what a config dependency's entry defines and record it as the
  /// owner. Its `patchedDependencies` slots are shared with the local owner.
  pub fn define_package_entry(&mut self, position: usize, settings: &Mapping, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
    let claimant = Claimant::Include(position);
    defined_slots(settings).try_for_each(|(key, slot)| {
      check_permitted(claimant, key, &slot, includes).and_then(|()| {
        if is_shareable_with_package(&slot) {
          Ok(())
        } else {
          self.define_slot(claimant, slot, includes)
        }
      })
    })
  }

  /// The source which owns `slot`, if any
  pub fn owner(&self, slot: &SettingSlot, includes: &[Include]) -> Option<Claimant> {
    match self.reservation_of(slot) {
      Some(position) if is_shareable_with_package(slot) && includes[position].is_package() => self.defined.get(slot).copied(),
      Some(position) => Some(Claimant::Include(position)),
      None => self.defined.get(slot).copied(),
    }
  }

  /// The include which reserves `slot`, directly or by reserving every catalog
  fn reservation_of(&self, slot: &SettingSlot) -> Option<usize> {
    self.reserved.get(slot).copied().or_else(|| match slot {
      SettingSlot::Catalog(_) => self.reserved.get(&SettingSlot::AllCatalogs).copied(),
      _ => None,
    })
  }

  fn reserve(&mut self, position: usize, slot: &SettingSlot, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
    let overlapping = self
      .reserved
      .iter()
      .find(|(reserved, _)| reserved.covers(slot) || slot.covers(reserved));
    let Some((reserved, &other)) = overlapping else {
      self.reserved.insert(slot.clone(), position);
      return Ok(());
    };
    let both_local = !includes[other].is_package() && !includes[position].is_package();
    if !is_shareable_with_package(slot) || both_local {
      return Err(PnpmWorkspaceError::DuplicateSetting {
        setting: reserved.min(slot).to_string(),
        first: format!("delegated to {}", includes[other].source),
        second: format!("delegated to {}", includes[position].source),
      });
    }
    if !includes[position].is_package() {
      self.reserved.insert(slot.clone(), position);
    }
    Ok(())
  }

  fn define(&mut self, claimant: Claimant, settings: &Mapping, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
    defined_slots(settings)
      .try_for_each(|(key, slot)| check_permitted(claimant, key, &slot, includes).and_then(|()| self.define_slot(claimant, slot, includes)))
  }

  fn define_slot(&mut self, claimant: Claimant, slot: SettingSlot, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
    self.check_slot(claimant, &slot, includes)?;
    let reservation = self.reservation_of(&slot);
    let reserved_by_package = reservation.is_some_and(|owner| is_shareable_with_package(&slot) && includes[owner].is_package());
    if reservation.is_none() || reserved_by_package {
      self.defined.insert(slot, claimant);
    }
    Ok(())
  }

  fn check_slot(&self, claimant: Claimant, slot: &SettingSlot, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
    let describe = |claimant| describe_claimant(claimant, includes);
    let reserved_by_other = self
      .reservation_of(slot)
      .filter(|&owner| claimant != Claimant::Include(owner) && (!is_shareable_with_package(slot) || !includes[owner].is_package()));
    if let Some(owner) = reserved_by_other {
      return Err(PnpmWorkspaceError::DuplicateSetting {
        setting: slot.to_string(),
        first: format!("delegated to {}", describe(Claimant::Include(owner))),
        second: format!("defined in {}", describe(claimant)),
      });
    }
    match self.defined.get(slot).filter(|&&other| other != claimant) {
      Some(&other) => Err(PnpmWorkspaceError::DuplicateSetting {
        setting: slot.to_string(),
        first: format!("defined in {}", describe(other)),
        second: format!("defined in {}", describe(claimant)),
      }),
      None => Ok(()),
    }
  }
}

/// An included source may define only the slots it is permitted
fn check_permitted(claimant: Claimant, key: &str, slot: &SettingSlot, includes: &[Include]) -> Result<(), PnpmWorkspaceError> {
  match claimant {
    Claimant::Include(position) if !includes[position].permits(key, slot) => Err(PnpmWorkspaceError::SettingNotDelegated {
      setting: slot.to_string(),
      spec: includes[position].source.to_string(),
    }),
    _ => Ok(()),
  }
}

fn is_shareable_with_package(slot: &SettingSlot) -> bool {
  matches!(slot, SettingSlot::Setting(name) if matches!(name.as_str(), "patchedDependencies" | "patchedDependencies.unused"))
}

fn describe_claimant(claimant: Claimant, includes: &[Include]) -> String {
  match claimant {
    Claimant::Root => "pnpm-workspace.yaml".to_string(),
    Claimant::Include(position) => includes[position].source.to_string(),
  }
}
