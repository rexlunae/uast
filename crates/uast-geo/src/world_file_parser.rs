use crate::{WorldFile, WorldFileError};
use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeType, Ordinate, Span, TokenKind, Tree, TreeBuilder};

/// A reader for world files: six numbers, one per line.
///
/// The tree keeps every number as a `Number` leaf over its text and every run of
/// whitespace as a token, so the file is written back unchanged.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldFileParser;

impl WorldFileParser {
    /// Reads a world file into its tree and its coefficients.
    pub fn parse(source: &str) -> Result<(Tree, WorldFile), WorldFileError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::new();
        let mut values = Vec::new();
        let bytes = source.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let start = at;
            let white = bytes[at].is_ascii_whitespace();
            while at < bytes.len() && bytes[at].is_ascii_whitespace() == white {
                at += 1;
            }
            let span = Span::new(start as u64, at as u64).unwrap_or(Span::EMPTY);
            if white {
                children.push(builder.push_leaf(
                    NodeType::TOKEN,
                    span,
                    vec![(
                        "kind".to_string(),
                        AttributeValue::Text(TokenKind::Whitespace.as_str().to_string()),
                    )],
                )?);
                continue;
            }
            let text = &source[start..at];
            // `f64::from_str` also takes `NaN` and `inf`, which no affine
            // transform can hold, so only finite numbers are accepted.
            let value: f64 = text
                .parse()
                .ok()
                .filter(|value: &f64| value.is_finite())
                .ok_or(WorldFileError::BadNumber { offset: start })?;
            values.push(Ordinate::new(value));
            children.push(builder.push_leaf(
                NodeType::NUMBER,
                span,
                vec![("value".to_string(), AttributeValue::Text(text.to_string()))],
            )?);
        }
        let [a, d, b, e, c, f] = values[..] else {
            return Err(WorldFileError::NotSixNumbers {
                found: values.len(),
            });
        };
        let whole = Span::new(0, source.len() as u64).unwrap_or(Span::EMPTY);
        let body = builder.push(
            NodeType::GROUP,
            whole,
            vec![(
                "role".to_string(),
                AttributeValue::Text("world-file".to_string()),
            )],
            &children,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            whole,
            vec![(
                "language".to_string(),
                AttributeValue::Text("code:world-file".to_string()),
            )],
            &[body],
        )?;
        Ok((builder.finish(root)?, WorldFile { a, d, b, e, c, f }))
    }
}

#[cfg(test)]
mod tests {
    use super::WorldFileParser;
    use crate::WorldFileError;

    #[test]
    fn six_numbers_map_pixels_to_the_world() {
        let text = "30.0\n0.0\n0.0\n-30.0\n500015.0\n4199985.0\n";
        let (tree, world) = WorldFileParser::parse(text).expect("the file reads");
        tree.check().expect("the tree is well formed");
        assert_eq!(world.pixel_to_world(0.0, 0.0), (500_015.0, 4_199_985.0));
        assert_eq!(world.pixel_to_world(10.0, 2.0), (500_315.0, 4_199_925.0));
        assert_eq!(world.to_text(), "30\n0\n0\n-30\n500015\n4199985\n");
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(
            WorldFileParser::parse("1\n2\n3\n"),
            Err(WorldFileError::NotSixNumbers { found: 3 })
        );
        assert_eq!(
            WorldFileParser::parse("1\n2\nx\n"),
            Err(WorldFileError::BadNumber { offset: 4 })
        );
        assert_eq!(
            WorldFileParser::parse("1\n0\n0\nNaN\n0\n0\n"),
            Err(WorldFileError::BadNumber { offset: 6 })
        );
    }
}
