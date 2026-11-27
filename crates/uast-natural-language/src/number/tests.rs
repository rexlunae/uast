use super::Number;
use crate::NumberFormat;

#[test]
fn a_number_crosses_languages_by_value() {
    let japanese = NumberFormat::ungrouped();
    let spanish = NumberFormat::spanish();
    let english = NumberFormat::english();
    let height = Number::parse("3775.56", &japanese).expect("a number");
    assert_eq!(height.write(&spanish), "3775,56");
    assert_eq!(height.write(&english), "3775.56");
    assert_eq!(height.fraction_digits, 2);
    assert_eq!(height.value.as_str(), "3775.56");
}

#[test]
fn a_grouped_source_is_grouped_in_the_target() {
    let english = NumberFormat::english();
    let spanish = NumberFormat::spanish();
    let height = Number::parse("3,776.24", &english).expect("a number");
    assert!(height.grouped);
    assert_eq!(height.write(&spanish), "3.776,24");
    // A number the Spanish wrote without grouping is written without it in
    // English too: the source did not group, and grouping is the source's
    // choice to make.
    let plain = Number::parse("3776,24", &spanish).expect("a number");
    assert!(!plain.grouped);
    assert_eq!(plain.write(&english), "3776.24");
}

#[test]
fn trailing_zeros_are_part_of_what_the_source_said() {
    let number = Number::plain("2.50").expect("a number");
    assert_eq!(number.fraction_digits, 2);
    assert_eq!(number.write(&NumberFormat::spanish()), "2,50");
}

#[test]
fn text_that_is_not_a_number_is_refused_so_it_is_left_alone() {
    assert!(Number::plain("m").is_err());
    assert!(Number::plain("3775.56").is_ok());
    // The plain format reads a grouped number by dropping its grouping.
    let grouped = Number::plain("3,775.56").expect("a number");
    assert_eq!(grouped.value.as_str(), "3775.56");
}
