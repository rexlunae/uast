use crate::CharacterCategory;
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
    /// The segment class of one character.
    ///
    /// White space is decided here because it has no writing-system role; every
    /// other class comes from [`CharacterCategory::of`], which is the single
    /// authority for the character classes the model pre-tokenizers name. A
    /// combining mark keeps its own kind so that a later fragment sees it and
    /// attaches it to the run before it, and Han and kana are words because the
    /// fragment vocabulary has no separate kind for a logogram or a syllabogram
    /// (spec 0001 §5.2 fixes the token kinds).
    pub(crate) fn from_char(ch: char) -> Self {
        if ch.is_whitespace() {
            return Self::Whitespace;
        }

        match CharacterCategory::of(ch) {
            Some(CharacterCategory::Diacritic) => Self::CombiningMark,
            Some(CharacterCategory::Digit) => Self::Number,
            Some(
                CharacterCategory::Letter
                | CharacterCategory::Syllabogram
                | CharacterCategory::Logogram,
            ) => Self::Word,
            Some(CharacterCategory::Punctuation | CharacterCategory::Symbol) => Self::Symbol,
            Some(CharacterCategory::Other(_)) | None => Self::Symbol,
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

#[cfg(test)]
mod tests {
    use super::FragmentKind;

    #[test]
    fn word_and_number_runs_are_the_classes_the_models_join() {
        assert_eq!(FragmentKind::from_char('a'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('ж'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('7'), FragmentKind::Number);
        assert_eq!(FragmentKind::from_char('\u{0663}'), FragmentKind::Number);
    }

    #[test]
    fn marks_keep_their_own_kind_so_they_can_be_joined_to_a_run() {
        assert_eq!(
            FragmentKind::from_char('\u{0301}'),
            FragmentKind::CombiningMark
        );
        assert_eq!(
            FragmentKind::from_char('\u{093F}'),
            FragmentKind::CombiningMark
        );
        assert_eq!(
            FragmentKind::from_char('\u{0E34}'),
            FragmentKind::CombiningMark
        );
    }

    #[test]
    fn the_cjk_split_classes_are_words() {
        assert_eq!(FragmentKind::from_char('猫'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('あ'), FragmentKind::Word);
        assert_eq!(FragmentKind::from_char('ア'), FragmentKind::Word);
    }

    #[test]
    fn punctuation_symbols_and_white_space_stay_apart() {
        assert_eq!(FragmentKind::from_char(','), FragmentKind::Symbol);
        assert_eq!(FragmentKind::from_char('+'), FragmentKind::Symbol);
        assert_eq!(FragmentKind::from_char(' '), FragmentKind::Whitespace);
        assert_eq!(FragmentKind::from_char('\n'), FragmentKind::Whitespace);
    }
}
