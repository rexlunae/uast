//! The C and C++ preprocessor (C11 6.10, C++ [cpp]), as a language of its
//! own.
//!
//! [`parse`] reads a file into the preprocessor's syntax tree (language
//! `code:c-preprocessor`): its text lines, directives and conditionals, each
//! token a leaf with its span. [`preprocess`] then turns the trees of a
//! translation unit into the unit's tree of tokens, as the compiler would:
//! `#include` brings in the trees of the files it names, found in the
//! configured directories; `#define` and `#undef` keep the macro table; of
//! each conditional only the branch whose condition holds is walked; and
//! macros are expanded with the standard's rescanning rules (hide sets, `#`,
//! `##`, `__VA_ARGS__`, `__VA_OPT__`). Each token of the result remembers the
//! file and byte where it was written and the macro whose use made it.
//!
//! An `#include` of a file in none of the searched directories is an
//! error, or, with [`Config::keep_missing_includes`], is left as written
//! and listed in [`Preprocessed::unexpanded`]: the input is read with only
//! the files it holds.
//!
//! Nothing outside the input decides the result: the target's predefined
//! macros and the answers to `__has_feature` and the like come from the
//! [`Config`] and the [`Files`] host. A construct the preprocessor cannot
//! carry out faithfully, such as a `#pragma` that changes how code is
//! compiled, is an error.
mod bridge_step;
mod bridged_include;
mod condition_kind;
mod condition_on_missing;
mod config;
mod cxx_library;
mod cxx_library_header;
mod directive;
mod error;
mod expr;
mod file_state;
mod file_system;
mod files;
mod kept_constant;
mod lexer;
mod line_mark;
mod macro_defined;
mod macro_definition;
mod preprocessed;
mod preprocessor;
mod standard_header;
mod syntax;
mod unexpanded_include;

pub use bridged_include::BridgedInclude;
pub use condition_on_missing::ConditionOnMissing;
pub use config::Config;
pub use cxx_library::CxxLibrary;
pub use cxx_library_header::CxxLibraryHeader;
pub use error::Error;
pub use file_system::FileSystem;
pub use files::Files;
pub use kept_constant::KeptConstant;
pub use lexer::Kind as TokenKind;
pub use line_mark::LineMark;
pub use macro_defined::MacroDefined;
pub use preprocessed::Preprocessed;
pub use standard_header::StandardHeader;
pub use syntax::{LANGUAGE, parse};
pub use uast_treesitter::CFamilyLanguage;
pub use unexpanded_include::UnexpandedInclude;

use condition_kind::ConditionKind;
use directive::Directive;
use lexer::{Origin, Token};
use preprocessor::Preprocessor;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
};
use uast_core::{AttributeKey, AttributeValue, NodeType, Span, Tree, TreeBuilder};

pub(crate) fn position(bytes: &[u8], offset: usize) -> (usize, usize) {
    let before = &bytes[..offset.min(bytes.len())];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let column = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(offset, |n| offset - n - 1)
        + 1;
    (line, column)
}

/// Lexes `source` into preprocessing tokens (kind and spelling) without
/// parsing directives or expanding macros.
pub fn lex(source: &[u8]) -> Vec<(TokenKind, Rc<str>)> {
    lexer::lex(source, 0)
        .into_iter()
        .map(|t| (t.kind, t.text))
        .collect()
}

/// Preprocesses the translation unit whose main file is `main`.
pub fn preprocess(
    main: &Path,
    config: &Config,
    files: &mut dyn Files,
) -> Result<Preprocessed, Error> {
    // A kept constant's name stands for one value and nothing else in the
    // unit: one the unit also uses as an ordinary name, or defines to more
    // than one value, is expanded instead, and the unit read again.
    let mut not_kept = HashSet::new();
    loop {
        let (unit, conflicts) = preprocess_keeping(main, config, files, &not_kept)?;
        if conflicts.is_empty() {
            return Ok(unit);
        }
        not_kept.extend(conflicts);
    }
}

