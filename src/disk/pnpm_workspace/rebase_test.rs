use {
  crate::disk::pnpm_workspace::rebase::{
    RebasedSection, rebase_glob, rebase_override_specifier, rebase_path, rebase_specifier, rebase_view,
  },
  serde_json::json,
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

/// `value` as pnpm reads a catalog specifier from `from`, in terms of `to`.
/// A specifier which does not move is returned as it is.
fn catalog_specifier(from: &str, to: &str, value: &str) -> String {
  rebase_specifier(value, Path::new(from), Path::new(to)).unwrap_or_else(|| value.to_string())
}

/// As `catalog_specifier`, for an override, which also moves `workspace:` paths
fn override_specifier(from: &str, to: &str, value: &str) -> String {
  rebase_override_specifier(value, Path::new(from), Path::new(to)).unwrap_or_else(|| value.to_string())
}

mod specifiers {
  use super::*;

  #[test]
  fn link_file_and_bare_paths_are_read_from_the_root() {
    for (value, expected) in [
      ("link:../libs/x", "link:libs/x"),
      ("link:./x", "link:config/x"),
      ("link:x", "link:config/x"),
      ("link:..", "link:."),
      ("file:../vendor/y", "file:vendor/y"),
      ("file:../x.tgz", "file:x.tgz"),
      ("../p", "./p"),
      ("./p", "./config/p"),
      ("../../p", "../p"),
    ] {
      assert_eq!(catalog_specifier(CONFIG, ROOT, value), expected, "{value}");
      assert_eq!(override_specifier(CONFIG, ROOT, value), expected, "{value}");
    }
  }

  #[test]
  fn backslashes_in_a_path_become_forward_slashes() {
    assert_eq!(catalog_specifier(CONFIG, ROOT, "link:..\\libs\\x"), "link:libs/x");
  }

  #[test]
  fn a_workspace_path_moves_in_an_override_and_not_in_a_catalog() {
    for (value, expected) in [("workspace:../p", "workspace:./p"), ("workspace:./p", "workspace:./config/p")] {
      assert_eq!(override_specifier(CONFIG, ROOT, value), expected, "{value}");
      assert_eq!(catalog_specifier(CONFIG, ROOT, value), value, "{value}");
    }
  }

  #[test]
  fn specifiers_which_are_not_paths_to_move_are_unchanged() {
    for value in [
      "^1.0.0",
      "1.0.0",
      "-",
      "$react",
      "catalog:",
      "catalog:shared",
      "npm:react@^18.0.0",
      "git+https://github.com/a/b.git",
      "https://example.com/x.tgz",
      "portal:../x",
      "repo.tgz",
      "user/repo",
      "workspace:^",
      "workspace:*",
      "workspace:1.0.0",
      "/abs/x",
      "~/x",
      "$HOME/x",
      "link:/abs/x",
      "file:/abs/x",
      "link:~/x",
      "C:/x",
    ] {
      assert_eq!(catalog_specifier(CONFIG, ROOT, value), value, "{value}");
      assert_eq!(override_specifier(CONFIG, ROOT, value), value, "{value}");
    }
  }

  #[test]
  fn a_specifier_in_the_directory_it_is_read_from_is_unchanged() {
    for value in ["link:./x", "file:../x", "./x", "../x", "workspace:./x"] {
      assert_eq!(catalog_specifier(ROOT, ROOT, value), value, "{value}");
      assert_eq!(override_specifier(ROOT, ROOT, value), value, "{value}");
    }
  }

  #[test]
  fn a_specifier_is_written_back_relative_to_the_file_it_is_in() {
    for (value, expected) in [
      ("link:vendor/x", "link:../vendor/x"),
      ("link:config/x", "link:x"),
      ("file:vendor/y", "file:../vendor/y"),
      ("./vendor/x", "../vendor/x"),
      ("./config/x", "./x"),
      ("link:.", "link:.."),
    ] {
      assert_eq!(catalog_specifier(ROOT, CONFIG, value), expected, "{value}");
    }
    assert_eq!(override_specifier(ROOT, CONFIG, "workspace:./p"), "workspace:../p");
  }

  #[test]
  fn what_is_read_from_a_file_is_written_back_as_it_was() {
    for value in ["link:../vendor/x", "file:../vendor/y", "../p", "link:x"] {
      let from_root = catalog_specifier(CONFIG, ROOT, value);
      assert_eq!(catalog_specifier(ROOT, CONFIG, &from_root), value, "{value}");
    }
    let from_root = override_specifier(CONFIG, ROOT, "workspace:../p");
    assert_eq!(override_specifier(ROOT, CONFIG, &from_root), "workspace:../p");
  }
}

mod view {
  use super::*;

  fn included_file() -> serde_json::Value {
    json!({
      "packages": ["../libs/*"],
      "catalog": {"a": "link:../v/a", "entries": {"b": "file:../v/b"}, "mode": "strict"},
      "catalogs": {"shared": {"c": "link:../v/c", "w": "workspace:../w", "n": 1}},
      "overrides": {
        "d": "link:../v/d",
        "link:../key": "^1.0.0",
        "rules": {"e": "workspace:../e"},
        "unused": "ignore"
      },
      "patchedDependencies": {"g": "../patches/g.patch"},
      "other": {"f": "link:../v/f"}
    })
  }

  #[test]
  fn catalog_and_override_values_are_read_from_the_root() {
    let view = rebase_view(&included_file(), Path::new(CONFIG), Path::new(ROOT));
    assert_eq!(
      view,
      json!({
        "packages": ["../libs/*"],
        "catalog": {"a": "link:v/a", "entries": {"b": "file:v/b"}, "mode": "strict"},
        "catalogs": {"shared": {"c": "link:v/c", "w": "workspace:../w", "n": 1}},
        "overrides": {
          "d": "link:v/d",
          "link:../key": "^1.0.0",
          "rules": {"e": "workspace:./e"},
          "unused": "ignore"
        },
        "patchedDependencies": {"g": "../patches/g.patch"},
        "other": {"f": "link:../v/f"}
      })
    );
  }

  #[test]
  fn a_view_from_the_root_directory_is_unchanged() {
    let view = rebase_view(&included_file(), Path::new(ROOT), Path::new(ROOT));
    assert_eq!(view, included_file());
  }
}

mod root_form_of_a_specifier {
  use super::*;

  #[test]
  fn a_leading_dot_slash_after_link_or_file_is_dropped() {
    for (value, expected) in [
      ("link:./x", "link:x"),
      ("file:./x.tgz", "file:x.tgz"),
      ("link:./vendor/x", "link:vendor/x"),
      ("link:vendor/x", "link:vendor/x"),
      ("link:../x", "link:../x"),
    ] {
      assert_eq!(RebasedSection::Catalog.root_form(value), Some(expected.to_string()), "{value}");
    }
  }

  #[test]
  fn a_bare_path_is_unchanged() {
    for value in ["./x", "../x"] {
      assert_eq!(RebasedSection::Catalog.root_form(value), Some(value.to_string()), "{value}");
    }
  }

  #[test]
  fn the_folder_itself_is_a_dot() {
    for value in ["link:.", "link:./", "link:"] {
      assert_eq!(RebasedSection::Catalog.root_form(value), Some("link:.".to_string()), "{value}");
    }
  }

  #[test]
  fn what_is_not_a_path_in_the_file_system_has_no_root_form() {
    for value in [
      "workspace:./p/",
      "workspace:./p",
      "workspace:*",
      "^1.0.0",
      "1.0.0",
      "/abs",
      "~/x",
      "link:/abs",
      "C:\\x",
    ] {
      assert_eq!(RebasedSection::Catalog.root_form(value), None, "{value}");
    }
  }

  #[test]
  fn what_a_specifier_is_read_as_is_already_in_root_form() {
    for value in ["link:../vendor/x", "link:./x", "file:../x.tgz", "../p", "./p", "link:..", "link:x"] {
      let read = catalog_specifier(CONFIG, ROOT, value);
      assert_eq!(RebasedSection::Catalog.root_form(&read), Some(read.clone()), "{value}");
    }
  }
}
