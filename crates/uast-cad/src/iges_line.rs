//! One fixed-format IGES line, located in the file.

/// Where a line is: its content (without the line end) and the line end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IgesLine {
    pub(crate) start: usize,
    pub(crate) content_end: usize,
    pub(crate) end: usize,
}

impl IgesLine {
    /// The columns `from..to` (0-based) of the line, as far as it has them.
    pub(crate) fn columns(self, source: &[u8], from: usize, to: usize) -> &[u8] {
        let content = &source[self.start..self.content_end];
        &content[from.min(content.len())..to.min(content.len())]
    }

    /// The column-73 letter, when the line is long enough to have one.
    pub(crate) fn letter(self, source: &[u8]) -> Option<u8> {
        self.columns(source, 72, 73).first().copied()
    }

    /// How many columns the line has.
    pub(crate) fn width(self) -> usize {
        self.content_end - self.start
    }

    /// Every line of `source`. A line longer than 80 columns that is a
    /// whole number of 80-column records, as a file written without line
    /// ends is, is split into them.
    pub(crate) fn split(source: &[u8]) -> Vec<Self> {
        let mut lines = Vec::new();
        let mut at = 0;
        while at < source.len() {
            let newline = source[at..].iter().position(|&b| b == b'\n');
            let end = newline.map_or(source.len(), |n| at + n + 1);
            let mut content_end = newline.map_or(source.len(), |n| at + n);
            if content_end > at && source[content_end - 1] == b'\r' {
                content_end -= 1;
            }
            let width = content_end - at;
            if width > 80 && width.is_multiple_of(80) {
                for record in (at..content_end).step_by(80) {
                    let last = record + 80 == content_end;
                    lines.push(Self {
                        start: record,
                        content_end: record + 80,
                        end: if last { end } else { record + 80 },
                    });
                }
            } else {
                lines.push(Self {
                    start: at,
                    content_end,
                    end,
                });
            }
            at = end;
        }
        lines
    }
}
