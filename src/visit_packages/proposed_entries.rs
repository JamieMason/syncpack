//! The catalog entries `fix` is about to write, judged before anything is
//! reported. Each joins the group which will judge it once it is there, so its
//! peers are compared with it, and what that group makes of it decides what is
//! written.

use {
  crate::{
    catalog_name::CatalogName,
    context::Context,
    instance::{FixableInstance, Instance, InstanceIdx, InstanceState, InvalidInstance, Name, UnfixableInstance},
    specifier::Specifier,
  },
  std::{collections::BTreeMap, rc::Rc},
};

/// A verdict can change the version to add, which is then judged in turn. This
/// bounds groups which never agree.
const MAX_ROUNDS: usize = 4;

/// What the group judging an entry makes of it: the specifier to write, or why
/// the entry is not to be written.
pub type EntryVerdict = Result<Rc<Specifier>, UnfixableInstance>;

type Entry = (CatalogName, Name);

/// Judge every instance again with the entries `fix` will add among them, until
/// what is added is what their groups make of it. `ctx` must have been judged
/// once already.
pub fn judge_with_proposed_entries(ctx: &mut Context, judge: impl Fn(&Context)) {
  if entries_to_add(ctx).is_empty() {
    return;
  }
  let real = ctx.instances.len();
  for _ in 0..MAX_ROUNDS {
    let proposed = add_to_groups(ctx, entries_to_add(ctx));
    judge(ctx);
    let changed = record_verdicts(ctx, &proposed);
    forget_from(ctx, real);
    if !changed {
      break;
    }
  }
}

/// The entries the instances say `fix` will add, and the specifier of each.
fn entries_to_add(ctx: &Context) -> BTreeMap<Entry, Rc<Specifier>> {
  let added = ctx.instances.iter().filter_map(|instance| match &*instance.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::MissingFromCatalog {
      catalog_name,
      winning_specifier,
    })) => Some((
      (catalog_name.clone(), instance.descriptor.name.clone()),
      Rc::clone(winning_specifier),
    )),
    _ => None,
  });
  // One already rejected stays out
  let rejected = |entry: &Entry| matches!(ctx.entry_verdicts.get(entry), Some(Err(_)));
  added.filter(|(entry, _)| !rejected(entry)).collect()
}

/// Make an instance of each entry and give it to its version group. Returns
/// where each one is, with the specifier it was given.
fn add_to_groups(ctx: &mut Context, entries: BTreeMap<Entry, Rc<Specifier>>) -> Vec<(Entry, InstanceIdx, Rc<Specifier>)> {
  let mut proposed = vec![];
  for (entry, specifier) in entries {
    let Some((instance, group_idx)) = ctx
      .proposed_entry(&entry.0, &entry.1, &specifier)
      .map(|proposed| (proposed.instance, proposed.group_idx))
    else {
      continue;
    };
    let idx = InstanceIdx(ctx.instances.len());
    ctx.instances.push(instance);
    ctx.version_groups[group_idx].add_instance(idx, &ctx.instances[idx.0]);
    proposed.push((entry, idx, specifier));
  }
  proposed
}

/// Keep what each group made of its entry. True when any of them asks for
/// something other than what was judged.
fn record_verdicts(ctx: &mut Context, proposed: &[(Entry, InstanceIdx, Rc<Specifier>)]) -> bool {
  let mut changed = false;
  for (entry, idx, specifier) in proposed {
    let verdict = verdict_on(&ctx.instances[idx.0], &entry.0);
    if !matches!(&verdict, Ok(asked) if asked.get_raw() == specifier.get_raw()) {
      ctx.entry_verdicts.insert(entry.clone(), verdict);
      changed = true;
    }
  }
  changed
}

fn verdict_on(entry: &Instance, catalog_name: &CatalogName) -> EntryVerdict {
  let as_proposed = || Rc::clone(&entry.descriptor.specifier);
  match &*entry.state.borrow() {
    InstanceState::Invalid(InvalidInstance::Fixable(FixableInstance::IsBanned)) => {
      Err(UnfixableInstance::MissingFromCatalogAndBannedFromCatalog(catalog_name.clone()))
    }
    InstanceState::Invalid(InvalidInstance::Fixable(_)) => {
      Ok(entry.expected_specifier.borrow().as_ref().map_or_else(as_proposed, Rc::clone))
    }
    InstanceState::Invalid(InvalidInstance::Unfixable(UnfixableInstance::CatalogCannotHoldSpecifier)) => {
      Err(UnfixableInstance::CatalogCannotHoldSpecifier)
    }
    InstanceState::Invalid(_) => Err(UnfixableInstance::MissingFromCatalogAndMismatchesInCatalog(catalog_name.clone())),
    _ => Ok(as_proposed()),
  }
}

/// Take the proposed entries back out: they are not yet in any file.
fn forget_from(ctx: &mut Context, real: usize) {
  ctx.instances.truncate(real);
  for group in &mut ctx.version_groups {
    group.forget_instances_from(real);
  }
}
