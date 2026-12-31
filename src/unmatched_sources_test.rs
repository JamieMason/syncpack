use {
  super::{Unmatched, check_sources},
  crate::test::mock_disk::MockDiskIo,
  std::path::{Path, PathBuf},
};

/// Relative to the mock's root, which has a drive on Windows
const FILES: &[&str] = &[
  "package.json",
  "packages/a/package.json",
  "packages/group/b/package.json",
  "packages/notes/readme.md",
  "packages/skipped/readme.md",
];

fn check(declared: &[&str]) -> Unmatched {
  let mut io = MockDiskIo::new();
  FILES.iter().for_each(|path| io.add_file(path, "{}".to_string()));
  let root = io.root().to_path_buf();
  let found: Vec<PathBuf> = FILES
    .iter()
    .filter(|path| path.ends_with("package.json"))
    .map(|path| root.join(path))
    .collect();
  let declared: Vec<String> = declared.iter().map(|pattern| pattern.to_string()).collect();
  check_sources(&io, &root, &declared, &found)
}

fn some(warnings: &[&str]) -> Unmatched {
  Unmatched::Some(warnings.iter().map(|warning| warning.to_string()).collect())
}

#[test]
fn nothing_declared_is_not_a_problem() {
  assert_eq!(check(&[]), some(&[]));
}

#[test]
fn reports_each_pattern_which_matches_nothing() {
  assert_eq!(
    check(&["packages/a", "gone/*", "apps/web"]),
    some(&["No package.json files match 'gone/*'", "No package.json files match 'apps/web'"])
  );
}

#[test]
fn reports_when_no_pattern_matches() {
  assert_eq!(
    check(&["gone/*", "!packages/a", "apps/*"]),
    Unmatched::All(vec!["gone/*".to_string(), "apps/*".to_string()])
  );
}

#[test]
fn reports_folders_without_a_package_json() {
  // The folder is named with the platform's separator
  let notes = Path::new("packages").join("notes");
  assert_eq!(
    check(&["./packages/*", "!packages/skipped"]),
    some(&[&format!("No package.json in '{}'", notes.display())])
  );
}

#[test]
fn does_not_expect_every_folder_of_a_deep_pattern_to_be_a_package() {
  assert_eq!(check(&["packages/**"]), some(&[]));
}
