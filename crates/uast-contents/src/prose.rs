//! Prose: text in a human language.

use uast_core::{LanguageTag, Tree};
use uast_natural_language::{DiscourseParser, Embedder, NaturalLanguageParser};

/// `text` read as discourse in the language it is written in (`und` when
/// that is not decided), with the parts `embedder` finds as their own
/// subtrees.
pub(crate) fn read(text: &str, embedder: Option<&dyn Embedder>) -> Option<Tree> {
    let analysis = NaturalLanguageParser::parse(text);
    let language = match analysis.best() {
        Some(best) if analysis.is_decided() => best.tag().clone(),
        _ => LanguageTag::undetermined(),
    };
    match embedder {
        Some(embedder) => DiscourseParser::parse_embedding(text, &language, embedder).ok(),
        None => DiscourseParser::parse(text, &language).ok(),
    }
}

/// Whether a string's value reads as words rather than as an identifier, a
/// path, a key or a mode: every word is letters (with inner `'`, `’` or `-`)
/// or a number, between ordinary punctuation, and there is more than one
/// word, or the one word is capitalised (`"Cancel"`) or written in a script
/// other than Latin.
pub(crate) fn looks_like_prose(text: &str) -> bool {
    let mut words = 0;
    let mut lettered = false;
    for word in text.split_whitespace() {
        let core = word.trim_matches(|c: char| {
            matches!(
                c,
                '.' | ','
                    | ';'
                    | ':'
                    | '!'
                    | '?'
                    | '"'
                    | '\''
                    | '('
                    | ')'
                    | '…'
                    | '“'
                    | '”'
                    | '‘'
                    | '’'
                    | '«'
                    | '»'
                    | '¿'
                    | '¡'
                    | '。'
                    | '、'
                    | '，'
                    | '！'
                    | '？'
            )
        });
        if core.is_empty() {
            continue;
        }
        let is_number = core
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',');
        let is_word = core
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-'))
            && core.chars().next().is_some_and(char::is_alphabetic);
        if !is_word && !is_number {
            return false;
        }
        lettered |= is_word;
        words += 1;
    }
    if !lettered {
        return false;
    }
    words > 1 || {
        let first = text.trim_start().chars().next();
        first.is_some_and(char::is_uppercase)
            || text.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
    }
}

#[cfg(test)]
mod tests {
    use super::looks_like_prose;

    #[test]
    fn words_are_prose_and_identifiers_are_not() {
        for prose in [
            "Hello, world!",
            "Cancel",
            "Could not open the file.",
            "Größe ändern",
            "保存",
        ] {
            assert!(looks_like_prose(prose), "{prose}");
        }
        for code in [
            "rb",
            "utf-8",
            "__main__",
            "foo_bar",
            "/usr/lib",
            "a=b",
            "x.y",
            "42",
            "--verbose",
        ] {
            assert!(!looks_like_prose(code), "{code}");
        }
    }
}
