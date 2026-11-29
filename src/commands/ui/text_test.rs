use super::printable;

#[test]
fn every_control_character_becomes_one_question_mark() {
  // C0 controls and DEL, including the ones which move the cursor or end a line
  let c0_and_del = (0u8..=0x1f).chain([0x7f]).map(char::from);
  // C1 controls, which some terminals act on as escape sequences
  let c1 = ('\u{80}'..='\u{9f}').collect::<Vec<_>>();
  for control in c0_and_del.chain(c1) {
    assert_eq!(printable(&control.to_string()), "?", "U+{:04X}", control as u32);
  }
}

#[test]
fn printable_text_is_returned_as_it_is() {
  let rows = [
    "@acme/ui",
    "https://registry.npmjs.org/",
    "C:\\Users\\me\\.npmrc",
    "\\\\server\\share\\.npmrc",
    "naïve-pkg",
    "café",
    "日本語",
    "Привет",
    "العربية",
    "עברית",
    "emoji 🙂",
    "no\u{A0}break",
    "braille \u{2800}",
    "quotes \" ' and spaces",
    "",
  ];
  for text in rows {
    assert_eq!(printable(text), text);
  }
}
