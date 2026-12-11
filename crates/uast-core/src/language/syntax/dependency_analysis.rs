use super::{Feature, MultiwordToken, SyntacticWord};
use crate::{LanguageError, Span};
use serde::{Deserialize, Serialize};

/// The Universal Dependencies analysis of one sentence: its syntactic words,
/// the multiword tokens that group some of them, and a dependency tree over
/// the words.
///
/// This is an annotation layer over a spine `Sentence` (spec 0001 §10, Q1),
/// not spine nodes, because a syntactic word need not be a contiguous
/// substring of the text and so cannot satisfy INV-2. [`align`](Self::align)
/// ties each token to its span in the source.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DependencyAnalysis {
    pub words: Vec<SyntacticWord>,
    pub multiword_tokens: Vec<MultiwordToken>,
}

impl DependencyAnalysis {
    /// Reads one CoNLL-U sentence block and checks it: word ids run from 1
    /// without gaps, every head names a word, exactly one word is the
    /// `root`, the heads form a tree, and multiword ranges name existing
    /// words without overlapping. Comment lines and empty nodes (enhanced
    /// dependencies, ids such as `8.1`) are skipped.
    pub fn from_conllu(block: &str) -> Result<Self, LanguageError> {
        let mut analysis = Self::default();
        for line in block.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            let [
                id,
                form,
                lemma,
                upos,
                xpos,
                feats,
                head,
                deprel,
                _deps,
                misc,
            ] = columns[..]
            else {
                return Err(error(format!(
                    "{line:?} has {} columns, not 10",
                    columns.len()
                )));
            };
            if id.contains('.') {
                continue;
            }
            if let Some((first, last)) = id.split_once('-') {
                let first = word_index(first)?;
                let last = word_index(last)?;
                if last <= first {
                    return Err(error(format!("multiword range {id} is empty")));
                }
                analysis.multiword_tokens.push(MultiwordToken {
                    form: form.to_string(),
                    first,
                    last,
                    span: None,
                    misc: optional(misc),
                });
                continue;
            }
            let index = word_index(id)?;
            if index != analysis.words.len() {
                return Err(error(format!(
                    "word id {id} follows word {}",
                    analysis.words.len()
                )));
            }
            analysis.words.push(SyntacticWord {
                form: form.to_string(),
                lemma: optional(lemma),
                upos: upos.parse()?,
                xpos: optional(xpos),
                features: features(feats)?,
                head: match head {
                    "0" => None,
                    head => Some(word_index(head)?),
                },
                relation: deprel.parse()?,
                span: None,
                misc: optional(misc),
                concept: None,
                morphemes: Vec::new(),
            });
        }
        analysis.check()?;
        Ok(analysis)
    }

    /// Writes the analysis as a CoNLL-U sentence block. The DEPS column,
    /// which this layer does not model, is written as `_`.
    pub fn to_conllu(&self) -> String {
        let mut out = String::new();
        for (index, word) in self.words.iter().enumerate() {
            if let Some(token) = self.multiword_tokens.iter().find(|t| t.first == index) {
                out.push_str(&format!(
                    "{}-{}\t{}\t_\t_\t_\t_\t_\t_\t_\t{}\n",
                    token.first + 1,
                    token.last + 1,
                    token.form,
                    token.misc.as_deref().unwrap_or("_"),
                ));
            }
            let features = if word.features.is_empty() {
                "_".to_string()
            } else {
                word.features
                    .iter()
                    .map(Feature::to_string)
                    .collect::<Vec<_>>()
                    .join("|")
            };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t_\t{}\n",
                index + 1,
                word.form,
                word.lemma.as_deref().unwrap_or("_"),
                word.upos,
                word.xpos.as_deref().unwrap_or("_"),
                features,
                word.head.map_or(0, |head| head + 1),
                word.relation,
                word.misc.as_deref().unwrap_or("_"),
            ));
        }
        out
    }

    /// The index of the root word.
    pub fn root(&self) -> Option<usize> {
        self.words.iter().position(|word| word.head.is_none())
    }

    /// The words that depend on `head`, in order.
    pub fn dependents(&self, head: usize) -> impl Iterator<Item = usize> + '_ {
        self.words
            .iter()
            .enumerate()
            .filter(move |(_, word)| word.head == Some(head))
            .map(|(index, _)| index)
    }

    /// Finds each token in `source`, which starts at byte `offset` of the
    /// document, and records its span: a multiword token's on the token, any
    /// other word's on the word. Tokens must appear in order, separated only
    /// by whitespace, as CoNLL-U requires of the text it annotates, and
    /// nothing but whitespace may follow the last one.
    pub fn align(&mut self, source: &str, offset: u64) -> Result<(), LanguageError> {
        let mut cursor = 0;
        let mut index = 0;
        while index < self.words.len() {
            let token = self
                .multiword_tokens
                .iter()
                .position(|token| token.first == index);
            let form = match token {
                Some(token) => self.multiword_tokens[token].form.clone(),
                None => self.words[index].form.clone(),
            };
            let skipped = source[cursor..].len() - source[cursor..].trim_start().len();
            let start = cursor + skipped;
            if !source[start..].starts_with(&form) {
                return Err(error(format!(
                    "token {form:?} is not at byte {} of the source",
                    offset + start as u64
                )));
            }
            cursor = start + form.len();
            let span = Span::new(offset + start as u64, offset + cursor as u64)
                .expect("a token ends after it starts");
            match token {
                Some(token) => {
                    self.multiword_tokens[token].span = Some(span);
                    index = self.multiword_tokens[token].last + 1;
                }
                None => {
                    self.words[index].span = Some(span);
                    index += 1;
                }
            }
        }
        let rest = source[cursor..].trim_start();
        if !rest.is_empty() {
            let start = source.len() - rest.len();
            return Err(error(format!(
                "text {rest:?} at byte {} follows the last token",
                offset + start as u64
            )));
        }
        Ok(())
    }

    /// Checks the analysis: one root, heads in range and acyclic, the root
    /// relation only on the root, multiword ranges in order, and every
    /// word's morphemes within its form. [`from_conllu`](Self::from_conllu)
    /// runs it; call it after building or deserializing an analysis.
    pub fn check(&self) -> Result<(), LanguageError> {
        let count = self.words.len();
        let roots = self.words.iter().filter(|word| word.head.is_none()).count();
        if roots != 1 {
            return Err(error(format!("{roots} roots, not 1")));
        }
        for (index, word) in self.words.iter().enumerate() {
            let is_root_relation = word.relation.relation == super::UniversalRelation::Root;
            if word.head.is_none() != is_root_relation {
                return Err(error(format!(
                    "word {} has head {:?} and relation {}",
                    index + 1,
                    word.head.map(|head| head + 1),
                    word.relation
                )));
            }
            for morpheme in &word.morphemes {
                morpheme.check(&word.form)?;
            }
            if word.head.is_some_and(|head| head >= count) {
                return Err(error(format!("word {} has no head word", index + 1)));
            }
        }
        // Every head is now in range, so the walks below can index freely.
        for index in 0..count {
            // Following heads from any word must reach the root within
            // `count` steps; a longer walk has entered a cycle.
            let mut current = index;
            for _ in 0..=count {
                match self.words[current].head {
                    Some(head) => current = head,
                    None => break,
                }
            }
            if self.words[current].head.is_some() {
                return Err(error(format!("word {} is in a cycle", index + 1)));
            }
        }
        let mut previous_last = None;
        for token in &self.multiword_tokens {
            if token.last >= count || previous_last.is_some_and(|last| token.first <= last) {
                return Err(error(format!(
                    "multiword token {:?} names words {}-{} out of order or range",
                    token.form,
                    token.first + 1,
                    token.last + 1
                )));
            }
            previous_last = Some(token.last);
        }
        Ok(())
    }
}

