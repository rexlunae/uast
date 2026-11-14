use std::cell::{Cell, RefCell};

/// What `add_subparsers` gives: the parsers of the subcommands, by name.
pub(crate) struct PySubparsers {
    /// Where the subcommand's name is stored, if anywhere.
    /// Set after it is made too (`subparsers.dest = ...`).
    /// None is argparse's SUPPRESS: the name is not stored.
    pub dest: RefCell<Option<String>>,
    /// Whether `dest` was set to None, which reads back as None rather
    /// than SUPPRESS (and stores nothing either).
    pub dest_none: Cell<bool>,
    /// Whether a subcommand must be given; set after it is made too, as
    /// scripts written for Pythons before 3.7 do (`subparsers.required =
    /// True`). Kept as given, and tested for truth when arguments are
    /// parsed, as argparse does.
    pub required: RefCell<uast_eval::Value>,
    /// The prefix of each subcommand parser's `prog`.
    pub prog: String,
    pub help: Option<String>,
    pub parsers: RefCell<Vec<Subcommand>>,
}

/// A subcommand's names (the first, then aliases), its help, and its
/// parser.
pub(crate) type Subcommand = (Vec<String>, Option<String>, uast_eval::Value);
