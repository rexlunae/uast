use crate::library::action::Action;
use crate::library::nargs::Nargs;
use uast_eval::Value;

/// One `add_argument` of an argparse parser.
pub(crate) struct ArgumentSpec {
    /// `-v`, `--verbose`; empty for a positional.
    pub options: Vec<String>,
    pub dest: String,
    pub action: Action,
    pub nargs: Nargs,
    pub default: Value,
    pub constant: Value,
    pub convert: Option<Value>,
    pub choices: Option<Vec<Value>>,
    pub required: bool,
    pub help: Option<String>,
    pub metavar: Option<String>,
    pub version: Option<String>,
}