fn error(message: String) -> LanguageError {
    LanguageError(format!("CoNLL-U: {message}"))
}

/// A 1-based CoNLL-U word id as a 0-based index.
fn word_index(id: &str) -> Result<usize, LanguageError> {
    match id.parse::<usize>() {
        Ok(id) if id > 0 => Ok(id - 1),
        _ => Err(error(format!("{id:?} is not a word id"))),
    }
}

fn optional(column: &str) -> Option<String> {
    (column != "_").then(|| column.to_string())
}

fn features(column: &str) -> Result<Vec<Feature>, LanguageError> {
    if column == "_" {
        return Ok(Vec::new());
    }
    column.split('|').map(str::parse).collect()
}

#[cfg(test)]
mod tests {
    use super::DependencyAnalysis;
    use crate::Span;
    use crate::language::syntax::{UPos, UniversalRelation};

    const ZUM: &str = "# text = Er geht zum Markt.
1\tEr\ter\tPRON\tPPER\tCase=Nom|Gender=Masc|Number=Sing|Person=3|PronType=Prs\t2\tnsubj\t_\t_
2\tgeht\tgehen\tVERB\tVVFIN\tMood=Ind|Number=Sing|Person=3|Tense=Pres|VerbForm=Fin\t0\troot\t_\t_
3-4\tzum\t_\t_\t_\t_\t_\t_\t_\t_
3\tzu\tzu\tADP\tAPPR\t_\t5\tcase\t_\t_
4\tdem\tder\tDET\tART\tCase=Dat|Definite=Def|Gender=Masc|Number=Sing|PronType=Art\t5\tdet\t_\t_
5\tMarkt\tMarkt\tNOUN\tNN\tCase=Dat|Gender=Masc|Number=Sing\t2\tobl\t_\tSpaceAfter=No
6\t.\t.\tPUNCT\t$.\t_\t2\tpunct\t_\t_
";

