use std::ops::Range;
use std::rc::Rc;

/// Where each character of a string starts, so that the string can be
/// indexed and sliced by character position without walking it each time.
pub struct TextIndex {
    /// The string indexed, held so that it is the same string while the
    /// index is.
    pub(crate) text: Rc<str>,
    /// The byte offset of each character, and the length at the end; none
    /// when every character is one byte, so that character `i` is byte `i`.
    starts: Option<Vec<usize>>,
}

impl TextIndex {
    pub(crate) fn new(text: Rc<str>) -> Self {
        let starts = (!text.is_ascii()).then(|| {
            text.char_indices()
                .map(|(at, _)| at)
                .chain(std::iter::once(text.len()))
                .collect()
        });
        Self { text, starts }
    }

    /// Whether the string has no characters.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// How many characters the string has.
    pub fn len(&self) -> usize {
        match &self.starts {
            Some(starts) => starts.len() - 1,
            None => self.text.len(),
        }
    }

    /// The bytes of the characters at positions `run`.
    fn bytes(&self, run: Range<usize>) -> Range<usize> {
        match &self.starts {
            Some(starts) => starts[run.start]..starts[run.end],
            None => run,
        }
    }

    /// The byte character `at` starts at; the end of the string for a
    /// position at or past its length.
    pub fn byte(&self, at: usize) -> usize {
        let at = at.min(self.len());
        match &self.starts {
            Some(starts) => starts[at],
            None => at,
        }
    }

    /// The position of the character that starts at byte `byte`: how many
    /// characters start before it.
    pub fn place(&self, byte: usize) -> usize {
        match &self.starts {
            Some(starts) => starts.partition_point(|&start| start < byte),
            None => byte.min(self.text.len()),
        }
    }

    /// The character at position `at`.
    pub(crate) fn char(&self, at: usize) -> &str {
        &self.text[self.bytes(at..at + 1)]
    }

    /// The characters at positions `run`.
    pub(crate) fn run(&self, run: Range<usize>) -> &str {
        &self.text[self.bytes(run)]
    }
}