/// The unit, keeping constants but those in `not_kept`, and the names of
/// those kept that conflict.
fn preprocess_keeping(
    main: &Path,
    config: &Config,
    files: &mut dyn Files,
    not_kept: &HashSet<Rc<str>>,
) -> Result<(Preprocessed, HashSet<Rc<str>>), Error> {
    let mut p = Preprocessor {
        config,
        files,
        macros: HashMap::new(),
        pushed: HashMap::new(),
        stack: vec![],
        parsed: vec![],
        pending: VecDeque::new(),
        isolated: 0,
        read: vec![],
        spellings: vec![],
        once: HashSet::new(),
        poisoned: HashSet::new(),
        counter: 0,
        out: String::new(),
        origins: vec![],
        last: None,
        emitted: vec![],
        defined: vec![],
        break_line: false,
        unexpanded: vec![],
        bridged: vec![],
        bridges_read: Default::default(),
        evaluating: 0,
        not_kept: not_kept.clone(),
        probing: 0,
        probed_pragma: false,
        kept: vec![],
        line_marks: vec![],
        presumed_lines: vec![],
        line_starts: HashMap::new(),
        call_barrier: 0,
        varying: HashSet::new(),
        decided_without: vec![],
    };
    let mut command_line = String::new();
    for define in &config.defines {
        let (name, value) = define.split_once('=').unwrap_or((define, "1"));
        command_line.push_str(&format!("#define {name} {value}\n"));
    }
    p.read.push((
        PathBuf::from("<command line>"),
        Rc::from(command_line.as_bytes()),
    ));
    p.spellings.push(PathBuf::from("<command line>"));
    p.open(0, None)?;
    if p.source_token()?.is_some() {
        return Err(p.error(
            Origin { file: 0, offset: 0 },
            "a predefined macro is not a #define",
        ));
    }
    // As clang reads them: `-imacros` files for their macros, then
    // `-include` files as the unit's first lines, each found as a
    // `#include "..."` in the working directory would find it.
    for (forced, keep) in config
        .imacros
        .iter()
        .map(|f| (f, false))
        .chain(config.includes.iter().map(|f| (f, true)))
    {
        let header = forced.to_string_lossy();
        let here = forced.to_path_buf();
        let found = if p.exists(&here)? {
            Some((here, None))
        } else {
            p.find(&header, false, false)?
        };
        let Some((path, found_in)) = found else {
            return Err(Error {
                path: header.to_string(),
                line: 0,
                column: 0,
                message: "cannot find the file given on the command line".into(),
            });
        };
        p.enter(path, found_in)?;
        while let Some(token) = p.next_token()? {
            if keep {
                p.emit(token);
            }
        }
    }
    p.enter(main.to_path_buf(), None)?.ok_or_else(|| Error {
        path: main.display().to_string(),
        line: 1,
        column: 1,
        message: "no such file".into(),
    })?;
    let main_identity = p.files.canonical(main);
    let main_file = p
        .read
        .iter()
        .position(|(path, _)| *path == main_identity)
        .unwrap_or(0);
    while let Some(token) = p.next_token()? {
        p.emit(token);
    }
    let tree = token_tree(&p.emitted, &p.presumed_lines, config.cplusplus).map_err(|e| Error {
        path: main.display().to_string(),
        line: 1,
        column: 1,
        message: format!("the token tree is not well formed: {e}"),
    })?;
    // A kept name with two values, or used also as an ordinary name.
    let mut conflicts = std::mem::take(&mut p.varying);
    if !p.kept.is_empty() {
        let names: HashSet<&str> = p.kept.iter().map(|c| c.name.as_str()).collect();
        for t in &p.emitted {
            if t.kind == lexer::Kind::Ident && t.kept.is_none() && names.contains(&*t.text) {
                conflicts.insert(t.text.clone());
            }
        }
    }
    let unit = Preprocessed {
        tree,
        text: p.out,
        files: p.read,
        main: main_file,
        origins: p.origins,
        macros: p.defined,
        unexpanded: p.unexpanded,
        bridged: p.bridged,
        kept: p.kept,
        decided_without: p.decided_without,
        line_marks: p.line_marks,
    };
    Ok((unit, conflicts))
}

/// The tree of a translation unit's tokens.
/// A token a line mark gave a presumed position has it as `line`, and
/// `line_name` when a mark named its file.
fn token_tree(
    tokens: &[Token],
    presumed: &[(u32, u32, Option<Rc<str>>)],
    cplusplus: bool,
) -> Result<Tree, uast_core::TreeError> {
    let mut b = TreeBuilder::new();
    let text = |k: &str, v: &str| (k.to_string(), AttributeValue::Text(v.to_string()));
    let mut leaves = Vec::with_capacity(tokens.len());
    let mut presumed = presumed.iter().peekable();
    for (i, t) in tokens.iter().enumerate() {
        let mut attributes = vec![
            AttributeKey::SyntaxKind.text(syntax::NodeKind::Token(t.kind).name()),
            AttributeKey::Text.text(&*t.text),
            ("file".into(), AttributeValue::Integer(t.origin.file as i64)),
            ("at".into(), AttributeValue::Integer(t.origin.offset as i64)),
        ];
        if let Some(name) = &t.from {
            attributes.push(text("macro", name));
        }
        if let Some((_, line, name)) = presumed.next_if(|(at, _, _)| *at as usize == i) {
            attributes.push(("line".into(), AttributeValue::Integer(i64::from(*line))));
            if let Some(name) = name {
                attributes.push(text("line_name", name));
            }
        }
        leaves.push(b.push_leaf(NodeType::TOKEN, Span::EMPTY, attributes)?);
    }
    let body = b.push(
        NodeType::GROUP,
        Span::EMPTY,
        vec![AttributeKey::SyntaxKind.text("token_sequence")],
        &leaves,
    )?;
    let language = if cplusplus { "code:c++" } else { "code:c" };
    let root = b.push(
        NodeType::ROOT,
        Span::EMPTY,
        vec![AttributeKey::Language.text(language)],
        &[body],
    )?;
    b.finish(root)
}

#[cfg(test)]
mod tests;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
