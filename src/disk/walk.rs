//! Finds the package.json files of a project, and reads them.
//!
//! The file system is walked from the project's root for files matching
//! the source patterns, leaving out what `.gitignore` files and the like
//! leave out, and never entering `node_modules` or `.git`.
//!
//! - The walk runs on several threads (`walk_in_parallel`). Threads meet files in no particular order, and syncpack's output depends on the
//!   order of the files, so they are sorted afterwards into the order a walk on one thread finds them in (`sort_into_walk_order`): each
//!   directory's entries in name order, whatever order the file system lists them in, so the output is the same on every machine.
//! - Files are read and parsed by other threads while the walk is still finding more (`walk_and_read_in_parallel`).
//! - Directories which cannot hold a matching file are not entered, see `WalkScope`.
//! - If the walk on several threads meets any error, the whole walk is done again on one thread (`walk_sequentially`), which logs each
//!   error as it meets it.
//!
//! Whichever way is taken, the files found, their order and what is logged
//! are the same.

use {
  super::{DiskIo, FoundPackageJsons, PackageJsonRead, read_package_json, read_package_jsons, walk_scope::WalkScope},
  crate::logger,
  std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    sync::{
      Arc, Mutex, PoisonError,
      atomic::{AtomicBool, Ordering},
      mpsc,
    },
    thread,
  },
};

/// Every `.json` file under `root` which matches `patterns`, in the order a
/// walk on one thread finds them.
pub(super) fn find_package_jsons(root: &Path, patterns: &[String]) -> Vec<PathBuf> {
  let (mut builder, scope) = walk_builder(root, patterns);
  walk_in_parallel(&builder, &scope, None).unwrap_or_else(|| {
    // What the abandoned walk logged is about to be logged again
    logger::discard_worker_lines();
    log::debug!("Walking on one thread, the walk on several threads met an error");
    walk_sequentially(&mut builder, &scope)
  })
}

/// `find_package_jsons`, with each file other than `except` read and parsed
/// by `io` while the walk goes on.
pub(super) fn find_and_read_package_jsons<T: DiskIo>(io: &T, root: &Path, patterns: &[String], except: Option<&Path>) -> FoundPackageJsons {
  let (mut builder, scope) = walk_builder(root, patterns);
  walk_and_read_in_parallel(io, &builder, &scope, except).unwrap_or_else(|| {
    // What the abandoned walk logged is about to be logged again
    logger::discard_worker_lines();
    log::debug!("Walking on one thread, the walk on several threads met an error");
    let paths = walk_sequentially(&mut builder, &scope);
    let reads = read_package_jsons(io, &paths, except);
    FoundPackageJsons { paths, reads }
  })
}

/// A walk of `root` which yields what matches the source `patterns`, and
/// the directories it need not enter.
pub(super) fn walk_builder(root: &Path, patterns: &[String]) -> (ignore::WalkBuilder, Arc<WalkScope>) {
  let mut builder = ignore::WalkBuilder::new(root);
  // Which dot directories to enter is for the patterns to say, as in
  // node-glob: `*` and `**` do not match a name starting with `.`
  builder.require_git(false).hidden(false);
  (builder, Arc::new(WalkScope::new(root, patterns)))
}

/// Should the walk yield this entry and, if it is a directory, enter it?
fn is_walkable(entry: &ignore::DirEntry, scope: &WalkScope) -> bool {
  let name = entry.file_name();
  if name == "node_modules" || name == ".git" {
    return false;
  }
  if entry.depth() == 0 {
    return true;
  }
  match entry.file_type().is_some_and(|file_type| file_type.is_dir()) {
    true => scope.may_contain_matches(entry.path()),
    false => is_matching_file(entry, scope),
  }
}

fn is_matching_file(entry: &ignore::DirEntry, scope: &WalkScope) -> bool {
  let matches = scope.matches_file(entry.path());
  if matches {
    log::debug!("Source patterns match '{}'", entry.path().display());
  }
  matches
}

/// Is this walked entry a `.json` file, or a link to one? Links to
/// directories are still not entered.
fn is_json_file(entry: &ignore::DirEntry) -> bool {
  entry.file_name().to_string_lossy().ends_with(".json")
    && entry
      .file_type()
      .is_some_and(|t| t.is_file() || (t.is_symlink() && entry.path().is_file()))
}

/// Walk on one thread, logging each error as it is met. The paths come
/// back depth first, with the entries of each directory in name order.
pub(super) fn walk_sequentially(builder: &mut ignore::WalkBuilder, scope: &Arc<WalkScope>) -> Vec<PathBuf> {
  let scope = Arc::clone(scope);
  builder
    .filter_entry(move |entry| is_walkable(entry, &scope))
    .sort_by_file_name(Ord::cmp)
    .build()
    .filter_map(|result| match result {
      Ok(entry) => Some(entry),
      Err(err) => {
        log::debug!("Walk error: {err}");
        None
      }
    })
    .filter(is_json_file)
    .map(|entry| entry.into_path())
    .collect()
}

