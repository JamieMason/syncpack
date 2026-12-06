use {
  crate::{
    commands::ui,
    context::Context,
    instance::{Instance, InstanceState, InvalidInstance, Severity, ValidInstance},
    logger::{self, info_line},
    source::Source,
  },
  colored::*,
  log::error,
  std::path::Path,
};

pub fn print(ctx: &Context, instance: &Instance) {
  match InstanceLine::new(ctx, instance) {
    Some(line) => info_line!("{}", line.render()),
    None => {
      let line = InstanceLine::of_kind(ctx, instance, Kind::Valid);
      let location = line.location(&file_link(line.without_ansi, line.cwd, line.file));
      error!("Instance '{location}' has an unknown state, this is a bug in syncpack");
      unreachable!("Unknown Instance State");
    }
  }
}

pub fn print_fixed(ctx: &Context, instance: &Instance) {
  info_line!("{}", InstanceLine::of_kind(ctx, instance, Kind::Fixed).render());
}

/// The link in an instance's line to the package.json it is in, or the name
/// of the pnpm yaml for an instance which is not in one.
pub fn file_link(without_ansi: bool, cwd: &Path, file: Option<&Path>) -> String {
  match file {
    Some(filepath) => ui::package::package_json_link(without_ansi, cwd, filepath),
    None => "pnpm-workspace.yaml".to_string(),
  }
}

/// Which of the ways of printing an instance applies to it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
  Ignored,
  Valid,
  Unfixable,
  Fixable,
  Suspect,
  Fixed,
}

/// Everything needed to print the line for one instance, as plain data
/// copied or borrowed from the `Instance` and `Context`: which of the ways
/// of printing an instance applies to it, and what goes in the line.
#[derive(Debug)]
pub struct InstanceLine<'a> {
  kind: Kind,
  /// The raw specifier of the instance
  actual: &'a str,
  /// The raw specifier it should have, for a line which shows one
  expected: Option<String>,
  name: &'a str,
  key: &'a str,
  internal_name: &'a str,
  dependency_type_path: &'a str,
  /// The package.json the instance is in, or `None` for the pnpm yaml
  file: Option<&'a Path>,
  cwd: &'a Path,
  is_local_instance: bool,
  /// The name of the instance's state, when status codes are shown
  state_name: Option<String>,
  show_hints: bool,
  /// Print links as plain text
  without_ansi: bool,
}

impl<'a> InstanceLine<'a> {
  /// The line `print` prints for an instance, chosen by its state and
  /// severity. `None` for an instance whose state was never assigned.
  pub fn new(ctx: &'a Context, instance: &'a Instance) -> Option<Self> {
    let kind = match &*instance.state.borrow() {
      InstanceState::Valid(ValidInstance::IsIgnored) => Kind::Ignored,
      InstanceState::Valid(_) => Kind::Valid,
      InstanceState::Invalid(InvalidInstance::Unfixable(_)) => Kind::Unfixable,
      InstanceState::Invalid(InvalidInstance::Conflict(_)) => Kind::Unfixable,
      InstanceState::Invalid(InvalidInstance::Fixable(_)) => match *instance.severity.borrow() {
        Some(Severity::Warn) => Kind::Suspect,
        Some(Severity::Error) => Kind::Unfixable,
        _ => Kind::Fixable,
      },
      InstanceState::Suspect(_) => match *instance.severity.borrow() {
        Some(Severity::Error) => Kind::Unfixable,
        Some(Severity::Fix) => Kind::Fixable,
        _ => Kind::Suspect,
      },
      InstanceState::Unknown => return None,
    };
    Some(Self::of_kind(ctx, instance, kind))
  }

