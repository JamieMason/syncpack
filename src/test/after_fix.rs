//! What a project is like before and after `fix`.

use crate::test::builder::TestBuilder;

/// Each instance of `foo`, as `lint` finds it in the project `new` makes and
/// then once `fix` has run, such as `a ^1.0.0 SemverRangeMismatch 1.0.0`.
pub async fn before_and_after_fix(new: impl Fn() -> TestBuilder) -> [Vec<String>; 2] {
  let described = |ctx: &crate::context::Context| {
    let mut found: Vec<String> = ctx
      .instances
      .iter()
      .filter(|instance| &*instance.descriptor.internal_name == "foo")
      .map(|instance| {
        let package = instance.id.rsplit(' ').next().unwrap();
        let expected = instance.expected_specifier.borrow().as_ref().map(|s| s.get_raw().to_string());
        let status = instance.state.borrow().get_name();
        format!(
          "{package} {} {status} {}",
          instance.descriptor.specifier.get_raw(),
          expected.unwrap_or_default()
        )
      })
      .collect();
    found.sort();
    found
  };
  let before = described(&new().run().await);
  let mut disk = new().with_subcommand("fix").run_command().await.disk;
  disk.keep_writes();
  [before, described(&new().run_on(&disk).await)]
}
