use {
  super::*,
  std::{
    collections::HashSet,
    sync::Mutex,
    thread::{self, ThreadId},
  },
};

#[test]
fn returns_results_in_input_order() {
  let items: Vec<usize> = (0..10_000).collect();
  let actual = par_map(&items, 1, |n| n * 2);
  let expected: Vec<usize> = items.iter().map(|n| n * 2).collect();
  assert_eq!(actual, expected);
}

#[test]
fn keeps_order_when_later_items_finish_first() {
  let items: Vec<u64> = (0..64).collect();
  let actual = par_map(&items, 1, |n| {
    // Earlier items take longest, so their threads finish last
    thread::sleep(std::time::Duration::from_micros((64 - n) * 50));
    *n
  });
  assert_eq!(actual, items);
}

#[test]
fn handles_empty_and_single_item_input() {
  let empty: Vec<u8> = vec![];
  assert_eq!(par_map(&empty, 1, |n| *n), Vec::<u8>::new());
  assert_eq!(par_map(&[7u8], 1, |n| *n), vec![7u8]);
}

#[test]
fn stays_on_the_calling_thread_below_the_threshold() {
  let seen: Mutex<HashSet<ThreadId>> = Mutex::new(HashSet::new());
  let items: Vec<usize> = (0..15).collect();
  par_map(&items, 8, |_| {
    seen.lock().unwrap().insert(thread::current().id());
  });
  assert_eq!(seen.into_inner().unwrap(), HashSet::from([thread::current().id()]));
}

#[test]
fn handles_lengths_which_do_not_divide_evenly() {
  for len in [2usize, 3, 5, 7, 9, 15, 16, 17, 31, 33, 100, 101] {
    let items: Vec<usize> = (0..len).collect();
    assert_eq!(par_map(&items, 1, |n| *n), items, "len {len}");
  }
}

#[test]
fn uses_no_more_threads_than_the_limit_given() {
  let seen: Mutex<HashSet<ThreadId>> = Mutex::new(HashSet::new());
  let items: Vec<usize> = (0..10_000).collect();
  let actual = par_map_on(3, &items, 1, |n| {
    seen.lock().unwrap().insert(thread::current().id());
    n + 1
  });
  let expected: Vec<usize> = items.iter().map(|n| n + 1).collect();
  assert_eq!(actual, expected);
  assert!(seen.into_inner().unwrap().len() <= 3);
}

#[test]
fn a_limit_of_zero_threads_still_does_the_work() {
  assert_eq!(par_map_on(0, &[1, 2, 3], 1, |n| n * 2), vec![2, 4, 6]);
}
