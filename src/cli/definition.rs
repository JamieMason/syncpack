//! The commands and options which the command line accepts, and the help
//! text of each.

use {
  clap::{Arg, Command, builder::ValueParser, crate_description, crate_name, crate_version},
  color_print::cformat,
  std::{env, path::PathBuf},
};

pub(super) fn create() -> Command {
  Command::new(crate_name!())
    .about(crate_description!())
    .version(crate_version!())
    .subcommand(
      Command::new("lint")
        .about("Lint all versions and ranges and exit with 0 or 1 based on whether all files match your Syncpack configuration file")
        .after_long_help(additional_help())
        .arg(config_option("lint"))
        .arg(dependencies_option("lint"))
        .arg(dependency_types_option("lint"))
        .arg(log_levels_option("lint"))
        .arg(no_ansi_option("lint"))
        .arg(show_option_versions("lint"))
        .arg(sort_option("lint"))
        .arg(source_option("lint"))
        .arg(source_mode_option("lint"))
        .arg(specifier_types_option("lint")),
    )
    .subcommand(
      Command::new("fix")
        .about("Ensure that multiple packages requiring the same dependency use the same version")
        .after_long_help(additional_help())
        .arg(config_option("fix"))
        .arg(dependencies_option("fix"))
        .arg(dependency_types_option("fix"))
        .arg(dry_run_option("fix"))
        .arg(log_levels_option("fix"))
        .arg(no_ansi_option("fix"))
        .arg(reporter_option("fix"))
        .arg(show_option_versions("fix"))
        .arg(sort_option("fix"))
        .arg(source_option("fix"))
        .arg(source_mode_option("fix"))
        .arg(specifier_types_option("fix")),
    )
    .subcommand(
      Command::new("format")
        .about("Sort package.json fields into a predictable order and nested fields alphabetically")
        .after_long_help(additional_help())
        .arg(
          Arg::new("check")
            .long("check")
            .long_help(cformat!(r#"Lint formatting instead of fixing it"#))
            .action(clap::ArgAction::SetTrue),
        )
        .arg(config_option("format"))
        .arg(dry_run_option("format"))
        .arg(log_levels_option("format"))
        .arg(no_ansi_option("format"))
        .arg(reporter_option("format"))
        .arg(source_option("format"))
        .arg(source_mode_option("format")),
    )
    .subcommand(
      Command::new("update")
        .about("Update to the latest versions on the npm registry")
        .after_long_help(additional_help())
        .arg(
          Arg::new("check")
            .long("check")
            .long_help(cformat!(r#"Check versions are up to date instead of updating them"#))
            .conflicts_with("interactive")
            .action(clap::ArgAction::SetTrue),
        )
        .arg(
          Arg::new("no-cache")
            .long("no-cache")
            .long_help(cformat!(
              r#"Bypass the on-disk cache of npm registry responses

By default Syncpack caches registry responses for 30 minutes in
$XDG_CACHE_HOME/syncpack, else $HOME/.cache/syncpack, else the system
temp directory, to avoid repeat network calls. Pass this flag to skip
both reading and writing the cache."#
            ))
            .action(clap::ArgAction::SetTrue),
        )
        .arg(
          Arg::new("interactive")
            .long("interactive")
            .short('i')
            .long_help(cformat!(
              r#"Pick which updates to apply through an interactive prompt.

<bold><underline>Keys:</underline></bold>
<blue>↑↓</>          navigate
<blue>space</>       toggle
<blue>a</>           toggle all
<blue>enter</>       confirm and write
<blue>esc</>         cancel without writing"#
            ))
            .action(clap::ArgAction::SetTrue),
        )
        .arg(config_option("update"))
        .arg(dependencies_option("update"))
        .arg(dependency_types_option("update"))
        .arg(dry_run_option("update"))
        .arg(log_levels_option("update"))
        .arg(no_ansi_option("update"))
        .arg(source_option("update"))
        .arg(source_mode_option("update"))
        .arg(specifier_types_option("update"))
        .arg(target_option("update")),
    )
    .subcommand(
      Command::new("list")
        .about("Query and inspect all dependencies in your project, both valid and invalid")
        .after_long_help(additional_help())
        .arg(config_option("list"))
        .arg(dependencies_option("list"))
        .arg(dependency_types_option("list"))
        .arg(log_levels_option("list"))
        .arg(no_ansi_option("list"))
        .arg(show_option_list("list"))
        .arg(sort_option("list"))
        .arg(source_option("list"))
        .arg(source_mode_option("list"))
        .arg(specifier_types_option("list")),
    )
    .subcommand(
      Command::new("json")
        .about("Output all dependencies as flattened JSON objects")
        .after_long_help(additional_help())
        .arg(config_option("json"))
        .arg(dependencies_option("json"))
        .arg(dependency_types_option("json"))
        .arg(log_levels_option("json"))
        .arg(no_ansi_option("json"))
        .arg(sort_option("json"))
        .arg(source_option("json"))
        .arg(source_mode_option("json"))
        .arg(specifier_types_option("json")),
    )
    .subcommand(
      Command::new("list-mismatches")
        .about("DEPRECATED: Use 'syncpack lint' instead")
        .hide(true)
        .disable_help_flag(true)
        .disable_version_flag(true),
    )
    .subcommand(
      Command::new("lint-semver-ranges")
        .about("DEPRECATED: Use 'syncpack lint' instead")
        .hide(true)
        .disable_help_flag(true)
        .disable_version_flag(true),
    )
    .subcommand(
      Command::new("fix-mismatches")
        .about("DEPRECATED: Use 'syncpack fix' instead")
        .hide(true)
        .disable_help_flag(true)
        .disable_version_flag(true),
    )
    .subcommand(
      Command::new("set-semver-ranges")
        .about("DEPRECATED: Use 'syncpack fix' instead")
        .hide(true)
        .disable_help_flag(true)
        .disable_version_flag(true),
    )
    .subcommand(
      Command::new("prompt")
        .about("MISSING: Not yet implemented in v14")
        .hide(true)
        .disable_help_flag(true)
        .disable_version_flag(true),
    )
}

fn config_option(_command: &str) -> Arg {
  Arg::new("config")
    .long("config")
    .value_name("PATH")
    .value_parser(ValueParser::new(parse_config_path))
    .long_help(cformat!(
      r#"Path to a specific config file to use. When set, config file discovery is skipped."#
    ))
}

/// The path as given: whether it exists is checked when the config is loaded,
/// through the injected disk.
fn parse_config_path(raw: &str) -> Result<PathBuf, String> {
  Ok(PathBuf::from(raw))
}

fn dependencies_option(command: &str) -> Arg {
  let short_help = "Only include dependencies whose name matches this glob pattern";
  Arg::new("dependencies")
    .long("dependencies")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Important:</underline></bold>
You <underline>must</> add quotes around your filter so your shell doesn't
interpret it.

<bold><underline>Patterns:</underline></bold>
Patterns are read as minimatch reads them. <bold>*</> and <bold>?</> do not match a
"/", so <bold>*-loader</> does not match "@x/foo-loader". <bold>**</> next to other
characters matches anything, "/" included.

<bold><underline>Examples:</underline></bold>
<dim>Exact match for "react"</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies 'react'</>
<dim>Every name containing "react", scoped names such as "@types/react" included</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies '**react**'</>
<dim>All dependencies under the AWS SDK scope</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies '@aws-sdk/**'</>
<dim>Exact match for "react" or "webpack" (2 approaches)</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies 'react' --dependencies 'webpack'</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies '{has_braces}'</>
<dim>Every name containing "react" or "webpack" (2 approaches)</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies '**react**' --dependencies '**webpack**'</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependencies '**{has_braces}**'</>"#,
      has_braces = "{react,webpack}"
    ))
    .action(clap::ArgAction::Append)
    .value_name("dependency-name-pattern")
}

fn show_option_versions(command: &str) -> Arg {
  let short_help = "Control what information is displayed in terminal output";
  Arg::new("show")
    .long("show")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Values:</underline></bold>
<blue>instances</>  Show every instance of every dependency
<blue>hints</>      Show a hint alongside dependencies developed in this repo
<blue>statuses</>   Show specifically how/why a dependency or instance is valid or invalid
<blue>all</>        Shorthand to enable all of the above
<blue>none</>       Shorthand to disable all of the above

<bold><underline>Examples:</underline></bold>
<dim>Only opt into showing status codes</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show statuses</>
<dim>Show all instances, not just their names</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show instances</>
<dim>Show highest level of detail</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show all</>
<dim>Show lowest level of detail</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show none</>"#
    ))
    .value_delimiter(',')
    .value_parser(["hints", "instances", "statuses", "all", "none"])
    .value_name("comma-separated-detail-names")
    .default_value("all")
}

