use {
  super::instance::{InstanceLine, file_link},
  crate::{commands::ui, context::Context, instance::Instance, source::Source},
};

/// How many of the most recent kinds of line of a dependency an instance is
/// compared with before it is given a line of its own. Instances arrive in
/// the order they are printed in, which keeps those used alike together.
const KINDS_COMPARED: usize = 8;

/// Renders the lines of the instances of one dependency after another.
///
/// Most instances of a dependency are used alike (`Instance::is_used_like`)
/// and their lines differ only in the file each is in. The text either side
/// of the link to the file is rendered once for each such kind of line, and
/// the link once for each file.
pub struct InstanceLines<'a> {
  ctx: &'a Context,
  /// The link to each source's file
  file_links: Vec<String>,
  /// The kinds of line of the dependency being reported
  kinds: Vec<KindOfLine<'a>>,
}

/// The line of every instance which is used like `instance`.
struct KindOfLine<'a> {
  instance: &'a Instance,
  /// The text either side of the link to the file, or `None` if the line
  /// has to be rendered whole for each instance
  around_file_link: Option<(String, String)>,
}

impl<'a> InstanceLines<'a> {
  pub fn new(ctx: &'a Context) -> Self {
    let without_ansi = ui::util::is_without_ansi(ctx);
    let file_of = |source: &'a Source| match source {
      Source::Package { file_idx, .. } => Some(ctx.disk.package_json_files[*file_idx].filepath.as_path()),
      Source::PnpmYaml => None,
    };
    Self {
      ctx,
      file_links: ctx
        .sources
        .all
        .iter()
        .map(|source| file_link(without_ansi, &ctx.disk.cwd, file_of(source)))
        .collect(),
      kinds: vec![],
    }
  }

  /// The instances asked about from now on are of another dependency.
  pub fn next_dependency(&mut self) {
    self.kinds.clear();
  }

  /// The line of `instance`, without its line break. `None` if its state
  /// was never assigned.
  pub fn line(&mut self, instance: &'a Instance) -> Option<String> {
    let kind = match self.kind_of(instance) {
      Some(kind) => kind,
      None => self.add_kind(instance)?,
    };
    let file_link = &self.file_links[instance.source_idx().0];
    Some(match &self.kinds[kind].around_file_link {
      Some((before, after)) => [before.as_str(), file_link, after].concat(),
      None => InstanceLine::new(self.ctx, instance)?.render_with_file_link(file_link),
    })
  }

  /// Which of `kinds` was rendered for an instance used like this one.
  fn kind_of(&self, instance: &Instance) -> Option<usize> {
    let first_compared = self.kinds.len().saturating_sub(KINDS_COMPARED);
    (first_compared..self.kinds.len())
      .rev()
      .find(|kind| self.kinds[*kind].instance.is_used_like(instance))
  }

  /// Render the kind of line `instance` has and return where it is in
  /// `kinds`. `None` if its state was never assigned.
  fn add_kind(&mut self, instance: &'a Instance) -> Option<usize> {
    let around_file_link = InstanceLine::new(self.ctx, instance)?.render_around_file_link();
    self.kinds.push(KindOfLine {
      instance,
      around_file_link,
    });
    Some(self.kinds.len() - 1)
  }

  /// How many kinds of line the dependency being reported has so far.
  #[cfg(test)]
  pub fn kinds_len(&self) -> usize {
    self.kinds.len()
  }
}