  fn of_kind(ctx: &'a Context, instance: &'a Instance, kind: Kind) -> Self {
    let shows_expected = matches!(kind, Kind::Fixable | Kind::Fixed);
    Self {
      kind,
      actual: instance.descriptor.specifier.get_raw(),
      expected: shows_expected.then(|| instance.expected_specifier.borrow().as_ref().unwrap().get_raw().to_string()),
      name: &instance.descriptor.name,
      key: &instance.descriptor.key,
      internal_name: &instance.descriptor.internal_name,
      dependency_type_path: &instance.descriptor.dependency_type.path,
      file: match &ctx.sources.all[instance.source_idx().0] {
        Source::Package { file_idx, .. } => Some(&ctx.disk.package_json_files[*file_idx].filepath),
        Source::PnpmYaml => None,
      },
      cwd: &ctx.disk.cwd,
      is_local_instance: instance.is_local_instance,
      state_name: ctx.config.cli.show_status_codes.then(|| instance.state.borrow().get_name()),
      show_hints: ctx.config.cli.show_hints,
      without_ansi: ctx.config.cli.disable_ansi || logger::strips_ansi(),
    }
  }

  /// The text of the line, without its line break.
  pub fn render(&self) -> String {
    self.render_with_file_link(&file_link(self.without_ansi, self.cwd, self.file))
  }

  /// The text of the line in two parts, either side of the link to the file
  /// the instance is in (see `file_link`). They are the same for every
  /// instance of a dependency which is used alike, see
  /// `Instance::is_used_like`. `None` if the line cannot be split.
  pub fn render_around_file_link(&self) -> Option<(String, String)> {
    // Stands in for the link. Nothing looks inside the link when a line is
    // rendered, so what is around it does not depend on it.
    const PLACEHOLDER: &str = "\u{1}file link\u{1}";
    let line = self.render_with_file_link(PLACEHOLDER);
    let mut parts = line.split(PLACEHOLDER);
    match (parts.next(), parts.next(), parts.next()) {
      (Some(before), Some(after), None) => Some((before.to_string(), after.to_string())),
      _ => None,
    }
  }

  /// `render`, with `file_link` as the link to the file the instance is in.
  pub fn render_with_file_link(&self, file_link: &str) -> String {
    let indent = " ".repeat(ui::DEFAULT_INDENT + 1);
    let location = self.location(file_link).dimmed().to_string();
    let state_link = self.state_link_in_parens();
    let local_hint = self.local_hint();
    let (icon, specifier) = match self.kind {
      Kind::Ignored => ("-".dimmed().to_string(), self.actual().dimmed().to_string()),
      Kind::Valid => ("-".dimmed().to_string(), self.actual()),
      Kind::Unfixable => (ui::icon::err(), self.actual().red().to_string()),
      Kind::Suspect => (ui::icon::warn(), self.actual().yellow().to_string()),
      Kind::Fixable => {
        let actual = self.actual().red();
        let arrow = ui::icon::dim_right_arrow();
        let expected = self.expected().dimmed();
        (ui::icon::err(), format!("{actual} {arrow} {expected}"))
      }
      Kind::Fixed => {
        let expected = self.expected();
        let arrow = ui::icon::dim_left_arrow();
        let actual = self.actual().dimmed();
        (ui::icon::ok(), format!("{expected} {arrow} {actual}"))
      }
    };
    ui::util::join_line(vec![&indent, &icon, &specifier, &location, &state_link, &local_hint])
  }

  fn actual(&self) -> String {
    if self.actual.is_empty() {
      "VERSION_IS_MISSING".yellow().to_string()
    } else {
      self.actual.to_string()
    }
  }

  fn expected(&self) -> String {
    self.expected.clone().unwrap_or_default()
  }

  fn local_hint(&self) -> String {
    if self.show_hints && self.is_local_instance {
      "(local)".purple().to_string()
    } else {
      "".to_string()
    }
  }

  fn location(&self, file_link: &str) -> String {
    let alias_info = if self.key != self.name {
      format!("of {}", self.key)
    } else if self.name != self.internal_name {
      format!("of {}", self.name)
    } else {
      "".to_string()
    };
    let path_to_prop = self.dependency_type_path.replace("/", ".");
    ui::util::join_line(vec![
      &alias_info,
      &"in".to_string(),
      &file_link.to_string(),
      &"at".to_string(),
      &path_to_prop,
    ])
  }

  /// If enabled, the reason code as a clickable link in parentheses
  fn state_link_in_parens(&self) -> String {
    match &self.state_name {
      Some(state_name) => {
        let state_link = ui::util::status_code_link(self.without_ansi, state_name);
        format!("({state_link})").dimmed().to_string()
      }
      None => "".to_string(),
    }
  }
}
