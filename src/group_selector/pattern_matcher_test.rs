use crate::group_selector::pattern_matcher::PatternMatcher;

#[test]
fn from_pattern_exact() {
  let matcher = PatternMatcher::from_pattern("react");
  assert!(matches!(matcher, PatternMatcher::Exact(_)));
  assert!(matcher.is_match("react"));
  assert!(!matcher.is_match("react-dom"));
  assert!(!matcher.is_match("preact"));
}

#[test]
fn from_pattern_prefix_with_slash_star_star() {
  let matcher = PatternMatcher::from_pattern("@aws-sdk/**");
  assert!(matches!(matcher, PatternMatcher::Prefix(_)));
  assert!(matcher.is_match("@aws-sdk/client-s3"));
  assert!(matcher.is_match("@aws-sdk/client-dynamodb"));
  assert!(!matcher.is_match("@aws-sdk"));
  assert!(!matcher.is_match("@aws"));
  assert!(!matcher.is_match("aws-sdk"));
}

#[test]
fn from_pattern_prefix_scoped_package() {
  let matcher = PatternMatcher::from_pattern("@types/**");
  assert!(matches!(matcher, PatternMatcher::Prefix(_)));
  assert!(matcher.is_match("@types/node"));
  assert!(matcher.is_match("@types/react"));
  assert!(!matcher.is_match("@types"));
  assert!(!matcher.is_match("types/node"));
}

#[test]
fn from_pattern_suffix_with_star_star_slash() {
  let matcher = PatternMatcher::from_pattern("**-loader");
  assert!(matches!(matcher, PatternMatcher::Suffix(_)));
  assert!(matcher.is_match("css-loader"));
  assert!(matcher.is_match("style-loader"));
  assert!(matcher.is_match("webpack-dev-loader"));
  assert!(!matcher.is_match("loader"));
  assert!(!matcher.is_match("css"));
}

#[test]
fn from_pattern_suffix_with_star_star() {
  let matcher = PatternMatcher::from_pattern("**-test");
  assert!(matches!(matcher, PatternMatcher::Suffix(_)));
  assert!(matcher.is_match("my-test"));
  assert!(matcher.is_match("another-test"));
  assert!(!matcher.is_match("test"));
}

#[test]
fn from_pattern_star_star_slash_matches_only_at_a_path_boundary() {
  let matcher = PatternMatcher::from_pattern("**/zoo");
  assert!(matches!(matcher, PatternMatcher::PathSuffix(_)));
  assert!(matcher.is_match("zoo"));
  assert!(matcher.is_match("@scope/zoo"));
  assert!(matcher.is_match("qar/zoo"));
  assert!(matcher.is_match("a/b/zoo"));
  assert!(!matcher.is_match("kazoo"));
  assert!(!matcher.is_match("@scope/kazoo"));
  assert!(!matcher.is_match("zoo/qar"));
}

#[test]
fn from_pattern_glob_complex() {
  let matcher = PatternMatcher::from_pattern("**/test/**");
  assert!(matches!(matcher, PatternMatcher::Glob(_)));
  assert!(matcher.is_match("foo/test/bar"));
  assert!(matcher.is_match("test/bar"));
  assert!(!matcher.is_match("test"));
}

#[test]
fn from_pattern_glob_with_question_mark() {
  let matcher = PatternMatcher::from_pattern("react?");
  assert!(matches!(matcher, PatternMatcher::Glob(_)));
  assert!(matcher.is_match("reacta"));
  assert!(matcher.is_match("react1"));
  assert!(!matcher.is_match("react"));
  assert!(!matcher.is_match("reactab"));
}

#[test]
fn from_pattern_glob_with_brackets() {
  let matcher = PatternMatcher::from_pattern("react[0-9]");
  assert!(matches!(matcher, PatternMatcher::Glob(_)));
  assert!(matcher.is_match("react1"));
  assert!(matcher.is_match("react9"));
  assert!(!matcher.is_match("react"));
  assert!(!matcher.is_match("reacta"));
}

#[test]
fn from_pattern_prefix_with_wildcard_in_prefix_falls_back_to_glob() {
  let matcher = PatternMatcher::from_pattern("@*/client/**");
  assert!(matches!(matcher, PatternMatcher::Glob(_)));
}