fn show_option_list(command: &str) -> Arg {
  let short_help = "Control what information is displayed in terminal output";
  Arg::new("show")
    .long("show")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Values:</underline></bold>
<blue>instances</>  Show every instance of every dependency
<blue>hints</>      Show a hint alongside dependencies developed in this repo
<blue>statuses</>   Show specifically how/why a dependency or instance is valid or invalid
<blue>all</>        Shorthand to enable all of the above
<blue>none</>       Shorthand to disable all of the above

<bold><underline>Examples:</underline></bold>
<dim>Only opt into showing status codes</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show statuses</>
<dim>Show all instances, not just their names</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show instances</>
<dim>Show ignored dependencies and instances</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show ignored</>
<dim>Show highest level of detail</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show all</>
<dim>Choose only some values</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show hints,statuses</>
<dim>Show lowest level of detail</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show none</>"#
    ))
    .value_delimiter(',')
    .value_parser(["hints", "ignored", "instances", "statuses", "all", "none"])
    .value_name("comma-separated-detail-names")
    .default_value("hints,statuses")
}

fn sort_option(command: &str) -> Arg {
  let short_help = "Change the order in which dependencies are displayed";
  Arg::new("sort")
    .long("sort")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>Sort by count, in descending order</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --sort count</>
<dim>Sort A-Z by name</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --sort name</>"#
    ))
    .action(clap::ArgAction::Set)
    .value_parser(["count", "name"])
    .value_name("choice")
    .default_value("name")
}

