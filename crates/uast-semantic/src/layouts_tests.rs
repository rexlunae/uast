//! [`Layouts`] where a program is checked: how many records are laid
//! out, counted.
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
/// records it holds: with 1000 and with 4000 records, as many records
/// are laid out as there are, where the check laid out each record on
/// its own, and so every record after it again.
#[test]
fn a_chain_of_nested_records_is_laid_out_once_for_each_record_where_it_is_checked() {
    for count in [1000, 4000] {
        let program = nested(count);
        let before = Layouts::misses();
        program.check().expect("checks");
        assert_eq!(Layouts::misses() - before, count, "{count}");
    }
}
