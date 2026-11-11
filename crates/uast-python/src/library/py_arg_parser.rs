use crate::library::argument_spec::ArgumentSpec;
use std::cell::RefCell;
use uast_eval::Map;

/// An `argparse.ArgumentParser`.
pub(crate) struct PyArgParser {
    pub prog: String,
    pub description: Option<String>,
    pub epilog: Option<String>,
    pub arguments: RefCell<Vec<ArgumentSpec>>,
    pub defaults: RefCell<Map>,
    /// The subcommands `add_subparsers` gave it, once it has.
    pub subparsers: RefCell<Option<std::rc::Rc<PySubparsers>>>,
}

/// What `add_subparsers` gives: the parsers of the subcommands, by name.
pub(crate) struct PySubparsers {
    /// Where the subcommand's name is stored, if anywhere.
    pub dest: Option<String>,
    pub required: bool,
    /// The prefix of each subcommand parser's `prog`.
    pub prog: String,
    pub help: Option<String>,
    pub parsers: RefCell<Vec<Subcommand>>,
}

/// A subcommand's names (the first, then aliases), its help, and its
/// parser.
pub(crate) type Subcommand = (Vec<String>, Option<String>, uast_eval::Value);
