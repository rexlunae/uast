use crate::Fragment;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FragmentKind {
    Word,
    Number,
    Whitespace,
    Symbol,
}

impl FragmentKind {
    /// The class of one grapheme cluster, named by its base character.
    ///
    /// Std names every class the pre-tokenizers split on: `is_whitespace` for
    /// the white-space run, `is_alphabetic` for `\p{L}`, `is_numeric` for
    /// `\p{N}`, and everything else for the punctuation-and-symbol run. A mark
    /// needs no class of its own, because the segmenter never splits inside a
    /// grapheme cluster, so a mark stays with the base it modifies.
    pub(crate) fn from_char(ch: char) -> Self {
        if ch.is_whitespace() {
            Self::Whitespace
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
        Some(FragmentKind::Symbol) => Fragment::Symbol(value),
        None => return,
    };

    fragments.push(fragment);
}

#[cfg(test)]
mod tests {
    use super::FragmentKind;

    #[test]
    fn std_classes_are_the_ones_the_models_split_on() {
        assert_eq!(FragmentKind::from_char('a'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('ж'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('7'), FragmentKind::Number);
        // Arabic-indic digit three.
        assert_eq!(FragmentKind::from_char('٣'), FragmentKind::Number);
        assert_eq!(FragmentKind::from_char(' '), FragmentKind::Whitespace);
        assert_eq!(FragmentKind::from_char('\n'), FragmentKind::Whitespace);
        assert_eq!(FragmentKind::from_char(','), FragmentKind::Symbol);
        assert_eq!(FragmentKind::from_char('+'), FragmentKind::Symbol);
    }
}
