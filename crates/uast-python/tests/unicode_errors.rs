//! Unicode errors with their parts (the codec, the text or bytes, where
//! the trouble starts and ends, why), the error handlers `codecs` names
//! (html5lib imports `xmlcharrefreplace_errors` and registers its own),
//! and `unicodedata.name`. The expected output of each is what CPython
//! 3.13 prints.

mod common;
use common::run;

fn same(ours: &str, cpython: &str) {
    for (line, (ours, cpython)) in ours.lines().zip(cpython.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(ours.lines().count(), cpython.lines().count());
}

#[test]
fn a_unicode_error_holds_and_says_its_parts() {
    same(
        &run(include_str!("unicode_errors/parts.py")),
        include_str!("unicode_errors/parts.out"),
    );
}

#[test]
fn codecs_names_its_error_handlers() {
    same(
        &run(include_str!("unicode_errors/handlers.py")),
        include_str!("unicode_errors/handlers.out"),
    );
}

#[test]
fn a_character_is_found_by_its_name() {
    same(
        &run(include_str!("unicode_errors/names.py")),
        include_str!("unicode_errors/names.out"),
    );
}
