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
mod state;
pub(crate) use state::State;
mod context;
pub(crate) use context::Lowering;

pub(crate) type R<T> = Result<T, Error>;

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
    lower_crate_for(root, files, None)
}

/// Lowers a crate as [`lower_crate`] does, built with the `cfg` settings
/// `cfg` when given: a module, item or statement configured out is left
/// out before it is read, as rustc leaves it out, so a module file it
/// names need not exist. Without settings every item is lowered and
/// chosen between as the program runs.
pub fn lower_crate_for(
    root: &SourceFile,
    files: &mut dyn FnMut(&str) -> Option<String>,
    cfg: Option<&[(String, Option<String>)]>,
) -> R<Program> {
    lower_crates(root, &[], files, cfg)
}

/// A crate the crate being lowered depends on: the name it is known by
/// (`log`, as in `log::info!` and `use log::Level`), its root file, and
/// the Cargo features it is built with.
#[derive(Debug, Clone)]
pub struct Dependency {
    pub name: String,
    pub root: SourceFile,
    pub features: Vec<String>,
}

/// Lowers a crate as [`lower_crate_for`] does, with the crates it depends
/// on in one program: each dependency's items are a module named as the
/// crate is, bound before the crate's own, so a path through it
/// (`log::Level`) and a `$crate` in its macros reach it. A dependency may
/// name the ones listed before it. Its features hold in its own `cfg`
/// (`feature = "std"`), when the settings are known.
pub fn lower_crates(
    root: &SourceFile,
    dependencies: &[Dependency],
    files: &mut dyn FnMut(&str) -> Option<String>,
    cfg: Option<&[(String, Option<String>)]>,
) -> R<Program> {
    let mut sources = vec![];
    let mut crates = vec![];
    for dependency in dependencies {
        let own = cfg.map(|cfg| {
            // A crate's features are its own: the root's are not its.
            let mut own: Vec<_> = cfg
                .iter()
                .filter(|(k, _)| k != "feature")
                .cloned()
                .collect();
            own.extend(
                dependency
                    .features
                    .iter()
                    .map(|f| ("feature".to_string(), Some(f.clone()))),
            );
            own
        });
        let mut root = dependency.root.clone();
        root.owns_directory = true;
        load(
            root,
            vec![dependency.name.clone()],
            files,
            own.as_deref(),
            &mut sources,
        )?;
        crates.push((dependency.name.clone(), own));
    }
    load(root.clone(), vec![], files, cfg, &mut sources)?;
    let mut state = State {
        cfg: cfg.map(<[_]>::to_vec),
        dependencies: crates,
        ..State::default()
    };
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
    cfg: Option<&[(String, Option<String>)]>,
    out: &mut Vec<(Vec<String>, SourceFile)>,
) -> R<()> {
    let tree = crate::parse(&file.text).map_err(|e| prefixed(&file.path, e))?;
    let t = SourceTree {
        tree: &tree,
        source: &file.text,
    };
    let root = tree.body().unwrap_or(tree.root());
    let mut declared = vec![];
    items::external_modules(t, root, &file, cfg, &mut declared);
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
        inner.push(name.clone());
        // `name/mod.rs` and a `#[path]` file hold their modules beside
        // them; `name.rs` holds them in `name/`.
        let owns_directory = !at.ends_with(&format!("/{name}.rs")) || candidates.len() == 1;
        load(
            SourceFile {
                path: at,
                text,
                owns_directory,
            },
            inner,
            files,
            cfg,
            out,
        )?;
    }
    Ok(())
}
