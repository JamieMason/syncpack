//! The command the user asked for, and what each command needs done on its
//! behalf before and while it runs.

/// The command the user asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Subcommand {
  Fix,
  FixMismatches,
  Format,
  Json,
  Lint,
  LintSemverRanges,
  List,
  ListMismatches,
  Prompt,
  SetSemverRanges,
  Update,
}

/// What a command needs to have been checked before it runs.
#[derive(Debug, Eq, PartialEq)]
pub enum Inspection {
  /// How each package.json file is written.
  Formatting,
  /// Whether every instance follows the rules of its groups.
  Versions,
  /// Nothing: the command does not look at the project.
  Nothing,
}

impl Subcommand {
  /// Does this command ask the npm registry which versions exist? Only
  /// `update` does, so only it needs a registry client, the registry config
  /// and threads to wait for responses on.
  pub fn asks_the_registry(self) -> bool {
    matches!(self, Self::Update)
  }

  /// Does this command draw to the terminal itself and wait for the user?
  /// Only the logger asks, and not in the unit tests.
  #[cfg_attr(test, allow(dead_code))]
  pub fn draws_to_the_terminal(self) -> bool {
    matches!(self, Self::Update)
  }

  /// What must be checked before this command runs.
  pub fn inspection(self) -> Inspection {
    match self {
      Self::Fix | Self::Json | Self::Lint | Self::List | Self::Update => Inspection::Versions,
      Self::Format => Inspection::Formatting,
      Self::FixMismatches | Self::LintSemverRanges | Self::ListMismatches | Self::Prompt | Self::SetSemverRanges => Inspection::Nothing,
    }
  }

  /// Does this command print its whole report and return, so that its lines
  /// can be written together? `update` and `prompt` draw to the terminal and
  /// wait for the user, and print as they go.
  pub fn prints_its_report_at_once(self) -> bool {
    matches!(self, Self::Fix | Self::Format | Self::Lint | Self::List)
  }

  /// Does this command look at the dependencies in package.json files?
  /// `format` only looks at how the files are written, so for it no instance
  /// is read, matched against the groups or added to one. The config file is
  /// checked in full all the same.
  pub fn reads_instances(self) -> bool {
    !matches!(self, Self::Format)
  }
}
