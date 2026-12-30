use {
  crate::{
    dependency::{DependencyType, Strategy},
    errors::UnsupportedConfigError,
    group_selector::GroupSelector,
    instance::{InstanceDescriptor, OverrideExemption},
    source::SourceKind,
    sources::SourceIdx,
    specifier::Specifier,
  },
  std::rc::Rc,
};

fn make_dep_type() -> DependencyType {
  DependencyType {
    name: "prod".to_string(),
    name_path: None,
    path: "/dependencies".to_string(),
    strategy: Strategy::VersionsByName,
    source: SourceKind::PackageJson,
    catalog: None,
    is_custom: false,
  }
}

fn descriptor(name: &str, is_local_dependency: bool) -> InstanceDescriptor {
  InstanceDescriptor {
    dependency_type: Rc::new(make_dep_type()),
    internal_name: name.into(),
    is_local_dependency,
    override_exemption: None,
    key: name.into(),
    name: name.into(),
    write_pointer: None,
    source_idx: SourceIdx(0),
    specifier: Specifier::new("1.0.0"),
    in_root_terms: false,
    from_root: None,
    is_in_config_dependency: false,
  }
}

fn selector(deps: Vec<&str>) -> GroupSelector {
  GroupSelector::new(
    deps.into_iter().map(|s| s.to_string()).collect(),
    vec![],
    "test".to_string(),
    vec![],
    vec![],
  )
}

const PKG_NAME: &str = "owner-pkg";

#[test]
fn local_keyword_includes_local_deps() {
  let s = selector(vec!["$LOCAL"]);
  assert!(s.can_add(&descriptor("bar", true), PKG_NAME));
  assert!(!s.can_add(&descriptor("baz", false), PKG_NAME));
}

#[test]
fn not_local_keyword_excludes_local_deps() {
  let s = selector(vec!["!$LOCAL"]);
  assert!(!s.can_add(&descriptor("bar", true), PKG_NAME));
  assert!(s.can_add(&descriptor("baz", false), PKG_NAME));
}

#[test]
fn local_plus_named_pattern_matches_either() {
  let s = selector(vec!["$LOCAL", "react"]);
  assert!(s.can_add(&descriptor("bar", true), PKG_NAME));
  assert!(s.can_add(&descriptor("react", false), PKG_NAME));
  assert!(!s.can_add(&descriptor("webpack", false), PKG_NAME));
}

#[test]
fn not_local_excludes_even_if_named_pattern_matches() {
  let s = selector(vec!["!$LOCAL", "react"]);
  assert!(!s.can_add(&descriptor("react", true), PKG_NAME));
  assert!(s.can_add(&descriptor("react", false), PKG_NAME));
  assert!(!s.can_add(&descriptor("webpack", false), PKG_NAME));
}

#[test]
fn empty_includes_with_not_local_includes_non_local_excludes_local() {
  let s = selector(vec!["!$LOCAL"]);
  assert!(s.can_add(&descriptor("anything", false), PKG_NAME));
  assert!(!s.can_add(&descriptor("local-pkg", true), PKG_NAME));
}

#[test]
fn dollar_local_literal_not_matched_as_pattern() {
  let s = selector(vec!["$LOCAL"]);
  assert!(!s.can_add(&descriptor("$LOCAL", false), PKG_NAME));
  assert!(s.can_add(&descriptor("some-local-pkg", true), PKG_NAME));
}