/// Threads used to walk the file system. Listing directories is bound by
/// the file system more than by the CPU: measured with files being read at
/// the same time, 8 was faster than 4, 10 a little faster than 8 and 12 no
/// faster than 10.
const WALK_THREADS: usize = 10;

/// Walk on several threads and return the same paths in the same order as
/// `walk_sequentially`. Returns `None` if any error was met, so that the
/// caller can fall back to the sequential walk and log exactly as it does.
///
/// Each `.json` file is also sent to `found_files`, if given, as soon as it
/// is met and so in no particular order. The sender is dropped before this
/// returns.
pub(super) fn walk_in_parallel(
  builder: &ignore::WalkBuilder,
  scope: &Arc<WalkScope>,
  found_files: Option<mpsc::Sender<PathBuf>>,
) -> Option<Vec<PathBuf>> {
  let scope = Arc::clone(scope);
  let json_files: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
  let failed = AtomicBool::new(false);
  let mut builder = builder.clone();
  let json_files_by_filter = Arc::clone(&json_files);
  builder
    .filter_entry(move |entry| {
      if !is_walkable(entry, &scope) {
        return false;
      }
      if is_json_file(entry) {
        let path = entry.path().to_path_buf();
        if let Some(found_files) = &found_files {
          // Fails only if nothing is receiving, which the caller then sees
          let _ = found_files.send(path.clone());
        }
        json_files_by_filter.lock().unwrap_or_else(PoisonError::into_inner).push(path);
      }
      true
    })
    .threads(WALK_THREADS)
    .build_parallel()
    .run(|| {
      Box::new(|result| match result {
        Ok(_) => ignore::WalkState::Continue,
        Err(_) => {
          failed.store(true, Ordering::Relaxed);
          ignore::WalkState::Quit
        }
      })
    });
  if failed.load(Ordering::Relaxed) {
    return None;
  }
  let json_files = mem::take(&mut *json_files.lock().unwrap_or_else(PoisonError::into_inner));
  Some(sort_into_walk_order(json_files))
}

/// Threads which read and parse files while the walk is still finding
/// others. Measured: 6 was faster than 4, and 8 no faster than 6.
const READ_THREADS: usize = 6;

/// `walk_in_parallel`, reading and parsing each file other than `except` on
/// other threads as soon as the walk meets it, so that reading does not wait
/// for the walk to finish. Returns what walking and then reading would:
/// the paths in walk order and one outcome per path read, in that order.
/// `None` if the walk declined, for the caller to fall back.
fn walk_and_read_in_parallel<T: DiskIo>(
  io: &T,
  builder: &ignore::WalkBuilder,
  walk_scope: &Arc<WalkScope>,
  except: Option<&Path>,
) -> Option<FoundPackageJsons> {
  let (found_files, files_to_read) = mpsc::channel::<PathBuf>();
  let files_to_read = Mutex::new(files_to_read);
  thread::scope(|scope| {
    let readers: Vec<_> = (0..READ_THREADS)
      .map(|_| {
        scope.spawn(|| {
          let mut reads: Vec<(PathBuf, PackageJsonRead)> = Vec::new();
          loop {
            // Ends once the walk is over and every file sent has been taken
            let next = files_to_read.lock().unwrap_or_else(PoisonError::into_inner).recv();
            let Ok(path) = next else { break };
            if except != Some(path.as_path()) {
              let read = read_package_json(io, &path);
              reads.push((path, read));
            }
          }
          reads
        })
      })
      .collect();
    let paths = walk_in_parallel(builder, walk_scope, Some(found_files));
    let mut read_by_path: HashMap<PathBuf, PackageJsonRead> = HashMap::new();
    for reader in readers {
      read_by_path.extend(reader.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
    }
    let paths = paths?;
    // Put the outcomes into walk order, whichever thread produced them
    let reads = paths
      .iter()
      .filter(|path| except != Some(path.as_path()))
      .map(|path| read_by_path.remove(path))
      .collect::<Option<Vec<PackageJsonRead>>>()?;
    Some(FoundPackageJsons { paths, reads })
  })
}

/// `paths` in the order a sequential walk yields them: depth first, with
/// the entries of each directory in name order. `Path` compares one
/// component at a time, so `a/b` comes before `a-b`, as it does in the walk.
pub(super) fn sort_into_walk_order(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
  paths.sort_unstable();
  paths
}
