#[cfg(test)]
#[path = "text_test.rs"]
mod text_test;

/// One `?` per control character
pub fn printable(text: &str) -> String {
  text.chars().map(|char| if char.is_control() { '?' } else { char }).collect()
}
