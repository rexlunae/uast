use serde::{Deserialize, Serialize};
use uast_core::Uast;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextParser;

impl TextParser {
    pub fn parse(source: impl Into<String>) -> Uast {
        Uast::from_text(source.into())
    }
}

#[cfg(test)]
mod tests {
    use super::TextParser;
    use uast_core::{Fragment, Uast};

    #[test]
    fn parse_delegates_to_the_shared_uast_conversion() {
        let ast = TextParser::parse("hello 42");

        assert_eq!(
            ast,
            Uast::Document(uast_core::Document {
                source: "hello 42".to_string(),
                lines: vec![uast_core::Line {
                    fragments: vec![
                        Fragment::Word("hello".to_string()),
                        Fragment::Whitespace(" ".to_string()),
                        Fragment::Number("42".to_string()),
                    ],
                    ends_with_newline: false,
                }],
            })
        );
    }
}