#[test]
fn from_pattern_suffix_with_wildcard_in_suffix_falls_back_to_glob() {
  let matcher = PatternMatcher::from_pattern("**/*-loader");
  assert!(matches!(matcher, PatternMatcher::Glob(_)));
}

#[test]
fn is_match_handles_empty_strings() {
  let exact = PatternMatcher::from_pattern("react");
  assert!(!exact.is_match(""));

  let prefix = PatternMatcher::from_pattern("@aws/**");
  assert!(!prefix.is_match(""));

  let suffix = PatternMatcher::from_pattern("**-loader");
  assert!(!suffix.is_match(""));
}

/// What `from_pattern` must select, beyond the shapes above
mod names {
  use crate::group_selector::pattern_matcher::PatternMatcher;

  fn selects(pattern: &str, name: &str) -> bool {
    PatternMatcher::from_pattern(pattern).is_match(name)
  }

  #[test]
  fn braces_extglobs_and_escapes_are_glob_syntax_not_part_of_an_exact_name() {
    assert!(selects("{react,lodash}", "react"));
    assert!(selects("@(react|lodash)", "lodash"));
    assert!(selects("@types/!(node)", "@types/react"));
    assert!(!selects("@types/!(node)", "@types/node"));
    assert!(selects("react\\-dom", "react-dom"));
  }

  #[test]
  fn a_single_star_or_question_mark_does_not_match_a_slash() {
    assert!(!selects("*", "@types/react"));
    assert!(!selects("*-loader", "@x/foo-loader"));
    assert!(!selects("react*", "react/jsx"));
    assert!(!selects("@types?react", "@types/react"));
    assert!(selects("*/react", "@types/react"));
  }

  #[test]
  fn double_star_next_to_other_characters_matches_anything_including_a_slash() {
    assert!(selects("**react**", "@types/react"));
    assert!(selects("**react**", "@react-aria/button"));
    assert!(selects("**react**", "react"));
    assert!(selects("**-loader", "@x/foo-loader"));
    assert!(selects("@aws**", "@aws-sdk/client/s3"));
    assert!(selects("**{react,vue}**", "@vue/runtime"));
    assert!(!selects("**react**", "@vue/runtime"), "still needs the letters in order");
  }

  #[test]
  fn double_star_between_slashes_matches_any_number_of_parts() {
    assert!(selects("@aws-sdk/**", "@aws-sdk/a/b"));
    assert!(selects("**/node", "@types/node"));
    assert!(selects("**/node", "node"));
    assert!(selects("@aws-sdk/**/b", "@aws-sdk/a/b"));
    assert!(!selects("@aws-sdk/**", "@aws-sdk"));
  }

  /// The patterns the `dependencies` docs give for every scoped override
  /// of `zoo`, against keys with plain and scoped parents
  #[test]
  fn the_documented_patterns_select_every_scoped_override_key() {
    for (pattern, key) in [
      ("**>zoo", "qar>zoo"),
      ("**>zoo", "@s/qar@1>zoo"),
      ("**>zoo", "a>@s/b>zoo"),
      ("zoo@*", "zoo@^1.0.0"),
      ("**>zoo@*", "qar>zoo@1"),
      ("**>zoo@*", "@s/qar@1>zoo@<2"),
      ("zoo:*", "zoo:1"),
      ("**/zoo", "qar/zoo"),
      ("**/zoo", "@s/qar/zoo"),
      ("**/zoo", "a/b/zoo"),
    ] {
      assert!(selects(pattern, key), "{pattern} {key}");
    }
    // A single `*` stops at a `/`
    assert!(!selects("*>zoo@*", "@s/qar>zoo@1"));
    assert!(!selects("*/zoo", "@s/qar/zoo"));
  }

  #[test]
  fn case_matters() {
    assert!(!selects("React", "react"));
  }

  /// `minimumReleaseAgeExclude` copies pnpm's and Bun's settings, which
  /// read globs their own way, so it keeps its own matching
  #[test]
  fn release_age_patterns_keep_their_matching() {
    let matcher = PatternMatcher::try_from_pattern("*").expect("a valid glob");
    assert!(matcher.is_match("@types/react"));
    assert!(matches!(PatternMatcher::try_from_pattern("{a,b}"), Ok(PatternMatcher::Exact(_))));
  }
}
