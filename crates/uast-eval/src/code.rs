use std::collections::HashMap;
use uast_semantic::Program;

/// A program being run, with its functions found by name.
pub struct Code {
    pub program: Program,
    functions: HashMap<String, usize>,
}

impl Code {
    pub fn new(program: Program) -> Self {
        let functions = program
            .functions
            .iter()
            .enumerate()
            .map(|(i, f)| (f.name.clone(), i))
            .collect();
        Self { program, functions }
    }

    pub fn function(&self, name: &str) -> Option<usize> {
        self.functions.get(name).copied()
    }
}
