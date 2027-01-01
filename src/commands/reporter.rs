use {
  crate::{
    cli::ReporterKind,
    commands::{json::instance_to_json, ui},
    context::Context,
    instance::Instance,
    json_pointer,
    logger::info_line,
    source::FormatMismatch,
    version_group::{DependencyCore, VersionGroup},
  },
  serde_json::{Value, json},
  std::path::Path,
};

pub trait FixReporter {
  fn on_group_header(&self, ctx: &Context, group: &VersionGroup);
  fn on_dependency(&self, ctx: &Context, dependency: &DependencyCore, variant: &str);
  fn on_instance(&self, ctx: &Context, instance: &Instance, variant: &str);
  fn on_no_issues(&self);
  fn on_unfixable_warning(&self);
}

pub trait FormatReporter {
  fn on_package_header(&self, ctx: &Context, name: &str, filepath: &Path, mismatch_count: usize);
  fn on_mismatch_fixed(&self, ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch);
  /// `actual` is the value the property has, if it has one.
  fn on_mismatch_unfixed(&self, ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch, actual: Option<&Value>);
  fn on_no_issues(&self);
}

/// The reporter which writes what `fix` did in the way the user asked for.
pub fn for_fix(kind: ReporterKind) -> &'static dyn FixReporter {
  match kind {
    ReporterKind::Pretty => &PrettyFixReporter,
    ReporterKind::Json => &JsonFixReporter,
  }
}

/// The reporter which writes what `format` found in the way the user asked
/// for.
pub fn for_format(kind: ReporterKind) -> &'static dyn FormatReporter {
  match kind {
    ReporterKind::Pretty => &PrettyFormatReporter,
    ReporterKind::Json => &JsonFormatReporter,
  }
}

// — Pretty implementations —

pub struct PrettyFixReporter;

impl FixReporter for PrettyFixReporter {
  fn on_group_header(&self, ctx: &Context, group: &VersionGroup) {
    ui::group::print_header(ctx, group);
  }

  fn on_dependency(&self, ctx: &Context, dependency: &DependencyCore, variant: &str) {
    ui::dependency::print_fixed(ctx, dependency, variant);
  }

  fn on_instance(&self, ctx: &Context, instance: &Instance, _variant: &str) {
    if ctx.config.cli.show_instances {
      ui::instance::print_fixed(ctx, instance);
    }
  }

  fn on_no_issues(&self) {
    ui::util::print_no_issues_found();
  }

  fn on_unfixable_warning(&self) {
    info_line!("");
    log::warn!("Some issues remain which cannot be fixed automatically, run syncpack lint to view them");
  }
}

pub struct PrettyFormatReporter;

impl FormatReporter for PrettyFormatReporter {
  fn on_package_header(&self, ctx: &Context, name: &str, filepath: &Path, mismatch_count: usize) {
    ui::package::print_invalid_package(ctx, name, filepath, mismatch_count);
  }

  fn on_mismatch_fixed(&self, ctx: &Context, _name: &str, _filepath: &Path, mismatch: &FormatMismatch) {
    ui::package::print_fixed(ctx, mismatch);
  }

  fn on_mismatch_unfixed(&self, ctx: &Context, _name: &str, _filepath: &Path, mismatch: &FormatMismatch, actual: Option<&Value>) {
    ui::package::print_invalid(ctx, mismatch, actual);
  }

  fn on_no_issues(&self) {
    ui::util::print_no_issues_found();
  }
}

// — JSON implementations —

pub struct JsonFixReporter;

impl FixReporter for JsonFixReporter {
  fn on_group_header(&self, _ctx: &Context, _group: &VersionGroup) {}

  fn on_dependency(&self, _ctx: &Context, _dependency: &DependencyCore, _variant: &str) {}

  fn on_instance(&self, ctx: &Context, instance: &Instance, variant: &str) {
    println!("{}", fix_line(ctx, instance, variant));
  }

  fn on_no_issues(&self) {}

  fn on_unfixable_warning(&self) {}
}

fn fix_line(ctx: &Context, instance: &Instance, variant: &str) -> String {
  serde_json::to_string(&instance_to_json(ctx, instance, variant)).unwrap()
}

#[cfg(test)]
#[path = "reporter_test.rs"]
mod reporter_test;

pub struct JsonFormatReporter;

fn mismatch_line(name: &str, filepath: &Path, mismatch: &FormatMismatch) -> String {
  let value = json!({
    "package": name,
    "filePath": filepath.to_string_lossy(),
    "property": json_property(&mismatch.property_path),
    "statusCode": format!("{:?}", mismatch.variant),
  });
  serde_json::to_string(&value).unwrap()
}

/// The keys of the property at the JSON pointer `path`.
fn json_property(path: &str) -> Vec<String> {
  json_pointer::keys(path).filter(|key| !key.is_empty()).collect()
}

impl FormatReporter for JsonFormatReporter {
  fn on_package_header(&self, _ctx: &Context, _name: &str, _filepath: &Path, _mismatch_count: usize) {}

  fn on_mismatch_fixed(&self, _ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch) {
    println!("{}", mismatch_line(name, filepath, mismatch));
  }

  fn on_mismatch_unfixed(&self, _ctx: &Context, name: &str, filepath: &Path, mismatch: &FormatMismatch, _actual: Option<&Value>) {
    println!("{}", mismatch_line(name, filepath, mismatch));
  }

  fn on_no_issues(&self) {}
}
