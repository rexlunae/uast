//! [`Layouts`] where a program is checked: how many types its walks
//! look at, counted.
use crate::layouts::Layouts;
use crate::{Field, Program, Signedness, TypeDefinition, TypeId, ValueType};
use uast_core::Span;

/// A program of `count` records, each of an `i32` and the next record,
/// the last of an `i32` alone.
fn nested(count: usize) -> Program {
    let i32 = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    let field = |name: &str, value_type: ValueType| Field {
        name: name.into(),
        value_type,
    };
    Program {
        types: (0..count)
            .map(|i| TypeDefinition::Record {
                name: format!("r{i}"),
                fields: if i + 1 < count {
                    vec![
                        field("n", i32),
                        field("next", ValueType::Aggregate(TypeId(i as u32 + 1))),
                    ]
                } else {
                    vec![field("n", i32)]
                },
                overlapping: false,
                span: Span::EMPTY,
            })
            .collect(),
        ..Program::default()
    }
}

/// Each record of a chain of records, each holding the next, is laid out
/// once where the program is checked, from the layouts kept of the
/// records it holds, and each type is looked at a number of times of its
/// own: with 1000 and with 4000 records, each record is asked for once,
/// and the walk from the first looks at each field and, once it is laid
/// out, at each record held again, four times as many types as there
/// are records less two, where a check that laid out each record on its
/// own, or looked again into a record laid out where it is asked for,
/// looked at every record after it again: 1,500,500 and 1,001,999 of
/// the 1000.
#[test]
fn a_chain_of_nested_records_is_laid_out_looking_at_each_type_a_few_times_where_it_is_checked() {
    for (count, looked) in [(1000, 3998), (4000, 15998)] {
        let program = nested(count);
        let before = Layouts::visits();
        program.check().expect("checks");
        assert_eq!(Layouts::visits() - before, looked, "{count}");
    }
}

/// The layouts a reader keeps answer for the program they hold: of two
/// programs whose type 0 differs, each gives its own, where one cache
/// given each program on each question gave the first's for the second,
/// a record of 4 bytes for one of 16.
#[test]
fn a_cache_of_layouts_answers_for_its_own_program() {
    let small = nested(1);
    let mut large = nested(1);
    large.types[0] = TypeDefinition::Record {
        name: "r0".into(),
        fields: vec![
            Field {
                name: "a".into(),
                value_type: ValueType::Fixed {
                    bits: 64,
                    signedness: Signedness::Signed,
                },
            },
            Field {
                name: "b".into(),
                value_type: ValueType::Fixed {
                    bits: 64,
                    signedness: Signedness::Signed,
                },
            },
        ],
        overlapping: false,
        span: Span::EMPTY,
    };
    let record = ValueType::Aggregate(TypeId(0));
    let mut of_small = crate::ProgramLayouts::new(&small);
    assert_eq!(of_small.layout(record).map(|l| l.size), Some(4));
    let mut of_large = crate::ProgramLayouts::new(&large);
    assert_eq!(of_large.layout(record).map(|l| l.size), Some(16));
    assert_eq!(of_small.layout(record).map(|l| l.size), Some(4));
    assert!(std::ptr::eq(of_large.program(), &large));
}
