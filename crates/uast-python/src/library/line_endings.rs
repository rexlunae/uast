//! How a text file's lines end.

/// How a text file's lines end, as `open(newline=...)` says: which
/// endings end a line that is read, whether they are read as `\n`, and
/// what a `\n` that is written becomes.
///
/// A file holds its text as it is in the file, endings and all, so that a
/// place in the text is a place in the file; the endings are made `\n`
/// as the text is taken to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LineEndings {
    /// `newline=None`: `\n`, `\r` and `\r\n` each end a line and are read
    /// as `\n`; a `\n` written is the system's line ending.
    Universal,
    /// `newline=''`: `\n`, `\r` and `\r\n` each end a line and are read as
    /// they are; what is written is written as it is.
    Kept,
    /// `newline='\n'`, and a binary file: only `\n` ends a line, and
    /// nothing is changed.
    Feed,
    /// `newline='\r'`: only `\r` ends a line; a `\n` written is `\r`.
    Return,
    /// `newline='\r\n'`: only `\r\n` ends a line; a `\n` written is
    /// `\r\n`.
    ReturnFeed,
}

impl LineEndings {
    /// What `newline` asks for, `None` being Python's `None`; nothing
    /// for a value that is not one of the five.
    pub(crate) fn named(newline: Option<&str>) -> Option<Self> {
        Some(match newline {
            None => Self::Universal,
            Some("") => Self::Kept,
            Some("\n") => Self::Feed,
            Some("\r") => Self::Return,
            Some("\r\n") => Self::ReturnFeed,
            Some(_) => return None,
        })
    }

    /// How the standard streams' lines end, which is as the system has
    /// them: as any text file's where a line ends `\r\n`, and unchanged
    /// elsewhere.
    pub(crate) fn standard() -> Self {
        if cfg!(windows) {
            Self::Universal
        } else {
            Self::Feed
        }
    }

    /// How many bytes the first line of `text` takes, its ending
    /// included: all of `text` when no line ends in it.
    pub(crate) fn line(self, text: &str) -> usize {
        match self {
            Self::Feed => text.find('\n').map_or(text.len(), |at| at + 1),
            Self::Return => text.find('\r').map_or(text.len(), |at| at + 1),
            Self::ReturnFeed => text.find("\r\n").map_or(text.len(), |at| at + 2),
            Self::Universal | Self::Kept => match text.find(['\r', '\n']) {
                Some(at) if text[at..].starts_with("\r\n") => at + 2,
                Some(at) => at + 1,
                None => text.len(),
            },
        }
    }

    /// How many bytes the first line of `text` takes, or as much of it
    /// as `size` characters read from it are (`readline(size)`).
    ///
    /// Only what `size` characters can reach is looked through, so that
    /// a long line read a little at a time is looked through once in
    /// all, and not once for each read.
    pub(crate) fn line_within(self, text: &str, size: Option<usize>) -> usize {
        let Some(size) = size else {
            return self.line(text);
        };
        // A character is four bytes at the most.
        let mut near = text.len().min(size.saturating_mul(4));
        while !text.is_char_boundary(near) {
            near -= 1;
        }
        let line = self.line(&text[..near]);
        self.characters(&text[..line], size)
    }

    /// Whether `text` holds a whole line whatever comes after it: an
    /// ending that more text could not make part of another. Where
    /// `\r\n` ends a line as `\r` does, a `\r` that ends `text` is not
    /// one yet.
    pub(crate) fn holds_line(self, text: &str) -> bool {
        match self {
            Self::Feed => text.contains('\n'),
            Self::Return => text.contains('\r'),
            Self::ReturnFeed => text.contains("\r\n"),
            Self::Universal | Self::Kept => self.line(text) < text.len() || text.ends_with('\n'),
        }
    }

    /// How many characters `text` holds as they are read, whatever comes
    /// after it: a `\r\n` read as `\n` is one, and a `\r` that ends
    /// `text`, which a `\n` may follow, is none yet.
    pub(crate) fn held(self, text: &str) -> usize {
        if self != Self::Universal {
            return text.chars().count();
        }
        let sure = text.strip_suffix('\r').unwrap_or(text);
        sure.chars().count() - sure.matches("\r\n").count()
    }

