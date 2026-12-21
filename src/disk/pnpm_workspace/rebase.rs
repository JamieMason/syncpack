use std::path::{Component, Path, PathBuf};

/// `glob`, relative to `from_dir`, as a glob relative to `to_dir`, keeping a
/// leading `!`. `None` when the glob does not move with its file.
pub(crate) fn rebase_glob(glob: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
  match glob.strip_prefix('!') {
    Some(negated) => rebase_path(negated, from_dir, to_dir).map(|path| format!("!{path}")),
    None => rebase_path(glob, from_dir, to_dir),
  }
}

/// `value`, a path relative to `from_dir`, as a path relative to `to_dir`
/// with `/` separators, keeping a leading `./`. `None` when the path does not
/// move with its file: absolute, under the home directory or starting with an
/// environment variable.
pub(crate) fn rebase_path(value: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
  moves_with_its_file(value)
    .then(|| lexical_normalise(&from_dir.join(value.replace('\\', "/"))))
    .and_then(|target| relative_path(&target, &lexical_normalise(to_dir)))
    .map(|relative| keep_leading_dot_slash(value, relative))
}

fn moves_with_its_file(value: &str) -> bool {
  let mut chars = value.chars();
  match chars.next() {
    None | Some('/' | '\\' | '~' | '$') => false,
    Some(first) if first.is_ascii_alphabetic() => chars.next() != Some(':'),
    Some(_) => true,
  }
}

fn keep_leading_dot_slash(value: &str, relative: String) -> String {
  let written_with_dot_slash = value.starts_with("./") || value.starts_with(".\\");
  match relative.as_str() {
    "" => ".".to_string(),
    _ if written_with_dot_slash && !relative.starts_with('.') => format!("./{relative}"),
    _ => relative,
  }
}

/// `path` with `.` dropped and each `..` folded into the segment before it,
/// without touching the file system
fn lexical_normalise(path: &Path) -> PathBuf {
  path.components().fold(PathBuf::new(), |mut normalised, component| {
    match component {
      Component::CurDir => {}
      Component::ParentDir if matches!(normalised.components().next_back(), Some(Component::Normal(_))) => {
        normalised.pop();
      }
      Component::ParentDir if normalised.has_root() => {}
      other => normalised.push(other),
    }
    normalised
  })
}

/// `target` as a `/` separated path from `base`. `None` when one is absolute
/// and the other is not, as no path leads from one to the other.
fn relative_path(target: &Path, base: &Path) -> Option<String> {
  (target.has_root() == base.has_root()).then(|| {
    let shared = target
      .components()
      .zip(base.components())
      .take_while(|(target_part, base_part)| target_part == base_part)
      .count();
    let climbs = base.components().skip(shared).map(|_| "..".to_string());
    let descents = target
      .components()
      .skip(shared)
      .map(|component| component.as_os_str().to_string_lossy().into_owned());
    climbs.chain(descents).collect::<Vec<_>>().join("/")
  })
}
