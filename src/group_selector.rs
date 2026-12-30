pub mod pattern_matcher;

#[cfg(test)]
mod group_selector_test;

use {
  crate::{
    dependency::DependencyType,
    errors::UnsupportedConfigError,
    instance::{InstanceDescriptor, OverrideExemption},
  },
  pattern_matcher::PatternMatcher,
};

#[derive(Clone, Debug)]
pub struct GroupSelector {
  /// Patterns to match against the installed dependency name.
  pub include_dependencies: Vec<PatternMatcher>,
  pub exclude_dependencies: Vec<PatternMatcher>,
  /// If true, match instances whose name is a local package name ($LOCAL).
  pub match_local: bool,
  /// If true, exclude instances whose name is a local package name (!$LOCAL).
  pub exclude_local: bool,
  /// Named locations where dependencies should be found.
  ///
  /// Possible values:
  /// - "dev" or "!dev"
  /// - "peer" or "!peer"
  /// - "prod" or "!prod"
  /// - "local" or "!local"
  /// - "overrides" or "!overrides"
  /// - "pnpm_overrides" or "!pnpm_overrides"
  /// - "resolutions" or "!resolutions"
  pub include_dependency_types: Vec<String>,
  pub exclude_dependency_types: Vec<String>,
  /// Optional label to describe the group.
  pub label: String,
  /// Patterns to match against the package name the dependency is located in.
  pub include_packages: Vec<PatternMatcher>,
  pub exclude_packages: Vec<PatternMatcher>,
  /// Types of version specifier the installed dependency should have.
  ///
  /// Possible values:
  /// - "alias" or "!alias"
  /// - "delete" or "!delete"
  /// - "exact" or "!exact"
  /// - "file" or "!file"
  /// - "hosted-git" or -!hosted-git"
  /// - "latest" or "!latest"
  /// - "range" or "!range"
  /// - "tag" or "!tag"
  /// - "unsupported" or "!unsupported"
  /// - "url" or "!url"
  /// - "workspace-protocol" or -!workspace-protocol"
  pub include_specifier_types: Vec<String>,
  pub exclude_specifier_types: Vec<String>,
  has_dependency_type_filters: bool,
  has_specifier_type_filters: bool,
  has_dependency_filters: bool,
  has_package_filters: bool,
  /// Whether a scoped override must be selected by a `dependencies` pattern matching its key
  scoped_needs_key: bool,
}

impl GroupSelector {
  pub fn new(
    dependencies: Vec<String>,
    dependency_types: Vec<String>,
    label: String,
    packages: Vec<String>,
    specifier_types: Vec<String>,
  ) -> GroupSelector {
    let (match_local, exclude_local, filtered_dependencies) =
      dependencies
        .into_iter()
        .fold((false, false, Vec::new()), |(mut ml, mut el, mut deps), d| {
          match d.as_str() {
            "$LOCAL" => ml = true,
            "!$LOCAL" => el = true,
            _ => deps.push(d),
          }
          (ml, el, deps)
        });

    let include_dependencies = create_patterns(true, &filtered_dependencies);
    let exclude_dependencies = create_patterns(false, &filtered_dependencies);
    let include_dependency_types = create_identifiers(true, &dependency_types);
    let exclude_dependency_types = create_identifiers(false, &dependency_types);
    let include_packages = create_patterns(true, &packages);
    let exclude_packages = create_patterns(false, &packages);
    let include_specifier_types = create_identifiers(true, &specifier_types);
    let exclude_specifier_types = create_identifiers(false, &specifier_types);

    GroupSelector {
      has_dependency_type_filters: !include_dependency_types.is_empty() || !exclude_dependency_types.is_empty(),
      has_specifier_type_filters: !include_specifier_types.is_empty() || !exclude_specifier_types.is_empty(),
      has_dependency_filters: !include_dependencies.is_empty() || !exclude_dependencies.is_empty() || match_local || exclude_local,
      has_package_filters: !include_packages.is_empty() || !exclude_packages.is_empty(),
      scoped_needs_key: true,

      include_dependencies,
      exclude_dependencies,
      match_local,
      exclude_local,
      include_dependency_types,
      exclude_dependency_types,
      label,
      include_packages,
      exclude_packages,
      include_specifier_types,
      exclude_specifier_types,
    }
  }

  /// Default groups and the CLI filters take scoped overrides without a key match
  pub fn admitting_scoped_overrides(self) -> Self {
    Self {
      scoped_needs_key: false,
      ..self
    }
  }

  /// Whether any `dependencies` pattern, `$LOCAL` or `!$LOCAL` was given
  pub fn has_dependency_filters(&self) -> bool {
    self.has_dependency_filters
  }