    /// How many bytes of `text` the first `count` characters read from it
    /// take: a `\r\n` that is read as `\n` is one character.
    pub(crate) fn characters(self, text: &str, count: usize) -> usize {
        if self != Self::Universal {
            return text
                .char_indices()
                .nth(count)
                .map_or(text.len(), |(at, _)| at);
        }
        let mut left = count;
        let mut characters = text.char_indices().peekable();
        while let Some((at, c)) = characters.next() {
            if left == 0 {
                return at;
            }
            left -= 1;
            if c == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
                characters.next();
            }
        }
        text.len()
    }

    /// `taken` from the file, as it is read: with its endings made `\n`
    /// where they are read so.
    pub(crate) fn read(self, taken: String) -> String {
        if self == Self::Universal && taken.contains('\r') {
            taken.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            taken
        }
    }

    /// What a `\n` that is written becomes, where that is not `\n`.
    fn feed_written(self) -> Option<&'static str> {
        match self {
            Self::Universal if cfg!(windows) => Some("\r\n"),
            Self::Return => Some("\r"),
            Self::ReturnFeed => Some("\r\n"),
            Self::Universal | Self::Kept | Self::Feed => None,
        }
    }

    /// Whether `text` is written as something other than itself.
    pub(crate) fn changes(self, text: &str) -> bool {
        self.feed_written().is_some() && text.contains('\n')
    }

    /// `text` as it is written, where that is not `text` itself: with
    /// each `\n` made the ending the file writes.
    pub(crate) fn written(self, text: &str) -> Option<String> {
        let ending = self.feed_written()?;
        text.contains('\n').then(|| text.replace('\n', ending))
    }

    /// Whether the endings met in the text read are kept count of
    /// (`newlines`): where any of the three ends a line.
    pub(crate) fn counted(self) -> bool {
        matches!(self, Self::Universal | Self::Kept)
    }
}

#[cfg(test)]
mod tests {
    use super::LineEndings;

    #[test]
    fn a_line_ends_where_its_file_says() {
        let text = "one\r\ntwo\rthree\nlast";
        let lines = |endings: LineEndings| {
            let mut rest = text;
            let mut lines = vec![];
            while !rest.is_empty() {
                let (line, after) = rest.split_at(endings.line(rest));
                lines.push(line);
                rest = after;
            }
            lines
        };
        let any = vec!["one\r\n", "two\r", "three\n", "last"];
        assert_eq!(lines(LineEndings::Universal), any);
        assert_eq!(lines(LineEndings::Kept), any);
        assert_eq!(
            lines(LineEndings::Feed),
            ["one\r\n", "two\rthree\n", "last"]
        );
        assert_eq!(
            lines(LineEndings::Return),
            ["one\r", "\ntwo\r", "three\nlast"]
        );
        assert_eq!(
            lines(LineEndings::ReturnFeed),
            ["one\r\n", "two\rthree\nlast"]
        );
    }

    #[test]
    fn a_line_asked_for_by_size_is_as_much_of_it_as_that_reads() {
        let text = "ab\r\ncd\re\nf";
        let all = [
            LineEndings::Universal,
            LineEndings::Kept,
            LineEndings::Feed,
            LineEndings::Return,
            LineEndings::ReturnFeed,
        ];
        for endings in all {
            // Looked for near the start, it is what it is looked for in
            // the whole line and then cut.
            for from in 0..text.len() {
                let rest = &text[from..];
                for size in 0..12 {
                    let whole = endings.characters(&rest[..endings.line(rest)], size);
                    assert_eq!(
                        endings.line_within(rest, Some(size)),
                        whole,
                        "{endings:?} {rest:?} {size}"
                    );
                }
                assert_eq!(endings.line_within(rest, None), endings.line(rest));
            }
        }
        // A `\r\n` read as `\n` is one character, and is not cut in two.
        assert_eq!(LineEndings::Universal.line_within(text, Some(2)), 2);
        assert_eq!(LineEndings::Universal.line_within(text, Some(3)), 4);
        assert_eq!(LineEndings::Kept.line_within(text, Some(3)), 3);
        assert_eq!(LineEndings::ReturnFeed.line_within(text, Some(3)), 3);
        // Characters of more than one byte.
        let wide = "\u{e9}\u{20ac}\u{1f600}\r\nx";
        assert_eq!(LineEndings::Universal.line_within(wide, Some(1)), 2);
        assert_eq!(LineEndings::Universal.line_within(wide, Some(2)), 5);
        assert_eq!(LineEndings::Universal.line_within(wide, Some(3)), 9);
        assert_eq!(LineEndings::Universal.line_within(wide, Some(4)), 11);
        assert_eq!(LineEndings::Kept.line_within(wide, Some(4)), 10);
        assert_eq!(
            LineEndings::Universal.line_within(wide, Some(usize::MAX)),
            11
        );
    }

