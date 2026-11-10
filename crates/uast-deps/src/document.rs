use crate::evaluator::Evaluator;
use crate::recursed_dep::join;
use crate::syntax::{children, field, parse, text};
use crate::{
    DepsEnvironment, DepsError, DepsValue, MAX_EVALUATED_BYTES, RecursedDep, RecursionState,
};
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

    /// Whether the document sets `use_relative_paths`, which makes its
    /// `deps` and `recursedeps` names relative to its own directory.
    pub fn use_relative_paths(&self) -> Result<bool, DepsError> {
        match self.statements.get("use_relative_paths") {
            None => Ok(false),
            Some(DepsValue::Bool(value)) => Ok(*value),
            Some(other) => Err(DepsError::new(format!(
                "use_relative_paths must be a boolean, not {other:?}"
            ))),
        }
    }

    /// Resolves `recursedeps` the way gclient does, for a document that is
    /// the file `deps_file` in the checkout-relative directory `owner`.
    ///
    /// An entry is a dependency name, or a `(name, deps_file)` pair naming a
    /// different file. Each is looked up in `deps`: it is
    /// [`Active`](RecursionState::Active) when it names a Git dependency
    /// whose `condition`, if any, holds in this document's environment. The
    /// directory gains `owner` as a prefix when `use_relative_paths` is set.
    /// Evaluating conditions draws on the document's evaluation budget.
    ///
    /// Recursion is resolved one level at a time: the caller reads each
    /// active entry's file and evaluates it with
    /// [`DepsEnvironment::inheriting`].
    pub fn recursedeps(
        &mut self,
        owner: &str,
        deps_file: &str,
    ) -> Result<Vec<RecursedDep>, DepsError> {
        let Some(entries) = self.statements.get("recursedeps") else {
            return Ok(Vec::new());
        };
        let entries = entries.list()?.to_vec();
        let deps = match self.statements.get("deps") {
            Some(deps) => deps.dict()?.clone(),
            None => BTreeMap::new(),
        };
        let relative = self.use_relative_paths()?;
        let mut out = Vec::with_capacity(entries.len());
        for entry in &entries {
            let (name, file) = match entry {
                DepsValue::String(name) | DepsValue::Literal(name) => {
                    (name.as_str(), deps_file.to_string())
                }
                DepsValue::List(pair) => match pair.as_slice() {
                    [name, file] => (name.string()?, file.string()?.to_string()),
                    _ => {
                        return Err(DepsError::new("a recursedeps pair is (name, deps_file)"));
                    }
                },
                other => {
                    return Err(DepsError::new(format!(
                        "recursedeps entry is not a name or a pair: {other:?}"
                    )));
                }
            };
            let state = match deps.get(name) {
                None => RecursionState::NotADependency,
                Some(DepsValue::Null) => RecursionState::Removed,
                Some(DepsValue::String(_) | DepsValue::Literal(_)) => RecursionState::Active,
                Some(DepsValue::Dict(spec)) => self.spec_state(spec)?,
                Some(other) => {
                    return Err(DepsError::new(format!(
                        "deps entry {name} is not a URL or a spec: {other:?}"
                    )));
                }
            };
            let directory = if relative {
                join(owner, name)
            } else {
                name.to_string()
            };
            out.push(RecursedDep {
                directory,
                deps_file: file,
                state,
            });
        }
        Ok(out)
    }

    /// Whether a dictionary dependency spec is an active Git dependency.
    fn spec_state(
        &mut self,
        spec: &BTreeMap<String, DepsValue>,
    ) -> Result<RecursionState, DepsError> {
        let dep_type = match spec.get("dep_type") {
            Some(value) => value.string()?,
            None => "git",
        };
        if dep_type != "git" {
            return Ok(RecursionState::NotGit);
        }
        if matches!(spec.get("url"), None | Some(DepsValue::Null)) {
            return Ok(RecursionState::Removed);
        }
        match spec.get("condition") {
            Some(condition) if !self.condition(condition.string()?)? => {
                Ok(RecursionState::ConditionFalse)
            }
            _ => Ok(RecursionState::Active),
        }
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
