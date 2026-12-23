//! What a project is left with once `update` has taken everything it offers.

use {
  crate::{cli::UpdateTarget, context::Context, test::builder::TestBuilder},
  serde_json::{Value, json},
};

/// Each instance of `foo` as `lint` then finds it, such as `a 2.0.0
/// IsHighestOrLowestSemver`, in the project `new` makes, after updating from a
/// registry with these versions.
pub async fn update_then_lint(new: impl Fn() -> TestBuilder, versions: Value) -> Vec<String> {
  let updating = new()
    .with_registry_updates(json!({ "foo": versions }))
    .with_update_target(UpdateTarget::Latest);
  let mut disk = updating.run_command().await.disk;
  disk.keep_writes();
  described(&new().run_on(&disk).await)
}

fn described(ctx: &Context) -> Vec<String> {
  let mut found: Vec<String> = ctx
    .instances
    .iter()
    .filter(|instance| &*instance.descriptor.internal_name == "foo")
    .map(|instance| {
      let package = instance.id.rsplit(' ').next().unwrap();
      let status = instance.state.borrow().get_name();
      format!("{package} {} {status}", instance.descriptor.specifier.get_raw())
    })
    .collect();
  found.sort();
  found
}
