//! The table of updates which `update` shows: one row for each specifier
//! that outdated instances of a dependency currently have.

use {
  crate::{
    commands::ui::update_row,
    context::Context,
    instance::{Instance, InstanceIdx},
    registry::updates::RegistryUpdates,
    tui::UpdateRow,
    version_group::to_update_with,
  },
  std::collections::HashMap,
};

/// Build the table of rows for the update view. Pure data transform —
/// no rendering, no I/O — so it can be unit-tested independently.
///
/// Outdated instances of each dependency are bucketed by their raw
/// current specifier (e.g. `^6.2.1` and `~6.2.1` are two buckets).
/// Each bucket becomes one `UpdateRow`. Buckets sort by count desc,
/// then by current version desc.
pub fn build_update_rows(ctx: &Context, registry_updates: &RegistryUpdates, now_unix_seconds: i64) -> Vec<UpdateRow> {
  let mut rows: Vec<UpdateRow> = Vec::new();
  let updatable_groups = ctx.version_groups.iter().enumerate().filter(|(_, group)| group.is_updatable());

  for (group_idx, group) in updatable_groups {
    for dep in group.get_sorted_dependencies(&ctx.config.cli.sort) {
      let mut outdated: Vec<(InstanceIdx, &Instance)> = dep
        .get_sorted_instances(&ctx.instances, &ctx.sources.all)
        .filter(|(_, instance)| instance.is_outdated())
        .collect();
      let targets: Vec<&Instance> = outdated.iter().map(|(_, instance)| *instance).collect();
      outdated.extend(to_update_with(&targets, ctx));
      if outdated.is_empty() {
        continue;
      }
      let dependency_outdated_count = outdated.len();
      let times = registry_updates.times_by_internal_name.get(&dep.internal_name);
      let time_since_release = |version: &Option<String>| {
        version
          .as_deref()
          .and_then(|version| times.and_then(|times| times.get(version)))
          .and_then(|released| update_row::time_difference(released, now_unix_seconds))
      };

      rows.extend(bucket_by_current_specifier(outdated).into_iter().map(|bucket| UpdateRow {
        group_idx,
        group_label: group.selector().label.clone(),
        dependency_name: dep.internal_name.clone(),
        dependency_outdated_count,
        bucket_count: bucket.indices.len(),
        current_time_label: time_since_release(&bucket.current_version),
        target_time_label: time_since_release(&bucket.target_version),
        current_raw: bucket.current_raw,
        target_raw: bucket.target_raw,
        instance_indices: bucket.indices,
      }));
    }
  }

  rows
}

/// The outdated instances of a dependency which are all written the same
/// way now, and so are all updated to the same thing.
struct Bucket {
  current_raw: String,
  target_raw: String,
  current_version: Option<String>,
  target_version: Option<String>,
  indices: Vec<InstanceIdx>,
}

/// Gather the outdated instances of a dependency by the specifier each has
/// now. The bucket of most instances is first, then that of the highest
/// current version; buckets which tie stay in the order they were found.
fn bucket_by_current_specifier(outdated: Vec<(InstanceIdx, &Instance)>) -> Vec<Bucket> {
  let mut buckets: Vec<Bucket> = Vec::new();
  for (idx, instance) in outdated {
    let current_raw = instance.descriptor.specifier.get_raw().to_string();
    if let Some(bucket) = buckets.iter_mut().find(|bucket| bucket.current_raw == current_raw) {
      bucket.indices.push(idx);
      continue;
    }
    let expected = instance.expected_specifier.borrow();
    let expected_specifier = expected.as_ref().expect("outdated instance must have an expected specifier");
    buckets.push(Bucket {
      current_raw,
      target_raw: expected_specifier.get_raw().to_string(),
      current_version: instance.descriptor.specifier.get_semver_number().map(String::from),
      target_version: expected_specifier.get_semver_number().map(String::from),
      indices: vec![idx],
    });
  }
  buckets.sort_by(|a, b| {
    b.indices
      .len()
      .cmp(&a.indices.len())
      .then_with(|| b.current_version.cmp(&a.current_version))
  });
  buckets
}

/// Keep only the rows the user picked, then rewrite each remaining row's
/// `dependency_outdated_count` to the sum of bucket counts that survived
/// the filter for its (group, dependency). Otherwise a multi-bucket dep
/// with one bucket left would still print the original total.
pub fn filter_rows_for_display(rows: &[UpdateRow], selection: &[bool]) -> Vec<UpdateRow> {
  let mut filtered: Vec<UpdateRow> = rows
    .iter()
    .zip(selection.iter())
    .filter(|&(_, &picked)| picked)
    .map(|(row, _)| row.clone())
    .collect();
  let mut totals: HashMap<(usize, String), usize> = HashMap::new();
  for row in &filtered {
    *totals.entry((row.group_idx, row.dependency_name.clone())).or_insert(0) += row.bucket_count;
  }
  for row in &mut filtered {
    if let Some(total) = totals.get(&(row.group_idx, row.dependency_name.clone())) {
      row.dependency_outdated_count = *total;
    }
  }
  filtered
}
