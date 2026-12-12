//! Word boundaries for every script, including the ones written without spaces.

use icu_segmenter::WordSegmenter;
use icu_segmenter::options::WordBreakInvariantOptions;

/// The pieces of `text` between Unicode word boundaries, with their byte
/// offsets, covering the text exactly: concatenating them gives `text` back.
///
/// Boundaries come from ICU4X's word segmenter, which follows UAX #29 and adds
/// a dictionary for the scripts that do not put spaces between words — Thai,
/// Lao, Khmer, Burmese, Chinese and Japanese — so `ไปโรงเรียนแล้ว` is three words
/// rather than twelve letters. Each piece says whether it is word-like (a word,
/// number or ideographic run) or not (white space, punctuation, symbols).
pub(crate) fn pieces(text: &str) -> Vec<Piece<'_>> {
    let segmenter = WordSegmenter::new_dictionary(WordBreakInvariantOptions::default());
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut boundaries = segmenter.segment_str(text).iter_with_word_type();
    // The first boundary is always offset 0.
    boundaries.next();
    for (end, word_type) in boundaries {
        pieces.push(Piece {
            offset: start,
            text: &text[start..end],
            word_like: word_type.is_word_like()
                || text[start..end].chars().any(char::is_alphanumeric),
        });
        start = end;
    }
    pieces
}

/// One piece of text between two word boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece<'a> {
    pub offset: usize,
    pub text: &'a str,
    pub word_like: bool,
}

#[cfg(test)]
mod tests {
    use super::pieces;

    fn words(text: &str) -> Vec<&str> {
        pieces(text)
            .into_iter()
            .filter(|piece| piece.word_like)
            .map(|piece| piece.text)
            .collect()
    }

    #[test]
    fn scripts_without_spaces_split_into_words() {
        assert_eq!(words("ไปโรงเรียนแล้ว"), ["ไป", "โรงเรียน", "แล้ว"]);
        assert_eq!(words("我们今天去学校"), ["我们", "今天", "去", "学校"]);
        assert_eq!(words("日本語の文章です"), ["日本語", "の", "文章", "です"]);
        assert_eq!(words("ຂ້ອຍໄປໂຮງຮຽນ"), ["ຂ້ອຍ", "ໄປ", "ໂຮງຮຽນ"]);
        assert_eq!(words("ខ្ញុំទៅសាលារៀន"), ["ខ្ញុំ", "ទៅ", "សាលារៀន"]);
        assert_eq!(words("ကျွန်တော်ကျောင်းသွားတယ်").len(), 4);
    }

    #[test]
    fn spaced_scripts_keep_their_boundaries() {
        assert_eq!(words("Hello, world 42!"), ["Hello", "world", "42"]);
        assert_eq!(words("dámelo İstanbul'da"), ["dámelo", "İstanbul'da"]);
        // Indic abugida words ending in vowel signs or combining marks (`ा`, `ं`, `ै`)
        // remain word-like even when ICU4X's last-codepoint word type reports None.
        assert_eq!(words("घर बड़ा नहीं है।"), ["घर", "बड़ा", "नहीं", "है"]);
    }

    #[test]
    fn pieces_cover_the_text_exactly() {
        for text in ["", "  a  b ", "ไปโรงเรียนแล้ว。", "👩‍👩‍👧 x²+y²", "a\u{0301}b"]
        {
            let joined: String = pieces(text).iter().map(|piece| piece.text).collect();
            assert_eq!(joined, text);
            let mut offset = 0;
            for piece in pieces(text) {
                assert_eq!(piece.offset, offset);
                offset += piece.text.len();
            }
        }
    }
}
