//! [`Accesses`] on programs of many records, each reached through a
//! pointer.
use super::Accesses;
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

/// `count` records, each of one number, and `count` functions, each
/// storing a number through a pointer stated to reach a record of its
/// own.
fn stores(count: usize) -> Program {
    let mut program = Program {
        types: (0..count)
            .map(|at| TypeDefinition::Record {
                name: format!("r{at}"),
                fields: vec![Field {
                    name: "x".into(),
                    value_type: I32,
                }],
                overlapping: false,
                span: Span::EMPTY,
            })
            .collect(),
        functions: (0..count)
            .map(|at| Function {
                name: format!("fill{at}"),
                parameters: vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
                return_type: ValueType::Unit,
                body: vec![Statement::Store {
                    address: e(K::Name("p".into())),
                    value: e(K::Literal(Literal::Fixed {
                        value: at.to_string(),
                        bits: 32,
                        signedness: Signedness::Signed,
                    })),
                    order: Some(ByteOrder::Little),
                }],
                span: Span::EMPTY,
            })
            .collect(),
        ..Program::default()
    };
    for at in 0..count {
        program.claims.targets.insert(
            format!("fill{at}"),
            vec![Some(ValueType::Aggregate(TypeId(at as u32)))],
        );
    }
    program.check().expect("checks");
    program
}

/// The access each of many parameters becomes is found among the
/// program's types by what it is, the types read in once as they grow,
/// so that a program of 250 or 1000 records, each reached through a
/// parameter of its own, has each record and each access read in once,
/// 500 and 2000 types, where each access scanned every type before it,
/// 93,625 and 1,499,500.
#[test]
fn the_accesses_of_many_records_are_made_looking_at_each_type_once() {
    for count in [250, 1000] {
        let mut program = stores(count);
        let before = Accesses::looked();
        let fallbacks = program.infer_references();
        let looked = Accesses::looked() - before;
        assert_eq!(fallbacks, vec![], "{count}");
        for function in &program.functions {
            assert!(
                matches!(function.parameters[0].value_type, ValueType::Reference(_)),
                "{count}: {:?}",
                function.parameters
            );
        }
        program.check().expect("checks with references");
        assert_eq!(looked, 2 * count, "{count}");
    }
}