/// A prepared selector has to agree with matching the patterns directly, for
/// every combination of filters.
#[test]
fn a_prepared_selector_decides_exactly_as_direct_matching_does() {
  use crate::group_selector::Candidate;

  let names_and_keys: [(&str, &str); 9] = [
    ("react", "react"),
    ("react-dom", "react-dom"),
    ("@aws-sdk/client-s3", "@aws-sdk/client-s3"),
    ("ts-loader", "ts-loader"),
    ("owner-pkg", "owner-pkg"),
    ("lodash", "lodash"),
    ("", ""),
    ("react", "foo@1>react"),
    ("react", "lodash"),
  ];
  let names = names_and_keys.map(|(name, _)| name);
  let packages = ["owner-pkg", "@scope/app", "docs", "tools-build"];
  let dependency_filters: [&[&str]; 13] = [
    &[],
    &["**"],
    &["react"],
    &["react**", "!react-dom"],
    &["@aws-sdk/**"],
    &["**-loader"],
    &["$LOCAL"],
    &["!$LOCAL", "!lodash"],
    &["$LOCAL", "lodash", "!react"],
    &["foo@1>**"],
    &["react**", "!foo@1>react"],
    &["**>react"],
    &["react", "!foo@1>react"],
  ];
  let package_filters: [&[&str]; 5] = [&[], &["**"], &["owner-pkg"], &["@scope/**", "!docs"], &["!tools-**"]];
  let dependency_type_filters: [&[&str]; 3] = [&[], &["prod"], &["!prod"]];
  let specifier_type_filters: [&[&str]; 3] = [&[], &["exact"], &["!exact"]];
  let strings = |values: &[&str]| values.iter().map(|value| value.to_string()).collect::<Vec<String>>();

  let mut compared = 0;
  for dependencies in dependency_filters {
    for package_filter in package_filters {
      for dependency_types in dependency_type_filters {
        for specifier_types in specifier_type_filters {
          let selector = GroupSelector::new(
            strings(dependencies),
            strings(dependency_types),
            "test".to_string(),
            strings(package_filter),
            strings(specifier_types),
          );
          let prepared = selector.prepare(&names, &packages);
          for (name_position, (name, key)) in names_and_keys.iter().enumerate() {
            for (package_position, package) in packages.iter().enumerate() {
              for (is_local, exemption) in [false, true]
                .into_iter()
                .flat_map(|is_local| [None, Some(OverrideExemption::Scoped)].map(|exemption| (is_local, exemption)))
              {
                let descriptor = InstanceDescriptor {
                  key: (*key).into(),
                  override_exemption: exemption,
                  ..descriptor(name, is_local)
                };
                let candidate = Candidate::new(&descriptor, package);
                assert_eq!(
                  prepared.matches(&candidate, name_position, package_position),
                  selector.matches(&candidate),
                  "dependencies {dependencies:?} packages {package_filter:?} types {dependency_types:?} \
                   specifiers {specifier_types:?} for '{name}' with key '{key}' (local: {is_local}, \
                   override_exemption: {exemption:?}) in '{package}'"
                );
                compared += 1;
              }
            }
          }
        }
      }
    }
  }
  assert_eq!(compared, 13 * 5 * 3 * 3 * 9 * 4 * 2 * 2);
}

fn keyed_descriptor(name: &str, key: &str) -> InstanceDescriptor {
  InstanceDescriptor {
    key: key.into(),
    ..descriptor(name, false)
  }
}

#[test]
fn dependency_pattern_matches_the_raw_key_when_it_differs_from_the_name() {
  assert!(selector(vec!["foo@1>bar"]).can_add(&keyed_descriptor("bar", "foo@1>bar"), PKG_NAME));
  let glob = selector(vec!["foo@1>*"]);
  assert!(glob.can_add(&keyed_descriptor("bar", "foo@1>bar"), PKG_NAME));
  assert!(!glob.can_add(&keyed_descriptor("bar", "other@1>bar"), PKG_NAME));
}

#[test]
fn dependency_pattern_does_not_match_an_unrelated_name_and_key() {
  let s = selector(vec!["foo@2>bar"]);
  assert!(!s.can_add(&keyed_descriptor("bar", "foo@1>bar"), PKG_NAME));
}

#[test]
fn negated_dependency_pattern_excludes_by_raw_key() {
  let s = selector(vec!["!foo@1>bar"]);
  assert!(!s.can_add(&keyed_descriptor("bar", "foo@1>bar"), PKG_NAME));
  assert!(s.can_add(&keyed_descriptor("bar", "foo@2>bar"), PKG_NAME));
}

#[test]
fn exclusion_by_raw_key_wins_over_inclusion_by_name() {
  let s = selector(vec!["bar", "!foo@1>bar"]);
  assert!(!s.can_add(&keyed_descriptor("bar", "foo@1>bar"), PKG_NAME));
  assert!(s.can_add(&keyed_descriptor("bar", "foo@2>bar"), PKG_NAME));
}

fn scoped_descriptor(name: &str, key: &str) -> InstanceDescriptor {
  InstanceDescriptor {
    override_exemption: Some(OverrideExemption::Scoped),
    ..keyed_descriptor(name, key)
  }
}

#[test]
fn a_scoped_override_is_not_selected_by_its_name() {
  assert!(!selector(vec!["bar"]).can_add(&scoped_descriptor("bar", "foo@1>bar"), PKG_NAME));
  assert!(!selector(vec!["ba*"]).can_add(&scoped_descriptor("bar", "foo@1>bar"), PKG_NAME));
}

