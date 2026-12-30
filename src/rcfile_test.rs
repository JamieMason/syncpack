use {
  crate::{
    errors::UnsupportedConfigError,
    rcfile::{
      RawRcfile, Rcfile, compute_all_dependency_types,
      semver_group::AnySemverGroup,
      update_group::{AnyUpdateGroup, UpdateGroup, UpdatePolicy},
    },
    specifier::update_target::UpdateTarget,
    version_group::{AnyVersionGroup, VersionGroup},
  },
  serde_json::json,
};

#[test]
fn default_format_bugs_is_false() {
  let rcfile = Rcfile::default();
  assert!(!rcfile.format_bugs);
}

#[test]
fn raw_minimum_release_age_is_none_when_omitted() {
  let raw: RawRcfile = serde_json::from_value(json!({})).unwrap();
  assert_eq!(raw.minimum_release_age, None);
}

#[test]
fn raw_minimum_release_age_captures_user_value() {
  let raw: RawRcfile = serde_json::from_value(json!({ "minimumReleaseAge": 60 })).unwrap();
  assert_eq!(raw.minimum_release_age, Some(60));
}

#[test]
fn raw_minimum_release_age_exclude_captures_entries() {
  let raw: RawRcfile = serde_json::from_value(json!({ "minimumReleaseAgeExclude": ["foo", "@myorg/*", "bar@1.0.0 || 1.0.1"] })).unwrap();
  assert_eq!(
    raw.minimum_release_age_exclude,
    Some(vec!["foo".to_string(), "@myorg/*".to_string(), "bar@1.0.0 || 1.0.1".to_string()])
  );
}

#[test]
fn try_from_keeps_an_empty_minimum_release_age_exclude_list() {
  let raw: RawRcfile = serde_json::from_value(json!({ "minimumReleaseAgeExclude": [] })).unwrap();
  let rcfile = Rcfile::try_from(raw).unwrap();
  assert_eq!(rcfile.minimum_release_age_exclude, Some(vec![]));
}

#[test]
fn raw_rcfile_defaults_when_every_key_is_omitted() {
  let raw: RawRcfile = serde_json::from_value(json!({})).unwrap();
  assert!(raw.custom_types.is_empty());
  assert_eq!(raw.indent, None);
  assert_eq!(raw.minimum_release_age_exclude, None);
  assert!(raw.sort_packages);
  assert!(raw.source.is_empty());
  assert!(!raw.strict);
}

#[test]
fn try_from_uses_user_value_when_set() {
  let raw: RawRcfile = serde_json::from_value(json!({ "minimumReleaseAge": 60 })).unwrap();
  let rcfile = Rcfile::try_from(raw).unwrap();
  assert_eq!(rcfile.minimum_release_age, Some(60));
}

#[test]
fn try_from_preserves_zero_when_user_disables_filter() {
  let raw: RawRcfile = serde_json::from_value(json!({ "minimumReleaseAge": 0 })).unwrap();
  let rcfile = Rcfile::try_from(raw).unwrap();
  assert_eq!(rcfile.minimum_release_age, Some(0));
}

#[test]
fn default_format_repository_is_false() {
  let rcfile = Rcfile::default();
  assert!(!rcfile.format_repository);
}

