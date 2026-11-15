//! The line endings a text file has met in what was read of it.

/// The line endings a text file has met in what was read of it
/// (`newlines`), as CPython comes to them.
///
/// CPython decodes a file a piece at a time, as reads ask for more than
/// it has decoded, and has met the endings of what it has decoded: more,
/// most often, than those of the text the program was given. A `\r` that
/// ends what is decoded is not yet an ending, a `\n` being able to follow
/// it: it becomes one when it is read, which takes decoding what follows
/// it or finding that nothing does. A write, and a seek to the start or
/// the end of the file, begin the count again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct EndingsMet {
    /// Whether a `\r` on its own was met.
    returns: bool,
    /// Whether a `\n` on its own was met.
    feeds: bool,
    /// Whether a `\r\n` was met.
    both: bool,
    /// How far into the file's text has been decoded, in bytes of it.
    decoded: usize,
    /// Whether what is decoded ends with a `\r` that is not yet an ending.
    held: bool,
}

impl EndingsMet {
    /// How much of a file CPython decodes at a time.
    const PIECE: usize = 8192;

    /// None met, and decoding to go on from `at`: as a write there, or a
    /// seek to the start or the end, leaves the count.
    pub(crate) fn begun(at: usize) -> Self {
        Self {
            decoded: at,
            ..Self::default()
        }
    }

    /// With decoding to go on from `at`, as a seek there leaves it: what
    /// was met stays met.
    pub(crate) fn sought(self, at: usize) -> Self {
        Self {
            decoded: at,
            held: false,
            ..self
        }
    }

    /// With the endings met in reading `text` as far as `read`: those of
    /// the pieces decoded to get there.
    pub(crate) fn read(mut self, text: &[u8], read: usize) -> Self {
        // A file cut shorter than what was decoded of it is decoded to
        // its end.
        if self.decoded > text.len() {
            self.decoded = text.len();
            self.held = false;
        }
        let counted = self.decoded - usize::from(self.held);
        // Pieces are decoded until what was read is among what can be
        // read of them, which a `\r` that ends them is not.
        while read > self.decoded - usize::from(self.held) && self.decoded < text.len() {
            self.decoded = (self.decoded + Self::PIECE).min(text.len());
            self.held = text[self.decoded - 1] == b'\r';
        }
        // All of it read: the file ended, and a `\r` that ends it is one.
        if read >= text.len() {
            self.held = false;
        }
        let mut rest = &text[counted..self.decoded - usize::from(self.held)];
        while let Some(at) = rest.iter().position(|b| matches!(b, b'\r' | b'\n')) {
            let ending = match &rest[at..] {
                [b'\r', b'\n', ..] => {
                    self.both = true;
                    2
                }
                [b'\r', ..] => {
                    self.returns = true;
                    1
                }
                _ => {
                    self.feeds = true;
                    1
                }
            };
            rest = &rest[at + ending..];
        }
        self
    }

    /// The endings met, in the order CPython gives them.
    pub(crate) fn named(self) -> Vec<&'static str> {
        [
            (self.returns, "\r"),
            (self.feeds, "\n"),
            (self.both, "\r\n"),
        ]
        .into_iter()
        .filter(|(met, _)| *met)
        .map(|(_, ending)| ending)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::EndingsMet;

    /// What is met reading `text` as far as each of `places` in turn.
    fn met(text: &[u8], places: &[usize]) -> Vec<Vec<&'static str>> {
        let mut met = EndingsMet::default();
        places
            .iter()
            .map(|read| {
                met = met.read(text, *read);
                met.named()
            })
            .collect()
    }

    #[test]
    fn the_endings_of_what_is_decoded_are_met_not_only_those_read() {
        let text = b"one\r\ntwo\rthree\nlast";
        assert_eq!(met(text, &[0]), [Vec::<&str>::new()]);
        assert_eq!(met(text, &[1]), [["\r", "\n", "\r\n"]]);
    }

    #[test]
    fn a_return_that_ends_what_is_decoded_waits_for_what_follows() {
        // The `\r` ends the first piece, and the `\n` begins the second.
        let mut text = vec![b'x'; 8191];
        text.extend_from_slice(b"\r\nrest\r");
        let all = text.len();
        assert_eq!(
            met(&text, &[1, 8191, 8193, all - 1, all]),
            [
                vec![],
                vec![],
                vec!["\r\n"],
                vec!["\r\n"],
                vec!["\r", "\r\n"]
            ]
        );
        // One that ends the file is an ending once it is read.
        assert_eq!(met(b"ab\r", &[2, 3]), [vec![], vec!["\r"]]);
    }

    #[test]
    fn a_write_begins_the_count_again_and_a_seek_elsewhere_keeps_it() {
        let text = b"a\nb\r\nc";
        let met = EndingsMet::default().read(text, 1);
        assert_eq!(met.named(), ["\n", "\r\n"]);
        assert_eq!(met.sought(2).named(), ["\n", "\r\n"]);
        assert_eq!(EndingsMet::begun(2).named(), Vec::<&str>::new());
        assert_eq!(EndingsMet::begun(2).read(text, 3).named(), ["\r\n"]);
        assert_eq!(
            EndingsMet::begun(5).read(text, 6).named(),
            Vec::<&str>::new()
        );
        // A file cut shorter than what was decoded of it.
        assert_eq!(
            EndingsMet::begun(9).read(text, 6).named(),
            Vec::<&str>::new()
        );
    }
}