  /// Validate that all dependency type filters reference known dependency types.
  pub fn validate_dependency_types(&self, all_dependency_types: &[DependencyType]) -> Result<(), UnsupportedConfigError> {
    for expected in self.include_dependency_types.iter().chain(self.exclude_dependency_types.iter()) {
      if !all_dependency_types.iter().any(|actual| actual.name == *expected) {
        return Err(UnsupportedConfigError::InvalidDependencyType { name: expected.clone() });
      }
    }
    Ok(())
  }

  /// Does this instance belong to the group?
  #[cfg(test)]
  pub fn can_add(&self, descriptor: &InstanceDescriptor, package_name: &str) -> bool {
    self.matches(&Candidate::new(descriptor, package_name))
  }

  /// Does the instance this `Candidate` was taken from belong to the group?
  /// Matches the patterns directly: `prepare` is the way to ask about many.
  #[cfg(test)]
  pub fn matches(&self, candidate: &Candidate) -> bool {
    self.decide(
      candidate,
      || {
        (candidate.name_selects() && matches_any_pattern(candidate.internal_name, &self.exclude_dependencies))
          || candidate.key_matches(&self.exclude_dependencies)
      },
      || {
        (candidate.name_selects() && matches_any_pattern(candidate.internal_name, &self.include_dependencies))
          || candidate.key_matches(&self.include_dependencies)
      },
      || self.matches_packages(candidate.package_name),
    )
  }

  /// The decision `matches` makes, given how to answer the three questions
  /// which need a pattern matching against a name: is the dependency's name
  /// excluded, is it included, and does the package's name match.
  #[inline]
  fn decide(
    &self,
    candidate: &Candidate,
    name_is_excluded: impl FnOnce() -> bool,
    name_is_included: impl FnOnce() -> bool,
    package_matches: impl FnOnce() -> bool,
  ) -> bool {
    // Ordered cheapest/most-likely-to-fail first: specifier types, dep types,
    // dep patterns, package patterns.
    if self.has_specifier_type_filters && !self.matches_specifier_types(candidate) {
      return false;
    }
    if self.has_dependency_type_filters && !self.matches_dependency_types(candidate) {
      return false;
    }
    if candidate.is_scoped && (self.scoped_needs_key || self.has_dependency_filters) {
      let is_excluded = !self.exclude_dependencies.is_empty() && name_is_excluded();
      let is_included = !self.include_dependencies.is_empty() && name_is_included();
      if is_excluded || !is_included {
        return false;
      }
    } else if self.has_dependency_filters {
      let is_local = candidate.is_local_dependency;
      let is_excluded = (!self.exclude_dependencies.is_empty() && name_is_excluded()) || (self.exclude_local && is_local);
      if is_excluded {
        return false;
      }
      let is_included = (self.include_dependencies.is_empty() && !self.match_local)
        || (!self.include_dependencies.is_empty() && name_is_included())
        || (self.match_local && is_local);
      if !is_included {
        return false;
      }
    }
    if self.has_package_filters && !package_matches() {
      return false;
    }
    true
  }

  /// Work out in advance which of `names` and `packages` this selector's
  /// patterns match. A monorepo has far fewer distinct dependency and
  /// package names than it has instances, so matching each name once and
  /// looking the answer up per instance replaces most pattern matching.
  ///
  /// `PreparedSelector::matches` then takes the positions in `names` and
  /// `packages` of an instance's dependency name and package name.
  pub fn prepare(&self, names: &[&str], packages: &[&str]) -> PreparedSelector<'_> {
    let answers = |patterns: &[PatternMatcher], values: &[&str]| -> Vec<bool> {
      if patterns.is_empty() {
        vec![]
      } else {
        values.iter().map(|value| matches_any_pattern(value, patterns)).collect()
      }
    };
    PreparedSelector {
      selector: self,
      name_is_excluded: answers(&self.exclude_dependencies, names),
      name_is_included: answers(&self.include_dependencies, names),
      package_matches: if self.has_package_filters {
        packages.iter().map(|package| self.matches_packages(package)).collect()
      } else {
        vec![]
      },
    }
  }

  #[inline]
  fn matches_dependency_types(&self, candidate: &Candidate) -> bool {
    matches_identifiers(
      candidate.dependency_type_name,
      &self.include_dependency_types,
      &self.exclude_dependency_types,
    )
  }

  /// Do the `packages` patterns of this selector accept `package_name`?
  #[inline]
  pub fn matches_packages(&self, package_name: &str) -> bool {
    let is_included = self.include_packages.is_empty() || matches_any_pattern(package_name, &self.include_packages);
    let is_excluded = !self.exclude_packages.is_empty() && matches_any_pattern(package_name, &self.exclude_packages);
    is_included && !is_excluded
  }

  #[inline]
  fn matches_specifier_types(&self, candidate: &Candidate) -> bool {
    matches_identifiers(
      candidate.specifier_type,
      &self.include_specifier_types,
      &self.exclude_specifier_types,
    )
  }
}

