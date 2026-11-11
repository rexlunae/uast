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
}