fn specifier_types_option(command: &str) -> Arg {
  let short_help = "Only include instances whose version specifiers are of the given type(s)";
  Arg::new("specifier-types")
    .long("specifier-types")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Values:</underline></bold>
<blue>alias</>               <yellow>npm:@preact/compat</>
<blue>exact</>               <yellow>1.2.3</>, <yellow>1.2.3-alpha</>, <yellow>1.2.3-rc.1</>
<blue>file</>                <yellow>file:./path/to/package</>
<blue>git</>                 <yellow>git+https://github.com/user/repo.git</>
<blue>latest</>              <yellow>latest</>, <yellow>*</>
<blue>major</>               <yellow>1</>
<blue>minor</>               <yellow>1.2</>
<blue>missing</>             A local package.json with a missing .version
<blue>range</>               <yellow>^1.2.3</>, <yellow>^1.2.3-alpha</>, <yellow>^1.2.3-rc.1</>
<blue>range-complex</>       <yellow>^1.2.3-alpha || ~1.2.3-rc.1</>
<blue>range-major</>         <yellow>^1</>
<blue>range-minor</>         <yellow>^1.2</>
<blue>tag</>                 <yellow>alpha</>
<blue>unsupported</>         <yellow>wtf|#|broken</>
<blue>url</>                 <yellow>https://example.com/package</>
<blue>workspace-protocol</>  <yellow>workspace:*</>

<bold><underline>Examples:</underline></bold>
<dim>Exact versions only</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show instances --specifier-types exact
<dim>Missing or unsupported versions</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show instances --specifier-types missing,unsupported
<dim>Latest or workspace protocol only</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --show instances --specifier-types latest,workspace-protocol"#
    ))
    .value_delimiter(',')
    .value_parser([
      "alias",
      "exact",
      "file",
      "git",
      "latest",
      "major",
      "minor",
      "missing",
      "range",
      "range-complex",
      "range-major",
      "range-minor",
      "tag",
      "unsupported",
      "url",
      "workspace-protocol",
    ])
    .value_name("comma-separated-specifier-type-names")
}

fn dependency_types_option(command: &str) -> Arg {
  let short_help = "Only include dependencies of the given type(s)";
  Arg::new("dependency-types")
    .long("dependency-types")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Built-in Types:</underline></bold>
<blue>dev</>            devDependencies
<blue>local</>          version
<blue>overrides</>      overrides
<blue>peer</>           peerDependencies
<blue>pnpmOverrides</>  overrides (in pnpm-workspace.yaml)
<blue>prod</>           dependencies
<blue>resolutions</>    resolutions

<bold><underline>Custom Types:</underline></bold>
See <blue>https://syncpack.dev/config/custom-types/</>

<bold><underline>Examples:</underline></bold>
<dim>devDependencies only</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependency-types dev
<dim>dependencies and devDependencies only</>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dependency-types dev,prod"#
    ))
    .value_delimiter(',')
    .value_name("comma-separated-dependency-type-names")
}

