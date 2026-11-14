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
    /// While it parses for an object of a class deriving from
    /// `ArgumentParser` (`lib/argparse_class.py`, which holds this parser),
    /// that object: errors, help and the version go through its own
    /// `error`, `print_help`, `_print_message` and `exit`, as CPython's
    /// parsing calls them. Held only for the parse, so the object and the
    /// parser it holds do not hold each other.
    pub owner: RefCell<Option<uast_eval::Value>>,
}
