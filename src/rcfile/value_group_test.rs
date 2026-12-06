use {
  crate::{
    errors::UnsupportedConfigError,
    rcfile::{
      RawRcfile,
      value_group::{AnyValueGroup, ValueGroup},
    },
  },
  serde_json::{Value, json},
};

/// The error `ValueGroup::from_config` gives for `group`.
fn config_error(group: Value) -> UnsupportedConfigError {
  let group: AnyValueGroup = serde_json::from_value(group).unwrap();
  ValueGroup::from_config(group, 3).expect_err("the group is not valid")
}

/// The errors `validate_unknown_fields` finds in a config with `value_groups`.
fn unknown_field_errors(value_groups: Value) -> Vec<UnsupportedConfigError> {
  let raw: RawRcfile = serde_json::from_value(json!({ "valueGroups": value_groups })).unwrap();
  raw.validate_unknown_fields().err().unwrap_or_default()
}

#[test]
fn rejects_an_unrecognised_property() {
  let errors = unknown_field_errors(json!([{ "values": { "author": "Jo" }, "notReal": true }]));
  assert_eq!(errors.len(), 1);
  assert!(
    matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "valueGroups[0].notReal"),
    "{errors:?}"
  );
}

#[test]
fn explains_that_only_packages_can_be_selected() {
  for property in ["dependencies", "dependencyTypes", "specifierTypes", "isIgnored"] {
    let errors = unknown_field_errors(json!([{ "values": { "author": "Jo" }, property: [] }]));
    assert_eq!(errors.len(), 1, "{property}");
    assert!(
      matches!(
        &errors[0],
        UnsupportedConfigError::UnsupportedValueGroupProperty { path, hint }
          if *path == format!("valueGroups[0].{property}") && hint.contains("packages")
      ),
      "{errors:?}"
    );
  }
}

#[test]
fn rejects_a_key_which_is_not_a_valid_path() {
  for key in ["scripts..build", ".scripts", "scripts.", "", "scripts.build\\", "scripts.build\\n"] {
    let error = config_error(json!({ "values": { key: "tsc" } }));
    assert!(
      matches!(&error, UnsupportedConfigError::InvalidValueGroupKey { index: 3, key: actual, .. } if actual == key),
      "{key}: {error:?}"
    );
  }
}

#[test]
fn rejects_an_empty_key_within_a_value() {
  for value in [json!({ "": "tsc" }), json!({ "build": { "": "tsc" } })] {
    let error = config_error(json!({ "values": { "scripts": value } }));
    assert!(
      matches!(&error, UnsupportedConfigError::EmptyKeyInValueGroupValue { index: 3, key } if key == "scripts"),
      "{value}: {error:?}"
    );
  }
}

#[test]
fn says_that_a_key_cannot_be_empty() {
  let error = config_error(json!({ "values": { "exports": { "": "./index.js" } } }));
  assert_eq!(error.to_string(), "valueGroups[3].values.exports: a key cannot be empty");
}

#[test]
fn rejects_a_severity_for_any_other_status() {
  let error = config_error(json!({ "severity": { "PropertyIsBannedByValueGroup": "warn" }, "values": { "author": "Jo" } }));
  assert_eq!(
    error.to_string(),
    "severity key 'PropertyIsBannedByValueGroup' is not valid on a value group at valueGroups[3].severity.PropertyIsBannedByValueGroup. Permitted: PropertyIsNotInValueGroup."
  );
}

#[test]
fn the_severity_key_is_the_name_of_the_status() {
  assert_eq!(
    format!("{:?}", crate::source::FormatMismatchVariant::PropertyIsNotInValueGroup),
    super::NOT_LISTED_STATUS
  );
}

#[test]
fn rejects_a_group_with_no_values() {
  let error = config_error(json!({ "packages": ["pkg-a"] }));
  assert!(
    matches!(error, UnsupportedConfigError::ValueGroupHasNoValues { index: 3 }),
    "{error:?}"
  );
}

#[test]
fn rejects_an_unknown_strategy() {
  let error = serde_json::from_value::<AnyValueGroup>(json!({ "strategy": "overwrite", "values": { "a": 1 } })).unwrap_err();
  assert!(error.to_string().contains("expected `merge` or `replace`"), "{error}");
}
