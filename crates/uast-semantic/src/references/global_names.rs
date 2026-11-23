use crate::{Program, ValueType};
use std::collections::HashMap;

/// The types of the names a function may use that the program binds, not
/// the function: what a call of each function gives, and what each
/// global holds. Read from the program once and shared by the facts of
/// each function, so that each name is found without a walk of the
/// program's functions, declarations and globals.
#[derive(Debug, Default)]
pub(crate) struct GlobalNames {
    /// What a call of each name gives: the first function of the name,
    /// or else the first declaration of it.
    calls: HashMap<String, ValueType>,
    /// What each name holds that no function binds: the first global of
    /// the name, or else the first declaration of it that is not a
    /// function.
    held: HashMap<String, ValueType>,
}

impl GlobalNames {
    pub(crate) fn new(program: &Program) -> Self {
        let mut calls = HashMap::new();
        for f in &program.functions {
            calls.entry(f.name.clone()).or_insert(f.return_type);
        }
        let mut held = HashMap::new();
        for g in &program.globals {
            held.entry(g.name.clone()).or_insert(g.value_type);
        }
        for d in &program.declarations {
            calls.entry(d.name.clone()).or_insert(d.return_type);
            if !d.kind.is_function() {
                held.entry(d.name.clone()).or_insert(d.return_type);
            }
        }
        Self { calls, held }
    }

    /// What a call of `function` gives.
    pub(crate) fn call(&self, function: &str) -> Option<ValueType> {
        self.calls.get(function).copied()
    }

    /// What the name `name` holds where no function binds it.
    pub(crate) fn held(&self, name: &str) -> Option<ValueType> {
        self.held.get(name).copied()
    }
}
