use {
  crate::{
    commands::ui,
    context::Context,
    instance::{InstanceState, Severity, ValidInstance},
    logger::info_line,
    version_group::DependencyCore,
  },
  colored::*,
  itertools::Itertools,
  log::error,
};

pub fn print(ctx: &Context, dependency: &DependencyCore, group_variant: &str) {
  match line(ctx, dependency, group_variant) {
    Some(line) => info_line!("{line}"),
    None => {
      let name = &dependency.internal_name;
      error!("Dependency '{name}' has an unknown state, this is a bug in syncpack");
      unreachable!("Unknown Dependency State");
    }
  }
}

/// The line `print` prints for a dependency, without its line break.
/// `None` for a dependency whose state was never assigned.
pub fn line(ctx: &Context, dependency: &DependencyCore, group_variant: &str) -> Option<String> {
  let line = match &dependency.get_state(&ctx.instances) {
    InstanceState::Valid(ValidInstance::IsIgnored) => ignored_line(ctx, dependency, group_variant),
    InstanceState::Valid(_) => valid_line(ctx, dependency, group_variant),
    InstanceState::Invalid(_) => match max_severity(ctx, dependency) {
      // Every Invalid instance downgraded to Warn → render the rollup yellow
      // instead of red so the dep line matches the instance lines below.
      Some(Severity::Warn) | Some(Severity::None) | None => suspect_line(ctx, dependency, group_variant),
      _ => invalid_line(ctx, dependency, group_variant),
    },
    InstanceState::Suspect(_) => match max_severity(ctx, dependency) {
      Some(Severity::Error) | Some(Severity::Fix) => invalid_line(ctx, dependency, group_variant),
      _ => suspect_line(ctx, dependency, group_variant),
    },
    InstanceState::Unknown => return None,
  };
  Some(line)
}

/// Highest resolved severity across this dependency's instances, ranked
/// Error > Fix > Warn > None. `None` when no instance has been resolved.
fn max_severity(ctx: &Context, dependency: &DependencyCore) -> Option<Severity> {
  dependency
    .instances
    .iter()
    .filter_map(|idx| *ctx.instances[idx.0].severity.borrow())
    .max_by_key(|s| severity_rank(*s))
}

fn severity_rank(severity: Severity) -> u8 {
  match severity {
    Severity::None => 0,
    Severity::Warn => 1,
    Severity::Fix => 2,
    Severity::Error => 3,
  }
}

fn ignored_line(ctx: &Context, dependency: &DependencyCore, group_variant: &str) -> String {
  let (count_column, name, local_hint, alias_hint, _, _) = get_common_parts(ctx, dependency, group_variant);
  let name = name.dimmed().to_string();
  ui::util::join_line(vec![&count_column, &name, &local_hint, &alias_hint])
}

fn valid_line(ctx: &Context, dependency: &DependencyCore, group_variant: &str) -> String {
  let (count_column, name, local_hint, alias_hint, expected_specifier, _) = get_common_parts(ctx, dependency, group_variant);
  let expected_specifier = if !expected_specifier.is_empty() {
    expected_specifier.dimmed().to_string()
  } else {
    expected_specifier
  };
  ui::util::join_line(vec![&count_column, &name, &expected_specifier, &local_hint, &alias_hint])
}

fn invalid_line(ctx: &Context, dependency: &DependencyCore, group_variant: &str) -> String {
  let (count_column, name, local_hint, alias_hint, expected_specifier, status_codes) = get_common_parts(ctx, dependency, group_variant);
  let expected_specifier = if !expected_specifier.is_empty() {
    expected_specifier.red().to_string()
  } else {
    expected_specifier
  };
  let status_codes = if !status_codes.is_empty() {
    status_codes.dimmed().to_string()
  } else {
    status_codes
  };
  ui::util::join_line(vec![
    &count_column,
    &name,
    &expected_specifier,
    &local_hint,
    &alias_hint,
    &status_codes,
  ])
}

fn suspect_line(ctx: &Context, dependency: &DependencyCore, group_variant: &str) -> String {
  let (count_column, name, local_hint, alias_hint, expected_specifier, status_codes) = get_common_parts(ctx, dependency, group_variant);
  // let name = name.yellow().to_string();
  let expected_specifier = if !expected_specifier.is_empty() {
    expected_specifier.yellow().to_string()
  } else {
    expected_specifier
  };
  let status_codes = if !status_codes.is_empty() {
    status_codes.dimmed().to_string()
  } else {
    status_codes
  };
  ui::util::join_line(vec![
    &count_column,
    &name,
    &expected_specifier,
    &local_hint,
    &alias_hint,
    &status_codes,
  ])
}

pub fn print_fixed(ctx: &Context, dependency: &DependencyCore, group_variant: &str) {
  let (count_column, name, local_hint, alias_hint, expected_specifier, _) = get_common_parts(ctx, dependency, group_variant);
  let icon = if ctx.config.cli.show_instances {
    "".to_string()
  } else {
    ui::icon::ok()
  };
  let expected_specifier = if !expected_specifier.is_empty() {
    expected_specifier.dimmed().to_string()
  } else {
    expected_specifier
  };
  let line = ui::util::join_line(vec![&count_column, &icon, &name, &expected_specifier, &local_hint, &alias_hint]);
  info_line!("{line}");
}

fn get_invalid_status_codes_in_brackets(ctx: &Context, dependency: &DependencyCore) -> String {
  if !ctx.config.cli.show_status_codes {
    return "".to_string();
  }
  let links = dependency
    .get_states(&ctx.instances)
    .iter()
    .filter(|state| matches!(state, InstanceState::Invalid(_) | InstanceState::Suspect(_)))
    .map(|state| state.get_name())
    .unique()
    .map(|state_name| ui::util::get_status_code_link(ctx, &state_name))
    .sorted()
    .collect::<Vec<String>>();
  if links.is_empty() {
    "".to_string()
  } else {
    let links = links.join(", ");
    format!("({links})")
  }
}

fn get_common_parts(ctx: &Context, dependency: &DependencyCore, _group_variant: &str) -> (String, String, String, String, String, String) {
  let instances_len = dependency.instances.len();
  let count_column = ui::util::count_column(instances_len);
  let name = dependency.internal_name.to_string();
  let local_hint = get_local_hint(ctx, dependency);
  let alias_hint = get_alias_hint(dependency);
  let expected_specifier = if ctx.config.cli.show_instances {
    // don't repeat expected specifier when we are listing every instance
    "".to_string()
  } else {
    get_raw_expected_specifier(dependency)
  };
  let status_codes = if ctx.config.cli.show_instances {
    // don't list statuses when we are listing every instance
    "".to_string()
  } else {
    get_invalid_status_codes_in_brackets(ctx, dependency)
  };
  (count_column, name, local_hint, alias_hint, expected_specifier, status_codes)
}

pub fn get_alias_hint(dependency: &DependencyCore) -> String {
  if dependency.has_alias {
    "(aliased)".purple().to_string()
  } else {
    "".to_string()
  }
}

fn get_local_hint(ctx: &Context, dependency: &DependencyCore) -> String {
  if ctx.config.cli.show_hints && dependency.local_instance.borrow().is_some() {
    "(local)".purple().to_string()
  } else {
    "".to_string()
  }
}

fn get_raw_expected_specifier(dependency: &DependencyCore) -> String {
  dependency
    .expected
    .borrow()
    .as_ref()
    .map(|expected| expected.get_raw().to_string())
    .unwrap_or_default()
}