fn reporter_option(command: &str) -> Arg {
  let short_help = "Set the output format for the command";
  Arg::new("reporter")
    .long("reporter")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>Output as newline-delimited JSON</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --reporter json</>"#
    ))
    .value_parser(["pretty", "json"])
    .value_name("reporter-name")
    .default_value("pretty")
}

fn dry_run_option(command: &str) -> Arg {
  let short_help = "Simulate changes without writing them to disk";
  Arg::new("dry-run")
    .long("dry-run")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --dry-run</>"#
    ))
    .action(clap::ArgAction::SetTrue)
}

fn log_levels_option(command: &str) -> Arg {
  let short_help = "Control how detailed the log output should be";
  Arg::new("log-levels")
    .long("log-levels")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>Turn off logging completely</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --log-levels off</>
<dim>Only show verbose debugging logs</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --log-levels debug</>
<dim>Show everything</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --log-levels error,warn,info,debug</>"#
    ))
    .value_delimiter(',')
    .value_parser(["off", "error", "warn", "info", "debug"])
    .value_name("comma-separated-log-level-names")
    .default_value("error,warn,info")
}

fn no_ansi_option(command: &str) -> Arg {
  let short_help = "Disable ANSI colored output and terminal hyperlinks";
  Arg::new("no-ansi")
    .long("no-ansi")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --no-ansi</>"#
    ))
    .action(clap::ArgAction::SetTrue)
}

fn source_option(command: &str) -> Arg {
  let short_help = "A list of quoted glob patterns for package.json files to read from";
  Arg::new("source")
    .long("source")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --source 'package.json' --source 'apps/*/package.json'</>

<bold><underline>Resolving Packages:</underline></bold>
Patterns are discovered in the following order, first one wins:

1. <blue>--source</> CLI options
2. <blue>.source</> property of your syncpack config file
3. <blue>.workspaces.packages</> property of package.json (yarn)
4. <blue>.workspaces</> property of package.json (npm and yarn)
5. <blue>.packages</> property of pnpm-workspace.yaml
6. <blue>.packages</> property of lerna.json
7. Default to <blue>["package.json","packages/*/package.json"]</>

Pass <blue>--source-mode extend</> to *append* your patterns to the discovered
ones instead of replacing them."#
    ))
    .action(clap::ArgAction::Append)
    .value_parser(ValueParser::new(validate_source))
    .value_name("file-pattern")
}

fn source_mode_option(command: &str) -> Arg {
  let short_help = "How --source patterns combine with workspace discovery";
  Arg::new("source-mode")
    .long("source-mode")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Values:</underline></bold>
- <blue>replace</> (default): your <blue>--source</> patterns replace workspace
  discovery entirely.
- <blue>extend</>: your <blue>--source</> patterns are appended to the
  discovered patterns (npm/yarn/pnpm/lerna).

<bold><underline>Example:</underline></bold>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --source-mode extend --source 'extra/package.json'</>"#
    ))
    .action(clap::ArgAction::Set)
    .value_parser(["replace", "extend"])
    .value_name("mode")
}

fn target_option(command: &str) -> Arg {
  let short_help = "Limit updates to only those within the semver portion";
  Arg::new("target")
    .long("target")
    .help(short_help)
    .long_help(cformat!(
      r#"{short_help}

<bold><underline>Examples:</underline></bold>
<dim>Accept any update in latest (x.x.x)</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --target latest</>
<dim>Only update minor versions (1.x.x)</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --target minor</>
<dim>Only update patch versions (1.2.x)</dim>
<dim>$</dim> <blue><bold>syncpack {command}</bold> --target patch</>"#
    ))
    .action(clap::ArgAction::Set)
    .value_parser(["latest", "minor", "patch"])
    .value_name("greediness")
    .default_value("latest")
}

fn additional_help() -> String {
  cformat!(
    r#"<bold><underline>References:</underline></bold>
- Documentation: <blue><underline>https://syncpack.dev</></>"#
  )
}

fn validate_source(value: &str) -> Result<String, String> {
  if value.ends_with(".json") {
    Ok(value.to_string())
  } else {
    Err("must end with '.json'".to_string())
  }
}
