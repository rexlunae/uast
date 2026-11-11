//! The parts of one format placeholder.

/// A placeholder's parts: each piece's span and what it is.
pub(crate) struct Parts {
    pub(crate) pieces: Vec<(usize, usize, &'static str)>,
    pub(crate) end: usize,
}

impl Parts {
    pub(crate) fn new() -> Self {
        Self {
            pieces: Vec::new(),
            end: 0,
        }
    }

    /// Records `start..end` as `role` when it is not empty.
    pub(crate) fn piece(&mut self, start: usize, end: usize, role: &'static str) {
        if start < end {
            self.pieces.push((start, end, role));
            self.end = end;
        }
    }
}
