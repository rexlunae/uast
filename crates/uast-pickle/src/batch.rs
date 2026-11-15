use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// How many items CPython's pickler adds with one opcode from protocol 1
/// on, its `_BATCHSIZE`.
pub(crate) const BATCH: usize = 1000;

/// One opcode that adds items to a list, a dict or an object.
///
/// A `List`, `Dict`, `Extend` or `Update` whose items were added otherwise
/// than CPython adds them carries `batches`: these, in order, spelled as
/// [`Batch::spell_all`] does. Where one ends and the next begins is what a
/// later item's hooks see of the container, and how the writer spells it
/// again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Batch {
    /// `APPEND` or `SETITEM`: one item. Spelled `1`.
    One,
    /// `APPENDS` or `SETITEMS` after a `MARK`: its items. Spelled `[n]`.
    Marked(usize),
    /// `LIST` or `DICT` after a `MARK`: the items the container was made
    /// with, so only first. Spelled `(n)`.
    Made(usize),
}

impl Batch {
    /// How many items it adds.
    pub const fn len(self) -> usize {
        match self {
            Self::One => 1,
            Self::Marked(n) | Self::Made(n) => n,
        }
    }

    /// Whether it adds none.
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Whether `protocol` has its opcodes: `APPENDS` and `SETITEMS` came
    /// with protocol 1.
    pub const fn in_protocol(self, protocol: u8) -> bool {
        !matches!(self, Self::Marked(_)) || protocol >= 1
    }

    /// The batches CPython writes `total` items in at `protocol`: those of
    /// a plain list or dict when `exact`, else those of an object's
    /// iterator of items. A plain list or dict made empty with `MARK` and
    /// `LIST` or `DICT` in protocol 0 begins with `Made(0)`.
    pub fn usual(total: usize, protocol: u8, exact: bool) -> Vec<Self> {
        let mut batches = Vec::new();
        if protocol == 0 {
            if exact {
                batches.push(Self::Made(0));
            }
            batches.extend(std::iter::repeat_n(Self::One, total));
            return batches;
        }
        if exact && total == 1 {
            return vec![Self::One];
        }
        for start in (0..total).step_by(BATCH) {
            let n = BATCH.min(total - start);
            batches.push(if n == 1 && !exact {
                Self::One
            } else {
                Self::Marked(n)
            });
        }
        batches
    }

    /// The batches a `batches` attribute spells, or `None` when it spells
    /// something else.
    pub fn parse_all(text: &str) -> Option<Vec<Self>> {
        text.split_whitespace().map(|t| t.parse().ok()).collect()
    }

    /// `batches` spelled for a `batches` attribute.
    pub fn spell_all(batches: &[Self]) -> String {
        let spelled: Vec<String> = batches.iter().map(Self::to_string).collect();
        spelled.join(" ")
    }
}

impl fmt::Display for Batch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::One => write!(f, "1"),
            Self::Marked(n) => write!(f, "[{n}]"),
            Self::Made(n) => write!(f, "({n})"),
        }
    }
}

impl FromStr for Batch {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        let count = |inner: &str| inner.parse::<usize>().map_err(drop);
        if s == "1" {
            Ok(Self::One)
        } else if let Some(inner) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            count(inner).map(Self::Marked)
        } else if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            count(inner).map(Self::Made)
        } else {
            Err(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Batch;

    #[test]
    fn batches_are_spelled_and_read_back() {
        let batches = [
            Batch::Made(2),
            Batch::One,
            Batch::Marked(1),
            Batch::Marked(3),
        ];
        let spelled = Batch::spell_all(&batches);
        assert_eq!(spelled, "(2) 1 [1] [3]");
        assert_eq!(Batch::parse_all(&spelled).as_deref(), Some(&batches[..]));
        assert_eq!(Batch::parse_all("2"), None);
    }

    #[test]
    fn the_usual_batches_are_cpythons() {
        assert_eq!(
            Batch::usual(2, 0, true),
            [Batch::Made(0), Batch::One, Batch::One]
        );
        assert_eq!(Batch::usual(2, 0, false), [Batch::One, Batch::One]);
        assert_eq!(Batch::usual(1, 2, true), [Batch::One]);
        assert_eq!(
            Batch::usual(1001, 2, true),
            [Batch::Marked(1000), Batch::Marked(1)]
        );
        assert_eq!(
            Batch::usual(1001, 2, false),
            [Batch::Marked(1000), Batch::One]
        );
        assert_eq!(Batch::usual(0, 2, true), []);
    }
}
