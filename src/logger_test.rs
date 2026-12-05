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

mod is_plain {
  use crate::logger::report_lines::is_plain;

  #[test]
  fn printable_text_and_line_breaks_are_plain() {
    assert!(is_plain(""));
    assert!(is_plain("= Default Version Group\n   3x react ^18.0.0\n"));
    // characters of more than one byte, among them U+00A0 whose first byte
    // is also the first byte of the C1 control characters
    assert!(is_plain("      \u{2718} 1.0.0 \u{2192} 2.0.0 caf\u{e9}\u{a0}\u{1f600}\n"));
    assert!(is_plain("\u{c0}\n"));
  }

  #[test]
  fn an_escape_is_not_plain() {
    assert!(!is_plain("\u{1b}[31mred\u{1b}[0m\n"));
    assert!(!is_plain("\u{1b}]8;;file:/a\u{1b}\\a\u{1b}]8;;\u{1b}\\\n"));
    assert!(!is_plain("a line\nthen \u{1b} alone\n"));
  }

  #[test]
  fn any_other_control_character_is_not_plain() {
    for control in [
      '\u{0}', '\u{7}', '\t', '\r', '\u{1f}', '\u{7f}', '\u{80}', '\u{85}', '\u{9b}', '\u{9f}',
    ] {
      assert!(!is_plain(&format!("a{control}b\n")), "{control:?}");
      assert!(!is_plain(&format!("{control}")), "{control:?}");
    }
  }
}
