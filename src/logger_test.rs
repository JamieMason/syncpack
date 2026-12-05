use {
  super::{DEBUG_BIT, DEFAULT_LEVELS, ERROR_BIT, INFO_BIT, TRACE_BIT, WARN_BIT, levels_to_bitmask, most_verbose_level},
  log::LevelFilter,
};

#[test]
fn the_most_verbose_level_of_the_defaults_is_info() {
  assert_eq!(most_verbose_level(DEFAULT_LEVELS), LevelFilter::Info);
}

#[test]
fn the_most_verbose_level_is_found_whatever_else_is_set() {
  assert_eq!(most_verbose_level(0), LevelFilter::Off);
  assert_eq!(most_verbose_level(ERROR_BIT), LevelFilter::Error);
  assert_eq!(most_verbose_level(ERROR_BIT | WARN_BIT), LevelFilter::Warn);
  assert_eq!(most_verbose_level(INFO_BIT), LevelFilter::Info);
  assert_eq!(most_verbose_level(DEBUG_BIT), LevelFilter::Debug);
  assert_eq!(most_verbose_level(ERROR_BIT | DEBUG_BIT), LevelFilter::Debug);
  assert_eq!(
    most_verbose_level(ERROR_BIT | WARN_BIT | INFO_BIT | DEBUG_BIT | TRACE_BIT),
    LevelFilter::Trace
  );
  assert_eq!(most_verbose_level(TRACE_BIT), LevelFilter::Trace);
}

#[test]
fn a_level_which_is_printed_is_never_above_the_most_verbose_level() {
  let all = [
    LevelFilter::Error,
    LevelFilter::Warn,
    LevelFilter::Info,
    LevelFilter::Debug,
    LevelFilter::Trace,
  ];
  for mask in 0u8..32 {
    let most_verbose = most_verbose_level(mask);
    for level in all {
      if mask & levels_to_bitmask(&[level]) != 0 {
        assert!(
          level <= most_verbose,
          "{level} is printed for mask {mask:#07b} but the limit is {most_verbose}"
        );
      }
    }
  }
}
