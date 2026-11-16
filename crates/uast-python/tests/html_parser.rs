//! `html.parser`, which is CPython's own module run here: every event it
//! gives for a page with the things pages have (scripts and styles whose
//! text is not markup, entities, comments, declarations, attributes
//! quoted every way), fed whole and in pieces. Catapult's tracing step
//! imports BeautifulSoup, which imports it.

mod common;
use common::run;

/// The expected output is what CPython 3.13 prints for the same file.
#[test]
fn the_parsers_events_are_cpythons() {
    let ours = run(include_str!("html_parser/events.py"));
    let cpython = include_str!("html_parser/events.out");
    for (line, (ours, cpython)) in ours.lines().zip(cpython.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(ours.lines().count(), cpython.lines().count());
}
