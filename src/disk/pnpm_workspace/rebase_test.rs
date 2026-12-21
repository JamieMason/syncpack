use {
  crate::disk::pnpm_workspace::rebase::{rebase_glob, rebase_path},
  std::path::Path,
};

const ROOT: &str = "/ws";
const CONFIG: &str = "/ws/config";

fn glob_from(from: &str, glob: &str) -> Option<String> {
  rebase_glob(glob, Path::new(from), Path::new(ROOT))
}

fn path_from(from: &str, value: &str) -> Option<String> {
  rebase_path(value, Path::new(from), Path::new(ROOT))
}

#[test]
fn a_glob_in_the_same_directory_is_unchanged() {
  assert_eq!(glob_from(ROOT, "libs/*"), Some("libs/*".to_string()));
}

#[test]
fn a_glob_is_re_expressed_relative_to_the_target_directory() {
  assert_eq!(glob_from(CONFIG, "libs/*"), Some("config/libs/*".to_string()));
}

#[test]
fn a_glob_climbing_out_of_the_source_directory_lands_on_the_target() {
  assert_eq!(glob_from(CONFIG, "../packages/*"), Some("packages/*".to_string()));
}

#[test]
fn a_negated_glob_keeps_its_bang() {
  assert_eq!(glob_from(CONFIG, "!../packages/skip"), Some("!packages/skip".to_string()));
}

#[test]
fn a_leading_dot_slash_is_kept() {
  assert_eq!(glob_from(CONFIG, "./libs/*"), Some("./config/libs/*".to_string()));
}

#[test]
fn backslashes_become_forward_slashes() {
  assert_eq!(glob_from(CONFIG, "libs\\*"), Some("config/libs/*".to_string()));
}

#[test]
fn a_source_directory_outside_the_target_is_reached_through_parent_segments() {
  assert_eq!(
    rebase_glob("libs/*", Path::new("/shared"), Path::new(ROOT)),
    Some("../shared/libs/*".to_string())
  );
}

#[test]
fn a_nested_source_directory_is_reached_through_every_segment() {
  assert_eq!(glob_from("/ws/a/b", "../../packages/*"), Some("packages/*".to_string()));
}

#[test]
fn paths_which_do_not_move_return_none() {
  for value in ["/abs/libs/*", "\\abs\\libs", "~/x", "$HOME/x", "C:/x"] {
    assert_eq!(path_from(CONFIG, value), None, "{value}");
    assert_eq!(glob_from(CONFIG, value), None, "{value}");
  }
}

#[test]
fn a_glob_resolving_to_the_target_directory_is_a_dot() {
  assert_eq!(glob_from(CONFIG, ".."), Some(".".to_string()));
  assert_eq!(glob_from(ROOT, "."), Some(".".to_string()));
}