#[test]
fn detects_v13_dependency_types_in_config() {
  let config_json = json!({
    "dependencyTypes": ["prod", "dev"],
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert!(rcfile.unknown_fields.contains_key("dependencyTypes"));
}

#[test]
fn detects_v13_specifier_types_in_config() {
  let config_json = json!({
    "specifierTypes": ["exact", "range"],
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert!(rcfile.unknown_fields.contains_key("specifierTypes"));
}

#[test]
fn detects_v13_lint_formatting_in_config() {
  let config_json = json!({
    "lintFormatting": true,
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert!(rcfile.unknown_fields.contains_key("lintFormatting"));
}

#[test]
fn detects_v13_lint_semver_ranges_in_config() {
  let config_json = json!({
    "lintSemverRanges": true,
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert!(rcfile.unknown_fields.contains_key("lintSemverRanges"));
}

#[test]
fn detects_v13_lint_versions_in_config() {
  let config_json = json!({
    "lintVersions": true,
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert!(rcfile.unknown_fields.contains_key("lintVersions"));
}

#[test]
fn detects_multiple_v13_properties_in_config() {
  let config_json = json!({
    "dependencyTypes": ["prod", "dev"],
    "specifierTypes": ["exact"],
    "lintFormatting": true,
    "lintSemverRanges": false,
    "lintVersions": true,
    "versionGroups": []
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert_eq!(rcfile.unknown_fields.len(), 5);
  assert!(rcfile.unknown_fields.contains_key("dependencyTypes"));
  assert!(rcfile.unknown_fields.contains_key("specifierTypes"));
  assert!(rcfile.unknown_fields.contains_key("lintFormatting"));
  assert!(rcfile.unknown_fields.contains_key("lintSemverRanges"));
  assert!(rcfile.unknown_fields.contains_key("lintVersions"));
}

#[test]
fn valid_v14_config_has_no_unknown_fields() {
  let config_json = json!({
    "versionGroups": [],
    "semverGroups": [],
    "indent": "  ",
    "source": ["packages/*/package.json"]
  });
  let rcfile: RawRcfile = serde_json::from_value(config_json).unwrap();
  assert_eq!(rcfile.unknown_fields.len(), 0);
}

#[test]
fn validate_unknown_fields_returns_deprecated_errors() {
  let raw: RawRcfile = serde_json::from_value(json!({
    "dependencyTypes": ["prod"],
    "specifierTypes": ["exact"],
    "lintFormatting": true,
    "lintSemverRanges": true,
    "lintVersions": true,
  }))
  .unwrap();
  let errors = raw.validate_unknown_fields().unwrap_err();
  assert_eq!(errors.len(), 5);
  for deprecated in [
    "dependencyTypes",
    "specifierTypes",
    "lintFormatting",
    "lintSemverRanges",
    "lintVersions",
  ] {
    assert!(
      errors
        .iter()
        .any(|e| matches!(e, UnsupportedConfigError::DeprecatedProperty { property, .. } if property == deprecated)),
      "{deprecated}"
    );
  }
}

#[test]
fn validate_unknown_fields_returns_unrecognised_errors() {
  let raw: RawRcfile = serde_json::from_value(json!({
    "notARealProperty": true,
  }))
  .unwrap();
  let errors = raw.validate_unknown_fields().unwrap_err();
  assert_eq!(errors.len(), 1);
  assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "notARealProperty"));
}

#[test]
fn validate_unknown_fields_returns_nested_unrecognised_errors() {
  let raw: RawRcfile = serde_json::from_value(json!({
    "versionGroups": [{ "label": "test", "notReal": true }],
    "semverGroups": [{ "range": "^", "bogus": 1 }],
  }))
  .unwrap();
  let errors = raw.validate_unknown_fields().unwrap_err();
  assert_eq!(errors.len(), 2);
  assert!(
    errors
      .iter()
      .any(|e| matches!(e, UnsupportedConfigError::UnrecognisedProperty { path } if path == "versionGroups[0].notReal"))
  );
  assert!(
    errors
      .iter()
      .any(|e| matches!(e, UnsupportedConfigError::UnrecognisedProperty { path } if path == "semverGroups[0].bogus"))
  );
}

#[test]
fn unsupported_config_errors_are_printed_one_per_line() {
  use crate::errors::UnsupportedConfigErrors;
  let unrecognised = |path: &str| UnsupportedConfigError::UnrecognisedProperty { path: path.to_string() };
  assert_eq!(
    UnsupportedConfigErrors(vec![unrecognised("a")]).to_string(),
    "Config property 'a' is not recognised"
  );
  assert_eq!(
    UnsupportedConfigErrors(vec![unrecognised("a"), unrecognised("b")]).to_string(),
    "Config property 'a' is not recognised\nConfig property 'b' is not recognised"
  );
}

#[test]
fn validate_unknown_fields_ok_when_valid() {
  let raw: RawRcfile = serde_json::from_value(json!({})).unwrap();
  assert!(raw.validate_unknown_fields().is_ok());
}

#[test]
fn try_from_no_longer_rejects_invalid_dependency_type() {
  // Dep-type validation lives in `Context::create`, not `TryFrom<RawRcfile>`,
  // so user-referenced catalog dep types resolve after discovery. A `RawRcfile`
  // referencing an unknown dep type parses cleanly here.
  let raw: RawRcfile = serde_json::from_value(json!({
    "versionGroups": [{
      "label": "test",
      "dependencyTypes": ["nonexistent"]
    }]
  }))
  .unwrap();
  assert!(Rcfile::try_from(raw).is_ok());
}

#[test]
fn context_create_rejects_invalid_dependency_type() {
  use crate::{
    context::{Context, ContextError},
    rcfile::from_disk::RcfileError,
    test::mock,
  };
  let config = mock::config_from_mock(json!({
    "versionGroups": [{
      "label": "test",
      "dependencyTypes": ["nonexistent"]
    }]
  }));
  let (disk, sources) = mock::disk_and_sources_from_mocks(vec![json!({"name": "pkg-a", "version": "0.0.0"})]);
  let err = Context::create(config, disk, sources, vec![]).unwrap_err();
  let ContextError::RcfileError(RcfileError::UnsupportedConfig(errs)) = err else {
    panic!("expected RcfileError::UnsupportedConfig");
  };
  assert!(
    errs
      .0
      .iter()
      .any(|e| matches!(e, UnsupportedConfigError::InvalidDependencyType { name } if name == "nonexistent"))
  );
}

#[test]
fn custom_type_with_explicit_source_parses() {
  use crate::{rcfile::compute_all_dependency_types, source::SourceKind};
  let raw: RawRcfile = serde_json::from_value(json!({
    "customTypes": {
      "x": { "strategy": "versionsByName", "path": "/x", "source": "PnpmWorkspace" }
    }
  }))
  .unwrap();
  let dep_types = compute_all_dependency_types(&raw.custom_types).expect("compute should succeed");
  let dt = dep_types
    .iter()
    .find(|dt| dt.name == "x")
    .expect("custom type x should produce a dep type");
  assert_eq!(dt.source, SourceKind::PnpmWorkspace);
  assert!(dt.catalog.is_none());
}

#[test]
fn custom_type_with_invalid_source_returns_error() {
  use crate::rcfile::compute_all_dependency_types;
  let raw: RawRcfile = serde_json::from_value(json!({
    "customTypes": {
      "x": { "strategy": "versionsByName", "path": "/x", "source": "BunYaml" }
    }
  }))
  .unwrap();
  let err = compute_all_dependency_types(&raw.custom_types).unwrap_err();
  match err {
    UnsupportedConfigError::InvalidSource { value } => assert_eq!(value, "BunYaml"),
    other => panic!("expected InvalidSource, got {other:?}"),
  }
}

#[test]
fn custom_type_without_source_field_defaults_package_json() {
  use crate::{rcfile::compute_all_dependency_types, source::SourceKind};
  let raw: RawRcfile = serde_json::from_value(json!({
    "customTypes": {
      "x": { "strategy": "versionsByName", "path": "/x" }
    }
  }))
  .unwrap();
  let dep_types = compute_all_dependency_types(&raw.custom_types).expect("compute should succeed");
  let dt = dep_types
    .iter()
    .find(|dt| dt.name == "x")
    .expect("custom type x should produce a dep type");
  assert_eq!(dt.source, SourceKind::PackageJson);
}

#[test]
fn rcfile_catalog_dep_type_names_uses_flag() {
  // Even a customType named "pnpmCatalogLike" (matching v2's prefix filter)
  // must NOT be treated as a catalog dep type — it isn't auto-generated and
  // its `catalog` is `None`.
  use crate::{
    catalog_name::CatalogName,
    dependency::{DependencyType, Strategy},
  };
  let mut rcfile = Rcfile::default();
  // Add a regular user dep type whose name happens to start with "pnpmCatalog".
  rcfile.all_dependency_types.push(DependencyType {
    name_path: None,
    name: "pnpmCatalogLike".to_string(),
    path: "/x".to_string(),
    strategy: Strategy::VersionsByName,
    source: crate::source::SourceKind::PackageJson,
    catalog: None,
    is_custom: false,
  });
  // Add an actual auto-gen catalog dep type.
  rcfile.all_dependency_types.push(DependencyType {
    name_path: None,
    name: "pnpmCatalog".to_string(),
    path: "/catalog".to_string(),
    strategy: Strategy::VersionsByName,
    source: crate::source::SourceKind::PnpmWorkspace,
    catalog: Some(CatalogName::Default),
    is_custom: false,
  });
  let names = rcfile.catalog_dep_type_names_for_test();
  assert_eq!(names, vec!["pnpmCatalog".to_string()]);
}

#[test]
fn semver_group_from_config_rejects_missing_required_fields() {
  let group: AnySemverGroup = serde_json::from_value(json!({
    "label": "bad group"
  }))
  .unwrap();
  let err = crate::rcfile::semver_group::SemverGroup::from_config(group).unwrap_err();
  assert!(matches!(err, UnsupportedConfigError::InvalidSemverGroup));
}

#[test]
fn update_group_parses_target_patch() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "target": "patch" })).unwrap();
  let parsed = UpdateGroup::from_config(group).unwrap();
  assert!(matches!(parsed.policy, UpdatePolicy::UpTo(UpdateTarget::Patch)));
}

#[test]
fn update_group_parses_target_minor() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "target": "minor" })).unwrap();
  let parsed = UpdateGroup::from_config(group).unwrap();
  assert!(matches!(parsed.policy, UpdatePolicy::UpTo(UpdateTarget::Minor)));
}

#[test]
fn update_group_parses_target_latest() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "target": "latest" })).unwrap();
  let parsed = UpdateGroup::from_config(group).unwrap();
  assert!(matches!(parsed.policy, UpdatePolicy::UpTo(UpdateTarget::Latest)));
}

