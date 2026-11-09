use super::MorphemeKind;
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// One morpheme of a syntactic word.
///
/// Turkish *evlerimde* ("in my houses") is *ev* + *-ler* + *-im* + *-de*;
/// Arabic *kātib* ("writer") is the root *k-t-b* interleaved with the
/// pattern *-ā-i-*. Each morpheme records where its surface material lies in
/// the word, so a discontinuous root or a circumfix is one morpheme with
/// several segments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Morpheme {
    /// The morpheme's underlying or citation form, such as `-lAr` or `ktb`.
    pub form: String,
    pub kind: MorphemeKind,
    /// The byte ranges of the word's form that realize the morpheme, in
    /// order. A zero morpheme, such as an unmarked singular, has none.
    pub segments: Vec<Range<usize>>,
    /// A Leipzig-style gloss, such as `PL` or `1SG.POSS`.
    pub gloss: Option<String>,
}

impl Morpheme {
    /// Checks the segments against `word`, the form of the word the morpheme
    /// belongs to: each is non-empty, on character boundaries, inside the
    /// word, after the one before it, and only discontinuous kinds have more
    /// than one.
    pub fn check(&self, word: &str) -> Result<(), LanguageError> {
        let error = |what: &str| {
            Err(LanguageError(format!(
                "morpheme {:?} of {word:?} {what}",
                self.form
            )))
        };
        if self.segments.len() > 1 && !self.kind.may_be_discontinuous() {
            return error(&format!(
                "is a {:?} with {} segments",
                self.kind,
                self.segments.len()
            ));
        }
        let mut previous_end = 0;
        for segment in &self.segments {
            if segment.start >= segment.end || segment.end > word.len() {
                return error(&format!("has segment {segment:?} outside the word"));
            }
            if !word.is_char_boundary(segment.start) || !word.is_char_boundary(segment.end) {
                return error(&format!("has segment {segment:?} inside a character"));
            }
            if segment.start < previous_end {
                return error(&format!("has segment {segment:?} out of order"));
            }
            previous_end = segment.end;
        }
        Ok(())
    }

    /// The surface text of each segment.
    pub fn surface<'a>(&self, word: &'a str) -> Vec<&'a str> {
        self.segments
            .iter()
            .filter_map(|segment| word.get(segment.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn morpheme(kind: MorphemeKind, segments: &[(usize, usize)]) -> Morpheme {
        Morpheme {
            form: "x".to_string(),
            kind,
            segments: segments.iter().map(|&(start, end)| start..end).collect(),
            gloss: None,
        }
    }

    #[test]
    fn a_discontinuous_root_spans_the_word() {
        // kātib: k ā t i b, with ā two bytes.
        let word = "kātib";
        let root = Morpheme {
            form: "ktb".to_string(),
            kind: MorphemeKind::Root,
            segments: vec![0..1, 3..4, 5..6],
            gloss: Some("write".to_string()),
        };
        root.check(word).unwrap();
        assert_eq!(root.surface(word), ["k", "t", "b"]);
        let pattern = morpheme(MorphemeKind::Transfix, &[(1, 3), (4, 5)]);
        pattern.check(word).unwrap();
        assert_eq!(pattern.surface(word), ["ā", "i"]);
    }

    #[test]
    fn segments_are_checked() {
        let word = "kātib";
        let cases = [
            (
                morpheme(MorphemeKind::Suffix, &[(0, 1), (3, 4)]),
                "split suffix",
            ),
            (
                morpheme(MorphemeKind::Root, &[(2, 3)]),
                "inside a character",
            ),
            (morpheme(MorphemeKind::Root, &[(3, 3)]), "empty"),
            (morpheme(MorphemeKind::Root, &[(5, 7)]), "past the end"),
            (
                morpheme(MorphemeKind::Root, &[(3, 4), (0, 1)]),
                "out of order",
            ),
        ];
        for (morpheme, what) in cases {
            assert!(morpheme.check(word).is_err(), "{what}");
        }
        morpheme(MorphemeKind::Suffix, &[]).check(word).unwrap();
    }
}
