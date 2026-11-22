use std::collections::HashMap;
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Implementation, Literal, Program,
    Signedness, Statement, TypeDefinition, TypeId, ValueType,
};

/// How far above the address of a value the number of the implementation
/// it was borrowed as is kept in a reference to an interface: above every
/// bit an address has, so that no address reaches into it.
pub(crate) const ABOVE: u32 = 64;

/// What a reference to an interface holds for a value borrowed as the
/// implementation at `index` among the program's, added to its address:
/// one more than `index`, above the address. None where the evaluator's
/// integers have no room for it, which is from the implementation
/// numbered 2^63 on: more than a program states, since a list of that
/// many is longer than any that fits in memory.
pub(crate) fn mark(index: usize) -> Option<i128> {
    let number = i64::try_from(index).ok()?.checked_add(1)?;
    Some(i128::from(number) << ABOVE)
}

/// A reference to an interface as the number it is: its address and,
/// above it, which implementation.
const WORD: ValueType = ValueType::Fixed {
    bits: 128,
    signedness: Signedness::Unsigned,
};

fn e(kind: K) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn word(value: u128) -> Expression {
    e(K::Literal(Literal::Fixed {
        value: value.to_string(),
        bits: 128,
        signedness: Signedness::Unsigned,
    }))
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    e(K::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn convert(to: ValueType, value: Expression) -> Expression {
    e(K::Convert {
        to,
        value: Box::new(value),
    })
}

/// Writes out each method of the program's interfaces as a function of
/// the name it is called by: it calls the function that implements the
/// method for the record the receiver was borrowed from, which the
/// receiver holds above the address of the value
/// ([`mark`]), on that address.
pub(crate) fn run(program: &mut Program) {
    let mut made = vec![];
    // The implementations of each interface, with where each is among
    // the program's: read once for every method.
    let mut implemented: HashMap<TypeId, Vec<(usize, &Implementation)>> = HashMap::new();
    for (index, implementation) in program.implementations.iter().enumerate() {
        implemented
            .entry(implementation.interface)
            .or_default()
            .push((index, implementation));
    }
    for (id, definition) in program.types.iter().enumerate() {
        let TypeDefinition::Interface { methods, span, .. } = definition else {
            continue;
        };
        for (at, method) in methods.iter().enumerate() {
            let Some((receiver, rest)) = method.parameters.split_first() else {
                continue;
            };
            let held = || e(K::Name(receiver.name.clone()));
            // Names of its own, which no parameter has.
            let mut which = String::from("$which");
            let mut value = String::from("$value");
            while method.parameters.iter().any(|p| p.name == which) {
                which.push('_');
            }
            while method.parameters.iter().any(|p| p.name == value) {
                value.push('_');
            }
            let mut body = vec![
                Statement::Let {
                    name: which.clone(),
                    value_type: Some(WORD),
                    value: binary(BinaryOp::ShiftRight, held(), word(u128::from(ABOVE))),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: value.clone(),
                    value_type: Some(ValueType::Pointer),
                    value: convert(
                        ValueType::Pointer,
                        binary(BinaryOp::BitAnd, held(), word((1 << ABOVE) - 1)),
                    ),
                    span: Span::EMPTY,
                },
            ];
            let of = implemented.get(&TypeId(id as u32));
            for &(index, implementation) in of.into_iter().flatten() {
                let Some(function) = implementation.functions.get(at) else {
                    continue;
                };
                let mut arguments = vec![e(K::Name(value.clone()))];
                arguments.extend(rest.iter().map(|p| e(K::Name(p.name.clone()))));
                let call = e(K::Call {
                    function: function.clone(),
                    arguments,
                });
                let then_body = if method.return_type == ValueType::Unit {
                    vec![
                        Statement::Evaluate { value: call },
                        Statement::Return {
                            value: e(K::Literal(Literal::Unit)),
                        },
                    ]
                } else {
                    vec![Statement::Return { value: call }]
                };
                body.push(Statement::If {
                    condition: binary(
                        BinaryOp::Equal,
                        e(K::Name(which.clone())),
                        // A number no reference holds where `mark`
                        // gives none.
                        word(index as u128 + 1),
                    ),
                    then_body,
                    else_body: vec![],
                });
            }
            // A receiver that was borrowed from nothing reaches nothing:
            // reading through it stops the program.
            body.push(Statement::Evaluate {
                value: e(K::Load {
                    value_type: ValueType::Fixed {
                        bits: 8,
                        signedness: Signedness::Unsigned,
                    },
                    address: Box::new(convert(ValueType::Pointer, word(0))),
                    order: None,
                }),
            });
            body.push(Statement::Return {
                value: if method.return_type == ValueType::Unit {
                    e(K::Literal(Literal::Unit))
                } else {
                    e(K::Zero(method.return_type))
                },
            });
            let mut parameters = method.parameters.clone();
            // The receiver is read as the number it is.
            parameters[0].value_type = WORD;
            made.push(Function {
                name: method.function.clone(),
                parameters,
                return_type: method.return_type,
                body,
                span: *span,
            });
        }
    }
    program.functions.extend(made);
}
