use {
  crate::{context::Context, logger::info_line, version_group::VersionGroup},
  colored::*,
};

pub fn print_header(_ctx: &Context, group: &VersionGroup) {
  info_line!("{}", header(group));
}

/// The line `print_header` prints for a group, without its line break.
pub fn header(group: &VersionGroup) -> String {
  let print_width = 80;
  let label = &group.selector().label;
  let header = format!("= {label} ");
  let divider = if header.len() < print_width {
    "=".repeat(print_width - header.len())
  } else {
    "".to_string()
  };
  let full_header = format!("{header}{divider}");
  full_header.blue().to_string()
}
