use crate::{label::Label, value::Members};
use uast_build::TargetKind;

/// A target as its definition left it, before configurations and
/// dependencies are applied.
pub(crate) struct TargetDef {
    pub label: Label,
    pub kind: TargetKind,
    /// The directory of the file that defined it, source-absolute with `/`.
    pub dir: String,
    /// The variables its block set.
    pub values: Members,
    pub deps: Vec<Label>,
    pub public_deps: Vec<Label>,
    pub data_deps: Vec<Label>,
    pub gen_deps: Vec<Label>,
    pub validations: Vec<Label>,
    pub configs: Vec<Label>,
    pub public_configs: Vec<Label>,
    pub all_dependent_configs: Vec<Label>,
}
