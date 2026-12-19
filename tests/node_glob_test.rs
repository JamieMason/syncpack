//! Glob patterns are meant to behave as they do in node-glob (and minimatch
//! for dependency names), which is what JavaScript developers expect. The
//! expected answers here are node-glob 14 and minimatch 11's own, recorded
//! by running them against the same files and names, apart from the few
//! marked as syncpack's own.

use {
  serde_json::{Value, json},
  std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
  },
};

/// A project holding a package.json in each of these folders, and one at
/// the root whose workspaces are the pattern under test.
const FOLDERS: &[&str] = &[
  "packages/a",
  "packages/b",
  "packages/.hidden",
  "packages/group/c",
  "packages/group/deep/d",
  "apps/web",
  "a",
  "Packages2/e",
  "packages/x[1]",
  "packages/node_modules/n",
];

/// Each workspace pattern and the folders node-glob finds a package.json
/// in, other than the root, for `<pattern>/package.json`. Patterns which
/// already end in `.json` are used as they are.
const FILE_PATTERNS: &[(&str, &[&str])] = &[
  ("packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
  ("./packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
  ("packages/*/", &["packages/a", "packages/b", "packages/x[1]"]),
  (
    "packages/**",
    &[
      "packages/a",
      "packages/b",
      "packages/group/c",
      "packages/group/deep/d",
      "packages/x[1]",
    ],
  ),
  (
    "packages/**/*",
    &[
      "packages/a",
      "packages/b",
      "packages/group/c",
      "packages/group/deep/d",
      "packages/x[1]",
    ],
  ),
  (
    "**",
    &[
      "Packages2/e",
      "a",
      "apps/web",
      "packages/a",
      "packages/b",
      "packages/group/c",
      "packages/group/deep/d",
      "packages/x[1]",
    ],
  ),
  ("*", &["a"]),
  ("**/a", &["a", "packages/a"]),
  ("a", &["a"]),
  (".", &[]),
  ("./", &[]),
  ("packages/{a,b}", &["packages/a", "packages/b"]),
  ("{packages,apps}/*", &["apps/web", "packages/a", "packages/b", "packages/x[1]"]),
  ("packages/{a,group/c}", &["packages/a", "packages/group/c"]),
  ("packages/?", &["packages/a", "packages/b"]),
  ("packages/[ab]", &["packages/a", "packages/b"]),
  ("packages/@(a|b)", &["packages/a", "packages/b"]),
  ("packages/!(a)", &["packages/b", "packages/x[1]"]),
  ("packages/+(a)", &["packages/a"]),
  ("packages/.*", &["packages/.hidden"]),
  ("packages/.hidden", &["packages/.hidden"]),
  ("packages/group/../a", &["packages/a"]),
  ("packages//a", &["packages/a"]),
  ("packages/x\\[1\\]", &["packages/x[1]"]),
  // A backslash escapes the `a`, it is not a path separator
  ("packages\\a", &[]),
  ("packages/*/package.json", &["packages/a", "packages/b", "packages/x[1]"]),
  (
    "**/package.json",
    &[
      "Packages2/e",
      "a",
      "apps/web",
      "packages/a",
      "packages/b",
      "packages/group/c",
      "packages/group/deep/d",
      "packages/x[1]",
    ],
  ),
  ("package.json", &[]),
  ("packages/{a..b}", &["packages/a", "packages/b"]),
  ("packages/[!a]", &["packages/b"]),
  ("apps/*{,/*}", &["apps/web"]),
  // A name starting with `.` is matched only by a `.` the pattern spells
  // out, which may be inside an extglob or a class
  ("packages/@(.hidden|a)", &["packages/.hidden", "packages/a"]),
  ("packages/?(.hidden)", &["packages/.hidden"]),
  ("packages/*(.hidden)", &["packages/.hidden"]),
  ("packages/+(.hidden)", &["packages/.hidden"]),
  ("packages/[.]hidden", &["packages/.hidden"]),
  ("packages/*.hidden", &[]),
  ("packages/[!a]hidden", &[]),
  // `..` after `**` is the parent of each folder `**` matches
  ("packages/**/../a", &["a", "packages/a"]),
  ("{x,packages}/**//../.hidden", &["packages/.hidden"]),
  ("packages/group/**/../c", &["packages/group/c"]),
  // node-glob reads this as an absolute path, so finds nothing. Syncpack has
  // always read it from the project's root, and keeps doing so.
  ("/packages/*", &["packages/a", "packages/b", "packages/x[1]"]),
];

/// node-glob ignores case where the file system does: on macOS and Windows.
/// It reports what it found in the pattern's case, syncpack in the case on
/// disk.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const CASE_PATTERNS: &[(&str, &[&str])] = &[("PACKAGES/*", &["packages/a", "packages/b", "packages/x[1]"])];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const CASE_PATTERNS: &[(&str, &[&str])] = &[("PACKAGES/*", &[])];

const NAMES: &[&str] = &[
  "react",
  "react-dom",
  "@types/node",
  "@types/react",
  "@aws-sdk/a",
  "@aws-sdk/a/b",
  "foo-loader",
  "@x/foo-loader",
  "a",
  "b",
  ".hidden",
  "lodash",
  "lodash.get",
];

/// Each `--dependencies` pattern and the names in `NAMES` it selects. These
/// are minimatch's answers, apart from those marked as syncpack's own.
const NAME_PATTERNS: &[(&str, &[&str])] = &[
  ("react", &["react"]),
  ("REACT", &[]),
  ("react*", &["react", "react-dom"]),
  ("react-*", &["react-dom"]),
  ("*react*", &["react", "react-dom"]),
  ("react?(-dom)", &["react", "react-dom"]),
  ("react-{dom,native}", &["react-dom"]),
  ("react\\-dom", &["react-dom"]),
  ("lodash?get", &["lodash.get"]),
  ("*.get", &["lodash.get"]),
  ("[ab]", &["a", "b"]),
  ("@(a|b)", &["a", "b"]),
  ("+(a|b)", &["a", "b"]),
  ("{react,lodash}", &["lodash", "react"]),
  // `*` does not match a `/`, so not a scoped name
  ("*", &["a", "b", "foo-loader", "lodash", "lodash.get", "react", "react-dom"]),
  ("*-loader", &["foo-loader"]),
  ("*/react", &["@types/react"]),
  ("@types/*", &["@types/node", "@types/react"]),
  ("@types/[nr]*", &["@types/node", "@types/react"]),
  ("@types/@(node|react)", &["@types/node", "@types/react"]),
  ("@types/!(node)", &["@types/react"]),
  ("@aws-sdk/*", &["@aws-sdk/a"]),
  ("@*/*", &["@aws-sdk/a", "@types/node", "@types/react", "@x/foo-loader"]),
  (
    "@{types,aws-sdk}/**",
    &["@aws-sdk/a", "@aws-sdk/a/b", "@types/node", "@types/react"],
  ),
  // `**` on its own between slashes matches any number of parts
  ("@types/**", &["@types/node", "@types/react"]),
  (
    "@*/**",
    &["@aws-sdk/a", "@aws-sdk/a/b", "@types/node", "@types/react", "@x/foo-loader"],
  ),
  ("@aws-sdk/**/b", &["@aws-sdk/a/b"]),
  ("**/node", &["@types/node"]),
  ("**/*react*", &["@types/react", "react", "react-dom"]),
  // Syncpack's own: `**` next to other characters matches anything, `/`
  // included, where minimatch reads it as `*`. So `**react**` selects every
  // name containing `react`, as the docs have always said.
  ("**react**", &["@types/react", "react", "react-dom"]),
  ("**-loader", &["@x/foo-loader", "foo-loader"]),
  (
    "**{react,lodash}**",
    &["@types/react", "lodash", "lodash.get", "react", "react-dom"],
  ),
  ("@aws**", &["@aws-sdk/a", "@aws-sdk/a/b"]),
  // Syncpack's own: `**` alone selects every name, as a group with no
  // `dependencies` does. minimatch would leave out `.hidden`.
  (
    "**",
    &[
      ".hidden",
      "@aws-sdk/a",
      "@aws-sdk/a/b",
      "@types/node",
      "@types/react",
      "@x/foo-loader",
      "a",
      "b",
      "foo-loader",
      "lodash",
      "lodash.get",
      "react",
      "react-dom",
    ],
  ),
  // A leading `!` excludes what the rest of the pattern matches
  (
    "!react",
    &[
      ".hidden",
      "@aws-sdk/a",
      "@aws-sdk/a/b",
      "@types/node",
      "@types/react",
      "@x/foo-loader",
      "a",
      "b",
      "foo-loader",
      "lodash",
      "lodash.get",
      "react-dom",
    ],
  ),
  (
    "!@*/**",
    &[".hidden", "a", "b", "foo-loader", "lodash", "lodash.get", "react", "react-dom"],
  ),
  (".*", &[".hidden"]),
];

fn temp_project(name: &str) -> PathBuf {
  let root = env::temp_dir().join(format!("syncpack-node-glob-{name}-{}", std::process::id()));
  let _ = fs::remove_dir_all(&root);
  fs::create_dir_all(&root).expect("create temp project");
  root
}

fn syncpack_json(root: &Path, args: &[&str]) -> Vec<Value> {
  let output = Command::new(env!("CARGO_BIN_EXE_syncpack"))
    .arg("json")
    .args(args)
    .current_dir(root)
    .output()
    .expect("failed to run syncpack");
  String::from_utf8(output.stdout)
    .expect("syncpack stdout was not valid UTF-8")
    .lines()
    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    .collect()
}

/// The folders, other than the root, of the packages syncpack finds when
/// the root's workspaces are `[pattern]`.
fn folders_found(root: &Path, pattern: &str) -> Vec<String> {
  let root_json = json!({"name": "root", "dependencies": {"x": "1.0.0"}, "workspaces": [pattern]});
  fs::write(root.join("package.json"), root_json.to_string()).expect("write root package.json");
  let real_root = root.canonicalize().expect("canonical root");
  let found: BTreeSet<String> = syncpack_json(root, &[])
    .iter()
    .filter_map(|line| line.get("package").and_then(Value::as_str).map(PathBuf::from))
    .filter_map(|path| {
      let relative = path.strip_prefix(&real_root).ok()?.parent()?.to_string_lossy().replace('\\', "/");
      (!relative.is_empty()).then_some(relative)
    })
    .collect();
  found.into_iter().collect()
}

fn assert_cases(cases: &[(&str, &[&str])], actual: impl Fn(&str) -> Vec<String>) {
  let failures: Vec<String> = cases
    .iter()
    .filter_map(|(pattern, expected)| {
      let actual = actual(pattern);
      (actual != *expected).then(|| format!("{pattern:<24} expected {expected:?}\n{:<24} actual   {actual:?}", ""))
    })
    .collect();
  assert!(
    failures.is_empty(),
    "{} of {} patterns differ:\n{}",
    failures.len(),
    cases.len(),
    failures.join("\n")
  );
}

#[test]
fn workspace_patterns_find_what_node_glob_finds() {
  let root = temp_project("files");
  for folder in FOLDERS {
    fs::create_dir_all(root.join(folder)).expect("create package folder");
    let package = json!({"name": folder, "dependencies": {"x": "1.0.0"}});
    fs::write(root.join(folder).join("package.json"), package.to_string()).expect("write package.json");
  }
  assert_cases(FILE_PATTERNS, |pattern| folders_found(&root, pattern));
  assert_cases(CASE_PATTERNS, |pattern| folders_found(&root, pattern));
  let _ = fs::remove_dir_all(&root);
}

#[test]
fn dependency_patterns_select_what_minimatch_matches() {
  let root = temp_project("names");
  let dependencies: serde_json::Map<String, Value> = NAMES.iter().map(|name| (name.to_string(), json!("1.0.0"))).collect();
  let package = json!({"name": "root", "dependencies": dependencies});
  fs::write(root.join("package.json"), package.to_string()).expect("write root package.json");
  assert_cases(NAME_PATTERNS, |pattern| {
    let found: BTreeSet<String> = syncpack_json(&root, &["--dependencies", pattern, "--dependency-types", "prod"])
      .iter()
      .filter_map(|line| line.get("dependency").and_then(Value::as_str).map(String::from))
      .collect();
    found.into_iter().collect()
  });
  let _ = fs::remove_dir_all(&root);
}
