use crate::Fragment;
use crate::Line;
use crate::fragment_kind::{FragmentKind, push_fragment};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub source: String,
    pub lines: Vec<Line>,
}

impl Document {
    /// Builds a document from already-decoded text, splitting it into
    /// tokenized lines. An empty source yields a document with no lines,
    /// while a lone newline yields two empty lines, mirroring
    /// [`Uast::from_text`](crate::Uast::from_text).
    pub fn new(source: String) -> Self {
        let lines = source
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
            .collect::<Vec<_>>();

        let mut lines = lines;
        if source.ends_with('\n') {
            lines.push(Line {
                fragments: Vec::new(),
                ends_with_newline: false,
            });
        }

        Self { source, lines }
    }
}

fn tokenize(content: &str) -> Vec<Fragment> {
    let mut fragments = Vec::new();
    let mut current = String::new();
    let mut current_kind: Option<FragmentKind> = None;

    for ch in content.chars() {
        let mut kind = FragmentKind::from_char(ch);
        if kind == FragmentKind::CombiningMark {
            kind = match current_kind {
                Some(FragmentKind::Word) => FragmentKind::Word,
                Some(FragmentKind::Number) => FragmentKind::Number,
                _ => FragmentKind::Symbol,
            };
        }

        if current_kind.is_some() && current_kind != Some(kind) {
            push_fragment(&mut fragments, &mut current, current_kind.take());
        }

        current_kind = Some(kind);
        current.push(ch);
    }

    push_fragment(&mut fragments, &mut current, current_kind);
    fragments
}

#[cfg(test)]
mod tests {
    use super::Document;

    #[test]
    fn empty_sources_yield_the_documented_line_boundaries() {
        assert!(Document::new(String::new()).lines.is_empty());

        let lone_newline = Document::new("\n".to_string());
        assert_eq!(lone_newline.lines.len(), 2);
        assert!(
            lone_newline
                .lines
                .iter()
                .all(|line| line.fragments.is_empty())
        );
    }
}
