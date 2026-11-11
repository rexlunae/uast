use std::cell::RefCell;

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
