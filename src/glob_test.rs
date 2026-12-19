//! Expected answers are minimatch 11's own, for each pattern against every
//! path in `PATHS`. Patterns starting with `!` are left out, minimatch reads
//! that as negating the whole pattern and callers handle it themselves. So
//! are `./a` and `a/./b`, which minimatch does not match but node-glob does.

use super::{Glob, has_magic};

const PATHS: &[&str] = &[
  "a",
  "b",
  "ab",
  "abc",
  "a.b",
  ".a",
  ".hidden",
  "x[1]",
  "x1",
  "a/b",
  "a/b/c",
  "a/.b/c",
  ".a/b",
  "a/b/c/d",
  "A",
  "foo-loader",
  "@x/foo-loader",
  "@types/node",
  "lodash.get",
  "a-1",
  "a-10",
  "a-2",
  "c",
  "(a)",
  "a,b",
  "a{b",
  "a\\b",
  "*",
  "a b",
  "abab",
  "aab",
  "e",
  "é",
];

const CASES: &[(&str, &[&str])] = &[
  (
    "*",
    &[
      "a",
      "b",
      "ab",
      "abc",
      "a.b",
      "x[1]",
      "x1",
      "A",
      "foo-loader",
      "lodash.get",
      "a-1",
      "a-10",
      "a-2",
      "c",
      "(a)",
      "a,b",
      "a{b",
      "a\\b",
      "*",
      "a b",
      "abab",
      "aab",
      "e",
      "é",
    ],
  ),
  (
    "**",
    &[
      "a",
      "b",
      "ab",
      "abc",
      "a.b",
      "x[1]",
      "x1",
      "a/b",
      "a/b/c",
      "a/b/c/d",
      "A",
      "foo-loader",
      "@x/foo-loader",
      "@types/node",
      "lodash.get",
      "a-1",
      "a-10",
      "a-2",
      "c",
      "(a)",
      "a,b",
      "a{b",
      "a\\b",
      "*",
      "a b",
      "abab",
      "aab",
      "e",
      "é",
    ],
  ),
  ("a", &["a"]),
  (
    "a*",
    &[
      "a", "ab", "abc", "a.b", "a-1", "a-10", "a-2", "a,b", "a{b", "a\\b", "a b", "abab", "aab",
    ],
  ),
  ("*a", &["a"]),
  ("*b*", &["b", "ab", "abc", "a.b", "a,b", "a{b", "a\\b", "a b", "abab", "aab"]),
  ("**b**", &["b", "ab", "abc", "a.b", "a,b", "a{b", "a\\b", "a b", "abab", "aab"]),
  ("a/*", &["a/b"]),
  ("a/**", &["a/b", "a/b/c", "a/b/c/d"]),
  ("a/**/c", &["a/b/c"]),
  ("**/c", &["a/b/c", "c"]),
  ("*/b", &["a/b"]),
  ("a/*/c", &["a/b/c"]),
  ("?", &["a", "b", "A", "c", "*", "e", "é"]),
  ("??", &["ab", "x1"]),
  ("a?", &["ab"]),
  ("[ab]", &["a", "b"]),
  ("[!ab]", &["A", "c", "*", "e", "é"]),
  ("[^ab]", &["A", "c", "*", "e", "é"]),
  ("[a-c]", &["a", "b", "c"]),
  ("[[:alpha:]]", &["a", "b", "A", "c", "e", "é"]),
  ("[[:digit:]]*", &[]),
  ("x\\[1\\]", &["x[1]"]),
  ("x[1]", &["x1"]),
  ("x[", &[]),
  ("x[]", &[]),
  ("\\*", &["*"]),
  ("a\\*", &[]),
  ("{a,b}", &["a", "b"]),
  ("{a,b}{,c}", &["a", "b"]),
  ("a{,/b}", &["a", "a/b"]),
  ("a/{b,b/c}", &["a/b", "a/b/c"]),
  ("{a..c}", &["a", "b", "c"]),
  ("a-{1..2}", &["a-1", "a-2"]),
  ("a-{01..10}", &["a-10"]),
  ("a-{1..10..9}", &["a-1", "a-10"]),
  ("{a}", &[]),
  ("{}", &[]),
  ("a{b", &["a{b"]),
  ("@(a|b)", &["a", "b"]),
  ("?(a)b", &["b", "ab"]),
  ("*(a)b", &["b", "ab", "aab"]),
  ("*(ab)", &["ab", "abab"]),
  ("+(a)b", &["ab", "aab"]),
  ("+(a|b)", &["a", "b", "ab", "abab", "aab"]),
  (
    "a!(b)",
    &["a", "abc", "a.b", "a-1", "a-10", "a-2", "a,b", "a{b", "a\\b", "a b", "abab", "aab"],
  ),
  ("a/!(b)", &[]),
  ("@(a|ab)c", &["abc"]),
  ("*.*", &["a.b", "lodash.get"]),
  (".*", &[".a", ".hidden"]),
  (".a/*", &[".a/b"]),
  ("**/.b/*", &["a/.b/c"]),
  ("a/.*/c", &["a/.b/c"]),
  ("a//b", &["a/b"]),
  ("a/b/../b", &["a/b"]),
  ("a/../a", &["a"]),
  ("*/../a", &["a"]),
  ("é", &["é"]),
  ("a b", &["a b"]),
  ("*-loader", &["foo-loader"]),
  ("**-loader", &["foo-loader"]),
  ("@x/*", &["@x/foo-loader"]),
  ("@types/**", &["@types/node"]),
  ("**/node", &["@types/node"]),
  ("lodash?get", &["lodash.get"]),
  ("(a)", &["(a)"]),
  ("a,b", &["a,b"]),
  ("a{b", &["a{b"]),
  (
    "@(a|b)*",
    &[
      "a", "b", "ab", "abc", "a.b", "a-1", "a-10", "a-2", "a,b", "a{b", "a\\b", "a b", "abab", "aab",
    ],
  ),
  ("*(a|b)", &["a", "b", "ab", "abab", "aab"]),
  ("[a-]", &["a"]),
  ("[]a]", &["a"]),
  ("[!]]", &["a", "b", "A", "c", "*", "e", "é"]),
];

