//! Source patterns are meant to behave as they do in node-glob, which is
//! what JavaScript developers expect. The expected answers here are node-glob
//! 14's own, recorded by running it against the same files.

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
