//! What each operator character is, shared by every notation's reader.

use uast_core::OperatorClass;

/// The operator dictionary: the class of each operator character, and the
/// characters that spell a negated relation.
///
/// The classes are TeX's atom classes as Unicode's `MathClass` data and
/// MathML's operator dictionary assign them, with one deliberate difference:
/// the quantifiers and `¬` are [`OperatorClass::Prefix`] rather than ordinary,
/// because that is what they are to a reader that goes on to say what a formula
/// means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OperatorDictionary;

impl OperatorDictionary {
    /// The class of an operator character, or `None` when the character is not
    /// an operator (a letter, a digit, white space).
    pub fn class_of(character: char) -> Option<OperatorClass> {
        Some(match character {
            '=' | '<' | '>' | ':' | '≤' | '≥' | '≠' | '≈' | '≡' | '∼' | '≃' | '≅' | '∝' | '∈'
            | '∉' | '∋' | '∌' | '⊂' | '⊃' | '⊆' | '⊇' | '⊊' | '⊋' | '⊄' | '⊅' | '⊈' | '⊉' | '→'
            | '←' | '↔' | '⇒' | '⇐' | '⇔' | '↦' | '⟶' | '⟵' | '⟷' | '⟹' | '⟸' | '⟺' | '⟼' | '↪'
            | '↩' | '↑' | '↓' | '↕' | '⇑' | '⇓' | '⇕' | '↗' | '↘' | '↙' | '↖' | '⇀' | '⇁' | '↼'
            | '↽' | '⇌' | '≪' | '≫' | '≺' | '≻' | '⪯' | '⪰' | '⊥' | '∥' | '∦' | '∣' | '∤' | '⊢'
            | '⊣' | '⊨' | '⊩' | '≔' | '≕' | '≝' | '≐' | '≜' | '≟' | '⊲' | '⊳' | '⊴' | '⊵' | '⊏'
            | '⊐' | '⊑' | '⊒' | '≲' | '≳' | '≍' | '⋈' | '≮' | '≯' | '≰' | '≱' | '≢' | '≁' | '≉'
            | '≇' | '≄' | '⩽' | '⩾' | '≦' | '≧' | '∽' | '≊' | '≋' | '≑' | '≗' | '≖' | '≏' | '≎'
            | '⊸' | '∷' | '∺' | '∻' | '≬' | '⋘' | '⋙' | '⊪' | '⊫' | '⊬' | '⊭' | '⊮' | '⊯' | '⋐'
            | '⋑' | '⋖' | '⋗' | '⪅' | '⪆' | '⪇' | '⪈' | '⪉' | '⪊' | '⋦' | '⋧' | '⋨' | '⋩' | '≨'
            | '≩' | '⊀' | '⊁' | '⌣' | '⌢' => OperatorClass::Relation,
            '+' | '-' | '−' | '±' | '∓' | '×' | '÷' | '·' | '∗' | '*' | '⋅' | '∘' | '∙' | '∪'
            | '∩' | '∖' | '⊕' | '⊗' | '⊖' | '⊙' | '⊘' | '∧' | '∨' | '⊓' | '⊔' | '⋆' | '†' | '‡'
            | '⊎' | '⋄' | '≀' | '⨿' | '⊠' | '⊡' | '⊞' | '⊟' | '⋉' | '⋊' | '⋋' | '⋌' | '/' | '⧸'
            | '⋒' | '⋓' | '⊼' | '⊻' | '⊛' | '⊚' | '⊝' | '⨯' | '∔' | '⋇' | '⋏' | '⋎' | '⊺' | '⨀' => {
                OperatorClass::Binary
            }
            '∑' | '∏' | '∐' | '∫' | '∬' | '∭' | '∮' | '∯' | '∰' | '∱' | '∲' | '∳' | '⨌' | '⋃'
            | '⋂' | '⨁' | '⨂' | '⋁' | '⋀' | '⨆' | '⨄' | '⨅' | '⨃' => {
                OperatorClass::Large
            }
            '(' | '[' | '{' | '⟨' | '⌊' | '⌈' | '⟦' | '⦃' | '⟮' | '⦇' | '⦉' | '⟪' | '⌜' | '⌞' => {
                OperatorClass::Open
            }
            ')' | ']' | '}' | '⟩' | '⌋' | '⌉' | '⟧' | '⦄' | '⟯' | '⦈' | '⦊' | '⟫' | '⌝' | '⌟' => {
                OperatorClass::Close
            }
            '|' | '‖' | '⦀' => OperatorClass::Fence,
            ',' | ';' | '.' => OperatorClass::Punctuation,
            '¬' | '∀' | '∃' | '∄' | '∇' | '√' | '∛' | '∜' | '⅀' => {
                OperatorClass::Prefix
            }
            '∞' | '∂' | '∅' | 'ℵ' | 'ℶ' | 'ℷ' | 'ℸ' | '′' | '″' | '‴' | '⁗' | '…' | '⋯' | '⋮'
            | '⋱' | '⋰' | '∠' | '∡' | '∢' | '△' | '▽' | '°' | '!' | '?' | '@' | '#' | '%' | '&'
            | '\'' | '∴' | '∵' | '⊤' | '♯' | '♭' | '♮' | '★' | '□' | '◇' | '∎' | 'ℏ' | 'ℓ'
            | '℘' | 'ℑ' | 'ℜ' | '⅁' | '⅂' | '⅃' | '⅄' | '\\' => {
                OperatorClass::Ordinary
            }
            _ => return None,
        })
    }

