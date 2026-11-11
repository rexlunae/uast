//! Text decoded from a run of source, mapped back to it.

/// Text decoded from a source range, with the source offset each decoded byte
/// came from.
pub(crate) struct Decoded {
    pub(crate) text: String,
    /// `places[i]` is the source offset of the character holding decoded
    /// byte `i`. Empty when the text is the source range unchanged.
    pub(crate) places: Vec<u64>,
    pub(crate) start: u64,
    pub(crate) end: u64,
}

impl Decoded {
    /// The source offset for decoded offset `at`. The run's ends map to the
    /// run's ends; anything dropped while decoding (a line continuation, a
    /// comment's `*` margin) belongs to the character before it.
    pub(crate) fn place(&self, at: u64) -> Option<u64> {
        if self.places.is_empty() {
            return self.start.checked_add(at).filter(|&p| p <= self.end);
        }
        let len = self.text.len() as u64;
        match at {
            0 => Some(self.start),
            at if at == len => Some(self.end),
            at if at < len => self.places.get(at as usize).copied(),
            _ => None,
        }
    }

    /// Appends `piece`, which came from source offset `from`.
    pub(crate) fn push(&mut self, piece: &str, from: u64) {
        self.text.push_str(piece);
        self.places.extend(std::iter::repeat_n(from, piece.len()));
    }

    /// Appends source text that decodes to itself.
    pub(crate) fn copy(&mut self, piece: &str, from: u64) {
        self.text.push_str(piece);
        self.places
            .extend((0..piece.len() as u64).map(|i| from + i));
    }
}