/// A `GroupSelector` with its patterns already matched against every
/// dependency name and package name it will be asked about. See
/// `GroupSelector::prepare`.
#[derive(Debug)]
pub struct PreparedSelector<'a> {
  selector: &'a GroupSelector,
  /// Per name: does an exclude pattern match? Empty if there are none.
  name_is_excluded: Vec<bool>,
  /// Per name: does an include pattern match? Empty if there are none.
  name_is_included: Vec<bool>,
  /// Per package: do the package patterns accept it? Empty if there are none.
  package_matches: Vec<bool>,
}

impl PreparedSelector<'_> {
  /// `GroupSelector::matches`, for a candidate whose `internal_name` is at
  /// `name` and whose `package_name` is at `package` in the lists given to
  /// `GroupSelector::prepare`.
  pub fn matches(&self, candidate: &Candidate, name: usize, package: usize) -> bool {
    self.selector.decide(
      candidate,
      || (candidate.name_selects() && self.name_is_excluded[name]) || candidate.key_matches(&self.selector.exclude_dependencies),
      || (candidate.name_selects() && self.name_is_included[name]) || candidate.key_matches(&self.selector.include_dependencies),
      || self.package_matches[package],
    )
  }
}

/// The parts of an instance which a `GroupSelector` matches against, as
/// plain borrowed data. An `InstanceDescriptor` holds `Rc`s and so cannot be
/// shared between threads; a `Candidate` taken from it can.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
  pub dependency_type_name: &'a str,
  /// The dependency's name, or the label of its dependency group. Only
  /// `GroupSelector::matches` reads it: a `PreparedSelector` is told where
  /// the name is among the names it was prepared with.
  #[cfg(test)]
  pub internal_name: &'a str,
  /// The raw key, when it differs from the name; cleared once a dependency group relabels the instance.
  pub distinct_key: Option<&'a str>,
  pub is_local_dependency: bool,
  /// Its key names a parent or a version range, so only the key can select it
  pub is_scoped: bool,
  /// Matched under the label of a dependency group which selected it
  pub is_relabelled: bool,
  pub package_name: &'a str,
  /// See `Specifier::get_config_identifier`
  pub specifier_type: &'static str,
}

impl<'a> Candidate<'a> {
  pub fn new(descriptor: &'a InstanceDescriptor, package_name: &'a str) -> Self {
    Self {
      dependency_type_name: &descriptor.dependency_type.name,
      #[cfg(test)]
      internal_name: &descriptor.internal_name,
      distinct_key: (descriptor.key != descriptor.name).then_some(descriptor.key.as_str()),
      is_local_dependency: descriptor.is_local_dependency,
      is_scoped: descriptor.override_exemption == Some(OverrideExemption::Scoped),
      is_relabelled: false,
      package_name,
      specifier_type: descriptor.specifier.get_config_identifier(),
    }
  }

  /// Matched under a dependency group's label, which replaces every other spelling.
  pub fn under_label(self) -> Self {
    Self {
      distinct_key: None,
      is_relabelled: true,
      ..self
    }
  }

  /// A label counts as the name only for a dependency group that already selected the instance by its key
  fn name_selects(&self) -> bool {
    !self.is_scoped || self.is_relabelled
  }

  fn key_matches(&self, patterns: &[PatternMatcher]) -> bool {
    self.distinct_key.is_some_and(|key| matches_any_pattern(key, patterns))
  }
}

fn create_patterns(is_include: bool, patterns: &[String]) -> Vec<PatternMatcher> {
  patterns
    .iter()
    .filter(|pattern| *pattern != "**" && pattern.starts_with('!') != is_include)
    // Only the leading `!`, a later one may be an extglob such as `!(a)`
    .map(|pattern| PatternMatcher::from_pattern(pattern.strip_prefix('!').unwrap_or(pattern)))
    .collect()
}

fn matches_any_pattern(value: &str, patterns: &[PatternMatcher]) -> bool {
  patterns.iter().any(|pattern| pattern.is_match(value))
}

fn create_identifiers(is_include: bool, patterns: &[String]) -> Vec<String> {
  patterns
    .iter()
    .filter(|pattern| *pattern != "**" && pattern.starts_with('!') != is_include)
    .map(|pattern| pattern.replace('!', ""))
    .collect()
}

fn matches_identifiers(name: &str, includes: &[String], excludes: &[String]) -> bool {
  let is_included = includes.is_empty() || matches_any_identifier(name, includes);
  let is_excluded = !excludes.is_empty() && matches_any_identifier(name, excludes);
  is_included && !is_excluded
}

fn matches_any_identifier(value: &str, identifiers: &[String]) -> bool {
  identifiers.iter().any(|id| id == value)
}
