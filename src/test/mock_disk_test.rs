use {
  super::MockDiskIo,
  crate::disk::DiskIo,
  std::{ffi::OsString, path::PathBuf},
};

#[test]
fn a_file_added_with_slashes_is_found_with_the_platform_separator() {
  assert_found_as_pkg_a_manifest("packages/pkg-a/package.json");
}

#[test]
fn repeated_slashes_and_dots_in_an_added_path_are_not_in_the_found_path() {
  assert_found_as_pkg_a_manifest("packages//pkg-a/./package.json");
}

/// Compared as `OsString`, because `PathBuf` treats `a//b` and `a/b` as equal,
/// and on Windows `/` and `\` too.
fn assert_found_as_pkg_a_manifest(added: &str) {
  let mut disk = MockDiskIo::new();
  disk.add_file(added, "{}".to_string());
  let found: Vec<OsString> = disk
    .find_package_jsons(disk.root(), &["packages/*/package.json".to_string()])
    .into_iter()
    .map(PathBuf::into_os_string)
    .collect();
  let expected = disk.root().join("packages").join("pkg-a").join("package.json");
  assert_eq!(found, [expected.into_os_string()]);
}
