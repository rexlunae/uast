use super::*;

/// `cfg` settings: each a name, with its value when it has one.
pub(crate) type Cfg = Vec<(String, Option<String>)>;

/// What lowering a crate builds up, carried across the trees of its files
/// and of the macro arguments it reads again.
#[derive(Default)]
pub(crate) struct State {
    pub functions: Vec<Function>,
    pub counter: usize,
    /// Statements the expression being lowered needs run before it.
    pub pre: Vec<Statement>,
    /// The return type written on each function being lowered, innermost
    /// last, as text.
    pub returns: Vec<Option<String>>,
    /// The statics declared in the bodies of the module's functions,
    /// bound once with the module's items, each under a name of its own.
    pub statics: Vec<Statement>,
    /// The type wanted of the value a block assigns to a name, by name,
    /// when the block's value is wanted as one.
    pub wanted: HashMap<String, String>,
    /// The name of the module's that the static in a function about to
    /// be lowered is kept under, given by the pass that bound its name.
    pub static_name: Option<String>,
    /// The names the `pub use` being read brings in, with their paths.
    pub reexports: Option<Vec<(String, Vec<String>)>>,
    /// The names the module's `pub use`s bring in, with their paths, for
    /// the module to bind once its items are.
    pub reexported: Vec<(String, Vec<String>)>,
    /// The loops being lowered, innermost last: their labels and the name
    /// a `break` with a value assigns.
    pub loops: Vec<(Option<String>, Option<String>)>,
    /// What names mean, innermost scope last.
    pub scopes: Vec<HashMap<String, Binding>>,
    /// What names mean as types, innermost scope last: the items a scope
    /// declares and what its `use` and `type` items bring in. A variable
    /// of a type's name hides the type's value, never the type.
    pub types: Vec<HashMap<String, Binding>>,
    /// The type `Self` names in the impl being lowered, as a path.
    pub self_type: Vec<Option<Vec<String>>>,
    /// The crate's modules, by path from the crate root, and the names
    /// each declares.
    pub modules: HashMap<Vec<String>, Vec<String>>,
    /// What each name a module's `pub use` brings in stands for, by the
    /// name's path from the crate root: a path from the crate root, or
    /// through the standard library or a dependency.
    pub public_uses: HashMap<Vec<String>, Vec<String>>,
    /// The enums the crate declares, by path, and their variants.
    pub enums: HashMap<Vec<String>, Vec<String>>,
    /// The path of the module being lowered.
    pub module: Vec<String>,
    /// The file being lowered, for messages.
    pub file: String,
    /// Where in its file the source being lowered starts, when it is a
    /// macro's arguments read again: the line and column.
    pub origin: Option<(usize, usize)>,
    /// The `macro_rules!` macros declared so far, by name.
    /// Each by the crate that declares it (`None` for the crate itself,
    /// a dependency's name for its) and its name.
    pub macros: HashMap<(Option<String>, String), std::rc::Rc<macro_rules::MacroRules>>,
    /// The crates the crate depends on, in the order they are bound, each
    /// with the `cfg` settings it is built with (when they are known).
    pub dependencies: Vec<(String, Option<Cfg>)>,
    /// The crate whose items are being lowered: `None` for the crate
    /// itself, a dependency's name for that dependency's.
    pub krate: Option<String>,
    /// The functions marked `#[track_caller]`, by their paths from the
    /// top of the program (a dependency's under its name).
    pub track_caller: std::collections::HashSet<Vec<String>>,
    /// Whether the function about to be lowered is one of them.
    pub tracked_next: bool,
    /// Whether the function being lowered is one of them: it is given
    /// its caller's place as `$caller`.
    pub tracking: bool,
    /// The `cfg` settings the crate is built with, when known: items and
    /// statements configured out are then left out, unread.
    pub cfg: Option<Vec<(String, Option<String>)>>,
}
