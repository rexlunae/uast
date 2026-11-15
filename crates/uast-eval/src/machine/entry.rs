//! Running a program whose entry is a C-style `main`.

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Program, Statement};

use super::PREFIX;
use super::operation::Operation;
use crate::{ErrorKind, Exception, Interpreter, Value};

/// The name the entry's result is bound to.
const RESULT: &str = "$main.result";

impl Interpreter {
    /// Runs `program` and then its function `entry` as a C `main`: given
    /// `argc` and `argv` made from `arguments` (the program's name first)
    /// when it takes two parameters, nothing when it takes none. Gives the
    /// status it returns, or the one it passes to `exit`.
    pub fn run_main(
        &mut self,
        mut program: Program,
        entry: &str,
        arguments: &[Vec<u8>],
    ) -> Result<i128, Exception> {
        let takes = program
            .functions
            .iter()
            .find(|f| f.name == entry)
            .map(|f| f.parameters.len());
        let given = match takes {
            Some(0) => vec![],
            Some(2) => vec![
                machine(Operation::ArgumentCount),
                machine(Operation::ArgumentVector),
            ],
            Some(n) => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("`{entry}` takes {n} parameters, not none or `argc` and `argv`"),
                ));
            }
            None => {
                return Err(self.error(ErrorKind::Name, &format!("no function `{entry}`")));
            }
        };
        program.body.push(Statement::Let {
            name: RESULT.into(),
            value_type: None,
            value: Expression::new(
                K::Call {
                    function: entry.into(),
                    arguments: given,
                },
                Span::EMPTY,
            ),
            span: Span::EMPTY,
        });
        self.memory.arguments = arguments.to_vec();
        // A run before this one made `argv` from its own arguments.
        self.memory.argv = None;
        match self.run(program) {
            Ok(Value::Map(m)) => match m.borrow().get_str(RESULT) {
                Some(Value::Int(n)) => Ok(n),
                // A `void` entry, or one that returns nothing, succeeds.
                _ => Ok(0),
            },
            Ok(_) => Ok(0),
            Err(e) if matches!(e.kind, Some(ErrorKind::Exit | ErrorKind::Ended)) => match e.value {
                Value::Int(n) => Ok(n),
                _ => Err(e),
            },
            Err(e) => Err(e),
        }
    }
}

fn machine(operation: Operation) -> Expression {
    Expression::new(
        K::Call {
            function: format!("{PREFIX}{}", operation.name()),
            arguments: vec![],
        },
        Span::EMPTY,
    )
}
