//! Numbers made from a seed, and the search for an input made of them which
//! breaks a property.
//!
//! Each input is made from a seed, so a failure can be run again, and is cut
//! down to the fewest items which still fail.

use std::fmt::Debug;

/// Numbers which look random and are the same on every run.
pub struct Random(u64);

impl Random {
  pub fn seeded(seed: u64) -> Self {
    Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1))
  }

  fn next(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
  }

  pub fn below(&mut self, limit: usize) -> usize {
    (self.next() % limit as u64) as usize
  }

  pub fn one_in(&mut self, chances: usize) -> bool {
    self.below(chances) == 0
  }

  pub fn pick<T: Clone>(&mut self, of: &[T]) -> T {
    of[self.below(of.len())].clone()
  }
}

/// The first of `runs` lists of items which `breaks` a property, cut down
/// to the fewest which still break it, with what it reported.
pub async fn first_to_break<T: Clone + Debug>(
  runs: u64,
  make: impl Fn(&mut Random) -> Vec<T>,
  breaks: impl AsyncFn(&[T]) -> Option<String>,
) -> Option<String> {
  for seed in 0..runs {
    let made = make(&mut Random::seeded(seed));
    if breaks(&made).await.is_some() {
      let (fewest, report) = cut_down(made, &breaks).await;
      return Some(format!("seed {seed}: {fewest:?}\n{report}"));
    }
  }
  None
}

/// Items are taken away one at a time for as long as the rest still break
/// the property.
pub async fn cut_down<T: Clone>(mut items: Vec<T>, breaks: &impl AsyncFn(&[T]) -> Option<String>) -> (Vec<T>, String) {
  let mut report = breaks(&items).await.unwrap_or_default();
  let mut idx = 0;
  while idx < items.len() {
    let mut without = items.clone();
    without.remove(idx);
    match breaks(&without).await {
      Some(still_broken) if !without.is_empty() => (items, report, idx) = (without, still_broken, 0),
      _ => idx += 1,
    }
  }
  (items, report)
}
