use {
  crate::{
    dependency::{DependencyType, Strategy},
    group_selector::GroupSelector,
    instance::InstanceDescriptor,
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
    is_catalog_definition: false,
  }
}

fn descriptor(name: &str, is_local_dependency: bool) -> InstanceDescriptor {
  InstanceDescriptor {
    dependency_type: Rc::new(make_dep_type()),
    internal_name: name.into(),
    is_local_dependency,
    key: name.into(),
    name: name.into(),
    source_idx: SourceIdx(0),
    specifier: Specifier::new("1.0.0"),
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
  let dependency_filters: [&[&str]; 11] = [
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
              for is_local in [false, true] {
                let descriptor = InstanceDescriptor {
                  key: (*key).into(),
                  ..descriptor(name, is_local)
                };
                let candidate = Candidate::new(&descriptor, package);
                assert_eq!(
                  prepared.matches(&candidate, name_position, package_position),
                  selector.matches(&candidate),
                  "dependencies {dependencies:?} packages {package_filter:?} types {dependency_types:?} \
                   specifiers {specifier_types:?} for '{name}' with key '{key}' (local: {is_local}) in '{package}'"
                );
                compared += 1;
              }
            }
          }
        }
      }
    }
  }
  assert_eq!(compared, 11 * 5 * 3 * 3 * 9 * 4 * 2);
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
