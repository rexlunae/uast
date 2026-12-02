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

    /// A `Stanza` over `source[start..end]`, which holds line-structured text.
    ///
    /// A stanza is the largest run of lines that white space alone separates
    /// from its neighbours; the caller splits on paragraph breaks, so what
    /// arrives here is one such run. Every line is a `Line`, and the white
    /// space that ends it belongs to the `Stanza`, exactly as the white space
    /// around a sentence belongs to its `Paragraph`.
    pub(super) fn stanza(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let mut children = Vec::new();
        let mut cursor = start;
        for (line_start, line_end) in line_spans(self.source, start, end) {
            if cursor < line_start {
                children.push(token(builder, self.source, cursor, line_start)?);
            }
            children.push(self.line(builder, line_start, line_end)?);
            cursor = line_end;
        }
        if cursor < end {
            children.push(token(builder, self.source, cursor, end)?);
        }
        builder.push(NodeType::STANZA, span(start, end), Vec::new(), &children)
    }

    /// A `Line` whose children are its clauses.
    ///
    /// A verse line is a unit of its own even when it is not a sentence: it may
    /// hold one clause, or several, or a fragment with no main verb at all.
    /// Sentence boundaries would put a line break inside a sentence, so they are
    /// used here to find clauses instead, and a line with no boundary inside it
    /// is one `Clause` over its visible text.
    pub(super) fn line(
        &mut self,
        builder: &mut TreeBuilder,
        start: usize,
        end: usize,
    ) -> Result<NodeId, TreeError> {
        let mut children = Vec::new();
        let mut cursor = start;
        for (clause_start, clause_end) in clause_spans(self.source, start, end) {
            if cursor < clause_start {
                children.push(token(builder, self.source, cursor, clause_start)?);
            }
            children.push(self.clause(builder, clause_start, clause_end)?);
            cursor = clause_end;
        }
        if cursor < end {
            children.push(token(builder, self.source, cursor, end)?);
        }
        builder.push(NodeType::LINE, span(start, end), Vec::new(), &children)
    }

    /// A `Clause`: the visible text of `source[start..end]`, read as words and
    /// embedded parts.
    ///
    /// Its completeness is not assumed either way. A verse clause is often a
    /// deliberate fragment, so the node states what it is -- a clause -- and
    /// leaves completeness to an analysis that has evidence for it. Marking a
    /// fragment as a failed sentence would report a parse error where the text
    /// is simply not a sentence.
    fn clause(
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
        builder.push(NodeType::CLAUSE, span(start, end), Vec::new(), &children)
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

/// The visible span of each line in `source[start..end]`.
///
/// A line is the text between line breaks, trimmed of the white space at its
/// edges: that white space is the stanza's, so a `Line` covers exactly its
/// visible characters. An empty line yields nothing, which leaves its break to
/// the stanza. `\r\n` ends one line, not two.
fn line_spans(source: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut cursor = start;
    let mut line_start = start;
    let text = &source[start..end];
    for (offset, character) in text.char_indices() {
        if character != '\n' {
            continue;
        }
        let line_end = start + offset;
        push_visible(source, line_start, line_end, &mut spans);
        line_start = line_end + 1;
        cursor = line_start;
    }
    if cursor < end {
        push_visible(source, line_start, end, &mut spans);
    }
    spans
}

/// Adds `source[start..end]` to `spans` when it has visible characters.
fn push_visible(source: &str, start: usize, end: usize, spans: &mut Vec<(usize, usize)>) {
    let text = &source[start..end];
    let visible_start = start + (text.len() - text.trim_start().len());
    let visible_end = start + text.trim_end().len();
    if visible_start < visible_end {
        spans.push((visible_start, visible_end));
    }
}

/// The visible span of each clause in a verse line.
///
/// A clause ends where a sentence would, but a line break inside the interval
/// does not start a new clause: the line already bounds it. A line with no
/// boundary inside it is one clause.
fn clause_spans(source: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut cursor = start;
    for (offset, segment) in source[start..end].split_sentence_bound_indices() {
        let segment_start = start + offset;
        let segment_end = segment_start + segment.len();
        push_visible(source, cursor.max(segment_start), segment_end, &mut spans);
        cursor = segment_end;
    }
    if spans.is_empty() {
        push_visible(source, start, end, &mut spans);
    }
    spans
}
