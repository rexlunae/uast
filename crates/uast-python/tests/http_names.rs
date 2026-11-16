//! `http`, `http.client`, `urllib.response` and `urllib.error`: the names
//! a library asks of them when it is imported and when it tests what it
//! was handed (html5lib asks whether its input is an `HTTPResponse`).
//! No connection is made here.

mod common;
use common::run;

fn same(ours: &str, cpython: &str) {
    for (line, (ours, cpython)) in ours.lines().zip(cpython.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(ours.lines().count(), cpython.lines().count());
}

/// The status codes, methods, exceptions and classes, and the response
/// wrappers over a file. The expected output is what CPython 3.13 prints.
#[test]
fn the_names_and_classes_are_cpythons() {
    same(
        &run(include_str!("http_names/names.py")),
        include_str!("http_names/names.out"),
    );
}

/// A property of a metaclass is read from its classes with the class, as
/// `HTTPStatus.__members__` is; the class's own property of the same name
/// stays its objects'. The expected output is what CPython 3.13 prints.
#[test]
fn a_metaclasss_property_is_read_from_its_classes() {
    same(
        &run(include_str!("http_names/metaclass_property.py")),
        include_str!("http_names/metaclass_property.out"),
    );
}
