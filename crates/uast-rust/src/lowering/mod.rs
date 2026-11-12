//! Rust items, statements and expressions into the semantic IR's dynamic
//! layer.
//!
//! Rust is expression-oriented and the IR is not: a block, `if`, `match` or
//! loop whose value is used is lowered into statements that assign a fresh
//! name, and an expression that has to run statements first (a `?`, a
//! `return` inside a call) hoists them into [`State::pre`], which the
//! statement around it runs first.
//!
//! What the lowering knows only from the source (which names a `use`
//! brings in, which crate items exist) is settled here; values (Option,
//! strings, iterators, the standard library) are the host's.

mod expressions;
mod items;
mod macro_rules;
mod macros;
mod names;
mod patterns;
mod statements;
mod target;

pub(crate) use names::Binding;
pub(crate) use target::Target;

use crate::source_tree::SourceTree;
use crate::{Error, SourceFile};
use std::collections::HashMap;
use uast_core::NodeId;
use uast_semantic::{Function, Program, Statement};

pub(crate) type R<T> = Result<T, Error>;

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
    /// The loops being lowered, innermost last: their labels and the name
    /// a `break` with a value assigns.
    pub loops: Vec<(Option<String>, Option<String>)>,
    /// What names mean, innermost scope last.
    pub scopes: Vec<HashMap<String, Binding>>,
    /// The type `Self` names in the impl being lowered, as a path.
    pub self_type: Vec<Option<Vec<String>>>,
    /// The crate's modules, by path from the crate root, and the names
    /// each declares.
    pub modules: HashMap<Vec<String>, Vec<String>>,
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
    pub macros: HashMap<String, std::rc::Rc<macro_rules::MacroRules>>,
}

/// Lowers one tree with the crate's [`State`].
pub(crate) struct Lowering<'a> {
    pub t: SourceTree<'a>,
    pub s: State,
}

impl Lowering<'_> {
    /// Where `n` is written, as `file:line:column`, for messages the
    /// program shows when it runs.
    pub fn place(&self, n: NodeId) -> String {
        let e = self.t.error(n, "");
        let (line, column) = self.s.origin.unwrap_or((e.line, e.column));
        format!("{}:{line}:{column}", self.s.file)
    }

    pub fn fresh(&mut self, stem: &str) -> String {
        self.s.counter += 1;
        format!("${stem}{}", self.s.counter)
    }

    /// An error at `n`, as a place in its file.
    pub fn error(&self, n: NodeId, message: &str) -> Error {
        let mut error = self.t.error(n, message);
        if let Some((line, column)) = self.s.origin {
            error.message = format!("{} (in a macro at {line}:{column})", error.message);
            error.line = line;
            error.column = column;
        }
        if !self.s.file.is_empty() {
            error.message = format!("{}: {}", self.s.file, error.message);
        }
        error
    }

    pub fn unsupported<T>(&self, n: NodeId, what: &str) -> R<T> {
        Err(self.error(
            n,
            &format!("cannot translate {what} `{}`", short(self.t.text(n))),
        ))
    }

    /// Runs `f`, giving the statements it hoisted apart from those hoisted
    /// before.
    pub fn isolated<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<(Vec<Statement>, T)> {
        let before = std::mem::take(&mut self.s.pre);
        let result = f(self);
        let hoisted = std::mem::replace(&mut self.s.pre, before);
        Ok((hoisted, result?))
    }

    /// Lowers `text`, read again as Rust (a macro's arguments), with `f`
    /// given the tree's root.
    pub fn reread<T>(
        &mut self,
        at: NodeId,
        text: &str,
        f: impl FnOnce(&mut Lowering<'_>, NodeId) -> R<T>,
    ) -> R<T> {
        let tree = crate::parse(text).map_err(|e| self.error(at, &e.message))?;
        let state = std::mem::take(&mut self.s);
        let origin = state.origin;
        let place = self.t.error(at, "");
        let mut inner = Lowering {
            t: SourceTree {
                tree: &tree,
                source: text,
            },
            s: state,
        };
        inner.s.origin = origin.or(Some((place.line, place.column)));
        let root = tree.body().unwrap_or(tree.root());
        let result = f(&mut inner, root);
        inner.s.origin = origin;
        self.s = inner.s;
        result
    }
}

fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    if line.chars().count() > 60 {
        format!("{}...", line.chars().take(60).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Lowers a crate whose root file is `root` into one program whose top
/// level binds the crate's items. Files of modules declared with `mod
/// name;` are read through `files`.
pub fn lower_crate(root: &SourceFile, files: &mut dyn FnMut(&str) -> Option<String>) -> R<Program> {
    let mut sources = vec![];
    load(root.clone(), vec![], files, &mut sources)?;
    let mut state = State::default();
    // Every module's names first, so a `use` can name what a later module
    // declares.
    for (path, file) in &sources {
        let tree = crate::parse(&file.text).map_err(|e| prefixed(&file.path, e))?;
        let t = SourceTree {
            tree: &tree,
            source: &file.text,
        };
        let root = tree.body().unwrap_or(tree.root());
        items::declared(t, root, path, &mut state);
    }
    let mut trees = HashMap::new();
    for (path, file) in &sources {
        trees.insert(path.clone(), file.clone());
    }
    let mut body = vec![];
    lower_module(&trees, vec![], &mut state, &mut body)?;
    Ok(Program {
        functions: std::mem::take(&mut state.functions),
        body,
        ..Default::default()
    })
}

/// Lowers the module at `path`, whose items it binds with `body`.
pub(crate) fn lower_module(
    files: &HashMap<Vec<String>, SourceFile>,
    path: Vec<String>,
    state: &mut State,
    body: &mut Vec<Statement>,
) -> R<()> {
    let file = &files[&path];
    let tree = crate::parse(&file.text).map_err(|e| prefixed(&file.path, e))?;
    let mut lowering = Lowering {
        t: SourceTree {
            tree: &tree,
            source: &file.text,
        },
        s: std::mem::take(state),
    };
    lowering.s.file = file.path.clone();
    lowering.s.module = path.clone();
    let root = tree.body().unwrap_or(tree.root());
    let result = lowering.module_items(root, files, body);
    *state = lowering.s;
    result
}

fn prefixed(path: &str, mut e: Error) -> Error {
    e.message = format!("{path}: {}", e.message);
    e
}

/// Reads the file of each module declared with `mod name;`, from the
/// directory Rust finds it in.
fn load(
    file: SourceFile,
    path: Vec<String>,
    files: &mut dyn FnMut(&str) -> Option<String>,
    out: &mut Vec<(Vec<String>, SourceFile)>,
) -> R<()> {
    let tree = crate::parse(&file.text).map_err(|e| prefixed(&file.path, e))?;
    let t = SourceTree {
        tree: &tree,
        source: &file.text,
    };
    let root = tree.body().unwrap_or(tree.root());
    let mut declared = vec![];
    items::external_modules(t, root, &file, &mut declared);
    out.push((path.clone(), file.clone()));
    for (name, candidates) in declared {
        let found = candidates
            .iter()
            .find_map(|c| files(c).map(|text| (c.clone(), text)));
        let Some((at, text)) = found else {
            return Err(Error::new(format!(
                "{}: module {name}: none of {} exists",
                file.path,
                candidates.join(", ")
            )));
        };
        let mut inner = path.clone();
        inner.push(name);
        load(
            SourceFile {
                path: at,
                text,
                owns_directory: true,
            },
            inner,
            files,
            out,
        )?;
    }
    Ok(())
}

impl Lowering<'_> {
    /// The statements lowering `n` (a module or file root) gives, the
    /// module declarations among them bound from `files`.
    pub fn module_items(
        &mut self,
        n: NodeId,
        files: &HashMap<Vec<String>, SourceFile>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        self.s.scopes.push(HashMap::new());
        let result = self.items(n, Some(files), body);
        self.s.scopes.pop();
        result
    }
}
