use crate::env::Env;

#[test]
fn get_matches_the_exact_name_except_on_windows() {
  for os in ["linux", "macos"] {
    let env = Env::from_pairs(os, [("NPM_TOKEN", "tok")]);
    assert_eq!(env.get("NPM_TOKEN"), Some("tok"), "{os}");
    assert_eq!(env.get("npm_token"), None, "{os} is case-sensitive");
    assert_eq!(env.get("MISSING"), None, "{os}");
  }
  let env = Env::from_pairs("windows", [("Path", "p")]);
  assert_eq!(env.get("Path"), Some("p"));
  assert_eq!(env.get("PATH"), Some("p"));
  assert_eq!(env.get("path"), Some("p"));
  assert_eq!(env.get("MISSING"), None);
}

#[test]
fn get_keeps_an_empty_value_on_every_os() {
  for os in ["linux", "macos", "windows"] {
    let env = Env::from_pairs(os, [("X", "")]);
    assert_eq!(env.get("X"), Some(""), "{os}");
  }
  let env = Env::from_pairs("windows", [("X", "")]);
  assert_eq!(env.get("x"), Some(""));
}

#[test]
fn get_ignore_case_matches_any_case_on_every_os() {
  for os in ["linux", "macos", "windows"] {
    let env = Env::from_pairs(os, [("Npm_Config_Registry", "mixed")]);
    for query in ["NPM_CONFIG_REGISTRY", "npm_config_registry", "Npm_Config_Registry"] {
      assert_eq!(env.get_ignore_case(query), Some("mixed"), "{os} {query}");
    }
    assert_eq!(env.get_ignore_case("npm_config_cache"), None, "{os}");
  }
}

#[test]
fn get_ignore_case_prefers_the_all_lowercase_name_when_several_match() {
  let env = Env::from_pairs(
    "linux",
    [
      ("NPM_CONFIG_REGISTRY", "upper"),
      ("npm_config_registry", "lower"),
      ("Npm_Config_Registry", "mixed"),
    ],
  );
  for query in ["NPM_CONFIG_REGISTRY", "npm_config_registry", "Npm_Config_Registry"] {
    assert_eq!(env.get_ignore_case(query), Some("lower"), "{query}");
  }
}

// npm drops empty values before choosing a spelling: https://github.com/npm/cli/blob/v12.2.3/workspaces/config/lib/index.js lines 368-380
#[test]
fn get_ignore_case_skips_empty_values_before_choosing() {
  let rows = [
    (
      "empty lowercase does not hide a set uppercase",
      vec![("npm_config_registry", ""), ("NPM_CONFIG_REGISTRY", "https://x.example/")],
      Some("https://x.example/"),
    ),
    ("all empty", vec![("npm_config_registry", ""), ("NPM_CONFIG_REGISTRY", "")], None),
    (
      "lowercase still wins among non-empty",
      vec![("npm_config_registry", "lower"), ("NPM_CONFIG_REGISTRY", "upper")],
      Some("lower"),
    ),
  ];
  for (label, pairs, expected) in rows {
    let env = Env::from_pairs("linux", pairs);
    assert_eq!(env.get_ignore_case("NPM_CONFIG_REGISTRY"), expected, "{label}");
  }
}

#[test]
fn home_is_home_then_userprofile_and_never_empty() {
  let rows = [
    ("HOME only", vec![("HOME", "/h")], Some("/h")),
    ("HOME beats USERPROFILE", vec![("HOME", "/h"), ("USERPROFILE", "/u")], Some("/h")),
    ("USERPROFILE when HOME is unset", vec![("USERPROFILE", "/u")], Some("/u")),
    (
      "USERPROFILE when HOME is empty",
      vec![("HOME", ""), ("USERPROFILE", "/u")],
      Some("/u"),
    ),
    ("both empty", vec![("HOME", ""), ("USERPROFILE", "")], None),
  ];
  for (label, pairs, expected) in rows {
    let env = Env::from_pairs("linux", pairs);
    assert_eq!(env.home(), expected, "{label}");
  }
}

#[test]
fn debug_output_never_prints_values() {
  let env = Env::from_pairs("linux", [("NPM_TOKEN", "tok-env-9d41c7"), ("HOME", "/home/secret-user-3b8f")]);
  let dump = format!("{env:?}");
  for secret in ["tok-env-9d41c7", "/home/secret-user-3b8f"] {
    assert!(!dump.contains(secret), "{secret} leaked into {dump}");
  }
}
