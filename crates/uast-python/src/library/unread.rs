//! What a file has left to read.

/// The text a file has left to read, taken from its front as it is read.
///
/// What is taken stays where it was until it is most of what is held, and
/// only then is the rest moved up, so that reading a file line by line takes
/// time by what is read and not, for each line, by all that is left.
#[derive(Debug, Default)]
pub(crate) struct Unread {
    text: String,
    /// How many bytes at the front of `text` have been taken.
    taken: usize,
}

impl Unread {
    /// `text`, none of it read.
    pub(crate) fn new(text: String) -> Self {
        Self { text, taken: 0 }
    }

    /// What is left.
    pub(crate) fn as_str(&self) -> &str {
        &self.text[self.taken..]
    }

    /// How many bytes are left.
    pub(crate) fn len(&self) -> usize {
        self.text.len() - self.taken
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Takes the first `bytes` bytes of what is left, which end at a
    /// character's end.
    pub(crate) fn take(&mut self, bytes: usize) -> String {
        if bytes == self.len() {
            return self.take_all();
        }
        let end = self.taken + bytes;
        let taken = self.text[self.taken..end].to_string();
        self.taken = end;
        // Moving the rest up costs what is left, and is done only when at
        // least as much has been taken: by what was read, in all.
        if self.taken >= self.len() {
            self.text.drain(..self.taken);
            self.taken = 0;
        }
        taken
    }

    /// Takes all that is left.
    pub(crate) fn take_all(&mut self) -> String {
        let mut text = std::mem::take(&mut self.text);
        text.drain(..self.taken);
        self.taken = 0;
        text
    }

    /// Adds `more` after what is left.
    pub(crate) fn push_str(&mut self, more: &str) {
        self.text.push_str(more);
    }

    /// Leaves nothing to read.
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.taken = 0;
    }
}

impl Extend<char> for Unread {
    fn extend<T: IntoIterator<Item = char>>(&mut self, more: T) {
        self.text.extend(more);
    }
}

#[cfg(test)]
mod tests {
    use super::Unread;

    #[test]
    fn what_is_taken_comes_off_the_front() {
        let mut unread = Unread::new("one\ntwo\nthree".to_string());
        assert_eq!(unread.take(4), "one\n");
        assert_eq!(unread.as_str(), "two\nthree");
        assert_eq!(unread.len(), 9);
        assert_eq!(unread.take(4), "two\n");
        unread.push_str("\nfour");
        assert_eq!(unread.as_str(), "three\nfour");
        assert_eq!(unread.take_all(), "three\nfour");
        assert!(unread.is_empty());
        assert_eq!(unread.take(0), "");
        unread.extend("ab".chars());
        assert_eq!(unread.take(1), "a");
        unread.clear();
        assert_eq!(unread.as_str(), "");
    }

    #[test]
    fn many_lines_are_taken_without_moving_the_rest_each_time() {
        let lines = 200_000;
        let mut unread = Unread::new("a line of the file\n".repeat(lines));
        let mut taken = 0;
        while !unread.is_empty() {
            let end = unread.as_str().find('\n').map_or(unread.len(), |n| n + 1);
            assert_eq!(unread.take(end), "a line of the file\n");
            taken += 1;
        }
        assert_eq!(taken, lines);
    }
}