#[test]
fn update_group_parses_is_ignored_true() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "isIgnored": true })).unwrap();
  let parsed = UpdateGroup::from_config(group).unwrap();
  assert!(matches!(parsed.policy, UpdatePolicy::Skip));
}

#[test]
fn update_group_rejects_neither_field() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "label": "x" })).unwrap();
  let err = UpdateGroup::from_config(group).unwrap_err();
  assert!(matches!(err, UnsupportedConfigError::InvalidUpdateGroup));
}

#[test]
fn update_group_rejects_both_fields() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "isIgnored": true, "target": "patch" })).unwrap();
  let err = UpdateGroup::from_config(group).unwrap_err();
  assert!(matches!(err, UnsupportedConfigError::InvalidUpdateGroup));
}

#[test]
fn update_group_rejects_unknown_target() {
  let group: AnyUpdateGroup = serde_json::from_value(json!({ "target": "nope" })).unwrap();
  let err = UpdateGroup::from_config(group).unwrap_err();
  assert!(matches!(err, UnsupportedConfigError::InvalidUpdateGroup));
}

#[test]
fn update_groups_unknown_field_raises_unrecognised_property() {
  let raw: RawRcfile = serde_json::from_value(json!({
    "updateGroups": [{ "target": "patch", "bogus": 1 }]
  }))
  .unwrap();
  let errors = raw.validate_unknown_fields().unwrap_err();
  assert_eq!(errors.len(), 1);
  assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "updateGroups[0].bogus"));
}

