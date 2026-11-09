use crate::{DepsError, DepsValue};
use std::collections::BTreeMap;

/// Caller-provided evaluation context; no platform is inferred from the host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepsEnvironment {
    pub inherited: BTreeMap<String, DepsValue>,
    pub builtins: BTreeMap<String, DepsValue>,
    pub overrides: BTreeMap<String, DepsValue>,
}
impl DepsEnvironment {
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
