use super::{Abi, ControlFlowGraph, LiftedProgram, TranslationError, Translator};
use crate::Program;
use uast_core::Tree;

/// A lifted program as a semantic [`Program`] (plan step L5b): one checked
/// [`Function`](crate::Function) for each function of its control-flow graph, and a
/// [`Declaration`](crate::Declaration) for each function it calls but does not hold.
///
/// Each labelled object in the program's data sections (`.data`, `.rodata`, `.bss`,
/// `.comm`) is a global: one value, or an array of values as wide as its directives
/// wrote them (bytes for a big-endian program). An operand naming one (`sym`,
/// `sym(%rip)`, `%hi(sym)` and `%lo(sym)`, `:lo12:sym`, `:lower16:sym`) is the
/// global's `Address` as a number, or the part of it the operator names, so loads
/// and stores through it reach the global.
///
/// Each register is a variable of type `Fixed`, unsigned, as wide as the widest slice
/// the program names, and each flag a one-bit variable; registers a function does
/// not take as parameters start at zero. Every function takes the stack pointer
/// first, then the argument registers [`DataFlow`](super::DataFlow) found it reads,
/// and returns the result register when it has a result. Memory, the stack among it,
/// is reached by `Load` and `Store`, so a stack argument is read where the caller
/// stored it. A call passes its callee the stack pointer the callee would see on
/// entry: below the return address a call pushes on x86, where the callee looks
/// for its stack arguments.
///
/// An instruction becomes one assignment per transfer, its guard an `If` around them;
/// the regions of its function's [`Structure`](super::Structure) become `If`, labelled
/// `While true`, `Break`, `Continue`, `Goto` and `Label` statements. A halt becomes a
/// failed `Assert`. The statements are as literal as the transfers;
/// [`Program::simplify`](crate::Program::simplify) folds them into fewer, larger
/// expressions.
pub struct MachineTranslation;

impl MachineTranslation {
    /// `lifted`, whose control-flow graph is `graph`, read from `tree` whose spans
    /// index `source`, under the calling convention `abi`.
    pub fn program(
        tree: &Tree,
        source: &[u8],
        lifted: &LiftedProgram,
        graph: &ControlFlowGraph,
        abi: Abi,
    ) -> Result<Program, TranslationError> {
        let mut translator = Translator::new(tree, source, lifted, graph, abi);
        let functions = (0..graph.functions.len())
            .map(|index| translator.function(index))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Program {
            functions,
            body: Vec::new(),
            declarations: translator.declarations.into_values().collect(),
            types: translator.data.types,
            globals: translator.data.globals,
            ..Program::default()
        })
    }

    /// Each function of `lifted` on its own, so one that cannot be translated does
    /// not keep the others back: it is declared instead, with the signature its
    /// callers use.
    pub fn functions(
        tree: &Tree,
        source: &[u8],
        lifted: &LiftedProgram,
        graph: &ControlFlowGraph,
        abi: Abi,
    ) -> (Program, Vec<(usize, TranslationError)>) {
        let mut translator = Translator::new(tree, source, lifted, graph, abi);
        let mut functions = Vec::new();
        let mut failed = Vec::new();
        for index in 0..graph.functions.len() {
            match translator.function(index) {
                Ok(function) => functions.push(function),
                Err(error) => failed.push((index, error)),
            }
        }
        // A function that failed is declared, so the calls to it still check.
        for (index, _) in &failed {
            let declaration = translator.declaration(*index);
            translator
                .declarations
                .entry(declaration.name.clone())
                .or_insert(declaration);
        }
        let program = Program {
            functions,
            body: Vec::new(),
            declarations: translator.declarations.into_values().collect(),
            types: translator.data.types,
            globals: translator.data.globals,
            ..Program::default()
        };
        (program, failed)
    }
}
