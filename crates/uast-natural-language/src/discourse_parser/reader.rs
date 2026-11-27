use std::ops::Range;

use uast_core::{NodeId, NodeType, TreeBuilder, TreeError};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Embedder, words};

use super::{span, token};

/// The source being read, and the parts of it in another language.
pub(super) struct Reader<'a> {
    pub(super) source: &'a str,
    pub(super) embedder: Option<&'a dyn Embedder>,
    pub(super) parts: &'a [Range<usize>],
}

impl Reader<'_> {
    /// A `Paragraph` over `source[start..end]`, which begins and ends with a
    /// visible character.
    pub(super) fn paragraph(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let source = self.source;
        let text = &source[start..end];
        let mut children = Vec::new();
        // Sentence boundaries, with any that falls inside an embedded part
        // dropped, so the part stays in one sentence.
        let mut segments: Vec<(usize, usize)> = Vec::new();
        for (offset, segment) in text.split_sentence_bound_indices() {
            let segment_start = start + offset;
            let segment_end = segment_start + segment.len();
            match segments.last_mut() {
                Some(last) if self.inside_part(last.1) => last.1 = segment_end,
                _ => segments.push((segment_start, segment_end)),
            }
        }
        for (segment_start, segment_end) in segments {
            // A sentence boundary can fall at a line break inside a paragraph, and
            // the next line's indentation then leads the segment. White space on
            // either side of the visible text is the paragraph's, not the
            // sentence's, so a sentence spans exactly its visible characters.
            let segment = &source[segment_start..segment_end];
            let visible_start = segment_end - segment.trim_start().len();
            let visible_end = segment_start + segment.trim_end().len();
            if visible_start >= visible_end {
                children.push(token(builder, source, segment_start, segment_end)?);
                continue;
            }
            if segment_start < visible_start {
                children.push(token(builder, source, segment_start, visible_start)?);
            }
            children.push(self.sentence(builder, visible_start, visible_end)?);
            if visible_end < segment_end {
                children.push(token(builder, source, visible_end, segment_end)?);
            }
        }
        builder.push(NodeType::PARAGRAPH, span(start, end), Vec::new(), &children)
    }

    /// Whether `offset` falls strictly inside an embedded part.
    fn inside_part(&self, offset: usize) -> bool {
        self.parts
            .iter()
            .any(|part| part.start < offset && offset < part.end)
    }

    /// A `Sentence` whose children are the word-boundary tokens of its text,
    /// and the subtrees of the embedded parts in it.
    fn sentence(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let mut children = Vec::new();
        let mut cursor = start;
        for part in self.parts {
            if part.start < start || part.end > end {
                continue;
            }
            let Some(embedded) = self.embed(builder, part)? else {
                continue;
            };
            self.words(builder, cursor, part.start, &mut children)?;
            children.push(embedded);
            cursor = part.end;
        }
        self.words(builder, cursor, end, &mut children)?;
        builder.push(NodeType::SENTENCE, span(start, end), Vec::new(), &children)
    }

    /// The word-boundary tokens of `source[start..end]`.
    pub(super) fn words(
        &self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
        children: &mut Vec<NodeId>,
    ) -> Result<(), TreeError> {
        if start >= end {
            return Ok(());
        }
        for piece in words::pieces(&self.source[start..end]) {
            let piece_start = start + piece.offset;
            children.push(token(
                builder,
                self.source,
                piece_start,
                piece_start + piece.text.len(),
            )?);
        }
        Ok(())
    }

    /// The subtree of an embedded part, placed where it is written, or `None`
    /// when it cannot be read.
    fn embed(
        &self,
        builder: &mut TreeBuilder,
        part: &Range<usize>,
    ) -> Result<Option<NodeId>, TreeError> {
        let Some(tree) = self
            .embedder
            .and_then(|embedder| embedder.read(&self.source[part.clone()]))
        else {
            return Ok(None);
        };
        let (Some(body), Some(language)) =
            (tree.body(), tree.node(tree.root()).attribute("language"))
        else {
            return Ok(None);
        };
        let mark = builder.len();
        match builder.graft(
            &tree,
            body,
            part.start as u64,
            vec![("language".to_string(), language.clone())],
        ) {
            Ok(id) => Ok(Some(id)),
            Err(_) => {
                builder.truncate(mark);
                Ok(None)
            }
        }
    }
}
