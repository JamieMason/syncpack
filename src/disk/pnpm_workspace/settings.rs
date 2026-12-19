use {
  crate::disk::{
    DiskIo, DiskIoError, File, YamlFile, location, package_map, parse_pnpm_yaml_file,
    pnpm_workspace::{PnpmWorkspaceError, selector::INCLUDE_KEY},
  },
  std::{
    io::ErrorKind,
    path::{Path, PathBuf},
  },
  yaml_serde::{Mapping, Value as YamlValue},
};

/// An included file as syncpack holds it, and its settings as pnpm reads them
pub struct SettingsFile {
  pub yaml: YamlFile,
  pub settings: Mapping,
}

/// The text of an included file, which is an error when it is missing
pub fn read_included_text<T: DiskIo>(io: &T, path: &Path) -> Result<File<String>, DiskIoError> {
  io.read_textfile(path)
    .unwrap_or_else(|| Err(DiskIoError::FileRead(ErrorKind::NotFound.into())))
}

/// Parse the text of an included file, named `spec` in errors
pub fn parse_included(spec: &str, raw: String, filepath: PathBuf) -> Result<SettingsFile, PnpmWorkspaceError> {
  parse_pnpm_yaml_file(raw, filepath)
    .map_err(|error| parse_error(spec, error))
    .map(with_empty_mapping_for_no_settings)
    .and_then(|yaml| included_settings(spec, &yaml.contents).map(|settings| SettingsFile { yaml, settings }))
    .and_then(|file| reject_nested_include(spec, file))
    .and_then(|file| reject_default_catalog_defined_twice(spec, &file.yaml.contents).map(|()| file))
}

/// The settings of a parsed file as pnpm reads them: merge keys applied,
/// tags dropped and every scalar key spelled as a string. `None` when the
/// file is not a mapping; the error is the problem, which never quotes the file.
pub fn settings_of(contents: &YamlValue) -> Result<Option<Mapping>, &'static str> {
  let mut value = contents.clone();
  value
    .apply_merge()
    .map_err(|_| "a merge key does not refer to a mapping")
    .and_then(|()| untag(value).ok_or("a mapping key is not a scalar"))
    .map(|value| match value {
      YamlValue::Mapping(settings) => Some(settings),
      YamlValue::Null => Some(Mapping::new()),
      _ => None,
    })
    .and_then(|settings| match settings.as_ref().and_then(|settings| settings.get("catalogs")) {
      None | Some(YamlValue::Null | YamlValue::Mapping(_)) => Ok(settings),
      Some(_) => Err(r#""catalogs" must be a mapping of catalogs"#),
    })
}

fn included_settings(spec: &str, contents: &YamlValue) -> Result<Mapping, PnpmWorkspaceError> {
  settings_of(contents)
    .map_err(|problem| PnpmWorkspaceError::ParseFragment {
      spec: spec.to_string(),
      problem: problem.to_string(),
    })
    .and_then(|settings| settings.ok_or_else(|| PnpmWorkspaceError::FragmentNotAMapping { spec: spec.to_string() }))
}

/// pnpm cannot tell which of `catalog` and `catalogs.default` is the default
/// catalog when one file defines both
pub fn reject_default_catalog_defined_twice(file: &str, contents: &YamlValue) -> Result<(), PnpmWorkspaceError> {
  let defines_catalog = contents
    .get("catalog")
    .and_then(|catalog| package_map("catalog", catalog))
    .is_some_and(|packages| !packages.is_empty());
  let defines_catalogs_default = contents
    .get("catalogs")
    .and_then(YamlValue::as_mapping)
    .is_some_and(|catalogs| catalogs.contains_key("default"));
  if defines_catalog && defines_catalogs_default {
    Err(PnpmWorkspaceError::DefaultCatalogDefinedTwice { file: file.to_string() })
  } else {
    Ok(())
  }
}

/// Never quotes the file, as yaml errors quote keys and values
fn parse_error(spec: &str, error: DiskIoError) -> PnpmWorkspaceError {
  let at = match &error {
    DiskIoError::YamlParse(error) => location(error),
    _ => String::new(),
  };
  PnpmWorkspaceError::ParseFragment {
    spec: spec.to_string(),
    problem: format!("it is not valid YAML{at}"),
  }
}

/// An empty file, or one of comments only, defines no settings
fn with_empty_mapping_for_no_settings(mut yaml: YamlFile) -> YamlFile {
  if yaml.contents.is_null() {
    yaml.contents = YamlValue::Mapping(Mapping::new());
  }
  yaml
}

fn reject_nested_include(spec: &str, file: SettingsFile) -> Result<SettingsFile, PnpmWorkspaceError> {
  if file.settings.contains_key(INCLUDE_KEY) {
    Err(PnpmWorkspaceError::NestedInclude { spec: spec.to_string() })
  } else {
    Ok(file)
  }
}

fn untag(value: YamlValue) -> Option<YamlValue> {
  match value {
    YamlValue::Tagged(tagged) => untag(tagged.value),
    YamlValue::Sequence(items) => items.into_iter().map(untag).collect::<Option<_>>().map(YamlValue::Sequence),
    YamlValue::Mapping(mapping) => mapping
      .into_iter()
      .map(|(key, value)| key_name(key).zip(untag(value)).map(|(key, value)| (YamlValue::String(key), value)))
      .collect::<Option<Mapping>>()
      .map(YamlValue::Mapping),
    scalar => Some(scalar),
  }
}

fn key_name(key: YamlValue) -> Option<String> {
  match key {
    YamlValue::String(name) => Some(name),
    YamlValue::Number(number) => Some(number.to_string()),
    YamlValue::Bool(flag) => Some(flag.to_string()),
    YamlValue::Null => Some("null".to_string()),
    YamlValue::Tagged(tagged) => key_name(tagged.value),
    YamlValue::Sequence(_) | YamlValue::Mapping(_) => None,
  }
}
