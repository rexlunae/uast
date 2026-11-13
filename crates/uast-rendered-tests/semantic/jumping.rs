//! A program that asks for what the evaluator does not do: a jump.

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Literal, Program, Statement};

/// As a language with jumps would spell it:
///
/// ```text
/// print("before")
/// goto later
/// print("skipped")
/// later:
/// print("after")
/// ```
pub fn program() -> Program {
    let print = |text: &str| Statement::Print {
        values: vec![Expression::new(
            K::Literal(Literal::String(text.into())),
            Span::EMPTY,
        )],
    };
    Program {
        body: vec![
            print("before"),
            Statement::Goto {
                label: "later".into(),
            },
            print("skipped"),
            Statement::Label {
                name: "later".into(),
            },
            print("after"),
        ],
        ..Program::default()
    }
}
