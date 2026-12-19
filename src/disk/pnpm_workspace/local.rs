use {
  crate::disk::{
    DiskIo, DiskIoError, File,
    pnpm_workspace::{
      PnpmWorkspaceError,
      index::{Include, IncludeSource},
      settings::{SettingsFile, parse_included, read_included_text},
    },
  },
  std::path::{Path, PathBuf},
};

/// A local file named by the include index, and the position of its include
pub struct LocalFile {
  pub position: usize,
  pub file: SettingsFile,
}

/// Read every local source, then parse each, as pnpm rejects a source which
/// names the root or another source before it parses any of them
pub fn read_local_files<T: DiskIo>(io: &T, root_path: &Path, includes: &[Include]) -> Result<Vec<LocalFile>, PnpmWorkspaceError> {
  read_texts(io, root_path, includes).and_then(|texts| {
    texts
      .into_iter()
      .map(|(position, spec, text)| parse_included(spec, text.contents, text.filepath).map(|file| LocalFile { position, file }))
      .collect()
  })
}

type LocalText<'a> = (usize, &'a str, File<String>);

fn read_texts<'a, T: DiskIo>(io: &T, root_path: &Path, includes: &'a [Include]) -> Result<Vec<LocalText<'a>>, PnpmWorkspaceError> {
  let root_identity = io.canonicalize(root_path).ok();
  let mut seen: Vec<(PathBuf, &str)> = Vec::new();
  local_sources(includes)
    .map(|(position, spec, path)| {
      let text = read_text(io, spec, path)?;
      let identity = io
        .canonicalize(path)
        .map_err(|error| read_error(spec, DiskIoError::FileRead(error)))?;
      if root_identity.as_ref() == Some(&identity) {
        return Err(PnpmWorkspaceError::IncludesRoot { spec: spec.to_string() });
      }
      if let Some((_, other)) = seen.iter().find(|(seen, _)| *seen == identity) {
        return Err(PnpmWorkspaceError::DuplicateSource {
          spec: spec.to_string(),
          other: other.to_string(),
        });
      }
      seen.push((identity, spec));
      Ok((position, spec, text))
    })
    .collect()
}

fn local_sources(includes: &[Include]) -> impl Iterator<Item = (usize, &str, &Path)> {
  includes.iter().enumerate().filter_map(|(position, include)| match &include.source {
    IncludeSource::Local { spec, path } => Some((position, spec.as_str(), path.as_path())),
    IncludeSource::Package(_) => None,
  })
}

fn read_text<T: DiskIo>(io: &T, spec: &str, path: &Path) -> Result<File<String>, PnpmWorkspaceError> {
  if io.path_exists(path) && !io.is_file(path) {
    return Err(PnpmWorkspaceError::NotAFile { spec: spec.to_string() });
  }
  read_included_text(io, path).map_err(|error| read_error(spec, error))
}

fn read_error(spec: &str, source: DiskIoError) -> PnpmWorkspaceError {
  PnpmWorkspaceError::ReadFragment {
    spec: spec.to_string(),
    source,
  }
}
