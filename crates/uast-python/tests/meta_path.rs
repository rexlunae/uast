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
