//! The commands of v13 which v14 does not have. Each prints what replaced
//! it and how to migrate, and fails.

use {
  crate::{context::Context, errors::SyncpackError},
  colored::{ColoredString, Colorize},
};

#[cfg(test)]
#[path = "deprecated_test.rs"]
mod deprecated_test;

/// What to tell someone who runs a command which v14 does not have.
pub struct Notice {
  /// The command, and what became of it.
  title: &'static str,
  /// Why it changed, as paragraphs of lines.
  explanation: &'static [fn() -> Vec<String>],
  /// The heading over the v13 and v14 commands.
  example_heading: &'static str,
  /// A way the command was run in v13.
  v13_command: &'static str,
  /// What to run in its place.
  v14_command: Replacement,
  /// Where the migration guide covers this command.
  url: &'static str,
}

/// What to run in v14 in place of a v13 command.
enum Replacement {
  Command(&'static str),
  NotYetImplemented,
}

pub const FIX_MISMATCHES: Notice = Notice {
  title: "fix-mismatches → fix",
  explanation: &[fix_commands_were_merged],
  example_heading: "Migration Example:",
  v13_command: "syncpack fix-mismatches",
  v14_command: Replacement::Command("syncpack fix"),
  url: "https://syncpack.dev/guide/migrate-v14/#fix-mismatches--fix",
};

pub const LINT_SEMVER_RANGES: Notice = Notice {
  title: "lint-semver-ranges → lint",
  explanation: &[lint_commands_were_merged, ranges_and_versions_are_checked_together],
  example_heading: "Migration Example:",
  v13_command: "syncpack lint-semver-ranges",
  v14_command: Replacement::Command("syncpack lint"),
  url: "https://syncpack.dev/guide/migrate-v14/#lint-semver-ranges--lint",
};

pub const LIST_MISMATCHES: Notice = Notice {
  title: "list-mismatches → lint",
  explanation: &[lint_commands_were_merged],
  example_heading: "Migration Example:",
  v13_command: "syncpack list-mismatches --types prod,dev",
  v14_command: Replacement::Command("syncpack lint --dependency-types prod,dev"),
  url: "https://syncpack.dev/guide/migrate-v14/#list-mismatches--lint",
};

pub const PROMPT: Notice = Notice {
  title: "prompt → Removed",
  explanation: &[prompt_is_not_yet_available, what_prompt_was_for],
  example_heading: "Status:",
  v13_command: "syncpack prompt",
  v14_command: Replacement::NotYetImplemented,
  url: "https://syncpack.dev/guide/migrate-v14/#prompt--removed",
};

pub const SET_SEMVER_RANGES: Notice = Notice {
  title: "set-semver-ranges → fix",
  explanation: &[fix_commands_were_merged, ranges_and_versions_are_checked_together],
  example_heading: "Migration Example:",
  v13_command: "syncpack set-semver-ranges",
  v14_command: Replacement::Command("syncpack fix"),
  url: "https://syncpack.dev/guide/migrate-v14/#set-semver-ranges--fix",
};

/// Print the notice for a command which v14 does not have. Always an error:
/// the command did not do what was asked of it.
pub fn run(_ctx: Context, notice: &Notice) -> Result<Context, SyncpackError> {
  eprint!("{}", render(notice));
  Err(SyncpackError::DeprecatedCommand)
}

/// The whole text of a notice, ending with a blank line
fn render(notice: &Notice) -> String {
  let mut lines = vec![
    "Deprecated in syncpack v14".red().bold().to_string(),
    String::new(),
    notice.title.yellow().bold().to_string(),
    String::new(),
  ];
  for paragraph in notice.explanation {
    lines.extend(paragraph());
    lines.push(String::new());
  }
  lines.extend([
    notice.example_heading.bold().to_string(),
    String::new(),
    format!("  {}", "# v13".dimmed()),
    format!("  {}", notice.v13_command.dimmed()),
    String::new(),
    format!("  {}", "# v14".dimmed()),
    format!("  {}", notice.v14_command.coloured()),
    String::new(),
    notice.url.blue().underline().to_string(),
  ]);
  lines.join("\n") + "\n\n"
}

impl Replacement {
  fn coloured(&self) -> ColoredString {
    match self {
      Self::Command(command) => command.cyan(),
      Self::NotYetImplemented => "# Not yet implemented".red(),
    }
  }
}

fn fix_commands_were_merged() -> Vec<String> {
  vec![
    format!(
      "{} and {} have been merged into a single {} command which autofixes",
      "fix-mismatches".cyan(),
      "set-semver-ranges".cyan(),
      "fix".green()
    ),
    format!(
      "issues found by {}. The {} command no longer fixes formatting, which is now handled",
      "syncpack lint".green(),
      "fix".green()
    ),
    format!("by {}.", "syncpack format".green()),
  ]
}

fn lint_commands_were_merged() -> Vec<String> {
  vec![
    format!(
      "{} and {} have been merged into a single {} command which checks",
      "list-mismatches".cyan(),
      "lint-semver-ranges".cyan(),
      "lint".green()
    ),
    "whether every specifier matches the semver group and version group they belong to.".to_string(),
    format!(
      "The {} command no longer checks formatting, which is now handled by {}.",
      "lint".green(),
      "syncpack format --check".green()
    ),
  ]
}

fn ranges_and_versions_are_checked_together() -> Vec<String> {
  vec![
    "It's no longer possible to manage semver ranges without also checking version mismatches,".to_string(),
    "because the two things are so closely linked. Changes to semver ranges affect which".to_string(),
    "versions are considered valid and can indirectly cause version mismatches, so they are".to_string(),
    format!(
      "now always checked and changed together via the {} and {} commands.",
      "lint".green(),
      "fix".green()
    ),
  ]
}

fn prompt_is_not_yet_available() -> Vec<String> {
  vec![
    format!(
      "The {} command is an interactive prompt which lists all current issues which syncpack",
      "prompt".cyan()
    ),
    "can't fix automatically. It is not yet available in v14 and will be added at a later date.".to_string(),
  ]
}

fn what_prompt_was_for() -> Vec<String> {
  vec![
    "Syncpack can't automatically fix mismatches between specifiers it does not support,".to_string(),
    "which are usually specifiers which are not semver, such as pnpm overrides, or complex".to_string(),
    format!("semver specifiers like {}.", "^1.2.3 || ^2.0.0".cyan()),
  ]
}
