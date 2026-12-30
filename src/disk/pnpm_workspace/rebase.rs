use {
  serde_json::Value,
  std::path::{Component, Path, PathBuf},
};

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

/// `view`, the JSON of a pnpm file in `from_dir`, with the specifiers in its
/// catalogs and overrides re-expressed from `to_dir`. Keys never move.
pub(crate) fn rebase_view(view: &Value, from_dir: &Path, to_dir: &Path) -> Value {
  let mut rebased = view.clone();
  for section in RebasedSection::ALL {
    section.rewrite(&mut rebased, &|value| section.rebase(value, from_dir, to_dir));
  }
  rebased
}

/// A section of a pnpm file whose paths pnpm reads from the workspace root
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RebasedSection {
  Catalog,
  Catalogs,
  Overrides,
}

impl RebasedSection {
  const ALL: [Self; 3] = [Self::Catalog, Self::Catalogs, Self::Overrides];

  /// The section whose top-level key is `key`
  pub(crate) fn named(key: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|section| section.key() == key)
  }

  /// The section which reads a path as both do: a `workspace:` path only
  /// when both are overrides
  pub(crate) fn stricter(self, other: Self) -> Self {
    match (self, other) {
      (Self::Overrides, Self::Overrides) => Self::Overrides,
      _ => Self::Catalog,
    }
  }

  /// `value` as pnpm writes it from any directory, when this section reads it
  /// as a path. `None` when it does not.
  pub(crate) fn root_form(self, value: &str) -> Option<String> {
    let here = Path::new("");
    let spec = match self {
      Self::Catalog | Self::Catalogs => LocalSpec::of_filesystem_path(value),
      Self::Overrides => LocalSpec::of_override(value),
    };
    spec.and_then(|spec| spec.render(here, here))
  }

  fn key(self) -> &'static str {
    match self {
      Self::Catalog => "catalog",
      Self::Catalogs => "catalogs",
      Self::Overrides => "overrides",
    }
  }

  /// `value`, written from `from_dir`, as pnpm writes it from `to_dir`.
  /// `None` when it does not move.
  pub(crate) fn rebase(self, value: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
    match self {
      Self::Catalog | Self::Catalogs => rebase_specifier(value, from_dir, to_dir),
      Self::Overrides => rebase_override_specifier(value, from_dir, to_dir),
    }
  }

  fn rewrite(self, view: &mut Value, rebase: &dyn Fn(&str) -> Option<String>) {
    match self {
      Self::Catalog => rewrite_section(view.get_mut(self.key()), "entries", rebase),
      Self::Catalogs => view
        .get_mut(self.key())
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|named| named.values_mut())
        .for_each(|values| rewrite_each(values, rebase)),
      Self::Overrides => rewrite_section(view.get_mut(self.key()), "rules", rebase),
    }
  }
}

/// A `link:`, `file:` or bare path specifier written from `from_dir`, as pnpm
/// writes it from `to_dir`. `None` when it does not move.
pub(crate) fn rebase_specifier(value: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
  (!is_same_dir(from_dir, to_dir))
    .then(|| LocalSpec::of_filesystem_path(value))
    .flatten()
    .and_then(|spec| spec.render(from_dir, to_dir))
}

/// `rebase_specifier` for an override, where pnpm also moves a `workspace:` path
pub fn rebase_override_specifier(value: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
  (!is_same_dir(from_dir, to_dir))
    .then(|| path_as_written_in(value, from_dir, to_dir))
    .flatten()
}

/// The path in `value`, written in `from_dir`, in the form pnpm writes it in
/// `to_dir`, which may be the same directory. `None` when there is no path
/// which moves with its file.
pub fn path_as_written_in(value: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
  LocalSpec::of_override(value).and_then(|spec| spec.render(from_dir, to_dir))
}

/// Does `value`, when it is a path, name one place whether it is written in
/// `a_dir` or in `b_dir`?
pub fn names_one_place(value: &str, a_dir: &Path, b_dir: &Path) -> bool {
  LocalSpec::of_override(value).is_some_and(|spec| is_same_dir(&a_dir.join(&spec.path), &b_dir.join(&spec.path)))
}

/// Do `a` and `b` name the same directory, without touching the file system?
pub(crate) fn is_same_dir(a: &Path, b: &Path) -> bool {
  lexical_normalise(a) == lexical_normalise(b)
}

fn rewrite_section(section: Option<&mut Value>, nested_key: &str, rebase: &dyn Fn(&str) -> Option<String>) {
  if let Some(section) = section {
    rewrite_each(section, rebase);
    if let Some(nested) = section.get_mut(nested_key) {
      rewrite_each(nested, rebase);
    }
  }
}

