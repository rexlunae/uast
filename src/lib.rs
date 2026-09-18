#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uast {
    Empty,
    Document(Document),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub source: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub fragments: Vec<Fragment>,
    pub ends_with_newline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fragment {
    Word(String),
    Number(String),
    Whitespace(String),
    Symbol(String),
}

impl From<String> for Uast {
    fn from(value: String) -> Self {
        if value.is_empty() {
            return Self::Empty;
        }

        let lines = value
            .split_inclusive('\n')
            .map(|raw_line| {
                let ends_with_newline = raw_line.ends_with('\n');
                let content = raw_line.strip_suffix('\n').unwrap_or(raw_line);
                let content = if ends_with_newline {
                    content.strip_suffix('\r').unwrap_or(content)
                } else {
                    content
                };

                Line {
                    fragments: tokenize(content),
                    ends_with_newline,
                }
            })
            .collect();

        Self::Document(Document {
            source: value,
            lines,
        })
    }
}

fn tokenize(content: &str) -> Vec<Fragment> {
    let mut fragments = Vec::new();
    let mut current = String::new();
    let mut current_kind: Option<FragmentKind> = None;

    for ch in content.chars() {
        let kind = FragmentKind::from_char(ch);

        if current_kind.is_some() && current_kind != Some(kind) {
            push_fragment(&mut fragments, &mut current, current_kind.take());
        }

        current_kind = Some(kind);
        current.push(ch);
    }

    push_fragment(&mut fragments, &mut current, current_kind);
    fragments
}

fn push_fragment(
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FragmentKind {
    Word,
    Number,
    Whitespace,
    Symbol,
}

impl FragmentKind {
    fn from_char(ch: char) -> Self {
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

#[cfg(test)]
mod tests {
    use super::{Fragment, Uast};

    #[test]
    fn from_string_creates_empty_uast_for_empty_input() {
        let ast = Uast::from(String::new());
        assert_eq!(ast, Uast::Empty);
    }

    #[test]
    fn from_string_preserves_line_structure() {
        let ast = Uast::from("hello, world\n42".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(document.source, "hello, world\n42");
        assert_eq!(document.lines.len(), 2);

        assert_eq!(
            document.lines[0].fragments,
            vec![
                Fragment::Word("hello".to_string()),
                Fragment::Symbol(",".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("world".to_string())
            ]
        );
        assert!(document.lines[0].ends_with_newline);

        assert_eq!(
            document.lines[1].fragments,
            vec![Fragment::Number("42".to_string())]
        );
        assert!(!document.lines[1].ends_with_newline);
    }

    #[test]
    fn from_string_supports_unicode_words() {
        let ast = Uast::from("naïve café".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![
                Fragment::Word("naïve".to_string()),
                Fragment::Whitespace(" ".to_string()),
                Fragment::Word("café".to_string())
            ]
        );
    }

    #[test]
    fn from_string_handles_crlf_line_endings() {
        let ast = Uast::from("alpha\r\nbeta".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Word("alpha".to_string())]
        );
        assert!(document.lines[0].ends_with_newline);
        assert_eq!(
            document.lines[1].fragments,
            vec![Fragment::Word("beta".to_string())]
        );
        assert!(!document.lines[1].ends_with_newline);
    }

    #[test]
    fn from_string_supports_unicode_numbers() {
        let ast = Uast::from("१२3".to_string());

        let Uast::Document(document) = ast else {
            panic!("expected document");
        };

        assert_eq!(
            document.lines[0].fragments,
            vec![Fragment::Number("१२3".to_string())]
        );
    }
}