fn matches(glob: &Glob, path: &str) -> bool {
  glob.is_match(&path.split('/').collect::<Vec<_>>())
}

#[test]
fn matches_what_minimatch_matches() {
  let failures: Vec<String> = CASES
    .iter()
    .filter_map(|(pattern, expected)| {
      let glob = Glob::new(pattern, false);
      let actual: Vec<&str> = PATHS.iter().copied().filter(|path| matches(&glob, path)).collect();
      (actual != *expected).then(|| format!("{pattern:<16} expected {expected:?}\n{:<16} actual   {actual:?}", ""))
    })
    .collect();
  assert!(
    failures.is_empty(),
    "{} of {} patterns differ:\n{}",
    failures.len(),
    CASES.len(),
    failures.join("\n")
  );
}

#[test]
fn a_dot_name_or_empty_name_in_a_path_pattern_is_dropped_as_node_glob_does() {
  for pattern in ["./a/b", "a/./b", "a//b", "/a/b", "a/b/"] {
    assert!(matches(&Glob::new(pattern, false), "a/b"), "{pattern}");
  }
}

#[test]
fn ignoring_case_compares_names_and_classes_without_case() {
  for (pattern, path) in [
    ("PACKAGES/*", "packages/a"),
    ("packages/[A-B]", "packages/b"),
    ("Packages/@(A|b)", "packages/a"),
  ] {
    assert!(matches(&Glob::new(pattern, true), path), "{pattern} {path}");
    assert!(!matches(&Glob::new(pattern, false), path), "{pattern} {path}");
  }
}

#[test]
fn a_directory_may_hold_a_match_only_if_the_pattern_can_reach_inside_it() {
  let reach = |pattern: &str, dir: &str| Glob::new(pattern, false).may_match_inside(&dir.split('/').collect::<Vec<_>>());
  assert!(reach("packages/*/package.json", "packages"));
  assert!(reach("packages/*/package.json", "packages/a"));
  assert!(!reach("packages/*/package.json", "packages/a/b"));
  assert!(!reach("packages/*/package.json", "packages/.a"), "* does not match a dot name");
  assert!(reach("packages/.*/package.json", "packages/.a"));
  assert!(reach("packages/**/package.json", "packages/a/b/c"));
  assert!(
    !reach("packages/**/package.json", "packages/a/.b"),
    "** does not enter a dot directory"
  );
  assert!(reach("{apps,libs}/*/package.json", "libs/x"));
  assert!(!reach("{apps,libs}/*/package.json", "docs"));
}

#[test]
fn finds_glob_syntax_including_braces_and_extglobs() {
  for pattern in ["a/*", "a/?", "a/[b]", "a/{b,c}", "a/{1..2}", "a/@(b)", "a/**"] {
    assert!(has_magic(pattern), "{pattern}");
  }
  for pattern in ["a/b", "a/{b}", "a/x\\[1\\]", "a(b)"] {
    assert!(!has_magic(pattern), "{pattern}");
  }
}

#[test]
fn nested_repetition_takes_polynomial_time() {
  let name = format!("{}c", "a".repeat(60));
  let started = std::time::Instant::now();
  for pattern in ["+(a|aa)", "*(*(a))", "*a*a*a*a*a*a*a*a*b", "!(*(a|aa))b"] {
    assert!(!Glob::new(pattern, false).is_match(&[name.as_str()]), "{pattern}");
  }
  assert!(started.elapsed().as_secs() < 2, "took {:?}", started.elapsed());
}