    #[test]
    fn an_ending_read_as_one_character_counts_as_one() {
        let text = "a\r\nb\rc";
        assert_eq!(LineEndings::Universal.characters(text, 2), 3);
        assert_eq!(LineEndings::Universal.characters(text, 4), 5);
        assert_eq!(LineEndings::Universal.characters(text, 9), 6);
        assert_eq!(LineEndings::Kept.characters(text, 2), 2);
        assert_eq!(LineEndings::Universal.read(text.to_string()), "a\nb\nc");
        assert_eq!(LineEndings::Kept.read(text.to_string()), text);
    }

    #[test]
    fn text_that_more_may_follow_holds_what_is_sure_of_it() {
        // A `\r` at the end may be half of a `\r\n`.
        assert_eq!(LineEndings::Universal.held("a\r\nb\r"), 3);
        assert_eq!(LineEndings::Universal.held("a\r\nb\rc"), 5);
        assert_eq!(LineEndings::Universal.held("\r"), 0);
        assert_eq!(LineEndings::Kept.held("a\r\nb\r"), 5);
        assert_eq!(LineEndings::Feed.held("a\r\nb\r"), 5);
        for endings in [LineEndings::Universal, LineEndings::Kept] {
            assert!(!endings.holds_line("ab\r") && !endings.holds_line("ab"));
            assert!(endings.holds_line("ab\rc") && endings.holds_line("ab\r\n"));
            assert!(endings.holds_line("ab\n") && endings.holds_line("\n"));
        }
        assert!(LineEndings::Feed.holds_line("a\n") && !LineEndings::Feed.holds_line("a\r"));
        assert!(LineEndings::Return.holds_line("a\r") && !LineEndings::Return.holds_line("a\n"));
        assert!(LineEndings::ReturnFeed.holds_line("a\r\n"));
        assert!(
            !LineEndings::ReturnFeed.holds_line("a\r")
                && !LineEndings::ReturnFeed.holds_line("a\n")
        );
    }

    #[test]
    fn a_feed_is_written_as_the_file_ends_its_lines() {
        assert_eq!(
            LineEndings::Return.written("a\nb\r\n"),
            Some("a\rb\r\r".to_string())
        );
        assert_eq!(
            LineEndings::ReturnFeed.written("a\nb"),
            Some("a\r\nb".to_string())
        );
        assert_eq!(LineEndings::ReturnFeed.written("ab"), None);
        assert!(LineEndings::Return.changes("a\n") && !LineEndings::Return.changes("a\r"));
        assert!(!LineEndings::Feed.changes("a\n") && !LineEndings::Kept.changes("a\n"));
        assert_eq!(LineEndings::Kept.written("a\n"), None);
        assert_eq!(LineEndings::Feed.written("a\n"), None);
        assert_eq!(
            LineEndings::named(Some("\r\n")),
            Some(LineEndings::ReturnFeed)
        );
        assert_eq!(LineEndings::named(None), Some(LineEndings::Universal));
        assert_eq!(LineEndings::named(Some("x")), None);
    }

    #[test]
    fn only_a_file_read_any_way_keeps_count_of_its_endings() {
        let counted: Vec<bool> = [None, Some(""), Some("\n"), Some("\r"), Some("\r\n")]
            .into_iter()
            .map(|newline| LineEndings::named(newline).is_some_and(LineEndings::counted))
            .collect();
        assert_eq!(counted, [true, true, false, false, false]);
        // The standard streams are as the system has them.
        assert_eq!(LineEndings::standard().counted(), cfg!(windows));
    }
}
