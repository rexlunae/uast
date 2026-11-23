//! [`Offsets`] on records nested in records: what it finds is what the
//! program's own layouts give, a field found by its name lays nothing
//! out, and each record of a chain of nested records is laid out once.
use super::Offsets;
use crate::{Field, Program, Signedness, TypeDefinition, TypeId, ValueType};
use uast_core::Span;

const I32: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};
const I8: ValueType = ValueType::Fixed {
    bits: 8,
    signedness: Signedness::Signed,
};

fn record(name: &str, fields: &[(&str, ValueType)], overlapping: bool) -> TypeDefinition {
    TypeDefinition::Record {
        name: name.into(),
        fields: fields
            .iter()
            .map(|(name, value_type)| Field {
                name: (*name).into(),
                value_type: *value_type,
            })
            .collect(),
        overlapping,
        span: Span::EMPTY,
    }
}

/// `count` records, each but the last holding the next after a byte and
/// a number, and the last a number alone: the first holds every other,
/// each nested in the one before.
fn chain(count: usize) -> Program {
    let mut types = Vec::with_capacity(count);
    for i in 0..count {
        let name = format!("r{i}");
        types.push(if i + 1 < count {
            let next = ValueType::Aggregate(TypeId(i as u32 + 1));
            record(&name, &[("c", I8), ("n", I32), ("next", next)], false)
        } else {
            record(&name, &[("n", I32)], false)
        });
    }
    Program {
        types,
        ..Program::default()
    }
}

/// The size of each record and array, and where each field of each
/// record starts, are those the program's own layouts give, and those C
/// gives: for records nested in records and in arrays, ones whose fields
/// overlap, ones that hold themselves through an array, which have none,
/// and ones with a field that has none.
#[test]
fn the_records_laid_out_from_their_fields_are_as_the_program_lays_them_out() {
    let at = |i: u32| ValueType::Aggregate(TypeId(i));
    let mut program = chain(5);
    program.types.extend([
        // 5: two of the first.
        TypeDefinition::Array {
            element: at(0),
            length: 2,
        },
        // 6: a byte, then two of the first, then the second.
        record("pair", &[("c", I8), ("two", at(5)), ("one", at(1))], false),
        // 7: the second or a byte, overlapping.
        record("either", &[("r", at(1)), ("c", I8)], true),
        // 8 and 9: each holds the other, through an array.
        record("me", &[("n", I32), ("us", at(9))], false),
        TypeDefinition::Array {
            element: at(8),
            length: 1,
        },
        // 10: a number, then a text, which has no layout.
        record("named", &[("n", I32), ("s", ValueType::String)], false),
        // 11: a byte, then the overlapping one, then the pair.
        record("all", &[("c", I8), ("e", at(7)), ("p", at(6))], false),
    ]);
    // The chain's from the last in, each four bytes, a byte and its
    // padding before the next; two of the first; a byte and its padding,
    // those two, and the second; the second, overlapping a byte; and a
    // byte and its padding, that one and the pair.
    let sizes = [
        Some(36),
        Some(28),
        Some(20),
        Some(12),
        Some(4),
        Some(72),
        Some(104),
        Some(28),
        None,
        None,
        None,
        Some(136),
    ];
    for (i, size) in sizes.into_iter().enumerate() {
        let laid = program.layout(at(i as u32));
        assert_eq!(laid.map(|layout| layout.size), size, "{i}");
        assert_eq!(laid.map(|layout| layout.align), size.map(|_| 4), "{i}");
    }
    // Asked from the outermost in, and from the innermost out.
    for order in [(0..12).collect::<Vec<u32>>(), (0..12).rev().collect()] {
        let offsets = Offsets::default();
        for &i in &order {
            assert_eq!(
                offsets.size(&program, at(i)),
                program.layout(at(i)).map(|layout| layout.size),
                "{i}"
            );
            if let TypeDefinition::Record { fields, .. } = &program.types[i as usize] {
                for field in fields {
                    assert_eq!(
                        offsets.field_named(&program, TypeId(i), &field.name),
                        program.field_offset(TypeId(i), &field.name),
                        "{i} {}",
                        field.name
                    );
                    assert_eq!(
                        offsets.field_type(&program, TypeId(i), &field.name),
                        Some(field.value_type),
                        "{i} {}",
                        field.name
                    );
                }
            }
        }
    }
}

/// The type of a field found by its name lays out no record: not the
/// one it is a field of, nor any that record holds, however many those
/// hold in turn.
#[test]
fn a_field_found_by_its_name_lays_out_no_record() {
    let program = chain(1000);
    let offsets = Offsets::default();
    for i in 0..1000 {
        assert_eq!(offsets.field_type(&program, TypeId(i), "n"), Some(I32));
    }
    assert_eq!(offsets.field_type(&program, TypeId(0), "none"), None);
    assert_eq!(offsets.laid_out(), 0);
}

/// Each record of a chain of nested records, each holding the next, is
/// laid out once, from the layouts found of the fields it holds, where
/// each record reached laid out every record after it again to find
/// where its last field ends. So with 500 and with 2000 records, where
/// each field of each starts, and which holds its fifth byte, is found
/// for four times as many in less than eight times as long, where
/// laying out every record after each again took fourteen. Each size is
/// timed as the least of three runs, the two sizes in turn.
#[test]
fn each_record_of_a_chain_of_nested_records_is_laid_out_once() {
    let reaching = |program: &Program, count: usize| {
        let offsets = Offsets::default();
        let started = std::time::Instant::now();
        for i in 0..count as u32 {
            for name in ["c", "n", "next"] {
                std::hint::black_box(offsets.field_named(program, TypeId(i), name));
            }
            std::hint::black_box(offsets.field_at(program, TypeId(i), 4));
        }
        let took = started.elapsed();
        assert_eq!(offsets.laid_out(), 2 * count - 1, "{count}");
        took
    };
    let (few, many) = (chain(500), chain(2000));
    let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
    for _ in 0..3 {
        least_few = least_few.min(reaching(&few, 500));
        least_many = least_many.min(reaching(&many, 2000));
    }
    assert!(
        least_many < least_few * 8,
        "2000 records took {least_many:?}, 500 {least_few:?}"
    );
}
