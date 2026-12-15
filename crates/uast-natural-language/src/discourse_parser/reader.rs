use std::ops::Range;

use uast_core::{AttributeKey, NodeId, NodeType, TreeBuilder, TreeError};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Embedder, words};

use super::{line_break_weight, span, token};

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
        // Sentence boundaries, with any that falls inside an embedded part or
        // inside a Japanese corner-bracket quotation (`「...」と...`) dropped so
        // the quoted clause stays inside its enclosing sentence.
        let mut segments: Vec<(usize, usize)> = Vec::new();
        for (offset, segment) in text.split_sentence_bound_indices() {
            let segment_start = start + offset;
            let segment_end = segment_start + segment.len();
            let continues_quote = segments.last().is_some_and(|last| {
                let prior = &source[last.0..last.1];
                let rest = &source[segment_start..end];
                has_unclosed_quote(prior, rest)
                    || (prior.ends_with(['」', '』']) && segment.starts_with('と'))
                    || (prior.ends_with(['"', '”', '»']) && segment.starts_with('.'))
            });
            match segments.last_mut() {
                Some(last) if self.inside_part(last.1) || continues_quote => last.1 = segment_end,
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
        let (Some(body), Some(language)) = (
            tree.body(),
            tree.node(tree.root()).attribute(AttributeKey::Language),
        ) else {
            return Ok(None);
        };
        let mark = builder.len();
        match builder.graft(
            &tree,
            body,
            part.start as u64,
            vec![(AttributeKey::Language.into(), language.clone())],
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
/// the stanza.
///
/// Every separator that [`line_break_weight`](super::line_break_weight) calls a
/// line break ends a line -- LF, CR, CRLF, VT, FF, NEL and U+2028 -- not LF
/// alone. A verse line that ends in a bare CR or U+2028 is still a line, and
/// splitting on one character would merge it with the next.
fn line_spans(source: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut line_start = start;
    let mut cursor = start;
    let mut previous = None;
    for (offset, character) in source[start..end].char_indices() {
        let at = start + offset;
        // One break ends a line; a paragraph separator (weight 2) is the
        // stanza's, and never reaches this reader.
        if line_break_weight(character, previous) == 1 {
            push_visible(source, line_start, at, &mut spans);
            line_start = at + character.len_utf8();
        }
        cursor = at + character.len_utf8();
        previous = Some(character);
    }
    if line_start < end || cursor < end {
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

/// Whether `prior` currently has an unclosed quotation that is closed later in
/// `rest` (covering CJK corner brackets, curly quotes, guillemets, and balanced
/// ASCII double quotes). Checking `rest` ensures an unmatched stray quote never
/// merges unrelated sentences across the paragraph.
fn has_unclosed_quote(prior: &str, rest: &str) -> bool {
    let mut single_cjk = 0usize;
    let mut double_cjk = 0usize;
    let mut curly_double = 0usize;
    let mut guillemet = 0usize;
    let mut ascii_double_odd = false;
    for ch in prior.chars() {
        match ch {
            '「' => single_cjk += 1,
            '」' => single_cjk = single_cjk.saturating_sub(1),
            '『' => double_cjk += 1,
            '』' => double_cjk = double_cjk.saturating_sub(1),
            '“' => curly_double += 1,
            '”' => curly_double = curly_double.saturating_sub(1),
            '«' => guillemet += 1,
            '»' => guillemet = guillemet.saturating_sub(1),
            '"' => ascii_double_odd = !ascii_double_odd,
            _ => {}
        }
    }
    (single_cjk > 0 && rest.contains('」'))
        || (double_cjk > 0 && rest.contains('』'))
        || (curly_double > 0 && rest.contains('”'))
        || (guillemet > 0 && rest.contains('»'))
        || (ascii_double_odd && rest.contains('"'))
}
