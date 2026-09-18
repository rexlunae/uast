use crate::Fragment;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FragmentKind {
    Word,
    Number,
    Whitespace,
    Symbol,
    CombiningMark,
}

impl FragmentKind {
    pub(crate) fn from_char(ch: char) -> Self {
        if ch.is_whitespace() {
            Self::Whitespace
        } else if is_combining_mark(ch) {
            Self::CombiningMark
        } else if ch.is_alphabetic() {
            Self::Word
        } else if ch.is_numeric() {
            Self::Number
        } else {
            Self::Symbol
        }
    }
}

pub(crate) fn push_fragment(
    fragments: &mut Vec<Fragment>,
    current: &mut String,
    kind: Option<FragmentKind>,
) {
    if current.is_empty() {
        return;
    }

    let value = std::mem::take(current);
    let fragment = match kind {
        Some(FragmentKind::Word) => Fragment::Word(value),
        Some(FragmentKind::Number) => Fragment::Number(value),
        Some(FragmentKind::Whitespace) => Fragment::Whitespace(value),
        Some(FragmentKind::Symbol | FragmentKind::CombiningMark) => Fragment::Symbol(value),
        None => return,
    };

    fragments.push(fragment);
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}
