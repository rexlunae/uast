use crate::library::argument_spec::ArgumentSpec;
use crate::library::py_subparsers::PySubparsers;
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