    /// The character for a relation struck through (`\not=` is `≠`), or `None`
    /// when Unicode has no precomposed form for it.
    pub fn negated(character: char) -> Option<char> {
        Some(match character {
            '=' => '≠',
            '<' => '≮',
            '>' => '≯',
            '≤' => '≰',
            '≥' => '≱',
            '≡' => '≢',
            '∼' => '≁',
            '≈' => '≉',
            '≅' => '≇',
            '≃' => '≄',
            '∈' => '∉',
            '∋' => '∌',
            '⊂' => '⊄',
            '⊃' => '⊅',
            '⊆' => '⊈',
            '⊇' => '⊉',
            '∣' => '∤',
            '∥' => '∦',
            '∃' => '∄',
            '≺' => '⊀',
            '≻' => '⊁',
            '⊢' => '⊬',
            '⊨' => '⊭',
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::OperatorDictionary;
    use uast_core::OperatorClass;

    #[test]
    fn operators_have_their_classes() {
        for (character, class) in [
            ('=', OperatorClass::Relation),
            ('∈', OperatorClass::Relation),
            ('→', OperatorClass::Relation),
            ('+', OperatorClass::Binary),
            ('−', OperatorClass::Binary),
            ('∪', OperatorClass::Binary),
            ('∑', OperatorClass::Large),
            ('∫', OperatorClass::Large),
            ('(', OperatorClass::Open),
            ('⟩', OperatorClass::Close),
            ('|', OperatorClass::Fence),
            (',', OperatorClass::Punctuation),
            ('∀', OperatorClass::Prefix),
            ('∞', OperatorClass::Ordinary),
        ] {
            assert_eq!(
                OperatorDictionary::class_of(character),
                Some(class),
                "{character}"
            );
        }
        for character in ['x', 'α', '7', ' '] {
            assert_eq!(OperatorDictionary::class_of(character), None, "{character}");
        }
    }

    #[test]
    fn negations_are_relations() {
        for character in ['=', '∈', '⊆', '≤', '∣'] {
            let negated = OperatorDictionary::negated(character).expect("negation");
            assert_eq!(
                OperatorDictionary::class_of(negated),
                Some(OperatorClass::Relation),
                "{negated}"
            );
        }
        assert_eq!(OperatorDictionary::negated('+'), None);
    }
}
