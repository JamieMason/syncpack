use {
  crate::{
    commands::ui,
    context::Context,
    logger::{self, info_line},
  },
  colored::*,
  itertools::Itertools,
};

#[cfg(test)]
#[path = "util_test.rs"]
mod util_test;

/// Join lines that are not empty with a space separator
pub fn join_line(lines: Vec<&String>) -> String {
  lines.into_iter().filter(|line| !line.is_empty()).join(" ")
}

/// Return a right-aligned column of a count of instances
/// Example "    38x"
pub fn count_column(count: usize) -> String {
  match ui::DEFAULT_INDENT {
    0 => format!("{count: >0}x"),
    1 => format!("{count: >1}x"),
    2 => format!("{count: >2}x"),
    3 => format!("{count: >3}x"),
    4 => format!("{count: >4}x"),
    5 => format!("{count: >5}x"),
    6 => format!("{count: >6}x"),
    _ => format!("{count: >7}x"),
  }
  .dimmed()
  .to_string()
}

/// Where each status code is documented: `{STATUS_BASE_URL}/{kebab-case-name}`
const STATUS_BASE_URL: &str = "https://syncpack.dev/status";

/// Render the reason code as a clickable link
pub fn get_status_code_link(ctx: &Context, pascal_case: &str) -> String {
  status_code_link(is_without_ansi(ctx), pascal_case)
}

/// `get_status_code_link` for callers which cannot hold a `Context`
pub fn status_code_link(without_ansi: bool, pascal_case: &str) -> String {
  if without_ansi {
    // only the text of a link is printed: its address is never looked at
    return link(true, "", pascal_case);
  }
  let mut url = String::with_capacity(STATUS_BASE_URL.len() + pascal_case.len() + 8);
  url.push_str(STATUS_BASE_URL);
  url.push('/');
  for (i, c) in pascal_case.chars().enumerate() {
    if i == 0 {
      url.extend(c.to_lowercase());
    } else if c.is_uppercase() {
      url.push('-');
      url.extend(c.to_lowercase());
    } else {
      url.push(c);
    }
  }
  link(false, url, pascal_case)
}

/// Should links be printed as plain text?
pub fn is_without_ansi(ctx: &Context) -> bool {
  ctx.config.cli.disable_ansi || logger::strips_ansi()
}

/// Render a clickable link, or its text alone when `without_ansi`
pub fn link(without_ansi: bool, url: impl Into<String>, text: impl Into<ColoredString>) -> String {
  if without_ansi {
    text.into().to_string()
  } else {
    format!("\u{1b}]8;;{}\u{1b}\\{}\u{1b}]8;;\u{1b}\\", url.into(), text.into())
  }
}

/// Convert eg. "/dependencies/react" to ".dependencies.react"
pub fn get_formatted_path(path: &str) -> String {
  if path == "/" { "root".to_string() } else { path.replace("/", ".") }
}

pub fn print_no_issues_found() {
  let icon = ui::icon::ok();
  info_line!("{icon} No issues found");
}
