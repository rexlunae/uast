//! What a YAML loader written in Python asks of the interpreter, beyond
//! `copyreg`: Chromium's policy templates step loads its definitions with
//! the pyyaml in its tree.

mod common;
use common::run;

/// A generator is an instance of `types.GeneratorType` (a loader tells a
/// constructor that fills its value in later from one that returns it),
/// `inspect.isgenerator` knows one, and `codecs` has the functions that
/// decode a chunk at a time, a character cut off at the end waiting for
/// the next chunk. The expected output is what CPython 3.13 prints for
/// the same program.
#[test]
fn generators_have_their_type_and_codecs_decodes_by_chunks() {
    let out = run(include_str!("yaml_idioms/loader_idioms.py"));
    let expected = include_str!("yaml_idioms/loader_idioms.out");
    for (line, (ours, cpython)) in out.lines().zip(expected.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(out.lines().count(), expected.lines().count());
}