#[test]
fn a_scoped_override_is_selected_by_a_pattern_matching_its_key() {
  for pattern in ["foo@1>bar", "**>bar", "*>bar", "foo@1>*"] {
    assert!(
      selector(vec![pattern]).can_add(&scoped_descriptor("bar", "foo@1>bar"), PKG_NAME),
      "{pattern}"
    );
  }
}

#[test]
fn a_scoped_override_is_not_selected_without_a_positive_dependencies_pattern() {
  let cases: [&[&str]; 6] = [&[], &["**"], &["!foo"], &["$LOCAL"], &["!$LOCAL"], &["!$LOCAL", "!foo"]];
  for dependencies in cases {
    for is_local in [false, true] {
      let descriptor = InstanceDescriptor {
        is_local_dependency: is_local,
        ..scoped_descriptor("bar", "foo@1>bar")
      };
      assert!(
        !selector(dependencies.to_vec()).can_add(&descriptor, PKG_NAME),
        "{dependencies:?} (local: {is_local})"
      );
    }
  }
}

#[test]
fn a_scoped_override_is_excluded_by_its_key_and_not_by_its_name() {
  let scoped = scoped_descriptor("bar", "foo@1>bar");
  assert!(selector(vec!["**>bar", "!bar"]).can_add(&scoped, PKG_NAME));
  assert!(!selector(vec!["**>bar", "!foo@1>bar"]).can_add(&scoped, PKG_NAME));
}

#[test]
fn a_scoped_override_is_not_selected_by_a_group_with_no_dependencies() {
  let by_dependency_type = GroupSelector::new(vec![], vec!["prod".to_string()], "test".to_string(), vec![], vec![]);
  let by_package = GroupSelector::new(vec![], vec![], "test".to_string(), vec![PKG_NAME.to_string()], vec![]);
  let by_specifier_type = GroupSelector::new(vec![], vec![], "test".to_string(), vec![], vec!["exact".to_string()]);
  for group in [by_dependency_type, by_package, by_specifier_type] {
    assert!(!group.can_add(&scoped_descriptor("bar", "foo@1>bar"), PKG_NAME));
  }
}

#[test]
fn a_default_group_takes_a_scoped_override_and_a_dependencies_filter_still_needs_its_key() {
  let scoped = scoped_descriptor("bar", "foo@1>bar");
  assert!(selector(vec![]).admitting_scoped_overrides().can_add(&scoped, PKG_NAME));
  assert!(!selector(vec!["bar"]).admitting_scoped_overrides().can_add(&scoped, PKG_NAME));
  assert!(selector(vec!["**>bar"]).admitting_scoped_overrides().can_add(&scoped, PKG_NAME));
}

fn strings(values: &[&str]) -> Vec<String> {
  values.iter().map(|value| value.to_string()).collect()
}

#[test]
fn specifier_types_select_instances_by_how_their_version_is_written() {
  let exact = descriptor("foo", false);
  let range = InstanceDescriptor {
    specifier: Specifier::new("^1.0.0"),
    ..descriptor("foo", false)
  };
  let s = GroupSelector::new(vec![], vec![], "test".to_string(), vec![], strings(&["exact"]));
  assert!(s.can_add(&exact, PKG_NAME));
  assert!(!s.can_add(&range, PKG_NAME));
}

#[test]
fn a_negated_package_pattern_excludes_only_that_package() {
  let s = GroupSelector::new(vec![], vec![], "test".to_string(), strings(&["!docs"]), vec![]);
  assert!(!s.can_add(&descriptor("foo", false), "docs"));
  assert!(s.can_add(&descriptor("foo", false), PKG_NAME));
}

#[test]
fn dependency_types_must_name_a_known_dependency_type() {
  let known = [make_dep_type()];
  let valid = GroupSelector::new(vec![], strings(&["prod", "!prod"]), "test".to_string(), vec![], vec![]);
  assert!(valid.validate_dependency_types(&known).is_ok());
  let invalid = GroupSelector::new(vec![], strings(&["!nonexistent"]), "test".to_string(), vec![], vec![]);
  assert!(matches!(
    invalid.validate_dependency_types(&known),
    Err(UnsupportedConfigError::InvalidDependencyType { name }) if name == "nonexistent"
  ));
}
