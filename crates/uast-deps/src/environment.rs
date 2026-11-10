use crate::{DepsError, DepsValue, EvaluatedDeps};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Caller-provided evaluation context; no platform is inferred from the host.
///
/// Serializes with every value's variant intact, so `Str('x')` and `'x'` stay
/// distinct across a JSON handoff (unlike [`DepsValue::json`], which is for
/// reporting). Missing maps read back as empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DepsEnvironment {
    pub inherited: BTreeMap<String, DepsValue>,
    pub builtins: BTreeMap<String, DepsValue>,
    pub overrides: BTreeMap<String, DepsValue>,
}
impl DepsEnvironment {
    /// The environment for a DEPS file reached through the parent's
    /// `recursedeps`: the parent's effective variables are inherited, with
    /// their `Str()` identity, and outrank the child's own `vars`. Builtins
    /// and overrides start empty; set them with struct update syntax when the
    /// child needs them, e.g.
    /// `DepsEnvironment { builtins, ..DepsEnvironment::inheriting(&parent) }`.
    pub fn inheriting(parent: &EvaluatedDeps) -> Self {
        Self {
            inherited: parent.variables.clone(),
            ..Self::default()
        }
    }

    pub(crate) fn apply(
        &self,
        variables: &mut BTreeMap<String, DepsValue>,
    ) -> Result<(), DepsError> {
        variables.extend(self.inherited.clone());
        variables.extend(self.builtins.clone());
        // Match gclient: unknown custom variables do not introduce variables.
        for (name, value) in &self.overrides {
            if variables.contains_key(name) {
                variables.insert(name.clone(), value.clone());
            }
        }
        for (name, value) in variables {
            if !matches!(
                value,
                DepsValue::String(_) | DepsValue::Literal(_) | DepsValue::Bool(_)
            ) {
                return Err(DepsError::new(format!(
                    "variable {name} must be a string or boolean"
                )));
            }
        }
        Ok(())
    }
}
