//! A `#line` directive or line marker: where the lines after it say they
//! are.

use std::rc::Rc;

/// A `#line` directive or a GNU line marker (`# 12 "name"`) read: the
/// lines of `file` after the directive's last line, `line`, are numbered
/// from `presumed` on and named `name` (the file's own path while no mark
/// has named one), as `__LINE__`, `__FILE__` and the source-location
/// builtins give them ([cpp.line]). Columns are not changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMark {
    /// The file the directive is in, an index into
    /// [`crate::Preprocessed::files`].
    pub file: u32,
    /// The directive's last physical line, from 1.
    pub line: u32,
    /// The number the line after it has.
    pub presumed: u32,
    /// The name the file has from then on, if a mark has named one.
    pub name: Option<Rc<str>>,
}

impl LineMark {
    /// The presumed line of physical line `line` of `file`, and the name
    /// a mark gave the file there (`None`: its own path), from `marks`
    /// in the order read.
    pub fn presumed(marks: &[LineMark], file: u32, line: u32) -> (u32, Option<Rc<str>>) {
        match marks.iter().rev().find(|m| m.file == file && m.line < line) {
            Some(m) => (m.presumed.wrapping_add(line - m.line - 1), m.name.clone()),
            None => (line, None),
        }
    }
}
