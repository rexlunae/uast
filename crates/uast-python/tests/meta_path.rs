//! The finders a program puts in `sys.meta_path`, and what a library that
//! serves lazily made modules through one asks of the interpreter when it
//! is imported: catapult's tracing step imports the `six` in its tree,
//! which ends by adding its importer to `sys.meta_path`.

mod common;
use common::{run, run_with};

fn same(ours: &str, cpython: &str) {
    for (line, (ours, cpython)) in ours.lines().zip(cpython.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(ours.lines().count(), cpython.lines().count());
}

/// `sys.meta_path` starts with CPython's three finders; a finder the
/// program adds is asked in its place (ahead of them before the
/// interpreter's own search, after them when that found nothing) and its
/// loader makes and runs the module. `moved.py` serves its submodules
/// that way. The expected output is what CPython 3.13 prints for the same
/// files.
#[test]
fn a_programs_finders_are_asked_in_their_place() {
    let out = run_with(
        include_str!("meta_path/main.py"),
        &[
            ("moved.py", include_str!("meta_path/moved.py")),
            ("queue_like.py", include_str!("meta_path/queue_like.py")),
        ],
        &[],
    )
    .unwrap();
    same(&out, include_str!("meta_path/main.out"));
}

/// What such a library does besides: `types.resolve_bases`, a class made
/// by calling a metaclass (whose `__init__` then runs on it), a
/// metaclass's `__new__` that has another metaclass make the class,
/// `dir` of an object whose class has a `__dir__`, and Python's own types
/// printed as classes. The expected output is what CPython 3.13 prints.
#[test]
fn a_compatibility_librarys_idioms() {
    let out = run(include_str!("meta_path/idioms.py"));
    same(&out, include_str!("meta_path/idioms.out"));
}

/// A finder is asked exactly where it stands among CPython's three: one
/// just ahead of `PathFinder` is asked before a file on `sys.path` is
/// looked for, but after the built-in and frozen modules. With none of
/// the three in the list only the program's finders are asked, and a list
/// bound to `sys.meta_path` anew is the one walked. A load that fails
/// leaves nothing behind, and `sys.modules` is where an import looks
/// first: a module taken out of it is imported anew, one put there is the
/// module. The expected output is what CPython 3.13 prints.
#[test]
fn a_finder_is_asked_where_it_stands() {
    let out = run_with(
        include_str!("meta_path/places.py"),
        &[("widget.py", include_str!("meta_path/widget.py"))],
        &[],
    )
    .unwrap();
    same(&out, include_str!("meta_path/places.out"));
}

/// `types.resolve_bases` passes on a failure of the `__mro_entries__`
/// lookup that is no AttributeError; `dir` sorts what `__dir__` gives as
/// `sorted` does, and asks a class's metaclass for it; a package's spec
/// with no loader makes a namespace package. The expected output is what
/// CPython 3.13 prints.
#[test]
fn lookups_that_fail_and_names_that_are_not_text() {
    let out = run(include_str!("meta_path/places_idioms.py"));
    same(&out, include_str!("meta_path/places_idioms.out"));
}

/// A finder that has no module at all, put first before anything else is
/// imported, stands in the way of nothing: the modules the interpreter
/// needs in order to ask it are found, and are then the modules the
/// program imports. The expected output is what CPython 3.13 prints.
#[test]
fn a_finder_that_declines_everything_hides_nothing() {
    let out = run_with(
        include_str!("meta_path/declines.py"),
        &[("widget.py", include_str!("meta_path/widget.py"))],
        &[],
    )
    .unwrap();
    same(&out, include_str!("meta_path/declines.out"));
}

/// With no finder at all nothing new is imported, but what the language
/// does itself goes on working where the interpreter does it with helper
/// modules of its own: the two-argument `iter`, iteration by
/// `__getitem__`, `bytearray` and `memoryview`, each used here for the
/// first time. The expected output is what CPython 3.13 prints.
#[test]
fn no_finders_leave_the_language_working() {
    let out = run_with(
        include_str!("meta_path/restricted.py"),
        &[("widget.py", include_str!("meta_path/widget.py"))],
        &[],
    )
    .unwrap();
    same(&out, include_str!("meta_path/restricted.out"));
}
