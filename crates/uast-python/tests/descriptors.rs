//! A function read through an object it is not stored on: its own
//! `__get__`, as a dispatcher that holds functions calls it (html5lib's
//! `MethodDispatcher`); and string escapes this interpreter's text cannot
//! hold.

mod common;
use common::run;

fn same(ours: &str, cpython: &str) {
    for (line, (ours, cpython)) in ours.lines().zip(cpython.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(ours.lines().count(), cpython.lines().count());
}

/// The expected output is what CPython 3.13 prints.
#[test]
fn a_function_binds_through_its_get() {
    same(
        &run(include_str!("descriptors/dispatch.py")),
        include_str!("descriptors/dispatch.out"),
    );
}

/// A lone surrogate is refused where CPython holds it, so the first line
/// differs from CPython's on purpose; the rest is what CPython 3.13
/// prints.
#[test]
fn a_lone_surrogate_escape_is_refused_and_bad_escapes_are_errors() {
    let ours = run(include_str!("descriptors/surrogates.py"));
    let (first, rest) = ours.split_once('\n').expect("more than one line");
    assert_eq!(first, "no lone surrogates SyntaxError");
    same(rest, include_str!("descriptors/surrogates.out"));
}
