use {super::get_javascript_contents, std::path::Path};

#[test]
fn import_uses_path_to_file_url() {
  let script = get_javascript_contents(Path::new("/home/jamie/syncpack.config.cjs"));
  assert!(script.contains("import(require('node:url').pathToFileURL("));
}

#[test]
fn require_uses_raw_path() {
  let script = get_javascript_contents(Path::new("/home/jamie/syncpack.config.cjs"));
  assert!(script.contains("require('/home/jamie/syncpack.config.cjs')"));
}

#[test]
fn escapes_windows_backslashes() {
  let script = get_javascript_contents(Path::new(r"C:\Users\jamie\syncpack.config.cjs"));
  assert!(script.contains(r"C:\\Users\\jamie\\syncpack.config.cjs"));
  assert!(!script.contains(r"'C:\Users"));
}

#[test]
fn escapes_single_quotes() {
  let script = get_javascript_contents(Path::new("/home/jamie's projects/syncpack.config.cjs"));
  assert!(script.contains(r"/home/jamie\'s projects/syncpack.config.cjs"));
}

/// Config files which Node.js runs, in a project on the real disk
mod a_config_file_run_by_node {
  use {
    crate::{
      cli::Cli,
      context::Context,
      disk::{DiskIo, LiveDiskIo},
      env::Env,
      instance::{FixableInstance::*, InstanceState, ValidInstance::*},
      syncpack::syncpack,
      test::{
        expect::{ExpectedInstance, expect},
        mock,
      },
    },
    std::{
      fs,
      path::{Path, PathBuf},
    },
  };

  /// A project on the real disk, removed when dropped. Its path is not
  /// canonicalised: on Windows that gives a `\\?\` path, which Node.js
  /// cannot load a file from.
  struct Project(PathBuf);

  impl Project {
    /// A project holding `files`, as `(relative path, contents)`
    fn holding(name: &str, files: &[(&str, &str)]) -> Self {
      LiveDiskIo::new()
        .exec_node_command(Path::new(env!("CARGO_MANIFEST_DIR")), &["--eval", ""])
        .expect("this test needs Node.js: install `node` and put it on the PATH");
      let root = std::env::temp_dir().join(format!("syncpack-js-config-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a file is in a directory")).expect("create dir");
        fs::write(path, contents).expect("write file");
      }
      Self(root)
    }

    /// What `lint` finds, with `--config` naming `config_file` if given
    async fn lint(&self, config_file: Option<&str>) -> Context {
      let cli = Cli {
        cwd: self.0.clone(),
        config_path: config_file.map(|file| self.0.join(file)),
        ..mock::cli()
      };
      let env = Env::from_pairs("linux", Vec::<(String, String)>::new());
      let (ctx, _) = syncpack(cli, &LiveDiskIo::new(), &env, None).await.expect("the project loads");
      ctx
    }
  }

  impl Drop for Project {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  #[tokio::test]
  async fn a_cjs_config_file_in_the_project_is_applied() {
    let project = Project::holding(
      "cjs-applied",
      &[
        (
          "package.json",
          r#"{"name":"root","version":"1.0.0","dependencies":{"foo":"1.0.0"}}"#,
        ),
        (
          "syncpack.config.cjs",
          r#"module.exports = { semverGroups: [{ dependencies: ["**"], dependencyTypes: ["prod"], range: "^" }] };"#,
        ),
      ],
    );
    let ctx = project.lint(None).await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::fixable(SemverRangeMismatch),
        dependency_name: "foo",
        id: "foo in /dependencies of root",
        actual: "1.0.0",
        expected: Some("^1.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "root",
        id: "root in /version of root",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }

  /// Neither the root package.json nor the rest of the workspaces are read
  #[tokio::test]
  async fn only_the_sources_of_the_config_are_read_when_it_sets_source() {
    let project = Project::holding(
      "source-set",
      &[
        (
          "package.json",
          r#"{"name":"root","version":"0.0.0","workspaces":["apps/*","libs/*"]}"#,
        ),
        ("apps-only.config.cjs", r#"module.exports = { source: ["apps/*/package.json"] };"#),
        (
          "apps/a/package.json",
          r#"{"name":"a","version":"0.0.0","dependencies":{"foo":"1.0.0"}}"#,
        ),
        (
          "libs/b/package.json",
          r#"{"name":"b","version":"0.0.0","dependencies":{"foo":"2.0.0"}}"#,
        ),
      ],
    );
    let ctx = project.lint(Some("apps-only.config.cjs")).await;
    expect(&ctx).to_have_instances(vec![
      ExpectedInstance {
        state: InstanceState::valid(IsLocalAndValid),
        dependency_name: "a",
        id: "a in /version of a",
        actual: "0.0.0",
        expected: Some("0.0.0"),
        overridden: None,
        severity: None,
      },
      ExpectedInstance {
        state: InstanceState::valid(IsHighestOrLowestSemver),
        dependency_name: "foo",
        id: "foo in /dependencies of a",
        actual: "1.0.0",
        expected: Some("1.0.0"),
        overridden: None,
        severity: None,
      },
    ]);
  }
}
