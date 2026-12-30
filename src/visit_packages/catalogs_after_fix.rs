//! Judge the project with its catalogs as `fix` will leave them, so the first
//! `lint` already shows everything which follows from a definition being added
//! or removed.

use {
  super::{proposed_entries, removed_definitions},
  crate::context::Context,
};

/// What is added or removed can change what else is, which is then judged in
/// turn. This bounds groups which never agree.
const MAX_ROUNDS: usize = 4;

pub fn judge_catalogs_as_fix_leaves_them(ctx: &mut Context, judge: impl Fn(&Context)) {
  let as_read = ctx.catalogs_by_dependency.clone();
  removed_definitions::leave_out(ctx, &as_read);
  judge(ctx);

  let real = ctx.instances.len();
  let mut unsettled = !proposed_entries::entries_to_add(ctx).is_empty();
  for _ in 0..MAX_ROUNDS {
    let in_use = ctx.definitions_named_by(&as_read, removed_definitions::specifier_after_fix);
    if in_use != ctx.definitions_in_use {
      ctx.definitions_in_use = in_use;
      removed_definitions::leave_out(ctx, &as_read);
      unsettled = true;
    }
    if !unsettled {
      break;
    }
    unsettled = proposed_entries::judge_among_their_peers(ctx, &judge);
    debug_assert_eq!(ctx.instances.len(), real, "a proposed entry was left behind");
  }
}
