//! [`Reached`] is found only where it is asked.
use super::Reached;
use crate::{
    Expression, ExpressionKind as K, Field, Function, Literal, Parameter, Program, Signedness,
    Statement, TypeDefinition, TypeId, ValueType,
};
use uast_core::{ByteOrder, Span};

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

/// A record of one number and a function that stores one through a
/// pointer stated to reach the record: exported, called from outside the
/// program, where `exported`.
fn store(exported: bool) -> Program {
    let mut program = Program {
        types: vec![TypeDefinition::Record {
            name: "r".into(),
            fields: vec![Field {
                name: "x".into(),
                value_type: I32,
            }],
            overlapping: false,
            span: Span::EMPTY,
        }],
        functions: vec![Function {
            name: "fill".into(),
            parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Unit,
            body: vec![Statement::Store {
                address: e(K::Name("p".into())),
                value: e(K::Literal(Literal::Fixed {
                    value: "7".into(),
                    bits: 32,
                    signedness: Signedness::Signed,
                })),
                order: Some(ByteOrder::Little),
            }],
            span: Span::EMPTY,
        }],
        ..Program::default()
    };
    program
        .claims
        .targets
        .insert("fill".into(), vec![Some(ValueType::Aggregate(TypeId(0)))]);
    if exported {
        program.claims.exported.insert("fill".into());
    }
    program.check().expect("checks");
    program
}

/// What the calls of each function reach by addresses they did not get
/// from their parameters is found only where an exported function keeps
/// a reference, the one thing that asks it: not at all for a program
/// that exports none, where it was found for every inference; and the
/// parameter is a reference either way.
#[test]
fn what_calls_reach_is_found_only_for_an_exported_function_with_a_reference() {
    for (exported, walks) in [(false, 0), (true, 1)] {
        let mut program = store(exported);
        let before = Reached::walks();
        let fallbacks = program.infer_references();
        assert_eq!(Reached::walks() - before, walks, "{exported}");
        assert_eq!(fallbacks, vec![], "{exported}");
        assert!(
            matches!(
                program.functions[0].parameters[0].value_type,
                ValueType::Reference(_)
            ),
            "{exported}: {:?}",
            program.functions[0].parameters
        );
    }
}