    #[test]
    fn a_contraction_is_one_token_and_two_words() {
        let mut analysis = DependencyAnalysis::from_conllu(ZUM).expect("valid CoNLL-U");
        assert_eq!(analysis.words.len(), 6);
        assert_eq!(analysis.words[2].form, "zu");
        assert_eq!(analysis.words[3].form, "dem");
        assert_eq!(analysis.multiword_tokens[0].form, "zum");
        assert_eq!(analysis.root(), Some(1));
        assert_eq!(analysis.words[1].upos, UPos::Verb);
        assert_eq!(analysis.words[0].features.len(), 5);
        assert_eq!(
            analysis.dependents(1).collect::<Vec<_>>(),
            [0, 4, 5],
            "Er, Markt and . depend on geht"
        );

        analysis.align("Er geht zum Markt.", 100).unwrap();
        assert_eq!(analysis.words[0].span, Span::new(100, 102));
        assert_eq!(analysis.multiword_tokens[0].span, Span::new(108, 111));
        assert_eq!(analysis.words[2].span, None, "zu is inside zum");
        assert_eq!(analysis.words[5].span, Span::new(117, 118));
    }

    #[test]
    fn conllu_round_trips() {
        let analysis = DependencyAnalysis::from_conllu(ZUM).unwrap();
        let written = analysis.to_conllu();
        assert_eq!(DependencyAnalysis::from_conllu(&written).unwrap(), analysis);
    }

    #[test]
    fn subtyped_relations_and_multivalued_features_parse() {
        let block = "1\tWho\twho\tPRON\tWP\tPronType=Rel,Int\t2\tnsubj:pass\t_\t_
2\twas\tbe\tAUX\tVBD\tNumber[psor]=Sing\t0\troot\t_\t_
";
        let analysis = DependencyAnalysis::from_conllu(block).unwrap();
        let relation = &analysis.words[0].relation;
        assert_eq!(relation.relation, UniversalRelation::Nsubj);
        assert_eq!(relation.to_string(), "nsubj:pass");
        assert_eq!(
            analysis.words[0].features[0].to_string(),
            "PronType=Int,Rel"
        );
        assert_eq!(analysis.words[1].features[0].name.as_str(), "Number[psor]");
    }

    #[test]
    fn malformed_analyses_are_errors() {
        let word =
            |id: u32, head: u32, rel: &str| format!("{id}\tw\t_\tX\t_\t_\t{head}\t{rel}\t_\t_\n");
        let cases = [
            (word(1, 0, "root") + &word(2, 0, "root"), "two roots"),
            (
                word(1, 2, "dep") + &word(2, 1, "dep"),
                "a cycle and no root",
            ),
            (
                word(1, 0, "root") + &word(2, 3, "dep") + &word(3, 2, "dep"),
                "a cycle",
            ),
            (word(1, 0, "root") + &word(2, 9, "dep"), "a missing head"),
            (word(1, 0, "root") + &word(3, 1, "dep"), "a gap in the ids"),
            (word(1, 0, "dep"), "a root that is not `root`"),
            (
                word(1, 0, "root") + &word(2, 1, "subj"),
                "an unknown relation",
            ),
            (
                word(1, 0, "root") + "2\tw\t_\tNOUNS\t_\t_\t1\tdep\t_\t_\n",
                "an unknown tag",
            ),
            (
                word(1, 0, "root") + "2\tw\t_\tX\t_\tcase=nom\t1\tdep\t_\t_\n",
                "a lowercase feature",
            ),
            (
                word(1, 0, "root") + "2-5\tww\t_\t_\t_\t_\t_\t_\t_\t_\n" + &word(2, 1, "dep"),
                "a range past the words",
            ),
            ("1\tw\t_\tX\n".to_string(), "too few columns"),
        ];
        for (block, what) in cases {
            assert!(DependencyAnalysis::from_conllu(&block).is_err(), "{what}");
        }
    }

    #[test]
    fn alignment_rejects_text_that_does_not_match() {
        let mut analysis = DependencyAnalysis::from_conllu(ZUM).unwrap();
        assert!(analysis.align("Er ging zum Markt.", 0).is_err());
    }

    #[test]
    fn a_missing_head_behind_a_valid_one_is_an_error() {
        // Word 1 points to word 2, whose head (4) does not exist.
        let block = "1\ta\ta\tX\t_\t_\t2\tdep\t_\t_
2\tb\tb\tX\t_\t_\t4\tdep\t_\t_
3\tc\tc\tX\t_\t_\t0\troot\t_\t_
";
        assert!(DependencyAnalysis::from_conllu(block).is_err());
    }

    #[test]
    fn alignment_rejects_text_after_the_last_token() {
        let mut analysis = DependencyAnalysis::from_conllu(ZUM).unwrap();
        assert!(analysis.align("Er geht zum Markt. Er", 0).is_err());
        assert!(analysis.align("Er geht zum Markt.  \n", 0).is_ok());
    }

    #[test]
    fn a_multiword_token_keeps_its_misc() {
        let block = ZUM.replace(
            "3-4\tzum\t_\t_\t_\t_\t_\t_\t_\t_",
            "3-4\tzum\t_\t_\t_\t_\t_\t_\t_\tSpaceAfter=No",
        );
        let analysis = DependencyAnalysis::from_conllu(&block).unwrap();
        assert_eq!(
            analysis.multiword_tokens[0].misc.as_deref(),
            Some("SpaceAfter=No")
        );
        assert!(
            analysis
                .to_conllu()
                .contains("3-4\tzum\t_\t_\t_\t_\t_\t_\t_\tSpaceAfter=No\n")
        );
    }
}
