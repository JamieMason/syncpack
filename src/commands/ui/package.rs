use {
  crate::{
    commands::ui,
    context::Context,
    instance::Severity,
    logger::info_line,
    source::{FormatMismatch, FormatMismatchVariant},
  },
  colored::*,
  serde_json::Value,
  std::path::Path,
};

pub fn print_invalid_package(ctx: &Context, name: &str, filepath: &Path, mismatch_count: usize) {
  let count_column = ui::util::count_column(mismatch_count);
  let file_link = get_package_json_link(ctx, filepath);
  let location = format!("at {file_link}").dimmed();
  info_line!("{count_column} {name} {location}");
}

/// `actual` is the value the property has, if it has one.
pub fn print_invalid(ctx: &Context, mismatch: &FormatMismatch, actual: Option<&Value>) {
  let indent = " ".repeat(ui::DEFAULT_INDENT + 1);
  let is_warning = mismatch.severity == Severity::Warn;
  let icon = if is_warning { ui::icon::warn() } else { ui::icon::err() };
  let status_code = format!("{:?}", mismatch.variant);
  let status_code_link = ui::util::get_status_code_link(ctx, &status_code);
  let status_code_link = if is_warning {
    status_code_link.yellow()
  } else {
    status_code_link.red()
  };
  let property_path = ui::util::get_formatted_path(&mismatch.property_path);
  let location = format!("at {property_path}").dimmed();
  match value_change(mismatch, actual) {
    Some((actual, expected)) => {
      let actual = if is_warning { actual.yellow() } else { actual.red() };
      let arrow = ui::icon::dim_right_arrow();
      let expected = expected.dimmed();
      info_line!("{indent} {icon} {status_code_link} {location} {actual} {arrow} {expected}")
    }
    None => info_line!("{indent} {icon} {status_code_link} {location}"),
  }
}

/// What a value group changes the property from and to, such as `"babel"`
/// and `"tsc"`. `None` for a mismatch which is not a value group's.
fn value_change(mismatch: &FormatMismatch, actual: Option<&Value>) -> Option<(String, String)> {
  let expected = match mismatch.variant {
    FormatMismatchVariant::PropertyDiffersFromValueGroup => mismatch.expected.to_string(),
    FormatMismatchVariant::PropertyIsBannedByValueGroup | FormatMismatchVariant::PropertyIsNotInValueGroup => "(removed)".to_string(),
    _ => return None,
  };
  let actual = actual.map_or_else(|| "(missing)".to_string(), Value::to_string);
  Some((actual, expected))
}

pub fn print_fixed(ctx: &Context, mismatch: &FormatMismatch) {
  let indent = " ".repeat(ui::DEFAULT_INDENT + 1);
  let icon = ui::icon::ok();
  let status_code = format!("{:?}", mismatch.variant);
  let status_code_link = ui::util::get_status_code_link(ctx, &status_code).dimmed();
  let property_path = ui::util::get_formatted_path(&mismatch.property_path);
  let location = format!("at {property_path}").dimmed();
  info_line!("{indent} {icon} {status_code_link} {location}");
}

/// Render a clickable link to a package.json file
pub fn get_package_json_link(ctx: &Context, package_file_path: &Path) -> String {
  package_json_link(ui::util::is_without_ansi(ctx), &ctx.disk.cwd, package_file_path)
}

/// `get_package_json_link` for callers which cannot hold a `Context`
pub fn package_json_link(without_ansi: bool, cwd: &Path, package_file_path: &Path) -> String {
  let file_path = package_file_path.to_str().unwrap();
  let relative_file_path = get_relative_file_path(cwd, package_file_path);
  ui::util::link(without_ansi, format!("file:{file_path}"), relative_file_path)
}

fn get_relative_file_path(cwd: &Path, file_path: &Path) -> String {
  file_path
    .strip_prefix(cwd)
    .ok()
    .and_then(|path| path.to_str().map(|path_str| path_str.to_string()))
    .expect("Failed to create relative file path")
}
