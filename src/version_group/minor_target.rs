//! Which minor version the instances of a `sameMinor` group should all have,
//! worked out from those which name one. `^1` and `*` name none.

use {
  super::{PreferVersion, plainest},
  crate::{
    instance::Instance,
    specifier::{HUGE, Specifier},
  },
  std::rc::Rc,
};

pub(super) enum MinorTarget {
  /// No instance names a minor.
  NoneNamed,
  /// They name different minors, and `preferVersion` is not there to choose.
  Disagreed,
  /// The specifier whose minor they should all have: the preferred one, or
  /// the highest when they all name the same minor anyway.
  Found(Rc<Specifier>),
}

pub(super) fn minor_target(prefer_version: &Option<PreferVersion>, named: &[&Instance]) -> MinorTarget {
  if prefer_version.is_none() && !name_at_most_one_minor(named) {
    return MinorTarget::Disagreed;
  }
  let specifiers = named.iter().map(|instance| Rc::clone(&instance.descriptor.specifier));
  let chosen = match prefer_version {
    Some(PreferVersion::LowestSemver) => plainest::lowest(specifiers),
    Some(PreferVersion::HighestSemver) | None => plainest::highest(specifiers),
  };
  chosen.map_or(MinorTarget::NoneNamed, MinorTarget::Found)
}

/// Do those which name a major all name the same one? `*` names none.
pub(super) fn all_named_majors_agree(versioned: &[&Instance]) -> bool {
  let mut majors = versioned
    .iter()
    .filter_map(|instance| instance.descriptor.specifier.get_node_version())
    .map(|version| version.major)
    .filter(|&major| major != HUGE);
  majors.next().is_none_or(|first| majors.all(|major| major == first))
}

fn name_at_most_one_minor(named: &[&Instance]) -> bool {
  let mut minors = named
    .iter()
    .filter_map(|instance| instance.descriptor.specifier.get_node_version())
    .map(|version| (version.major, version.minor));
  minors.next().is_none_or(|first| minors.all(|minor| minor == first))
}
