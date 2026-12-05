use {
  crate::logger,
  std::{num::NonZeroUsize, thread},
};

#[cfg(test)]
#[path = "parallel_test.rs"]
mod parallel_test;

/// Upper bound on worker threads for work held back by the CPU. Measured on
/// a 15 core machine: 12 is 2-4% faster than 8 for the formatting, JSON
/// and line rendering stages of a big monorepo and no slower anywhere.
const MAX_THREADS: usize = 12;

/// How many threads to use for `len` items when one thread should have at
/// least `min_per_thread` of them and there should be no more than
/// `max_threads`.
fn thread_count(len: usize, min_per_thread: usize, max_threads: usize) -> usize {
  let available = thread::available_parallelism().map(NonZeroUsize::get).unwrap_or(1);
  let wanted = len / min_per_thread.max(1);
  wanted.clamp(1, available.min(max_threads).max(1))
}

/// How many of `len` items each thread is given by `par_map` when one
/// thread should have at least `min_per_thread` of them. For a caller which
/// wants its threads to each work on a run of items as a whole: it can
/// split the items into chunks of this size and `par_map` over the chunks.
pub fn chunk_size(len: usize, min_per_thread: usize) -> usize {
  len.div_ceil(thread_count(len, min_per_thread, MAX_THREADS)).max(1)
}

/// Map `f` over `items` on several threads and return the results in the
/// order of `items`, exactly as `items.iter().map(f).collect()` would.
///
/// `items` is split into one contiguous chunk per thread and the chunks'
/// results are joined in chunk order, so the output never depends on which
/// thread finishes first. `f` must not have side effects whose order
/// matters (such as logging): return the data and act on it afterwards.
///
/// Runs on the calling thread alone when there are fewer than twice
/// `min_per_thread` items.
pub fn par_map<T, R, F>(items: &[T], min_per_thread: usize, f: F) -> Vec<R>
where
  T: Sync,
  R: Send,
  F: Fn(&T) -> R + Sync,
{
  par_map_on(MAX_THREADS, items, min_per_thread, f)
}

/// `par_map` on no more than `max_threads` threads, for work which is held
/// back by something other than the CPU and gets slower with more.
pub fn par_map_on<T, R, F>(max_threads: usize, items: &[T], min_per_thread: usize, f: F) -> Vec<R>
where
  T: Sync,
  R: Send,
  F: Fn(&T) -> R + Sync,
{
  let threads = thread_count(items.len(), min_per_thread, max_threads);
  if threads <= 1 {
    return items.iter().map(f).collect();
  }
  let chunk_size = items.len().div_ceil(threads);
  let f = &f;
  let out = thread::scope(|scope| {
    let mut chunks = items.chunks(chunk_size);
    let first = chunks.next().unwrap_or(&[]);
    let handles: Vec<_> = chunks
      .map(|chunk| scope.spawn(move || chunk.iter().map(f).collect::<Vec<R>>()))
      .collect();
    // The calling thread takes the first chunk rather than sitting idle.
    let mut out: Vec<R> = Vec::with_capacity(items.len());
    out.extend(first.iter().map(f));
    for handle in handles {
      match handle.join() {
        Ok(results) => out.extend(results),
        Err(panic) => std::panic::resume_unwind(panic),
      }
    }
    out
  });
  // Anything the threads logged is printed now, in a fixed order
  logger::print_worker_lines();
  out
}
