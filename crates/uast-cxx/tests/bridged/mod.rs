//! The host a C++ program runs with when Rust defines functions for its
//! cxx bridges, and running such a program.

use std::collections::HashMap;
use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind, Statement};

/// A host whose globals are the functions Rust defines for the program's
/// bridges.
struct Bridged {
    globals: HashMap<String, uast_eval::Value>,
}

impl uast_eval::Host for Bridged {
    fn global(&mut self, name: &str) -> Option<uast_eval::Value> {
        self.globals.get(name).cloned()
    }
}

/// What `main` of `unit` gives, its calls across bridges into Rust run in
/// the Rust interpreter. A bridge's file listed in `crates` (file, crate
/// root, module path) is that module of that crate; any other is the root
/// of its own.
pub fn run(
    unit: uast_cxx::Unit,
    files: &[(&str, &str)],
    crates: &[(&str, &str, &[&str])],
) -> Result<i128, String> {
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").map_err(|e| e.to_string())?;
    let mut program = lowered.program;
    program
        .check()
        .map_err(|e| format!("does not check: {e:?}"))?;
    let texts: HashMap<String, String> = files
        .iter()
        .map(|(p, s)| (p.to_string(), s.to_string()))
        .collect();
    let globals = uast_rust::bridged_functions(
        &program,
        &mut |file| {
            let (root, module) = match crates.iter().find(|(f, _, _)| *f == file) {
                Some((_, root, module)) => (*root, module.iter().map(|m| m.to_string()).collect()),
                None => (file, vec![]),
            };
            // A crate's root not among `files` is read from disk, with
            // the module files beside it.
            let text = texts
                .get(root)
                .cloned()
                .or_else(|| std::fs::read_to_string(root).ok());
            text.map(|text| uast_rust::BridgeCrate {
                root: uast_rust::SourceFile {
                    path: root.to_string(),
                    text,
                    owns_directory: true,
                },
                module,
                dependencies: vec![],
            })
        },
        Rc::new(uast_rust::RustHost::default),
    )
    .map_err(|e| e.to_string())?;
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(Bridged { globals });
    let module = interpreter.run(program).map_err(|e| match &e.value {
        uast_eval::Value::Str(s) => format!("runs: {s}"),
        other => format!("runs: {other:?}"),
    })?;
    let uast_eval::Value::Map(map) = module else {
        return Err("not a module".into());
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Ok(n),
        other => Err(format!("main gave {other:?}")),
    }
}
