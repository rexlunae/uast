//! Deeply nested expressions are lowered without a depth cap. Each conversion
//! recurses through the lowering's expression walker, which runs on more stack
//! when little is left rather than overflowing a test thread's stack.
use std::collections::HashSet;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, Parameter, Program, Signedness, Statement, ValueType,
};

const U128: ValueType = ValueType::Fixed {
    bits: 128,
    signedness: Signedness::Unsigned,
};
const U32X4: ValueType = ValueType::Vector {
    lanes: 4,
    bits: 32,
    signedness: Signedness::Unsigned,
};

fn convert(to: ValueType, value: Expression) -> Expression {
    Expression::new(
        K::Convert {
            to,
            value: Box::new(value),
        },
        Span::EMPTY,
    )
}

/// `a as u32x4 as u128 as u32x4 ...`, `pairs` times over.
fn deep_expression(pairs: usize) -> Expression {
    let mut value = convert(U32X4, Expression::new(K::Name("a".into()), Span::EMPTY));
    for _ in 0..pairs {
        value = convert(U32X4, convert(U128, value));
    }
    value
}

#[test]
fn deeply_nested_expressions_lower_without_overflowing() {
    let program = Program {
        functions: vec![Function {
            name: "deep".into(),
            parameters: vec![Parameter::new("a", U128, Span::EMPTY)],
            return_type: U128,
            body: vec![Statement::Return {
                // 66 nested conversions, deeper than the 40 the vector test
                // needs, and far past what one default test stack can hold.
                value: convert(U128, deep_expression(32)),
            }],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program.check().expect("checks");
    let exported: HashSet<String> = program.functions.iter().map(|f| f.name.clone()).collect();
    let tree = uast_rustgen::compile_program(&program, &exported, None, "deep_expressions")
        .expect("compiles");
    let files = uast_rustgen::render_crate(&tree).expect("renders");
    assert!(files.iter().any(|(path, _)| path == "src/lib.rs"));
}
