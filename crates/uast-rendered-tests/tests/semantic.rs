//! Programs built as semantic IR, which no Python lowers to, run evaluated
//! and as the Rust they were rendered to when this crate was built.

use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Code, Host, Interpreter};

#[path = "../semantic/jumping.rs"]
mod jumping;
#[path = "../semantic/labelled.rs"]
mod labelled;

/// A host that keeps what the program prints.
struct Printed(Rc<RefCell<Vec<String>>>);

impl Host for Printed {
    fn print(&mut self, line: &str) {
        self.0.borrow_mut().push(line.to_string());
    }
}

/// What a run of `code` prints, and what it fails with if it fails.
fn run(code: Code) -> (Vec<String>, Option<String>) {
    let lines = Rc::new(RefCell::new(vec![]));
    let mut interpreter = Interpreter::new(Printed(lines.clone()));
    let failed = interpreter.run_code(code).err().map(|e| e.message);
    (lines.take(), failed)
}

/// What a run of `code`, which must not fail, prints.
fn printed(code: Code) -> Vec<String> {
    let (lines, failed) = run(code);
    assert_eq!(failed, None);
    lines
}

#[test]
fn loops_are_left_by_label_through_the_parts_of_a_try() {
    let evaluated = printed(Code::new(labelled::program()));
    assert_eq!(
        evaluated,
        [
            "seen 1 1",
            "kept 1 1",
            "seen 2 1",
            "kept 2 1",
            "seen 2 2",
            "seen 3 1",
            "kept 3 1",
            "seen 3 2",
            "caught early 1 1",
            "caught early 2 1",
            "3",
            "5",
        ]
    );
    assert_eq!(printed(uast_rendered_tests::labelled()), evaluated);
}

#[test]
fn what_the_evaluator_refuses_is_refused_when_it_is_reached() {
    let evaluated = run(Code::new(jumping::program()));
    assert_eq!(
        evaluated,
        (
            vec!["before".to_string()],
            Some("goto later: the evaluator has no jumps".to_string())
        )
    );
    assert_eq!(run(uast_rendered_tests::jumping()), evaluated);
}
