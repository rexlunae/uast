//! `traceback`: the calls an exception passed through, shown by a
//! program's own error handling.

mod common;
use common::{run, run_with};

/// `format_exc`, `print_exc`, `print_exception`, `format_exception`,
/// `format_tb`, `extract_tb`, `walk_tb` and `TracebackException` show the
/// frames of the exception being handled, or of the traceback given. The
/// program prints each frame's line only, since a frame here has no
/// function name or source line; the expected output is what CPython 3.13
/// prints for the same program.
#[test]
fn a_handler_sees_the_frames_cpython_shows() {
    let out = run(include_str!("traceback/frames.py"));
    let expected = include_str!("traceback/frames.out");
    for (line, (ours, cpython)) in out.lines().zip(expected.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(out.lines().count(), expected.lines().count());
}

/// A program that catches a failed import and prints it shows where the
/// import was: Chromium's policy templates step hid a missing module
/// behind a fallback import, and its traceback had no frames to say so.
#[test]
fn a_failed_import_inside_a_package_shows_the_import_site() {
    let out = run_with(
        r#"import traceback
try:
    import pkg
except ImportError:
    print(traceback.format_exc(), end='')
"#,
        &[
            ("pkg/__init__.py", "\nfrom .inner import *\n"),
            ("pkg/inner.py", "import os\n\nimport nosuchmodule\n"),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(
        out,
        r#"Traceback (most recent call last):
  File "/work/main.py", line 3
  File "/work/pkg/__init__.py", line 2
  File "/work/pkg/inner.py", line 3
ModuleNotFoundError: No module named 'nosuchmodule'
"#
    );
}