#[test]
fn version_group_from_config_rejects_invalid_policy() {
  let group: AnyVersionGroup = serde_json::from_value(json!({
    "label": "bad",
    "policy": "notAPolicy"
  }))
  .unwrap();
  let sources = crate::sources::Sources::new();
  let err = VersionGroup::from_config(group, 0, &sources).unwrap_err();
  assert!(matches!(err, UnsupportedConfigError::InvalidVersionGroupPolicy(p) if p == "notAPolicy"));
}

mod source_mode {
  use {
    crate::rcfile::{RawRcfile, Rcfile, SourceMode},
    serde_json::json,
  };

  #[test]
  fn raw_defaults_to_replace_when_omitted() {
    let raw: RawRcfile = serde_json::from_value(json!({})).unwrap();
    assert_eq!(raw.source_mode, SourceMode::Replace);
  }

  #[test]
  fn raw_parses_extend() {
    let raw: RawRcfile = serde_json::from_value(json!({ "sourceMode": "extend" })).unwrap();
    assert_eq!(raw.source_mode, SourceMode::Extend);
  }

  #[test]
  fn raw_parses_replace() {
    let raw: RawRcfile = serde_json::from_value(json!({ "sourceMode": "replace" })).unwrap();
    assert_eq!(raw.source_mode, SourceMode::Replace);
  }