fn rewrite_each(map: &mut Value, rebase: &dyn Fn(&str) -> Option<String>) {
  map
    .as_object_mut()
    .into_iter()
    .flat_map(|entries| entries.values_mut())
    .for_each(|entry| {
      if let Some(rebased) = entry.as_str().and_then(rebase) {
        *entry = Value::String(rebased);
      }
    });
}

/// A specifier naming a path relative to the file it is written in
struct LocalSpec {
  /// `link:`, `file:`, `workspace:` or empty for a bare path
  protocol: &'static str,
  path: String,
}

impl LocalSpec {
  fn of_filesystem_path(value: &str) -> Option<Self> {
    ["link:", "file:"]
      .into_iter()
      .find(|protocol| value.starts_with(protocol))
      .map_or_else(
        || {
          is_unambiguous_bare_path(value)
            .then(|| Self::relative("", value.replace('\\', "/")))
            .flatten()
        },
        |protocol| Self::relative(protocol, without_protocol(value)),
      )
  }

  fn of_override(value: &str) -> Option<Self> {
    Self::of_filesystem_path(value).or_else(|| {
      value
        .strip_prefix("workspace:")
        .filter(|path| is_workspace_path(path))
        .and_then(|_| Self::relative("workspace:", without_protocol(value)))
    })
  }

  /// `None` for a path which names the same place from every directory
  fn relative(protocol: &'static str, path: String) -> Option<Self> {
    (!names_its_own_location(&path) && !path.starts_with("~/")).then_some(Self { protocol, path })
  }

  fn render(&self, from_dir: &Path, to_dir: &Path) -> Option<String> {
    relative_path(&lexical_normalise(&from_dir.join(&self.path)), &lexical_normalise(to_dir))
      .map(|relative| if relative.is_empty() { ".".to_string() } else { relative })
      .map(|path| match self.protocol {
        "" => as_bare_path(path),
        "workspace:" if !path.starts_with('.') && !names_its_own_location(&path) => format!("workspace:./{path}"),
        protocol => format!("{protocol}{path}"),
      })
  }
}

/// The path of a `link:`, `file:` or `workspace:` specifier as pnpm reads it,
/// where slashes after the protocol make it absolute unless `~` or `.` follows
fn without_protocol(value: &str) -> String {
  let forward = value.replace('\\', "/");
  let after_protocol = forward.split_once(':').map_or(forward.as_str(), |(_, path)| path);
  let after_slashes = after_protocol.trim_start_matches('/');
  match after_slashes {
    _ if is_drive_letter_prefix(after_slashes) => after_slashes.to_string(),
    _ if !after_protocol.starts_with('/') => after_protocol.to_string(),
    _ if after_slashes.starts_with(['~', '.']) => after_slashes.to_string(),
    _ => format!("/{after_slashes}"),
  }
}

/// A bare path keeps a prefix which marks it as a path, not a git shorthand
/// or a dist-tag, and a tarball on a drive takes `file:`
fn as_bare_path(path: String) -> String {
  match path {
    _ if is_drive_letter_prefix(&path) && is_tarball_filename(&path) => format!("file:{path}"),
    _ if is_drive_letter_prefix(&path) || is_filespec(&path) => path,
    _ => format!("./{path}"),
  }
}

fn is_workspace_path(path: &str) -> bool {
  path.starts_with(['.', '/']) || matches!(path.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

fn is_unambiguous_bare_path(value: &str) -> bool {
  !is_drive_letter_prefix(value) && is_filespec(value)
}

fn is_filespec(value: &str) -> bool {
  let mut chars = value.chars();
  match chars.next() {
    Some('.' | '/' | '\\') => true,
    Some('~') => matches!(chars.next(), Some('/' | '\\')),
    Some(first) if first.is_ascii_alphabetic() => chars.next() == Some(':'),
    _ => false,
  }
}

fn is_tarball_filename(value: &str) -> bool {
  let lower = value.to_ascii_lowercase();
  [".tgz", ".tar.gz", ".tar"].iter().any(|suffix| lower.ends_with(suffix))
}

fn is_drive_letter_prefix(value: &str) -> bool {
  let mut chars = value.chars();
  chars.next().is_some_and(|first| first.is_ascii_alphabetic()) && chars.next() == Some(':')
}

fn names_its_own_location(path: &str) -> bool {
  path.starts_with('/') || is_drive_letter_prefix(path)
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
