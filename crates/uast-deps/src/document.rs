use crate::evaluator::Evaluator;
use crate::syntax::{children, field, parse, text};
use crate::{DepsEnvironment, DepsError, DepsValue, MAX_EVALUATED_BYTES};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

/// Evaluated assignments and effective variables, retaining `Str()` identity.
/// Conditions share the document's remaining evaluation budget.
#[derive(Debug)]
pub struct EvaluatedDeps {
    pub statements: BTreeMap<String, DepsValue>,
    pub variables: BTreeMap<String, DepsValue>,
    evaluator: Evaluator,
}
impl EvaluatedDeps {
    /// Resolve a GN argument or a condition expression using effective variables.
    pub fn evaluate_condition(&mut self, source: &str) -> Result<DepsValue, DepsError> {
        self.evaluator
            .condition(source, &self.variables, &mut vec![])
            .map_err(Into::into)
    }
    /// Resolve a dependency condition and require a boolean result.
    pub fn condition(&mut self, source: &str) -> Result<bool, DepsError> {
        self.evaluate_condition(source)?.boolean()
    }
}

pub(crate) fn evaluate(source: &str, environment: &DepsEnvironment) -> Result<EvaluatedDeps> {
    let tree = parse(source)?;
    let mut assignments = BTreeMap::new();
    for statement in children(tree.root_node()) {
        ensure!(
            statement.kind() == "expression_statement",
            "DEPS only permits declarative assignments"
        );
        let expressions = children(statement);
        ensure!(
            expressions.len() == 1 && expressions[0].kind() == "assignment",
            "DEPS only permits declarative assignments"
        );
        let assignment = expressions[0];
        ensure!(
            assignment.child_by_field_name("type").is_none(),
            "annotated DEPS assignments are unsupported"
        );
        let name = field(assignment, "left")?;
        ensure!(
            name.kind() == "identifier",
            "DEPS assignment target must be a name"
        );
        let name = text(name, source);
        ensure!(
            assignments
                .insert(name, field(assignment, "right")?)
                .is_none(),
            "duplicate DEPS assignment: {name}"
        );
    }
    let mut evaluator = Evaluator {
        remaining_bytes: MAX_EVALUATED_BYTES,
        condition_depth: 0,
    };
    let mut variables = match assignments.get("vars") {
        Some(node) => evaluator.data(*node, source, None)?.dict()?.clone(),
        None => BTreeMap::new(),
    };
    environment.apply(&mut variables)?;
    let mut statements = BTreeMap::new();
    for (name, node) in assignments {
        statements.insert(
            name.to_owned(),
            evaluator
                .data(node, source, Some(&variables))
                .with_context(|| format!("evaluate DEPS {name}"))?,
        );
    }
    let mut effective = statements
        .get("vars")
        .map(DepsValue::dict)
        .transpose()?
        .cloned()
        .unwrap_or_default();
    environment.apply(&mut effective)?;
    Ok(EvaluatedDeps {
        statements,
        variables: effective,
        evaluator,
    })
}