  #[test]
  fn raw_rejects_invalid_value() {
    let result: Result<RawRcfile, _> = serde_json::from_value(json!({ "sourceMode": "merge" }));
    assert!(result.is_err(), "unknown sourceMode value must not deserialize");
  }

  #[test]
  fn not_flagged_as_unknown_field() {
    let raw: RawRcfile = serde_json::from_value(json!({ "sourceMode": "extend" })).unwrap();
    assert!(!raw.unknown_fields.contains_key("sourceMode"));
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn try_from_propagates_value() {
    let raw: RawRcfile = serde_json::from_value(json!({ "sourceMode": "extend" })).unwrap();
    let rcfile = Rcfile::try_from(raw).unwrap();
    assert_eq!(rcfile.source_mode, SourceMode::Extend);
  }

  #[test]
  fn try_from_default_is_replace() {
    let raw: RawRcfile = serde_json::from_value(json!({})).unwrap();
    let rcfile = Rcfile::try_from(raw).unwrap();
    assert_eq!(rcfile.source_mode, SourceMode::Replace);
  }
}

mod comment_properties {
  use {
    crate::{errors::UnsupportedConfigError, rcfile::RawRcfile},
    serde_json::json,
  };

  #[test]
  fn ignored_at_root() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "// why we pin react": "see issue #123",
      "//": "this is a comment",
      "// another note": true,
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn coexist_with_real_config() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "// note": "explanation",
      "indent": "  ",
      "source": ["packages/*/package.json"],
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
    assert_eq!(raw.indent, Some("  ".to_string()));
  }

  #[test]
  fn do_not_mask_errors_at_root() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "// note": "this is fine",
      "notARealProperty": true,
    }))
    .unwrap();
    let errors = raw.validate_unknown_fields().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "notARealProperty"));
  }

  #[test]
  fn ignored_in_custom_types() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "customTypes": {
        "myType": {
          "strategy": "versionsByName",
          "path": "myDeps",
          "// note": "this explains the custom type"
        }
      }
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn do_not_mask_errors_in_custom_types() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "customTypes": {
        "myType": {
          "strategy": "versionsByName",
          "path": "myDeps",
          "// note": "fine",
          "bogus": true
        }
      }
    }))
    .unwrap();
    let errors = raw.validate_unknown_fields().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "customTypes.myType.bogus"));
  }

  #[test]
  fn ignored_in_dependency_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "dependencyGroups": [{
        "aliasName": "group1",
        "// reason": "explain grouping"
      }]
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn do_not_mask_errors_in_dependency_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "dependencyGroups": [{
        "aliasName": "group1",
        "// reason": "fine",
        "bogus": true
      }]
    }))
    .unwrap();
    let errors = raw.validate_unknown_fields().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "dependencyGroups[0].bogus"));
  }

  #[test]
  fn ignored_in_semver_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "semverGroups": [{
        "range": "^",
        "// why": "pin everything"
      }]
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn do_not_mask_errors_in_semver_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "semverGroups": [{
        "range": "^",
        "// why": "fine",
        "bogus": 1
      }]
    }))
    .unwrap();
    let errors = raw.validate_unknown_fields().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "semverGroups[0].bogus"));
  }

  #[test]
  fn ignored_in_version_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "versionGroups": [{
        "label": "test",
        "// note": "explanation"
      }]
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }

  #[test]
  fn do_not_mask_errors_in_version_groups() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "versionGroups": [{
        "label": "test",
        "// note": "fine",
        "notReal": true
      }]
    }))
    .unwrap();
    let errors = raw.validate_unknown_fields().unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(matches!(&errors[0], UnsupportedConfigError::UnrecognisedProperty { path } if path == "versionGroups[0].notReal"));
  }

  #[test]
  fn ignored_across_all_nested_locations() {
    let raw: RawRcfile = serde_json::from_value(json!({
      "// root comment": "ok",
      "customTypes": {
        "myType": {
          "strategy": "versionsByName",
          "path": "myDeps",
          "// ct comment": "ok"
        }
      },
      "dependencyGroups": [{ "aliasName": "g", "// dg comment": "ok" }],
      "semverGroups": [{ "range": "^", "// sg comment": "ok" }],
      "versionGroups": [{ "label": "v", "// vg comment": "ok" }],
    }))
    .unwrap();
    assert!(raw.validate_unknown_fields().is_ok());
  }
}

