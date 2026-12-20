//! How seriously a version group takes each state an instance can be in:
//! whether it is fixed, reported as an error or a warning, or let be.

use {
  super::VersionGroup,
  crate::{
    errors::UnsupportedConfigError,
    instance::{Instance, InstanceState, InvalidInstance, Severity, SuspectInstance, severity::SeverityMap},
  },
};

impl VersionGroup {
  /// Resolve the action and severity for `instance` against this group's
  /// configured severity map and the rcfile's `strict` flag. Writes the
  /// resolved severity onto `instance.severity` as a side effect so reporters,
  /// JSON output, and `to_have_instances` test assertions can read it
  /// directly without re-invoking the resolver. See `.plans/severity.md` §3.5.
  pub fn resolve_action(&self, instance: &Instance, strict: bool) -> InstanceAction {
    let severity = self.compute_severity(instance, strict);
    *instance.severity.borrow_mut() = Some(severity);
    match severity {
      Severity::None => InstanceAction::Valid,
      Severity::Fix => InstanceAction::Fix(Severity::Fix),
      Severity::Warn | Severity::Error => InstanceAction::Render(severity),
    }
  }

  fn compute_severity(&self, instance: &Instance, strict: bool) -> Severity {
    let state = instance.state.borrow();
    match &*state {
      InstanceState::Unknown | InstanceState::Valid(_) => Severity::None,
      InstanceState::Invalid(InvalidInstance::Unfixable(_)) | InstanceState::Invalid(InvalidInstance::Conflict(_)) => Severity::Error,
      InstanceState::Invalid(InvalidInstance::Fixable(_)) => {
        let key = state.get_name();
        self.severity.get(&key).copied().unwrap_or(Severity::Fix)
      }
      InstanceState::Suspect(SuspectInstance::RefuseToPinLocal) | InstanceState::Suspect(SuspectInstance::RefuseToSnapLocal) => {
        let key = state.get_name();
        let default = if strict { Severity::Error } else { Severity::Warn };
        self.severity.get(&key).copied().unwrap_or(default)
      }
      InstanceState::Suspect(_) => {
        // Other Suspect variants are not user-configurable; strict promotes Warn → Error.
        if strict { Severity::Error } else { Severity::Warn }
      }
    }
  }
}

/// Resolver output consumed by each command's iteration loop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstanceAction {
  /// Do nothing — instance is Valid or Unknown.
  Valid,
  /// Render as warning or error; never apply the fix.
  Render(Severity),
  /// Apply the fix; render under `fix`/`lint`.
  Fix(Severity),
}

impl InstanceAction {
  /// Is the instance wrong in a way which makes a command fail: an error,
  /// or something which should be fixed and has not been?
  pub fn is_issue(self) -> bool {
    matches!(self, Self::Render(Severity::Error) | Self::Fix(_))
  }

  /// Should the instance be changed by `fix`?
  pub fn is_fix(self) -> bool {
    matches!(self, Self::Fix(_))
  }

  /// Is the instance wrong in a way which `fix` cannot put right?
  pub fn is_unfixable(self) -> bool {
    matches!(self, Self::Render(Severity::Error))
  }
}

pub(super) const BANNED_KEYS: &[&str] = &["IsBanned"];
pub(super) const PINNED_KEYS: &[&str] = &[
  "DiffersToPin",
  "PinOverridesSemverRange",
  "PinOverridesSemverRangeMismatch",
  "RefuseToPinLocal",
];
pub(super) const PREFERRED_SEMVER_KEYS: &[&str] = &[
  "SemverRangeMismatch",
  "DiffersToLocal",
  "DiffersToReadOnly",
  "DiffersToCatalog",
  "MissingFromCatalog",
  "DiffersToHighestOrLowestSemver",
];
pub(super) const SAME_RANGE_KEYS: &[&str] = &["SemverRangeMismatch", "DiffersToReadOnly"];
pub(super) const SEMVER_RANGE_ONLY_KEYS: &[&str] = &["SemverRangeMismatch"];
pub(super) const SAME_MINOR_KEYS: &[&str] = &[
  "DiffersToHighestOrLowestSemverMinor",
  "SemverRangeMismatch",
  "SameMinorOverridesSemverRange",
  "SameMinorOverridesSemverRangeMismatch",
  "DiffersToReadOnlyMinor",
];
pub(super) const SNAPPED_TO_KEYS: &[&str] = &["DiffersToSnapTarget", "SemverRangeMismatch", "RefuseToSnapLocal"];
pub(super) const CATALOG_KEYS: &[&str] = &["NotUsingCatalog", "MissingFromCatalog"];

pub(super) fn validate_severity(
  severity: SeverityMap,
  group_type: &'static str,
  index: usize,
  permitted: &'static [&'static str],
) -> Result<SeverityMap, UnsupportedConfigError> {
  for key in severity.keys() {
    if !permitted.contains(&key.as_str()) {
      return Err(UnsupportedConfigError::InvalidSeverityKey {
        path: format!("versionGroups[{index}].severity.{key}"),
        group_type: group_type.to_string(),
        key: key.clone(),
        permitted: permitted.to_vec(),
      });
    }
  }
  Ok(severity)
}
