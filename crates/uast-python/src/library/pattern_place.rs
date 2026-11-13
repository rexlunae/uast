//! Where a position is in a pattern, as the error of a bad pattern says it.

/// A position in a pattern with the line and column it is at.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PatternPlace {
    /// The position as it was given, which may be past the pattern's end
    /// or negative.
    pub at: i128,
    /// The line, counted from one: one more than the newlines before the
    /// position.
    pub line: i128,
    /// The column, counted from one: how far the position is past the
    /// last newline before it.
    pub column: i128,
    /// Whether the pattern has more lines than one, and so a line and a
    /// column worth saying.
    lines: bool,
}

impl PatternPlace {
    /// The place of the position `at` in a pattern, of whose characters
    /// `newlines` says whether each is a newline. What is before a
    /// negative position is counted from the end, as a slice's is.
    pub(crate) fn of(newlines: &[bool], at: i128) -> Self {
        let length = newlines.len() as i128;
        let end = if at < 0 { at + length } else { at };
        let before = &newlines[..end.clamp(0, length) as usize];
        let last = before.iter().rposition(|newline| *newline);
        Self {
            at,
            line: before.iter().filter(|newline| **newline).count() as i128 + 1,
            column: at - last.map_or(-1, |last| last as i128),
            lines: newlines.contains(&true),
        }
    }

    /// `message` with the place after it.
    pub(crate) fn said(&self, message: &str) -> String {
        let Self {
            at, line, column, ..
        } = self;
        match self.lines {
            true => format!("{message} at position {at} (line {line}, column {column})"),
            false => format!("{message} at position {at}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PatternPlace;

    fn place(pattern: &str, at: i128) -> PatternPlace {
        let newlines: Vec<bool> = pattern.chars().map(|c| c == '\n').collect();
        PatternPlace::of(&newlines, at)
    }

    #[test]
    fn a_place_is_a_line_and_a_column_counted_from_one() {
        let found = place("a\nbc", 3);
        assert_eq!((found.line, found.column), (2, 2));
        assert_eq!(found.said("m"), "m at position 3 (line 2, column 2)");
        assert_eq!(place("pat", 2).said("m"), "m at position 2");
    }

    #[test]
    fn a_position_outside_the_pattern_is_kept_as_given() {
        let past = place("a\nb", 9);
        assert_eq!((past.line, past.column), (2, 8));
        let negative = place("a\nbc", -1);
        assert_eq!((negative.line, negative.column), (2, -2));
        let before = place("a\nbc", -9);
        assert_eq!((before.line, before.column), (1, -8));
    }
}