fn raw_with_custom_types(custom_types: serde_json::Value) -> RawRcfile {
  serde_json::from_value(json!({ "customTypes": custom_types })).unwrap()
}

const RECOGNISED_STRATEGIES: [&str; 4] = ["name@version", "name~version", "version", "versionsByName"];

#[test]
fn custom_type_with_unrecognised_strategy_is_an_error_naming_the_type_and_the_valid_strategies() {
  let raw = raw_with_custom_types(json!({ "myType": { "strategy": "bogus", "path": "x" } }));
  let message = compute_all_dependency_types(&raw.custom_types).unwrap_err().to_string();
  for expected in ["myType", "bogus"].into_iter().chain(RECOGNISED_STRATEGIES) {
    assert!(message.contains(expected), "should mention '{expected}', got: {message}");
  }
}

#[test]
fn custom_type_strategy_must_match_exactly() {
  for strategy in ["", "VersionsByName", "versionsbyname", " version", "name~Version", "name@version "] {
    let raw = raw_with_custom_types(json!({ "myType": { "strategy": strategy, "path": "x" } }));
    let err = compute_all_dependency_types(&raw.custom_types).expect_err(&format!("strategy '{strategy}' should be rejected"));
    assert!(
      err.to_string().contains("myType"),
      "'{strategy}' error should name the type, got: {err}"
    );
  }
}

#[test]
fn every_recognised_strategy_is_valid() {
  for strategy in RECOGNISED_STRATEGIES {
    let raw = raw_with_custom_types(json!({ "myType": { "strategy": strategy, "namePath": "n", "path": "x" } }));
    assert!(
      compute_all_dependency_types(&raw.custom_types).is_ok(),
      "strategy '{strategy}' should be valid"
    );
  }
}

#[test]
fn name_path_is_not_required_by_strategies_that_do_not_read_it() {
  for strategy in ["name@version", "version", "versionsByName"] {
    let raw = raw_with_custom_types(json!({ "myType": { "strategy": strategy, "path": "x" } }));
    assert!(
      compute_all_dependency_types(&raw.custom_types).is_ok(),
      "strategy '{strategy}' should be valid without namePath"
    );
  }
}

#[test]
fn a_bad_custom_type_fails_the_config_even_beside_a_good_one() {
  let raw = raw_with_custom_types(json!({
    "good": { "strategy": "versionsByName", "path": "a" },
    "bad": { "strategy": "bogus", "path": "b" }
  }));
  let message = compute_all_dependency_types(&raw.custom_types).unwrap_err().to_string();
  assert!(message.contains("bad"), "should name the bad type, got: {message}");
  assert!(!message.contains("good"), "should not name the good type, got: {message}");
}

#[test]
fn invalid_custom_type_strategy_fails_rcfile_try_from() {
  for (custom_type, expected) in [
    (json!({ "strategy": "bogus", "path": "x" }), "bogus"),
    (json!({ "strategy": "name~version", "path": "x" }), "namePath"),
  ] {
    let raw = raw_with_custom_types(json!({ "myType": custom_type }));
    let message = Rcfile::try_from(raw).unwrap_err().to_string();
    assert!(
      message.contains("myType") && message.contains(expected),
      "should mention 'myType' and '{expected}', got: {message}"
    );
  }
}

#[test]
fn dependency_types_are_in_a_stable_order() {
  use crate::rcfile::compute_all_dependency_types;
  let raw: RawRcfile = serde_json::from_value(json!({
    "customTypes": {
      "b": { "strategy": "versionsByName", "path": "b" },
      "a": { "strategy": "versionsByName", "path": "a" }
    }
  }))
  .unwrap();
  let dep_types = compute_all_dependency_types(&raw.custom_types).expect("compute should succeed");
  let names: Vec<&str> = dep_types.iter().map(|dt| dt.name.as_str()).collect();
  assert_eq!(
    names,
    [
      "dev",
      "local",
      "overrides",
      "peer",
      "pnpmOverrides",
      "prod",
      "resolutions",
      "a",
      "b"
    ]
  );
}
