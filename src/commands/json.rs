use {
  crate::{
    context::Context,
    dependency::Strategy,
    errors::SyncpackError,
    instance::{Instance, InstanceState, InvalidInstance, Severity, UnfixableInstance},
    json_pointer,
    source::Source,
    version_group::InstanceAction,
  },
  serde::Serialize,
  serde_json::Value,
  std::borrow::Cow,
};

#[cfg(test)]
#[path = "json_test.rs"]
mod json_test;

/// One line of `syncpack json` output. Holds only plain data copied or
/// borrowed from an `Instance`, which lets lines be serialised on several
/// threads (an `Instance` itself cannot be shared between them). The order
/// of the fields is the order of the keys in the output.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonInstance<'a> {
  dependency: &'a str,
  key: &'a str,
  dependency_group: &'a str,
  dependency_type: &'a str,
  package: Cow<'a, str>,
  property: Vec<String>,
  strategy: &'a Strategy,
  version_group: &'a str,
  preferred_semver_range: Option<String>,
  status_code: String,
  status_type: &'static str,
  severity: Severity,
  actual: JsonSpecifier<'a>,
  expected: Option<JsonSpecifier<'static>>,
  /// What a config dependency's catalog needs to define before this instance
  /// can use it
  #[serde(skip_serializing_if = "Option::is_none")]
  catalog_needs: Option<JsonSpecifier<'static>>,
}

#[derive(Serialize)]
struct JsonSpecifier<'a> {
  raw: Cow<'a, str>,
  r#type: &'static str,
}

impl<'a> JsonInstance<'a> {
  pub fn new(ctx: &'a Context, instance: &'a Instance, variant_label: &'a str) -> Self {
    let package = package_of(ctx, &ctx.sources.all[instance.source_idx().0]);
    let dependency_type = &instance.descriptor.dependency_type;
    Self {
      dependency: &instance.descriptor.name,
      key: &instance.descriptor.key,
      dependency_group: &instance.descriptor.internal_name,
      dependency_type: &dependency_type.name,
      package,
      property: json_pointer::keys(&dependency_type.path).filter(|key| !key.is_empty()).collect(),
      strategy: &dependency_type.strategy,
      version_group: variant_label,
      preferred_semver_range: instance.preferred_semver_range.as_ref().map(|range| range.unwrap()),
      status_code: instance.state.borrow().get_name(),
      status_type: instance.state.borrow().get_status_type(),
      severity: instance.severity.borrow().unwrap_or(Severity::None),
      actual: JsonSpecifier {
        raw: Cow::Borrowed(instance.descriptor.specifier.get_raw()),
        r#type: instance.descriptor.specifier.get_config_identifier(),
      },
      expected: instance.expected_specifier.borrow().as_ref().map(|expected| JsonSpecifier {
        raw: Cow::Owned(expected.get_raw().to_string()),
        r#type: expected.get_config_identifier(),
      }),
      catalog_needs: catalog_needs(instance),
    }
  }
}

fn catalog_needs(instance: &Instance) -> Option<JsonSpecifier<'static>> {
  match &*instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Unfixable(
      UnfixableInstance::MissingFromConfigDependencyCatalog { needs, .. }
      | UnfixableInstance::MissingFromCatalogInConfigDependency { needs },
    )) => Some(JsonSpecifier {
      raw: Cow::Owned(needs.get_raw().to_string()),
      r#type: needs.get_config_identifier(),
    }),
    _ => None,
  }
}

pub fn instance_to_json(ctx: &Context, instance: &Instance, variant_label: &str) -> Value {
  serde_json::to_value(JsonInstance::new(ctx, instance, variant_label)).expect("a JsonInstance is always valid JSON")
}

/// The `package` of an instance: the path of its package.json, or the name
/// of the yaml file it is in.
fn package_of<'a>(ctx: &'a Context, source: &'a Source) -> Cow<'a, str> {
  match source {
    Source::Package { file_idx, .. } => ctx.disk.package_json_files[*file_idx].filepath.to_string_lossy(),
    Source::PnpmYaml { .. } | Source::YarnRc => Cow::Borrowed(source.name()),
  }
}

/// The text of a line either side of the value of its `package`: the line
/// is `before`, then the package as JSON, then `after`, which ends with the
/// line break. Every instance of a dependency which is used in the same way
/// (see `Instance::is_used_like`) has the same two parts, so they are made
/// once for all of them.
struct LineParts {
  before: String,
  after: String,
}

impl LineParts {
  fn new(ctx: &Context, instance: &Instance, variant_label: &str) -> Self {
    // An empty `package` marks where the two parts meet. Inside a JSON
    // string a `"` is always escaped, so the marker can only be the key.
    const MARKER: &str = r#","package":"","#;
    let line = JsonInstance {
      package: Cow::Borrowed(""),
      ..JsonInstance::new(ctx, instance, variant_label)
    };
    let text = serde_json::to_string(&line).expect("a JsonInstance is always valid JSON");
    let at = text.find(MARKER).expect("a line has a package");
    let value_at = at + MARKER.len() - r#""","#.len();
    let mut after = String::with_capacity(text.len() - value_at - 1);
    after.push_str(&text[value_at + 2..]);
    after.push('\n');
    Self {
      before: text[..value_at].to_string(),
      after,
    }
  }
}

/// How many of the most recent `LineParts` of a dependency an instance is
/// compared with before it is given parts of its own. Instances arrive in
/// the order they are printed in, which keeps those used alike together.
const PARTS_COMPARED: usize = 8;

/// The text of `syncpack json` and whether any instance has an issue.
fn render(ctx: &Context) -> (String, bool) {
  let mut is_invalid = false;
  let strict = ctx.config.rcfile.strict;
  // The `package` of every source as JSON, worked out once for each file
  let packages: Vec<String> = ctx
    .sources
    .all
    .iter()
    .map(|source| serde_json::to_string(&package_of(ctx, source)).expect("a string is always valid JSON"))
    .collect();
  let mut parts: Vec<LineParts> = vec![];
  // The instance each of `parts` was made from
  let mut made_from: Vec<&Instance> = vec![];
  let mut text = String::new();

  ctx
    .version_groups
    .iter()
    .filter(|group| !group.is_ignored() || ctx.config.cli.show_ignored)
    .for_each(|group| {
      let variant_label = group.variant_label();
      group.get_sorted_dependencies(&ctx.config.cli.sort).for_each(|dep| {
        let first_of_dependency = parts.len();
        dep
          .get_sorted_instances(&ctx.instances, &ctx.sources.all)
          .for_each(|(_, instance)| {
            let action = group.resolve_action(instance, strict);
            if matches!(action, InstanceAction::Render(Severity::Error) | InstanceAction::Fix(_)) {
              is_invalid = true;
            }
            let compared_from = first_of_dependency.max(parts.len().saturating_sub(PARTS_COMPARED));
            let same_parts = (compared_from..parts.len()).rev().find(|i| made_from[*i].is_used_like(instance));
            let parts_idx = same_parts.unwrap_or_else(|| {
              parts.push(LineParts::new(ctx, instance, variant_label));
              made_from.push(instance);
              parts.len() - 1
            });
            text.push_str(&parts[parts_idx].before);
            text.push_str(&packages[instance.source_idx().0]);
            text.push_str(&parts[parts_idx].after);
          });
      });
    });

  (text, is_invalid)
}

pub fn run(ctx: Context) -> Result<Context, SyncpackError> {
  let (text, is_invalid) = render(&ctx);
  print!("{text}");

  if is_invalid { Err(ctx.issues_found()) } else { Ok(ctx) }
}
