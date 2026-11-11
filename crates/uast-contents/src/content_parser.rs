//! The reader that recognises the language of a run of literal text.

use serde::{Deserialize, Serialize};
use uast_core::{Tree, Uast};
use uast_json::JsonParser;
use uast_treesitter::{Content, ContentReader};
use uast_xml::XmlParser;

use crate::{FormatEmbedder, prose, regex_reader, sql_reader, tiling};

/// Reads string literals, docstrings and comments in the language they hold.
///
/// See the [crate documentation](crate) for what is recognised. Recognition
/// is deterministic: a structured language is accepted only when its own
/// parser reads the whole text, and prose only when the text is made of words.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentParser;

impl ContentReader for ContentParser {
    fn read(&self, content: &Content<'_>) -> Option<Tree> {
        let text = content.text;
        if text.trim().is_empty() {
            return None;
        }
        if content.role.is_commentary() {
            return prose::read(text, None);
        }
        if content
            .callee
            .is_some_and(regex_reader::is_regex_constructor)
            && let Some(tree) = regex_reader::read(text)
        {
            return Some(tree);
        }
        if !content.interpolated
            && let Some(tree) = structured(text)
        {
            return Some(tree);
        }
        let format = FormatEmbedder::for_host(content.host);
        if format.has_placeholders(text) {
            return prose::read(text, Some(&format));
        }
        prose::looks_like_prose(text).then(|| prose::read(text, None))?
    }
}

/// `text` read as JSON, XML or SQL, when one of them reads all of it.
fn structured(text: &str) -> Option<Tree> {
    let first = text.chars().next()?;
    let last = text.chars().next_back()?;
    match (first, last) {
        ('{', '}') | ('[', ']') => match JsonParser::parse(text) {
            Ok(Uast::Tree(tree)) => tiling::fill(&tree, text),
            _ => None,
        },
        ('<', '>') => XmlParser::parse_tree(text)
            .ok()
            .and_then(|tree| tiling::fill(&tree, text)),
        _ => sql_reader::read(text),
    }
}
