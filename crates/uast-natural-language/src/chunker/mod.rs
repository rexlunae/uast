use uast_core::{
    DependencyAnalysis, DependencyRelation, Feature, FeatureName, FeatureValue, LanguageError,
    LanguageTag, MultiwordToken, NodeId, NodeType, Side, Span, SyntacticWord, TokenKind, Tree,
    UPos, UniversalRelation,
};

mod clause_order;
mod nominal_reading;
mod phrase;
mod word;

use crate::{CaseMarking, Morphology, Piece, WordUnits};
use nominal_reading::{NominalCandidates, NominalReading};
use phrase::{Phrase, phrase_role};
use word::Word;

use crate::{Catalog, DiscourseParser, LanguageProfile};
pub use clause_order::ClauseOrder;

/// Reads one sentence into a shallow dependency analysis.
///
/// This is the small end of parsing: the clause shapes it knows are a subject
/// and a predicate, with a copula or a verb, an object or a prepositional
/// phrase -- and it refuses everything else, naming the word it stopped at.
/// Words come from a lexicon, so a word the dictionary does not have is refused
/// too: a tag guessed from spelling would be a parse nobody could check.
///
/// What it reads, it reads in the shape the Universal Dependencies layer
/// expects, so a tree from here can be transferred, realized, or written into a
/// treebank's format without a second model in between.
#[derive(Debug, Clone, Copy)]
pub struct Chunker<'a> {
    catalog: &'a Catalog,
    profile: &'a LanguageProfile,
}

struct QuotedComplement {
    analysis: DependencyAnalysis,
    open: (String, Span),
    close: (String, Span),
    mark: Option<(String, Span)>,
}

/// Whether `word` is a change-of-state copular verb (`become`, `なる`, `werden`).
fn is_become_verb(word: &Word) -> bool {
    word.concept
        .as_ref()
        .is_some_and(|c| c.as_str() == "uast:become")
        || matches!(word.lemma.as_str(), "become" | "なる" | "werden")
}

/// Whether `word` is a ditransitive verb that takes a double-object
/// (`Iobj` + `Obj`) frame such as *give the child the book* / *даёт ребёнку книгу*.
fn is_ditransitive_verb(word: &Word) -> bool {
    word.concept
        .as_ref()
        .is_some_and(|c| matches!(c.as_str(), "uast:give" | "uast:send"))
        || matches!(
            word.lemma.as_str(),
            "give"
                | "geben"
                | "давать"
                | "дать"
                | "dawać"
                | "давати"
                | "dávat"
                | "dar"
                | "donner"
                | "doni"
        )
}

/// Whether `word` is a modal, future, or dummy-do auxiliary that cannot serve
/// as a bare copula (`UniversalRelation::Cop`) in verbal-predicate languages.
fn is_non_copula_aux(word: &Word) -> bool {
    word.concept.as_ref().is_some_and(|c| {
        matches!(
            c.as_str(),
            "uast:will_aux"
                | "uast:would_aux"
                | "uast:cnd_part"
                | "uast:can_modal"
                | "uast:must_modal"
                | "uast:may_modal"
                | "uast:need_modal"
                | "uast:should_modal"
                | "uast:prohibit_modal"
                | "uast:do_aux"
                | "uast:have_aux"
                | "uast:subj_concord"
        )
    })
}

/// Whether `word` is an infinitive-taking modal or future auxiliary.
fn is_modal_or_future_aux(word: &Word) -> bool {
    word.concept.as_ref().is_some_and(|c| {
        matches!(
            c.as_str(),
            "uast:can_modal"
                | "uast:must_modal"
                | "uast:may_modal"
                | "uast:need_modal"
                | "uast:should_modal"
                | "uast:prohibit_modal"
                | "uast:will_aux"
                | "uast:would_aux"
        ) || (*c == uast_core::ConceptId::COPULA
            && word.features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Fut")
            }))
    })
}

/// Whether `word` is an analytic conditional particle (`uast:cnd_part`, e.g. Russian `бы`).
fn is_cnd_part(word: &Word) -> bool {
    word.concept
        .as_ref()
        .is_some_and(|c| c.as_str() == "uast:cnd_part")
}

/// Whether `word` is a control/desiderative verb taking an infinitival `Xcomp`
/// complement (e.g. English `want to <V>`, Russian `хотеть <V>`, German `wollen`,
/// French `vouloir`, Spanish `querer`, Esperanto `voli`).
fn is_xcomp_inf_verb(word: &Word) -> bool {
    word.concept.as_ref().is_some_and(|c| {
        matches!(
            c.as_str(),
            "uast:want"
                | "uast:begin"
                | "uast:try"
                | "uast:decide"
                | "uast:learn"
                | "uast:forget"
                | "uast:promise"
                | "uast:plan"
                | "uast:intend"
        )
    })
}

/// Whether `word` is a subject-control verb whose infinitival `Xcomp` takes
/// a language-specific marker (`to` EN, extraposed `zu` DE, `à`/`de` FR, `a` ES).
fn is_marked_xcomp_verb(word: &Word) -> bool {
    word.upos == UPos::Verb
        && word.concept.as_ref().is_some_and(|c| {
            matches!(
                c.as_str(),
                "uast:begin"
                    | "uast:try"
                    | "uast:decide"
                    | "uast:learn"
                    | "uast:forget"
                    | "uast:promise"
                    | "uast:plan"
                    | "uast:intend"
            )
        })
}

/// Resolves the local or subject-controlled subject (`Nsubj`) of `verb_idx`,
/// walking up through subject-control `Xcomp` edges (`uast:want`, e.g. French
/// `Je veux me voir.` -> `je`, English `I want to see myself.` -> `I`).
pub(crate) fn controlling_subject(nodes: &[SyntacticWord], verb_idx: usize) -> Option<usize> {
    if let Some(subj) = nodes.iter().position(|dep| {
        dep.head == Some(verb_idx) && dep.relation.relation == UniversalRelation::Nsubj
    }) {
        return Some(subj);
    }
    let mut curr = verb_idx;
    let mut steps = 0;
    while steps < nodes.len() && nodes[curr].relation.relation == UniversalRelation::Xcomp {
        let parent = nodes[curr].head?;
        let is_subject_control = nodes[parent].concept.as_ref().is_some_and(|c| {
            matches!(
                c.as_str(),
                "uast:want"
                    | "uast:ready"
                    | "uast:happy"
                    | "uast:begin"
                    | "uast:try"
                    | "uast:decide"
                    | "uast:learn"
                    | "uast:forget"
                    | "uast:promise"
                    | "uast:plan"
                    | "uast:intend"
            )
        });
        if !is_subject_control {
            break;
        }
        if let Some(subj) = nodes.iter().position(|dep| {
            dep.head == Some(parent) && dep.relation.relation == UniversalRelation::Nsubj
        }) {
            return Some(subj);
        }
        curr = parent;
        steps += 1;
    }
    None
}

/// Whether `word` is an infinitive marker particle (`uast:inf_to`, English `to` / German `zu`).
fn is_inf_to_part(word: &Word) -> bool {
    word.upos == UPos::Part
        && word
            .concept
            .as_ref()
            .is_some_and(|c| c.as_str() == "uast:inf_to")
}

/// Whether `word` is a predicative adjective that governs an infinitival
/// `Xcomp` complement (`ready`/`готов`/`bereit`/`prêt`/`listo`/`preta`,
/// `happy`/`рад`/`froh`/`content`/`contento`/`feliĉa`).
fn is_xcomp_inf_adj(word: &Word) -> bool {
    word.upos == UPos::Adj
        && word
            .concept
            .as_ref()
            .is_some_and(|c| matches!(c.as_str(), "uast:ready" | "uast:happy"))
}

/// Returns the index of the first `,` token outside any balanced quotation.
fn find_comma_outside_quotes(tokens: &[(String, TokenKind, Span)]) -> Option<usize> {
    let mut double_ascii = false;
    let mut curly = 0usize;
    let mut guillemet = 0usize;
    for (idx, (tok, kind, _)) in tokens.iter().enumerate() {
        match tok.as_str() {
            "\"" => double_ascii = !double_ascii,
            "“" => curly += 1,
            "”" => curly = curly.saturating_sub(1),
            "«" => guillemet += 1,
            "»" => guillemet = guillemet.saturating_sub(1),
            "," if *kind == TokenKind::Symbol && !double_ascii && curly == 0 && guillemet == 0 => {
                return Some(idx);
            }
            _ => {}
        }
    }
    None
}

/// Appends extracted direct-quoted complements as `ccomp` children of the
/// governing verbal predicate closest to each quotation in source order, with
/// `PunctSide=Ini`/`Fin` quotes and any quotative `mark`.
fn attach_quoted_ccomps(
    analysis: &mut DependencyAnalysis,
    quoted_ccomps: Vec<QuotedComplement>,
    verb_last: bool,
    catalog: &Catalog,
    language: &LanguageTag,
) -> Result<(), LanguageError> {
    if quoted_ccomps.is_empty() {
        return Ok(());
    }
    let outer_count = analysis.words.len();
    let ini_feat: Feature = "PunctSide=Ini".parse().expect("PunctSide=Ini");
    let fin_feat: Feature = "PunctSide=Fin".parse().expect("PunctSide=Fin");
    for QuotedComplement {
        analysis: inner,
        open: (open_form, open_span),
        close: (close_form, close_span),
        mark,
    } in quoted_ccomps
    {
        // Locate the governing reporting verb by source position:
        // - Prefer clause-level predicates (`Root`, `Advcl`, `Ccomp`, `Conj`).
        // - Also allow a relative-clause predicate (`Acl`) when it immediately
        //   precedes the quote (no intervening words after it before the quote)
        //   AND does not already govern a nominal direct object (`Obj`), so
        //   `The book which says "the house is quiet" is big.` attaches to
        //   `says`, while `The child says on the book which the man bought
        //   "the house is quiet".` skips `bought` (which already has `Obj`
        //   `which`) and attaches to `says`.
        let is_clause_verb = |i: usize| {
            analysis.words[i].upos == UPos::Verb
                && matches!(
                    analysis.words[i].relation.relation,
                    UniversalRelation::Root
                        | UniversalRelation::Advcl
                        | UniversalRelation::Ccomp
                        | UniversalRelation::Conj
                )
        };
        let has_nominal_obj = |i: usize| {
            analysis.words[..outer_count]
                .iter()
                .any(|w| w.head == Some(i) && w.relation.relation == UniversalRelation::Obj)
        };
        let is_open_acl_verb = |i: usize| {
            if analysis.words[i].upos != UPos::Verb
                || analysis.words[i].relation.relation != UniversalRelation::Acl
                || has_nominal_obj(i)
            {
                return false;
            }
            // An explicitly intransitive relative-clause verb (e.g. `ran` in
            // `The child says on the dog which ran "the house is big".`)
            // cannot govern a direct quotation; prefer the matrix reporting verb.
            let lemma = analysis.words[i]
                .lemma
                .as_deref()
                .unwrap_or(&analysis.words[i].form);
            let is_intransitive = catalog
                .lexicon
                .iter()
                .find(|entry| {
                    entry.language.is_compatible_with(language)
                        && entry.upos == Some(UPos::Verb)
                        && entry.headword.eq_ignore_ascii_case(lemma)
                })
                .and_then(|entry| entry.valency.takes_an_object())
                == Some(false);
            !is_intransitive
        };
        let following_verb = (0..outer_count)
            .filter(|&i| {
                (is_clause_verb(i) || is_open_acl_verb(i))
                    && analysis.words[i]
                        .span
                        .is_some_and(|s| s.start >= close_span.end)
            })
            .min_by_key(|&i| analysis.words[i].span.map(|s| s.start).unwrap_or(u64::MAX));
        let preceding_clause_verb = (0..outer_count)
            .filter(|&i| {
                is_clause_verb(i)
                    && analysis.words[i]
                        .span
                        .is_some_and(|s| s.end <= open_span.start)
            })
            .max_by_key(|&i| analysis.words[i].span.map(|s| s.end).unwrap_or(0));
        let preceding_word = (0..outer_count)
            .filter(|&i| {
                analysis.words[i]
                    .span
                    .is_some_and(|s| s.end <= open_span.start)
            })
            .max_by_key(|&i| analysis.words[i].span.map(|s| s.end).unwrap_or(0));
        let preceding_verb = match preceding_word {
            Some(w) if is_open_acl_verb(w) => Some(w),
            _ => preceding_clause_verb,
        };
        let governor = if verb_last {
            following_verb.or(preceding_verb).or_else(|| {
                analysis
                    .root()
                    .filter(|&r| analysis.words[r].upos == UPos::Verb)
            })
        } else {
            preceding_verb
        };
        let Some(governor) = governor else {
            return Err(LanguageError::new(
                "quoted complement requires a governing verbal predicate",
            ));
        };
        let Some(inner_root_rel) = inner.root() else {
            return Err(LanguageError::new("quoted clause has no root"));
        };
        let offset = analysis.words.len();
        let inner_root = offset + inner_root_rel;
        for mut word in inner.words {
            word.head = match word.head {
                Some(head) => Some(offset + head),
                None => Some(governor),
            };
            if word.relation.relation == UniversalRelation::Root {
                word.relation = DependencyRelation {
                    relation: UniversalRelation::Ccomp,
                    subtype: None,
                };
            }
            analysis.words.push(word);
        }
        analysis.words.push(SyntacticWord {
            form: open_form.clone(),
            lemma: Some(open_form),
            upos: UPos::Punct,
            xpos: None,
            features: vec![ini_feat.clone()],
            head: Some(inner_root),
            relation: "punct".parse().expect("punct"),
            span: Some(open_span),
            misc: None,
            concept: None,
            morphemes: Vec::new(),
        });
        analysis.words.push(SyntacticWord {
            form: close_form.clone(),
            lemma: Some(close_form),
            upos: UPos::Punct,
            xpos: None,
            features: vec![fin_feat.clone()],
            head: Some(inner_root),
            relation: "punct".parse().expect("punct"),
            span: Some(close_span),
            misc: None,
            concept: None,
            morphemes: Vec::new(),
        });
        if let Some((mark_form, mark_span)) = mark {
            analysis.words.push(SyntacticWord {
                form: mark_form.clone(),
                lemma: Some(mark_form),
                upos: UPos::Sconj,
                xpos: None,
                features: Vec::new(),
                head: Some(inner_root),
                relation: "mark".parse().expect("mark"),
                span: Some(mark_span),
                misc: None,
                concept: None,
                morphemes: Vec::new(),
            });
        }
    }
    analysis.check()
}

/// Whether the clause headed by `root` carries negative polarity (`Polarity=Neg`)
/// directly on `root`, on an immediate dependent (such as an `advmod` negator),
/// or on a modifier of its auxiliary/copula.
fn clause_is_negated(words: &[SyntacticWord], root: usize) -> bool {
    let has_neg = |w: &SyntacticWord| {
        w.features
            .iter()
            .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
    };
    has_neg(&words[root])
        || words.iter().enumerate().any(|(i, dep)| {
            dep.head == Some(root)
                && (has_neg(dep)
                    || (matches!(
                        dep.relation.relation,
                        UniversalRelation::Cop | UniversalRelation::Aux
                    ) && words
                        .iter()
                        .any(|child| child.head == Some(i) && has_neg(child))))
        })
}

/// Promotes a Russian negated `пока` clause (`пока ... не`) from temporal
/// `uast:while` to `uast:until` when the subordinate predicate is perfective
/// (`Aspect=Perf`, e.g. `пока собака не увидит дом`, `пока собака не увидела
/// дом`), tagging the single expletive `не` particle with
/// `uast:until_neg_expl`.
///
/// Imperfective negated `пока` clauses (`Пока ребёнок не читает книгу, ...`)
/// carry literal negation ("while ... not ...") rather than an endpoint
/// reading, so this returns `Ok(false)` and leaves `пока` (`uast:while`) and
/// `не` (`Polarity=Neg`) intact.
fn promote_russian_poka_ne_to_until(
    words: &mut [SyntacticWord],
    sub_root: usize,
) -> Result<bool, LanguageError> {
    let is_perfective = words[sub_root]
        .features
        .iter()
        .any(|f| f.has(&FeatureName::ASPECT, &FeatureValue::PERF));
    if !is_perfective {
        return Ok(false);
    }
    let has_neg = |w: &SyntacticWord| {
        w.features
            .iter()
            .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
    };
    let mut neg_indices: Vec<usize> = Vec::new();
    if has_neg(&words[sub_root]) {
        neg_indices.push(sub_root);
    }
    for (idx, w) in words.iter().enumerate() {
        if w.head == Some(sub_root) {
            if has_neg(w) {
                neg_indices.push(idx);
            }
            if matches!(
                w.relation.relation,
                UniversalRelation::Cop | UniversalRelation::Aux
            ) {
                for (c_idx, child) in words.iter().enumerate() {
                    if child.head == Some(idx) && has_neg(child) {
                        neg_indices.push(c_idx);
                    }
                }
            }
        }
    }
    if neg_indices.len() == 1 {
        let ne_idx = neg_indices[0];
        let is_ru_ne = words[ne_idx].relation.relation == UniversalRelation::Advmod
            && words[ne_idx].upos == UPos::Part
            && words[ne_idx]
                .lemma
                .as_deref()
                .unwrap_or(&words[ne_idx].form)
                .to_lowercase()
                == "не";
        if is_ru_ne {
            words[ne_idx].concept =
                Some("uast:until_neg_expl".parse().expect("uast:until_neg_expl"));
            return Ok(true);
        }
    }
    Err(LanguageError::new(
        "Russian perfective `пока` with non-`не` or multiple negation cannot be read as `until`",
    ))
}

/// Merges a parsed subordinate clause (`sub`) onto `main`'s root as `advcl`,
/// attaching any subordinating `mark` word to `sub`'s root.
fn attach_advcl(
    main: &mut DependencyAnalysis,
    sub: DependencyAnalysis,
    mark: Option<&Word>,
) -> Result<(), LanguageError> {
    let main_root = main
        .root()
        .ok_or_else(|| LanguageError::new("matrix clause has no root"))?;
    let sub_root_rel = sub
        .root()
        .ok_or_else(|| LanguageError::new("subordinate clause has no root"))?;
    let offset = main.words.len();
    let sub_root = offset + sub_root_rel;
    for mut word in sub.words {
        word.head = match word.head {
            Some(head) => Some(offset + head),
            None => Some(main_root),
        };
        if word.relation.relation == UniversalRelation::Root {
            word.relation = DependencyRelation {
                relation: UniversalRelation::Advcl,
                subtype: None,
            };
        }
        main.words.push(word);
    }
    if let Some(mark_word) = mark {
        main.words.push(SyntacticWord {
            form: mark_word.form.clone(),
            lemma: Some(mark_word.lemma.clone()),
            upos: mark_word.upos,
            xpos: None,
            features: mark_word.features.clone(),
            head: Some(sub_root),
            relation: "mark".parse().expect("mark"),
            span: mark_word.span,
            misc: None,
            concept: mark_word.concept.clone(),
            morphemes: mark_word.morphemes.clone(),
        });
    }
    main.check()
}

/// Whether `profile` places normal verbal negation (`Advmod` with
/// `Polarity=Neg`, excluding French pre-verbal clitic `ne`) *before* a modal
/// `Aux` (e.g. Chinese `不能看`, Indonesian `tidak bisa melihat`, Russian
/// `не может видеть`, Spanish `no puede ver`), as opposed to after the modal
/// (English `can not see`, French `peut pas voir`).
fn neg_precedes_aux(profile: &LanguageProfile) -> bool {
    let neg_rule = profile.order.rules.iter().find(|rule| {
        rule.relation == UniversalRelation::Advmod
            && rule.side == uast_core::Side::Before
            && rule.when.iter().any(|f| {
                f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
            })
            && !rule.when.iter().any(|f| f.name == FeatureName::CLITIC)
    });
    let aux_rule = profile.order.rules.iter().find(|rule| {
        rule.relation == UniversalRelation::Aux
            && rule.side == uast_core::Side::Before
            && rule.when.is_empty()
            && rule.when_head.is_empty()
    });
    match (neg_rule, aux_rule) {
        (Some(neg), Some(aux)) => neg.rank < aux.rank,
        _ => false,
    }
}

fn single_sentence(tree: &Tree) -> Result<NodeId, LanguageError> {
    let mut sentences = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::SENTENCE);
    let sentence = sentences
        .next()
        .ok_or_else(|| LanguageError::new("the text holds no sentence to read"))?;
    if sentences.next().is_some() {
        return Err(LanguageError::new(
            "the text holds more than one sentence to read",
        ));
    }
    Ok(sentence)
}

impl<'a> Chunker<'a> {
    /// Reads from `catalog`'s lexicon, with `profile`'s fusions: a token a
    /// language writes as one word's worth of letters is read as the words it
    /// holds (*del* is *de* and *el*).
    pub fn new(catalog: &'a Catalog, profile: &'a LanguageProfile) -> Self {
        Self { catalog, profile }
    }

    /// `text` read as `language`. Requires exactly one sentence; surrounding
    /// whitespace is allowed.
    ///
    /// ```
    /// use uast_natural_language::{Catalog, Chunker};
    ///
    /// // The built-in catalog is a lexicon without parts of speech, so a
    /// // sentence cannot be tagged from it, and the reader says so.
    /// let profile = uast_natural_language::LanguageProfile::english();
    /// let chunker = Chunker::new(Catalog::builtin(), &profile);
    /// assert!(chunker.analyse("The cat sat.", &"en".parse().expect("a tag")).is_err());
    /// ```
    pub fn analyse(
        &self,
        text: &str,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let tree = DiscourseParser::parse(text, language)
            .map_err(|error| LanguageError::new(format!("the text cannot be read: {error}")))?;
        let sentence = single_sentence(&tree)?;

        let tokens: Vec<(String, TokenKind, Span)> = tree
            .subtree_ids(sentence)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
            .map(|id| {
                let span = tree.node(id).span;
                (
                    text[span.start as usize..span.end as usize].to_string(),
                    TokenKind::of_text(&text[span.start as usize..span.end as usize]),
                    span,
                )
            })
            .filter(|(form, kind, _)| {
                *kind != TokenKind::Whitespace && !self.profile.orthography.is_word_separator(form)
            })
            .collect();

        self.analyse_tokens(tokens, language)
    }

    fn analyse_tokens(
        &self,
        mut tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        tokens = self.combine_multiword_sconj_tokens(tokens, language);
        // Check for a leading adverbial subordinate clause (`Because ..., ...`
        // or German `Weil ..., sieht ...`) BEFORE extracting direct quotations,
        // ignoring commas inside quotes, so each clause keeps and attaches its
        // own quotations to its own reporting verb.
        if ClauseOrder::of(self.profile) != ClauseOrder::VerbLast
            && tokens.len() >= 4
            && let Some(sconj_word) = self.sconj_candidate(&tokens[0].0, tokens[0].2, language)
            && let Some(comma_idx) = find_comma_outside_quotes(&tokens)
            && comma_idx >= 2
            && comma_idx + 1 < tokens.len()
        {
            let mut sub_tokens = tokens[1..comma_idx].to_vec();
            let main_tokens = tokens[comma_idx + 1..].to_vec();
            let fronted_ru_cnd = if language.as_str().split('-').next() == Some("ru")
                && sub_tokens.len() >= 2
                && sub_tokens[0].0.to_lowercase() == "бы"
            {
                Some(sub_tokens.remove(0))
            } else {
                None
            };
            let is_without = sconj_word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:without")
                || sconj_word.lemma.eq_ignore_ascii_case("without");
            let is_after = sconj_word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:after")
                || sconj_word.lemma.eq_ignore_ascii_case("after");
            let is_in_order_to = sconj_word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:in_order_to");
            let parsed_pair = if is_without {
                self.analyse_gerund_tokens(sub_tokens, language)
                    .and_then(|sub| {
                        self.analyse_tokens(main_tokens, language)
                            .map(|main| (sub, main))
                    })
            } else if is_in_order_to {
                self.analyse_purpose_inf_tokens(sub_tokens, language)
                    .and_then(|sub| {
                        let main = if self.profile.order.verb_second {
                            self.analyse_v2_after_fronted_clause(main_tokens, language)
                        } else {
                            self.analyse_tokens(main_tokens, language)
                        };
                        main.map(|main| (sub, main))
                    })
            } else if self.profile.order.verb_second {
                self.analyse_v2_subordinate_tokens(sub_tokens, language)
                    .and_then(|sub| {
                        self.analyse_v2_after_fronted_clause(main_tokens, language)
                            .map(|main| (sub, main))
                    })
            } else {
                let sub_result = if is_after {
                    self.analyse_tokens(sub_tokens.clone(), language)
                        .or_else(|_| self.analyse_gerund_tokens(sub_tokens, language))
                } else {
                    self.analyse_tokens(sub_tokens, language)
                };
                sub_result.and_then(|mut sub| {
                    if let Some((cnd_form, _, cnd_span)) = fronted_ru_cnd {
                        let sub_root = sub
                            .root()
                            .ok_or_else(|| LanguageError::new("subordinate clause has no root"))?;
                        let has_past_carrier = sub.words[sub_root].features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        }) || sub.words.iter().any(|dep| {
                            dep.head == Some(sub_root)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Cop | UniversalRelation::Aux
                                )
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::TENSE
                                        && f.values.iter().any(|v| v.as_str() == "Past")
                                })
                        });
                        let already_has_cnd = sub.words.iter().any(|dep| {
                            dep.head == Some(sub_root)
                                && dep.concept.as_ref().is_some_and(|c| c.as_str() == "uast:cnd_part")
                        });
                        if !has_past_carrier || already_has_cnd {
                            return Err(LanguageError::new(
                                "Russian fronted conditional particle `бы` requires a single past-tense carrier",
                            ));
                        }
                        sub.words.push(SyntacticWord {
                            form: cnd_form,
                            lemma: Some("бы".to_string()),
                            upos: UPos::Aux,
                            xpos: None,
                            features: vec!["Mood=Cnd".parse().expect("Mood=Cnd")],
                            head: Some(sub_root),
                            relation: "aux".parse().expect("aux"),
                            span: Some(cnd_span),
                            misc: None,
                            concept: Some("uast:cnd_part".parse().expect("uast:cnd_part")),
                            morphemes: Vec::new(),
                        });
                        sub.check()?;
                    }
                    self.analyse_tokens(main_tokens, language)
                        .map(|main| (sub, main))
                })
            };
            if let Ok((mut sub_analysis, mut main_analysis)) = parsed_pair {
                let mut sconj_word = sconj_word;
                if language.as_str().split('-').next() == Some("ru")
                    && sconj_word
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:while")
                    && let Some(sub_root) = sub_analysis.root()
                    && clause_is_negated(&sub_analysis.words, sub_root)
                    && promote_russian_poka_ne_to_until(&mut sub_analysis.words, sub_root)?
                {
                    sconj_word.concept = Some("uast:until".parse().expect("uast:until"));
                }
                attach_advcl(&mut main_analysis, sub_analysis, Some(&sconj_word))?;
                return Ok(main_analysis);
            }
        }

        // Extract balanced direct quotes (`"..."`, `“...”`, `«...»`) in
        // non-VerbLast clauses before stripping trailing punctuation, so
        // `The child says "is the house big?"` keeps `?` inside the quote and
        // `The child says "the house is big".` keeps `.` on the matrix verb.
        let quoted_ccomps = if ClauseOrder::of(self.profile) != ClauseOrder::VerbLast {
            self.extract_quoted_ccomps(&mut tokens, language)
        } else {
            Vec::new()
        };

        // Leading inverted question/exclamation marks (`¿`, `¡`) in Spanish.
        let mut leading_punctuation = Vec::new();
        while let Some((text, kind, span)) = tokens.first() {
            if *kind == TokenKind::Symbol && matches!(text.as_str(), "¿" | "¡") {
                leading_punctuation.push((text.clone(), *span));
                tokens.remove(0);
            } else {
                break;
            }
        }
        // Punctuation goes after the clause and hangs from its root.
        let mut punctuation = Vec::new();
        while let Some((text, kind, span)) = tokens.last() {
            if *kind != TokenKind::Symbol {
                break;
            }
            punctuation.push((text.clone(), *span));
            tokens.pop();
        }
        punctuation.reverse();

        // Strip optional clause-boundary commas before trailing subordinating
        // conjunctions (e.g. German *Das Haus ist groß, weil ...*) and commas
        // framing relative clauses (e.g. German *Der Hund, der das Haus sieht,
        // ist groß.*, Russian *Книга, которую ребёнок читает, большая.*,
        // English supplementary *The house, which the dog sees, is big.*).
        let mut supplementary_rel_spans: std::collections::HashSet<Span> =
            std::collections::HashSet::new();
        if ClauseOrder::of(self.profile) != ClauseOrder::VerbLast {
            let mut cleaned = Vec::with_capacity(tokens.len());
            let mut i = 0;
            let mut in_rel_clause = false;
            while i < tokens.len() {
                if tokens[i].1 == TokenKind::Symbol
                    && tokens[i].0 == ","
                    && i > 0
                    && i + 1 < tokens.len()
                {
                    let starts_sconj = self
                        .sconj_candidate(&tokens[i + 1].0, tokens[i + 1].2, language)
                        .is_some();
                    let starts_ru_li_ccomp = language.as_str().split('-').next() == Some("ru")
                        && (tokens
                            .get(i + 2)
                            .is_some_and(|t| t.0.eq_ignore_ascii_case("ли"))
                            || (tokens[i + 1].0.eq_ignore_ascii_case("не")
                                && tokens
                                    .get(i + 3)
                                    .is_some_and(|t| t.0.eq_ignore_ascii_case("ли"))));
                    let starts_cconj = self.is_cconj_token(&tokens[i + 1].0, language);
                    let starts_rel = self.is_relative_marker_token(&tokens[i + 1].0, language);
                    let starts_int_pron = self
                        .profile
                        .orthography
                        .separates_subordinate_clauses_with_comma
                        && !starts_rel
                        && self.catalog.lexicon.iter().any(|entry| {
                            entry.language.is_compatible_with(language)
                                && matches!(entry.upos, Some(UPos::Pron | UPos::Adv))
                                && entry.matching_inflections(&tokens[i + 1].0).any(|inf| {
                                    inf.features.iter().any(|f| {
                                        f.name == FeatureName::PRON_TYPE
                                            && f.values.iter().any(|v| v.as_str() == "Int")
                                    })
                                })
                        });
                    let starts_de_zu_xcomp = language.as_str().split('-').next() == Some("de")
                        && tokens[i + 1..].iter().any(|(form, kind, _)| {
                            *kind == TokenKind::Word && form.eq_ignore_ascii_case("zu")
                        });
                    let starts_ru_kak_obl = language.as_str().split('-').next() == Some("ru")
                        && tokens[i + 1].0.to_lowercase() == "как";
                    if starts_sconj
                        || starts_ru_li_ccomp
                        || starts_cconj
                        || starts_int_pron
                        || starts_de_zu_xcomp
                        || starts_ru_kak_obl
                    {
                        i += 1;
                        continue;
                    }
                    if starts_rel {
                        in_rel_clause = true;
                        // In languages whose orthography does NOT require commas
                        // around restrictive relative clauses (e.g. English,
                        // French, Spanish, Esperanto), comma-framing carries
                        // the semantic supplementary (non-restrictive) meaning.
                        if !self
                            .profile
                            .orthography
                            .separates_subordinate_clauses_with_comma
                        {
                            supplementary_rel_spans.insert(tokens[i + 1].2);
                        }
                        i += 1;
                        continue;
                    }
                    if in_rel_clause {
                        in_rel_clause = false;
                        i += 1;
                        continue;
                    }
                }
                if language.as_str().split('-').next() == Some("fr")
                    && tokens[i].1 == TokenKind::Symbol
                    && tokens[i].0 == "-"
                    && i > 0
                    && i + 1 < tokens.len()
                    && tokens[i - 1].1 == TokenKind::Word
                    && matches!(
                        tokens[i + 1].0.to_lowercase().as_str(),
                        "le" | "la" | "les" | "moi" | "toi" | "nous"
                    )
                {
                    i += 1;
                    continue;
                }
                cleaned.push(tokens[i].clone());
                i += 1;
            }
            tokens = cleaned;
        }

        let (mut word_candidates, multiword_tokens) = self.words_candidates(&tokens, language)?;
        // An isolated, unfused lexical token has no syntactic context to justify
        // overriding its preferred (highest-priority) reading with a lower-priority
        // verb reading unless explicit exclamatory punctuation signals a command.
        // Keep the top reading plus any explicit imperative (`Mood=Imp`) verb
        // reading when punctuated as a command (`!`), so `Run!` parses as an
        // imperative while `Run.` and Spanish `Canto.` preserve the preferred noun.
        if word_candidates.len() == 1 && multiword_tokens.is_empty() {
            let has_command_cue = punctuation
                .iter()
                .any(|(mark, _)| matches!(mark.as_str(), "!" | "！"));
            let mut idx = 0usize;
            word_candidates[0].retain(|word| {
                let keep = idx == 0
                    || (has_command_cue
                        && word.upos == UPos::Verb
                        && word.features.iter().any(|feature| {
                            feature.name.as_str() == "Mood"
                                && feature.values.iter().any(|value| value.as_str() == "Imp")
                        }));
                idx += 1;
                keep
            });
        }
        // In questions (`?`), prioritize a clause-opening interrogative pronoun
        // candidate (`PronType=Int`, e.g. Russian `Что`, French `Qui`/`Que`,
        // Esperanto `Kiu`) ahead of homographic relative/subordinator readings.
        let has_question_cue = punctuation
            .iter()
            .any(|(mark, _)| matches!(mark.as_str(), "?" | "？" | "¿"));
        if has_question_cue
            && !word_candidates.is_empty()
            && let Some(int_pos) = word_candidates[0].iter().position(|w| {
                w.upos == UPos::Pron
                    && w.features.iter().any(|f| {
                        f.name == FeatureName::PRON_TYPE
                            && f.values.iter().any(|v| v.as_str() == "Int")
                    })
            })
            && int_pos > 0
        {
            let int_word = word_candidates[0].remove(int_pos);
            word_candidates[0].insert(0, int_word);
        }
        // The clause shape decides the reader, whatever the language's
        // segmentation: a verb-final language whose text is already tokenized --
        // Korean, whose particles are words of their own -- reads its phrases by
        // the particles that follow them, exactly as Japanese does once its
        // pieces are words. A subject-first language reads positionally.
        //
        // When a surface form has multiple POS entries in the catalog (for
        // example, a treebank where `book` is both a frequent verb and a noun),
        // candidates are tried in catalog/frequency order so isolated preference
        // is preserved while sentence context can still recover the grammatical
        // word class.
        let mut analysis = try_word_readings(&word_candidates, |words| {
            match ClauseOrder::of(self.profile) {
                // A verb-final language whose text is already tokenized reads its
                // phrases by the particles that follow them, exactly as Japanese
                // does once its pieces are words; a subject-first language reads
                // positionally.
                ClauseOrder::VerbLast => self.particle_clause(words, punctuation.clone(), language),
                // A verb-initial clause and a subject-first one differ in where the
                // roles fall, and the clause reader decides that from the stated
                // shape, so both read positionally.
                ClauseOrder::SubjectFirst | ClauseOrder::VerbInitial => self.read(
                    words,
                    multiword_tokens.clone(),
                    punctuation.clone(),
                    language,
                ),
            }
        })?;
        attach_quoted_ccomps(&mut analysis, quoted_ccomps, false, self.catalog, language)?;
        if !leading_punctuation.is_empty()
            && let Some(root_idx) = analysis.words.iter().position(|w| w.head.is_none())
        {
            for (text, span) in leading_punctuation {
                analysis.words.push(SyntacticWord {
                    form: text.clone(),
                    lemma: Some(text),
                    upos: UPos::Punct,
                    xpos: None,
                    features: vec!["PunctSide=Ini".parse().expect("PunctSide=Ini")],
                    head: Some(root_idx),
                    relation: "punct".parse().expect("punct"),
                    span: Some(span),
                    misc: None,
                    concept: None,
                    morphemes: Vec::new(),
                });
            }
        }
        if !supplementary_rel_spans.is_empty() {
            let nonrestrictive_heads: Vec<usize> = analysis
                .words
                .iter()
                .filter_map(|word| {
                    let is_rel_marker = word
                        .span
                        .is_some_and(|s| supplementary_rel_spans.contains(&s))
                        && word.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Rel")
                        });
                    if is_rel_marker
                        && let Some(head) = word.head
                        && analysis.words[head].relation.relation == UniversalRelation::Acl
                    {
                        Some(head)
                    } else {
                        None
                    }
                })
                .collect();
            for head in nonrestrictive_heads {
                analysis.words[head].relation.subtype =
                    Some("nonrestrictive".parse().expect("nonrestrictive"));
            }
        }
        // In pro-drop languages (e.g. Spanish `Lee el libro!`, Turkish
        // `Kitabı oku!`), an exclamation mark disambiguates a subjectless
        // finite verb that has an explicit `Mood=Imp` inflection.
        let has_exclamation = analysis
            .words
            .iter()
            .any(|w| w.upos == UPos::Punct && matches!(w.form.as_str(), "!" | "！"));
        if let Some(root_idx) = analysis
            .words
            .iter()
            .position(|w| w.head.is_none() && w.upos == UPos::Verb)
            && !analysis.words.iter().any(|dep| {
                dep.head == Some(root_idx) && dep.relation.relation == UniversalRelation::Nsubj
            })
        {
            let has_neg = analysis.words.iter().any(|dep| {
                dep.head == Some(root_idx)
                    && dep.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
            });
            let form = analysis.words[root_idx].form.clone();
            let lemma = analysis.words[root_idx]
                .lemma
                .clone()
                .unwrap_or_else(|| form.clone());
            if has_neg {
                // In Spanish, a subjectless negated 2nd-person present
                // subjunctive main verb (`No leas el libro!`, `No comas la
                // manzana!`, `No abras la puerta!`) is the standard negative
                // imperative (prohibitive) and normalizes to `Mood=Imp`.
                let is_es_neg_sub_imp = language.as_str().split('-').next() == Some("es")
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::SUB))
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::PERSON, &FeatureValue::SECOND))
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::PRES))
                    && !analysis.words.iter().any(|dep| {
                        dep.head == Some(root_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                // In languages whose affirmative imperative form is forbidden
                // under negation (e.g. Spanish `no lee` = 3sg indicative, not
                // negative imperative `no leas`), narrow a `Mood=Imp,Ind` verb
                // to its indicative inflection instead of promoting imperative.
                let has_imp = analysis.words[root_idx].features.iter().any(|f| {
                    f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Imp")
                });
                if is_es_neg_sub_imp {
                    analysis.words[root_idx]
                        .features
                        .retain(|f| f.name != FeatureName::MOOD && f.name != FeatureName::TENSE);
                    analysis.words[root_idx]
                        .features
                        .push(Feature::new(FeatureName::MOOD, FeatureValue::IMP));
                } else if has_imp
                    && matches!(language.as_str().split('-').next(), Some("es" | "ca"))
                    && let Some(ind_features) = self.catalog.lexicon.iter().find_map(|entry| {
                        (entry.language.is_compatible_with(language)
                            && entry.upos == Some(UPos::Verb)
                            && entry.headword.eq_ignore_ascii_case(&lemma))
                        .then(|| {
                            entry.matching_inflections(&form).find(|inf| {
                                !inf.features.iter().any(|f| {
                                    (f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp"))
                                        || (f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|v| v.as_str() == "Inf"))
                                })
                            })
                        })
                        .flatten()
                        .map(|inf| inf.features.clone())
                    })
                {
                    analysis.words[root_idx].features = ind_features;
                }
            } else if has_exclamation
                && let Some(imp_features) = self.catalog.lexicon.iter().find_map(|entry| {
                    (entry.language.is_compatible_with(language)
                        && entry.upos == Some(UPos::Verb)
                        && entry.headword.eq_ignore_ascii_case(&lemma))
                    .then(|| {
                        entry.matching_inflections(&form).find(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::MOOD
                                    && f.values.iter().any(|v| v.as_str() == "Imp")
                            })
                        })
                    })
                    .flatten()
                    .map(|inf| inf.features.clone())
                })
            {
                analysis.words[root_idx].features = imp_features;
            }
        }
        self.reject_ambiguous_polar_if(&analysis, language)?;
        Ok(analysis)
    }

    /// Rejects a trailing polar-question-ambiguous subordinator (`en` `if`,
    /// `es`/`fr` `si`, `de` `ob` — NOT German `falls`) immediately after a
    /// verb that has neither a direct object (`Obj`) nor a clausal complement
    /// (`Ccomp`, including attached direct quotes), whenever:
    /// 1. the verb is a known polar-complement predicate (`know`, `wonder`,
    ///    `ask`, `confirm`, `see`, `say`, etc., regardless of nominal valency), or
    /// 2. the verb is explicitly marked `Transitive` and not in the
    ///    non-clausal-complement allowlist (`read`, `eat`, `buy`, `leave`, etc.).
    ///
    /// Forms-only imported verbs with unknown nominal valency (`leave`) that
    /// are not polar-complement predicates remain valid conditionals.
    fn reject_ambiguous_polar_if(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        for (advcl_idx, word) in analysis.words.iter().enumerate() {
            if word.relation.relation != UniversalRelation::Advcl {
                continue;
            }
            let Some(verb_idx) = word.head else {
                continue;
            };
            let verb = &analysis.words[verb_idx];
            if verb.upos != UPos::Verb {
                continue;
            }
            let Some(mark) = analysis.words.iter().find(|dep| {
                dep.head == Some(advcl_idx) && dep.relation.relation == UniversalRelation::Mark
            }) else {
                continue;
            };
            let mark_lemma = mark.lemma.as_deref().unwrap_or(&mark.form).to_lowercase();
            let is_polar_ccomp_marker = (lang_base == "en" && mark_lemma == "if")
                || (matches!(lang_base, "es" | "fr") && mark_lemma == "si")
                || (lang_base == "de" && mark_lemma == "ob");
            if !is_polar_ccomp_marker {
                continue;
            }
            let trails_verb = match (verb.span, mark.span) {
                (Some(vs), Some(ms)) => ms.start >= vs.end,
                _ => true,
            };
            if !trails_verb {
                continue;
            }
            let has_complement = analysis.words.iter().any(|dep| {
                dep.head == Some(verb_idx)
                    && matches!(
                        dep.relation.relation,
                        UniversalRelation::Obj | UniversalRelation::Ccomp
                    )
            });
            if has_complement {
                continue;
            }
            let verb_lemma = verb.lemma.as_deref().unwrap_or(&verb.form).to_lowercase();
            let lex_valency = self
                .catalog
                .lexicon
                .iter()
                .find(|entry| {
                    entry.language.is_compatible_with(language)
                        && entry.upos == Some(UPos::Verb)
                        && entry.headword.eq_ignore_ascii_case(&verb_lemma)
                })
                .and_then(|entry| entry.valency.takes_an_object());
            let is_known_polar_verb = verb.concept.as_ref().is_some_and(|c| {
                matches!(
                    c.as_str(),
                    "uast:know"
                        | "uast:see"
                        | "uast:say"
                        | "uast:ask"
                        | "uast:wonder"
                        | "uast:tell"
                )
            }) || matches!(
                verb_lemma.as_str(),
                "know"
                    | "wonder"
                    | "ask"
                    | "see"
                    | "say"
                    | "tell"
                    | "confirm"
                    | "verify"
                    | "check"
                    | "doubt"
                    | "forget"
                    | "remember"
                    | "decide"
                    | "care"
                    | "matter"
                    | "hear"
                    | "discover"
                    | "learn"
                    | "explain"
                    | "show"
                    | "prove"
                    | "determine"
                    | "test"
                    | "guess"
                    | "realize"
                    | "notice"
                    | "understand"
                    | "saber"
                    | "preguntar"
                    | "ver"
                    | "decir"
                    | "confirmar"
                    | "dudar"
                    | "savoir"
                    | "demander"
                    | "voir"
                    | "dire"
                    | "confirmer"
                    | "douter"
                    | "wissen"
                    | "fragen"
                    | "sehen"
                    | "sagen"
                    | "bestätigen"
                    | "zweifeln"
            );
            let non_clausal_transitive = matches!(
                verb_lemma.as_str(),
                "read"
                    | "eat"
                    | "write"
                    | "buy"
                    | "drink"
                    | "cook"
                    | "play"
                    | "sing"
                    | "drive"
                    | "paint"
                    | "clean"
                    | "open"
                    | "close"
                    | "enter"
                    | "leave"
                    | "lesen"
                    | "essen"
                    | "kaufen"
                    | "leer"
                    | "comer"
                    | "comprar"
                    | "lire"
                    | "manger"
                    | "acheter"
            );
            let ambiguous =
                is_known_polar_verb || (lex_valency == Some(true) && !non_clausal_transitive);
            if ambiguous {
                return Err(LanguageError::new(format!(
                    "{:?} after {:?} without a complement is ambiguous between an embedded question and a conditional clause",
                    mark.form, verb.form
                )));
            }
        }
        Ok(())
    }

    /// Extracts balanced direct quotations (`"..."`, `“...”`, `«...»`) from
    /// `tokens`, parsing each quoted clause recursively and leaving only the
    /// surrounding matrix/subordinate tokens in `tokens`.
    fn extract_quoted_ccomps(
        &self,
        tokens: &mut Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Vec<QuotedComplement> {
        let mut quoted_ccomps = Vec::new();
        let mut outer = Vec::with_capacity(tokens.len());
        let mut idx = 0;
        while idx < tokens.len() {
            let piece = tokens[idx].0.as_str();
            let closer = match piece {
                "\"" => Some("\""),
                "“" => Some("”"),
                "«" => Some("»"),
                _ => None,
            };
            if let Some(close_mark) = closer {
                let open_span = tokens[idx].2;
                let mut depth = 1usize;
                let mut j = idx + 1;
                let mut found_close = None;
                while j < tokens.len() {
                    let tok = tokens[j].0.as_str();
                    if piece != close_mark && tok == piece {
                        depth += 1;
                    } else if tok == close_mark {
                        depth -= 1;
                        if depth == 0 {
                            found_close = Some(j);
                            break;
                        }
                    }
                    j += 1;
                }
                if let Some(close_idx) = found_close
                    && close_idx > idx + 1
                {
                    let inner_tokens = tokens[idx + 1..close_idx].to_vec();
                    let close_span = tokens[close_idx].2;
                    if let Ok(inner_analysis) = self.analyse_tokens(inner_tokens, language) {
                        quoted_ccomps.push(QuotedComplement {
                            analysis: inner_analysis,
                            open: (piece.to_string(), open_span),
                            close: (close_mark.to_string(), close_span),
                            mark: None,
                        });
                        idx = close_idx + 1;
                        continue;
                    }
                }
            }
            outer.push(tokens[idx].clone());
            idx += 1;
        }
        *tokens = outer;
        quoted_ccomps
    }

    /// Parses a subjectless present-participle/gerund VP (e.g. `reading the book`
    /// after `Without ...`).
    fn analyse_gerund_tokens(
        &self,
        tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let (word_candidates, multiword_tokens) = self.words_candidates(&tokens, language)?;
        try_word_readings(&word_candidates, |words| {
            let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
            let mut nodes: Vec<SyntacticWord> = words
                .iter()
                .map(|word| SyntacticWord {
                    form: word.form.clone(),
                    lemma: Some(word.lemma.clone()),
                    upos: word.upos,
                    xpos: None,
                    features: word.features.clone(),
                    head: None,
                    relation: "dep".parse().expect("a relation"),
                    span: word.span,
                    misc: None,
                    concept: word.concept.clone(),
                    morphemes: word.morphemes.clone(),
                })
                .collect();
            let mut at = 0;
            let root = self.gerund_clause(&words, &mut nodes, &mut at, language)?;
            self.case_from_relation(&words, &mut nodes, language)?;
            self.resolve_reflexive_binding(&mut nodes)?;
            self.normalize_modal_negation_semantics(&mut nodes, language);
            self.finish(
                &forms,
                words.len(),
                nodes,
                at,
                root,
                Vec::new(),
                multiword_tokens.clone(),
            )
        })
    }

    fn gerund_clause(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        let Some(word) = words.get(*at) else {
            return Err(LanguageError::new(
                "expected a present participle after subordinator",
            ));
        };
        let is_part = word.upos == UPos::Verb
            && word.features.iter().any(|f| {
                f.name == FeatureName::VERB_FORM
                    && f.values
                        .iter()
                        .any(|v| matches!(v.as_str(), "Part" | "Ger"))
            });
        if !is_part {
            return Err(LanguageError::new(format!(
                "expected a present participle (-ing) after subordinator, found {:?}",
                word.form
            )));
        }
        self.verbal(words, nodes, at, None, language)
    }

    /// Parses a subjectless purpose infinitival VP (e.g. `read the book` after
    /// `In order to ...`, Russian `читать книгу` after `Чтобы ...`, German
    /// `das Buch zu lesen` after `Um ...`, French `lire le livre` after
    /// `Pour ...`, Spanish `leer el libro` after `Para ...`, Esperanto
    /// `legi la libron` after `Por ...`).
    fn analyse_purpose_inf_tokens(
        &self,
        tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let (word_candidates, multiword_tokens) = self.words_candidates(&tokens, language)?;
        try_word_readings(&word_candidates, |words| {
            let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
            let mut nodes: Vec<SyntacticWord> = words
                .iter()
                .map(|word| SyntacticWord {
                    form: word.form.clone(),
                    lemma: Some(word.lemma.clone()),
                    upos: word.upos,
                    xpos: None,
                    features: word.features.clone(),
                    head: None,
                    relation: "dep".parse().expect("a relation"),
                    span: word.span,
                    misc: None,
                    concept: word.concept.clone(),
                    morphemes: word.morphemes.clone(),
                })
                .collect();
            let mut at = 0;
            let root = self.purpose_inf_clause(&words, &mut nodes, &mut at, language)?;
            self.case_from_relation(&words, &mut nodes, language)?;
            self.resolve_reflexive_binding(&mut nodes)?;
            self.normalize_modal_negation_semantics(&mut nodes, language);
            self.finish(
                &forms,
                words.len(),
                nodes,
                at,
                root,
                Vec::new(),
                multiword_tokens.clone(),
            )
        })
    }

    fn purpose_inf_clause(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        if lang_base == "de" {
            // German purpose infinitive: `um [complements/advs...] zu <InfVerb|sein>`.
            let mut pre_obls: Vec<usize> = Vec::new();
            let mut pre_advs: Vec<usize> = Vec::new();
            let mut pre_nps: Vec<usize> = Vec::new();
            let mut pre_pred_adj: Option<usize> = None;
            while *at < words.len() && !is_inf_to_part(&words[*at]) {
                match words[*at].upos {
                    UPos::Adp => {
                        let obl =
                            self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                        pre_obls.push(obl);
                    }
                    UPos::Part | UPos::Adv => {
                        pre_advs.push(*at);
                        *at += 1;
                    }
                    UPos::Adj
                        if pre_pred_adj.is_none()
                            && words.get(*at + 1).is_some_and(is_inf_to_part) =>
                    {
                        pre_pred_adj = Some(*at);
                        *at += 1;
                    }
                    _ if self.starts_noun_phrase(words, *at) => {
                        let np = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                        pre_nps.push(np);
                    }
                    _ => break,
                }
            }
            if !words.get(*at).is_some_and(is_inf_to_part) {
                return Err(LanguageError::new(
                    "German purpose clause after `um` requires infinitive marker `zu`",
                ));
            }
            let zu_idx = *at;
            *at += 1;
            if pre_pred_adj.is_none()
                && words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Aux && w.concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                })
            {
                pre_pred_adj = pre_nps.pop().or_else(|| pre_obls.pop());
            }
            if let Some(pred_adj) = pre_pred_adj
                && words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Aux && w.concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                })
            {
                let cop_idx = *at;
                *at += 1;
                self.require_infinitive_form(words, nodes, cop_idx)?;
                self.attach(nodes, cop_idx, pred_adj, UniversalRelation::Cop);
                self.attach(nodes, zu_idx, pred_adj, UniversalRelation::Mark);
                for adv in pre_advs {
                    self.attach(nodes, adv, pred_adj, UniversalRelation::Advmod);
                }
                for obl in pre_obls {
                    self.attach(nodes, obl, pred_adj, UniversalRelation::Obl);
                }
                return Ok(pred_adj);
            }
            if !words.get(*at).is_some_and(|w| w.upos == UPos::Verb) {
                return Err(LanguageError::new(
                    "expected an infinitive verb after German `zu` in purpose clause",
                ));
            }
            let inf_verb = *at;
            *at += 1;
            self.require_infinitive_form(words, nodes, inf_verb)?;
            self.attach(nodes, zu_idx, inf_verb, UniversalRelation::Mark);
            for adv in pre_advs {
                self.attach(nodes, adv, inf_verb, UniversalRelation::Advmod);
            }
            for obl in pre_obls {
                self.attach(nodes, obl, inf_verb, UniversalRelation::Obl);
            }
            if pre_nps.len() == 2 && is_ditransitive_verb(&words[inf_verb]) {
                let first_not_dat =
                    self.nominal_case(words, nodes, pre_nps[0], UniversalRelation::Iobj, language)?
                        == Some(false);
                let second_not_dat =
                    self.nominal_case(words, nodes, pre_nps[1], UniversalRelation::Iobj, language)?
                        == Some(false);
                if first_not_dat && !second_not_dat {
                    self.attach(nodes, pre_nps[1], inf_verb, UniversalRelation::Iobj);
                    self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Obj);
                } else {
                    self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Iobj);
                    self.attach(nodes, pre_nps[1], inf_verb, UniversalRelation::Obj);
                }
            } else if pre_nps.len() == 1 {
                self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Obj);
            } else if !pre_nps.is_empty() {
                return Err(LanguageError::new(
                    "too many noun phrases before German `um ... zu` infinitive",
                ));
            }
            return Ok(inf_verb);
        }

        // Non-German purpose infinitive (`in order to`, `чтобы`, `pour`, `para`, `por`):
        // require an infinitival verb or infinitival copula directly after any
        // pre-infinitive negation particles (`not`/`не`/`ne pas`/`no`/`ne`).
        let mut negs = Vec::new();
        while words.get(*at).is_some_and(|w| {
            matches!(w.upos, UPos::Part | UPos::Adv)
                && w.features.iter().any(|f| {
                    f.name == FeatureName::POLARITY
                        && f.values.contains(&uast_core::FeatureValue::NEG)
                })
        }) {
            negs.push(*at);
            *at += 1;
        }
        let sub = match words.get(*at).map(|w| w.upos) {
            Some(UPos::Verb) => {
                let verb = self.verbal(words, nodes, at, None, language)?;
                self.require_infinitive_form(words, nodes, verb)?;
                verb
            }
            Some(UPos::Aux)
                if words[*at].concept.as_ref() == Some(&uast_core::ConceptId::COPULA) =>
            {
                let cop_idx = *at;
                self.require_infinitive_form(words, nodes, cop_idx)?;
                self.copular(words, nodes, at, None, language)?
            }
            _ => {
                return Err(LanguageError::new(
                    "purpose clause after subordinator requires an infinitive verb or copula",
                ));
            }
        };
        for neg in negs {
            self.attach(nodes, neg, sub, UniversalRelation::Advmod);
        }
        Ok(sub)
    }

    /// Parses the body of a fronted verb-final subordinate clause in a V2
    /// language (e.g. German `der Hund den Mann sieht` from `Weil der Hund den
    /// Mann sieht, sieht der Mann den Hund.`).
    fn analyse_v2_subordinate_tokens(
        &self,
        mut tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let quoted_ccomps = self.extract_quoted_ccomps(&mut tokens, language);
        let (word_candidates, multiword_tokens) = self.words_candidates(&tokens, language)?;
        let mut analysis = try_word_readings(&word_candidates, |words| {
            let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
            let mut nodes: Vec<SyntacticWord> = words
                .iter()
                .map(|word| SyntacticWord {
                    form: word.form.clone(),
                    lemma: Some(word.lemma.clone()),
                    upos: word.upos,
                    xpos: None,
                    features: word.features.clone(),
                    head: None,
                    relation: "dep".parse().expect("a relation"),
                    span: word.span,
                    misc: None,
                    concept: word.concept.clone(),
                    morphemes: word.morphemes.clone(),
                })
                .collect();
            let mut at = 0;
            let root = self.v2_subordinate_clause(&words, &mut nodes, &mut at, language)?;
            self.predicate_agreement(&words, &mut nodes, root, language)?;
            self.case_from_relation(&words, &mut nodes, language)?;
            self.resolve_reflexive_binding(&mut nodes)?;
            self.normalize_modal_negation_semantics(&mut nodes, language);
            self.finish(
                &forms,
                words.len(),
                nodes,
                at,
                root,
                Vec::new(),
                multiword_tokens.clone(),
            )
        })?;
        attach_quoted_ccomps(&mut analysis, quoted_ccomps, true, self.catalog, language)?;
        Ok(analysis)
    }

    /// Parses the matrix clause of a V2 sentence whose first constituent slot
    /// is already filled by a fronted subordinate clause (e.g. German
    /// `sieht der Mann den Hund.` or `ist das Haus groß.` after `Weil ...,`).
    fn analyse_v2_after_fronted_clause(
        &self,
        mut tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let quoted_ccomps = self.extract_quoted_ccomps(&mut tokens, language);
        let mut punctuation = Vec::new();
        while let Some((text, kind, span)) = tokens.last() {
            if *kind != TokenKind::Symbol {
                break;
            }
            punctuation.push((text.clone(), *span));
            tokens.pop();
        }
        punctuation.reverse();
        let (word_candidates, multiword_tokens) = self.words_candidates(&tokens, language)?;
        let mut analysis = try_word_readings(&word_candidates, |words| {
            let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
            let mut nodes: Vec<SyntacticWord> = words
                .iter()
                .map(|word| SyntacticWord {
                    form: word.form.clone(),
                    lemma: Some(word.lemma.clone()),
                    upos: word.upos,
                    xpos: None,
                    features: word.features.clone(),
                    head: None,
                    relation: "dep".parse().expect("a relation"),
                    span: word.span,
                    misc: None,
                    concept: word.concept.clone(),
                    morphemes: word.morphemes.clone(),
                })
                .collect();
            let mut at = 0;
            let root = match words.get(at).map(|w| w.upos) {
                Some(UPos::Verb) => self.verbal(&words, &mut nodes, &mut at, None, language)?,
                Some(UPos::Aux) => {
                    let cop = at;
                    at += 1;
                    let is_copular_aux = words[cop].concept.as_ref()
                        == Some(&uast_core::ConceptId::COPULA)
                        || (!is_non_copula_aux(&words[cop])
                            && !matches!(
                                words[cop].lemma.as_str(),
                                "do" | "can"
                                    | "could"
                                    | "will"
                                    | "would"
                                    | "shall"
                                    | "should"
                                    | "may"
                                    | "might"
                                    | "must"
                            ));
                    let subject = self.noun_phrase_inner(
                        &words,
                        &mut nodes,
                        &mut at,
                        language,
                        is_copular_aux,
                        false,
                    )?;
                    let mut post_modifiers = Vec::new();
                    while words.get(at).is_some_and(|word| {
                        word.upos == UPos::Adv
                            || (word.upos == UPos::Part
                                && word
                                    .features
                                    .iter()
                                    .any(|f| f.name == FeatureName::POLARITY))
                    }) {
                        post_modifiers.push(at);
                        at += 1;
                    }
                    if let Some(verb) = self.v2_modal_bracket(
                        &words,
                        &mut nodes,
                        &mut at,
                        cop,
                        Some(subject),
                        &post_modifiers,
                        language,
                    )? {
                        verb
                    } else if !is_copular_aux {
                        return Err(LanguageError::new(
                            "expected a verbal bracket after fronted-clause V2 auxiliary",
                        ));
                    } else {
                        let pred = match words.get(at).map(|w| w.upos) {
                            Some(UPos::Adj) => {
                                let adj = at;
                                at += 1;
                                adj
                            }
                            Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => {
                                self.noun_phrase_after_predicate(
                                    &words, &mut nodes, &mut at, language,
                                )?
                            }
                            _ => {
                                return Err(LanguageError::new(
                                    "expected a predicate after fronted-clause V2 copula",
                                ));
                            }
                        };
                        nodes[pred].head = None;
                        nodes[pred].relation = "root".parse().expect("a relation");
                        self.attach(&mut nodes, subject, pred, UniversalRelation::Nsubj);
                        self.attach(&mut nodes, cop, pred, UniversalRelation::Cop);
                        for modifier in post_modifiers {
                            self.attach(&mut nodes, modifier, pred, UniversalRelation::Advmod);
                        }
                        pred
                    }
                }
                _ => {
                    return Err(LanguageError::new(
                        "a V2 matrix clause after a fronted subordinate clause must open with the finite verb or copula",
                    ));
                }
            };
            self.predicate_agreement(&words, &mut nodes, root, language)?;
            self.case_from_relation(&words, &mut nodes, language)?;
            self.resolve_reflexive_binding(&mut nodes)?;
            self.normalize_modal_negation_semantics(&mut nodes, language);
            self.finish(
                &forms,
                words.len(),
                nodes,
                at,
                root,
                punctuation.clone(),
                multiword_tokens.clone(),
            )
        })?;
        attach_quoted_ccomps(&mut analysis, quoted_ccomps, false, self.catalog, language)?;
        // In pro-drop languages (e.g. Spanish `Lee el libro!`, Turkish
        // `Kitabı oku!`), an exclamation mark disambiguates a subjectless
        // finite verb that has an explicit `Mood=Imp` inflection.
        let has_exclamation = analysis
            .words
            .iter()
            .any(|w| w.upos == UPos::Punct && matches!(w.form.as_str(), "!" | "！"));
        if let Some(root_idx) = analysis
            .words
            .iter()
            .position(|w| w.head.is_none() && w.upos == UPos::Verb)
            && !analysis.words.iter().any(|dep| {
                dep.head == Some(root_idx) && dep.relation.relation == UniversalRelation::Nsubj
            })
        {
            let has_neg = analysis.words.iter().any(|dep| {
                dep.head == Some(root_idx)
                    && dep.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
            });
            let form = analysis.words[root_idx].form.clone();
            let lemma = analysis.words[root_idx]
                .lemma
                .clone()
                .unwrap_or_else(|| form.clone());
            if has_neg {
                // In Spanish, a subjectless negated 2nd-person present
                // subjunctive main verb (`No leas el libro!`, `No comas la
                // manzana!`, `No abras la puerta!`) is the standard negative
                // imperative (prohibitive) and normalizes to `Mood=Imp`.
                let is_es_neg_sub_imp = language.as_str().split('-').next() == Some("es")
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::SUB))
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::PERSON, &FeatureValue::SECOND))
                    && analysis.words[root_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::PRES))
                    && !analysis.words.iter().any(|dep| {
                        dep.head == Some(root_idx)
                            && matches!(
                                dep.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                // In languages whose affirmative imperative form is forbidden
                // under negation (e.g. Spanish `no lee` = 3sg indicative, not
                // negative imperative `no leas`), narrow a `Mood=Imp,Ind` verb
                // to its indicative inflection instead of promoting imperative.
                let has_imp = analysis.words[root_idx].features.iter().any(|f| {
                    f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Imp")
                });
                if is_es_neg_sub_imp {
                    analysis.words[root_idx]
                        .features
                        .retain(|f| f.name != FeatureName::MOOD && f.name != FeatureName::TENSE);
                    analysis.words[root_idx]
                        .features
                        .push(Feature::new(FeatureName::MOOD, FeatureValue::IMP));
                } else if has_imp
                    && matches!(language.as_str().split('-').next(), Some("es" | "ca"))
                    && let Some(ind_features) = self.catalog.lexicon.iter().find_map(|entry| {
                        (entry.language.is_compatible_with(language)
                            && entry.upos == Some(UPos::Verb)
                            && entry.headword.eq_ignore_ascii_case(&lemma))
                        .then(|| {
                            entry.matching_inflections(&form).find(|inf| {
                                !inf.features.iter().any(|f| {
                                    (f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp"))
                                        || (f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|v| v.as_str() == "Inf"))
                                })
                            })
                        })
                        .flatten()
                        .map(|inf| inf.features.clone())
                    })
                {
                    analysis.words[root_idx].features = ind_features;
                }
            } else if has_exclamation
                && let Some(imp_features) = self.catalog.lexicon.iter().find_map(|entry| {
                    (entry.language.is_compatible_with(language)
                        && entry.upos == Some(UPos::Verb)
                        && entry.headword.eq_ignore_ascii_case(&lemma))
                    .then(|| {
                        entry.matching_inflections(&form).find(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::MOOD
                                    && f.values.iter().any(|v| v.as_str() == "Imp")
                            })
                        })
                    })
                    .flatten()
                    .map(|inf| inf.features.clone())
                })
            {
                analysis.words[root_idx].features = imp_features;
            }
        }
        self.reject_ambiguous_polar_if(&analysis, language)?;
        Ok(analysis)
    }

    fn is_relative_marker_token(&self, surface: &str, language: &LanguageTag) -> bool {
        let lower = surface.to_lowercase();
        if self
            .profile
            .relatives
            .iter()
            .any(|r| r.to_lowercase() == lower)
        {
            return true;
        }
        self.catalog.lexicon.iter().any(|entry| {
            entry.language.is_compatible_with(language)
                && (self
                    .profile
                    .relatives
                    .iter()
                    .any(|r| r.to_lowercase() == entry.headword.to_lowercase())
                    || entry.inflections.iter().any(|inf| {
                        inf.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Rel")
                        })
                    }))
                && (entry.headword.to_lowercase() == lower
                    || entry.matching_inflections(surface).next().is_some())
        })
    }

    /// Whether a finite verb or copula in a verb-final relative clause has at
    /// least one finite inflection compatible in `Number` and `Person` with
    /// `subject` (either the antecedent noun or an inner NP).
    fn relative_verb_agrees_with(
        &self,
        words: &[Word],
        nodes: &[SyntacticWord],
        verb: usize,
        subject: usize,
        language: &LanguageTag,
    ) -> Result<bool, LanguageError> {
        let Some(entry) = self.catalog.lexicon.get(words[verb].lexeme_index) else {
            return Ok(true);
        };
        let finite_inflections: Vec<&[Feature]> = entry
            .matching_inflections(&words[verb].form)
            .filter(|inf| {
                !inf.features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM
                        && f.values
                            .iter()
                            .any(|v| matches!(v.as_str(), "Inf" | "Part" | "Ger"))
                })
            })
            .map(|inf| inf.features.as_slice())
            .collect();
        if finite_inflections.is_empty() {
            return Ok(false);
        }
        let Ok((_, subj_candidates)) = self.nominal_readings(words, nodes, subject, language, None)
        else {
            return Ok(true);
        };
        if subj_candidates.is_empty() {
            return Ok(true);
        }
        let subject_person = if matches!(nodes[subject].upos, UPos::Noun | UPos::Propn) {
            Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD))
        } else {
            nodes[subject]
                .features
                .iter()
                .find(|f| f.name == FeatureName::PERSON)
                .cloned()
        };
        let matching_verb_readings: Vec<Vec<Feature>> = finite_inflections
            .into_iter()
            .filter(|verb_feats| {
                subject_person.as_ref().is_none_or(|sp| {
                    verb_feats
                        .iter()
                        .find(|f| f.name == FeatureName::PERSON)
                        .is_none_or(|vp| sp.intersection(vp).is_some())
                })
            })
            .map(|verb_feats| {
                verb_feats
                    .iter()
                    .filter(|f| f.name == FeatureName::NUMBER)
                    .cloned()
                    .collect()
            })
            .collect();
        if matching_verb_readings.is_empty() {
            return Ok(false);
        }
        let mut combined = subj_candidates;
        combined.push((verb, matching_verb_readings));
        Ok(NominalReading::admits(
            &combined,
            &self.profile.agreement.marked,
        ))
    }

    fn is_cconj_token(&self, surface: &str, language: &LanguageTag) -> bool {
        let lower = surface.to_lowercase();
        self.catalog.lexicon.iter().any(|entry| {
            entry.language.is_compatible_with(language)
                && entry.upos == Some(UPos::Cconj)
                && (entry.headword.eq_ignore_ascii_case(surface)
                    || entry.headword == lower
                    || entry
                        .inflections
                        .iter()
                        .any(|infl| infl.form.eq_ignore_ascii_case(surface) || infl.form == lower))
        })
    }

    fn combine_multiword_sconj_tokens(
        &self,
        tokens: Vec<(String, TokenKind, Span)>,
        language: &LanguageTag,
    ) -> Vec<(String, TokenKind, Span)> {
        let split_sconj_surface = |surface: &str| -> Vec<(String, TokenKind)> {
            let mut parts = Vec::new();
            for chunk in surface.split_whitespace() {
                if let Some(word_part) = chunk.strip_suffix(',') {
                    if !word_part.is_empty() {
                        parts.push((word_part.to_lowercase(), TokenKind::Word));
                    }
                    parts.push((",".to_string(), TokenKind::Symbol));
                } else {
                    parts.push((chunk.to_lowercase(), TokenKind::Word));
                }
            }
            parts
        };
        let mut multiword_sconjs: Vec<Vec<(String, TokenKind)>> = Vec::new();
        for entry in self.catalog.lexicon.iter().filter(|entry| {
            entry.language.is_compatible_with(language)
                && matches!(
                    entry.upos,
                    Some(UPos::Sconj | UPos::Pron | UPos::Adv | UPos::Det | UPos::Adp)
                )
        }) {
            if entry.headword.contains(' ') {
                let parts = split_sconj_surface(&entry.headword);
                if parts.len() >= 2 && !multiword_sconjs.contains(&parts) {
                    multiword_sconjs.push(parts);
                }
            }
            for infl in &entry.inflections {
                if infl.form.contains(' ') {
                    let parts = split_sconj_surface(&infl.form);
                    if parts.len() >= 2 && !multiword_sconjs.contains(&parts) {
                        multiword_sconjs.push(parts);
                    }
                }
            }
        }
        if multiword_sconjs.is_empty() {
            return tokens;
        }
        struct MultiwordSconjMatch {
            consumed: usize,
            combined: String,
            merged_span: Span,
            trailing: Option<(String, Span)>,
        }
        let is_fr = language.as_str().split('-').next() == Some("fr");
        let is_es = language.as_str().split('-').next() == Some("es");
        let mut out = Vec::with_capacity(tokens.len());
        let mut i = 0usize;
        while i < tokens.len() {
            if tokens[i].1 != TokenKind::Word {
                out.push(tokens[i].clone());
                i += 1;
                continue;
            }
            let mut best: Option<MultiwordSconjMatch> = None;
            for parts in &multiword_sconjs {
                let n = parts.len();
                if i + n > tokens.len() {
                    continue;
                }
                let kinds_match = (0..n).all(|k| tokens[i + k].1 == parts[k].1);
                if !kinds_match {
                    continue;
                }
                let exact_match = (0..n).all(|k| tokens[i + k].0.to_lowercase() == parts[k].0);
                if exact_match {
                    let mut combined = String::new();
                    for (idx, (form, kind, _)) in tokens[i..i + n].iter().enumerate() {
                        if idx > 0 && *kind != TokenKind::Symbol {
                            combined.push(' ');
                        }
                        combined.push_str(form);
                    }
                    let merged_span = Span {
                        start: tokens[i].2.start,
                        end: tokens[i + n - 1].2.end,
                    };
                    if best.as_ref().is_none_or(|m| n > m.consumed) {
                        best = Some(MultiwordSconjMatch {
                            consumed: n,
                            combined,
                            merged_span,
                            trailing: None,
                        });
                    }
                    continue;
                }
                // French vowel-elided multi-word `... que` / `... de` expressions
                // (`parce qu'un`, `parce qu'il`, `pendant qu'un`, `beaucoup
                // d'enfants`, `peu d'hommes`): split the elided `qu'`/`d'`<rest>
                // token into `<prefix> que`/`<prefix> de` + `<rest>` when
                // `<rest>` begins with a French vowel or mute `h`.
                if is_fr
                    && parts.iter().all(|(_, kind)| *kind == TokenKind::Word)
                    && let Some((full_tail, elided_prefix)) =
                        match parts.last().map(|(p, _)| p.as_str()) {
                            Some("que") => Some(("que", "qu")),
                            Some("de") => Some(("de", "d")),
                            _ => None,
                        }
                    && (0..n - 1).all(|k| tokens[i + k].0.to_lowercase() == parts[k].0)
                {
                    let last_tok = &tokens[i + n - 1];
                    let elided = last_tok
                        .0
                        .get(..elided_prefix.len())
                        .filter(|p| p.eq_ignore_ascii_case(elided_prefix))
                        .and_then(|_| {
                            let after_prefix = &last_tok.0[elided_prefix.len()..];
                            let apos_len = if after_prefix.starts_with('\'') {
                                1
                            } else if after_prefix.starts_with('\u{2019}') {
                                '\u{2019}'.len_utf8()
                            } else {
                                return None;
                            };
                            let rest = &after_prefix[apos_len..];
                            rest.chars()
                                .next()
                                .filter(|ch| {
                                    matches!(
                                        ch.to_lowercase().next(),
                                        Some(
                                            'a' | 'à'
                                                | 'â'
                                                | 'e'
                                                | 'é'
                                                | 'è'
                                                | 'ê'
                                                | 'ë'
                                                | 'i'
                                                | 'î'
                                                | 'ï'
                                                | 'o'
                                                | 'ô'
                                                | 'u'
                                                | 'ù'
                                                | 'û'
                                                | 'ü'
                                                | 'y'
                                                | 'h'
                                        )
                                    )
                                })
                                .map(|_| (elided_prefix.len() + apos_len, rest.to_string()))
                        });
                    if let Some((prefix_len, rest)) = elided {
                        let mut combined_parts: Vec<&str> = tokens[i..i + n - 1]
                            .iter()
                            .map(|(form, _, _)| form.as_str())
                            .collect();
                        combined_parts.push(full_tail);
                        let combined = combined_parts.join(" ");
                        let split_point =
                            (last_tok.2.start + prefix_len as u64).min(last_tok.2.end);
                        let merged_span = Span {
                            start: tokens[i].2.start,
                            end: split_point,
                        };
                        let rest_span = Span {
                            start: split_point,
                            end: last_tok.2.end,
                        };
                        if best.as_ref().is_none_or(|m| n > m.consumed) {
                            best = Some(MultiwordSconjMatch {
                                consumed: n,
                                combined,
                                merged_span,
                                trailing: Some((rest, rest_span)),
                            });
                        }
                    }
                }
                // French multi-word `... de` + `le`/`les` contraction
                // (`près du`, `près des`, `au lieu du`, `au lieu des`):
                // split `du`/`des` into `<prefix> de` + `le`/`les`.
                if is_fr
                    && parts.iter().all(|(_, kind)| *kind == TokenKind::Word)
                    && parts.last().map(|(p, _)| p.as_str()) == Some("de")
                    && (0..n - 1).all(|k| tokens[i + k].0.to_lowercase() == parts[k].0)
                    && let Some(article) = if tokens[i + n - 1].0.eq_ignore_ascii_case("du") {
                        Some("le")
                    } else if tokens[i + n - 1].0.eq_ignore_ascii_case("des") {
                        Some("les")
                    } else {
                        None
                    }
                {
                    let last_tok = &tokens[i + n - 1];
                    let mut combined_parts: Vec<&str> = tokens[i..i + n - 1]
                        .iter()
                        .map(|(form, _, _)| form.as_str())
                        .collect();
                    combined_parts.push("de");
                    let combined = combined_parts.join(" ");
                    let split_point = (last_tok.2.start + 1).min(last_tok.2.end);
                    let merged_span = Span {
                        start: tokens[i].2.start,
                        end: split_point,
                    };
                    let rest_span = Span {
                        start: split_point,
                        end: last_tok.2.end,
                    };
                    if best.as_ref().is_none_or(|m| n > m.consumed) {
                        best = Some(MultiwordSconjMatch {
                            consumed: n,
                            combined,
                            merged_span,
                            trailing: Some((article.to_string(), rest_span)),
                        });
                    }
                }
                // Spanish multi-word `... de` + `el` contraction (`antes del`,
                // `después del`): split `del` into `<prefix> de` + `el`.
                if is_es
                    && parts.iter().all(|(_, kind)| *kind == TokenKind::Word)
                    && parts.last().map(|(p, _)| p.as_str()) == Some("de")
                    && (0..n - 1).all(|k| tokens[i + k].0.to_lowercase() == parts[k].0)
                    && tokens[i + n - 1].0.eq_ignore_ascii_case("del")
                {
                    let last_tok = &tokens[i + n - 1];
                    let mut combined_parts: Vec<&str> = tokens[i..i + n - 1]
                        .iter()
                        .map(|(form, _, _)| form.as_str())
                        .collect();
                    combined_parts.push("de");
                    let combined = combined_parts.join(" ");
                    let split_point = (last_tok.2.start + 1).min(last_tok.2.end);
                    let merged_span = Span {
                        start: tokens[i].2.start,
                        end: split_point,
                    };
                    let rest_span = Span {
                        start: split_point,
                        end: last_tok.2.end,
                    };
                    if best.as_ref().is_none_or(|m| n > m.consumed) {
                        best = Some(MultiwordSconjMatch {
                            consumed: n,
                            combined,
                            merged_span,
                            trailing: Some(("el".to_string(), rest_span)),
                        });
                    }
                }
            }
            if let Some(m) = best {
                out.push((m.combined, TokenKind::Word, m.merged_span));
                if let Some((rest, rest_span)) = m.trailing {
                    out.push((rest, TokenKind::Word, rest_span));
                }
                i += m.consumed;
            } else if is_fr
                && let Some((prefix_len, rest)) = [
                    ("puisqu'", 7usize),
                    ("Puisqu'", 7usize),
                    ("puisqu\u{2019}", 6 + '\u{2019}'.len_utf8()),
                    ("Puisqu\u{2019}", 6 + '\u{2019}'.len_utf8()),
                ]
                .into_iter()
                .find_map(|(prefix, len)| {
                    tokens[i]
                        .0
                        .strip_prefix(prefix)
                        .filter(|rest| !rest.is_empty())
                        .map(|rest| (len, rest.to_string()))
                })
            {
                let span = tokens[i].2;
                let split_point = (span.start + prefix_len as u64).min(span.end);
                out.push((
                    "puisque".to_string(),
                    TokenKind::Word,
                    Span {
                        start: span.start,
                        end: split_point,
                    },
                ));
                out.push((
                    rest,
                    TokenKind::Word,
                    Span {
                        start: split_point,
                        end: span.end,
                    },
                ));
                i += 1;
            } else {
                out.push(tokens[i].clone());
                i += 1;
            }
        }
        out
    }

    fn sconj_candidate(&self, surface: &str, span: Span, language: &LanguageTag) -> Option<Word> {
        let lower = surface.to_lowercase();
        let (lexeme_index, entry) =
            self.catalog.lexicon.iter().enumerate().find(|(_, entry)| {
                entry.language.is_compatible_with(language)
                    && entry.upos == Some(UPos::Sconj)
                    && (entry.headword.eq_ignore_ascii_case(surface)
                        || entry.headword == lower
                        || entry.inflections.iter().any(|infl| {
                            infl.form.eq_ignore_ascii_case(surface) || infl.form == lower
                        }))
            })?;
        Some(Word {
            form: surface.to_string(),
            lemma: entry.headword.clone(),
            upos: UPos::Sconj,
            features: entry
                .inflections
                .first()
                .map(|infl| infl.features.clone())
                .unwrap_or_default(),
            span: Some(span),
            concept: if entry.concepts.len() == 1 {
                entry.concepts.first().cloned()
            } else {
                None
            },
            morphemes: Vec::new(),
            lexeme_index,
            morphology_features: Vec::new(),
        })
    }

    fn has_lexicon_concept(&self, word: &Word, target: &str) -> bool {
        word.concept.as_ref().is_some_and(|c| c.as_str() == target)
            || self
                .catalog
                .lexicon
                .get(word.lexeme_index)
                .is_some_and(|entry| entry.concepts.iter().any(|c| c.as_str() == target))
    }

    fn is_adverbial_sconj(&self, word: &Word) -> bool {
        let is_adv_concept = |c: &uast_core::ConceptId| {
            matches!(
                c.as_str(),
                "uast:because"
                    | "uast:when_sconj"
                    | "uast:if"
                    | "uast:after"
                    | "uast:without"
                    | "uast:although"
                    | "uast:while"
                    | "uast:whereas"
                    | "uast:before"
                    | "uast:until"
                    | "uast:in_order_to"
                    | "uast:as_soon_as"
                    | "uast:since_reason"
            )
        };
        word.concept.as_ref().is_some_and(is_adv_concept)
            || self
                .catalog
                .lexicon
                .get(word.lexeme_index)
                .is_some_and(|entry| entry.concepts.iter().any(is_adv_concept))
    }

    /// `text` read as `language` with a morphological layer: the pieces are
    /// words once `morphology` has read them, and every word carries the
    /// morphemes it was read from. Requires exactly one sentence.
    ///
    /// This is the reader for a language written without spaces between words
    /// and marking its clauses with particles -- Japanese. The layer settles
    /// what a word is and what it is made of; the profile settles where it
    /// stands and what marks it; and the clause shape [`ClauseOrder::of`] reads
    /// from the profile decides which reader runs. English, Spanish and German
    /// read exactly as they did.
    pub fn analyse_with(
        &self,
        text: &str,
        language: &LanguageTag,
        morphology: &dyn Morphology,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let tree = DiscourseParser::parse(text, language)
            .map_err(|error| LanguageError::new(format!("the text cannot be read: {error}")))?;
        let sentence = single_sentence(&tree)?;
        let tokens: Vec<Span> = tree
            .subtree_ids(sentence)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
            .map(|id| tree.node(id).span)
            .filter(|span| {
                TokenKind::of_text(&text[span.start as usize..span.end as usize])
                    != TokenKind::Whitespace
            })
            .collect();
        self.analyse_with_tokens(tokens, text, language, morphology)
    }

    fn analyse_with_tokens(
        &self,
        mut tokens: Vec<Span>,
        text: &str,
        language: &LanguageTag,
        morphology: &dyn Morphology,
    ) -> Result<DependencyAnalysis, LanguageError> {
        // Punctuation goes after the clause and hangs from its root. Stop at
        // closing quotation marks so balanced direct quotes (`"..."`, `「...」`,
        // `«...»`) remain intact for quote extraction below.
        let mut punctuation = Vec::new();
        while let Some(span) = tokens.last() {
            let piece = &text[span.start as usize..span.end as usize];
            if TokenKind::of_text(piece) != TokenKind::Symbol
                || matches!(piece, "\"" | "”" | "»" | "」" | "』")
            {
                break;
            }
            punctuation.push((piece.to_string(), *span));
            tokens.pop();
        }
        punctuation.reverse();

        // In Japanese verb-final clauses, extract balanced quoted clauses
        // (`「...」と` / `『...』と`), analyze each inner clause recursively with
        // the same chunker and morphology, and attach them as `ccomp`
        // dependents of the outer matrix verb.
        let mut quoted_ccomps: Vec<QuotedComplement> = Vec::new();
        if ClauseOrder::of(self.profile) == ClauseOrder::VerbLast
            && language.as_str().split('-').next() == Some("ja")
        {
            let mut outer_tokens = Vec::with_capacity(tokens.len());
            let mut idx = 0;
            while idx < tokens.len() {
                let piece = &text[tokens[idx].start as usize..tokens[idx].end as usize];
                let closer = match piece {
                    "「" => Some("」"),
                    "『" => Some("』"),
                    _ => None,
                };
                if let Some(close_mark) = closer {
                    let open_span = tokens[idx];
                    let mut depth = 1usize;
                    let mut j = idx + 1;
                    let mut found_close = None;
                    while j < tokens.len() {
                        let tok = &text[tokens[j].start as usize..tokens[j].end as usize];
                        if tok == piece {
                            depth += 1;
                        } else if tok == close_mark {
                            depth -= 1;
                            if depth == 0 {
                                found_close = Some(j);
                                break;
                            }
                        }
                        j += 1;
                    }
                    if let Some(close_idx) = found_close
                        && close_idx > idx + 1
                    {
                        let inner_tokens = tokens[idx + 1..close_idx].to_vec();
                        let close_span = tokens[close_idx];
                        let mut next_idx = close_idx + 1;
                        let mut mark: Option<(String, Span)> = None;
                        if let Some(&after_span) = tokens.get(next_idx) {
                            let after_text =
                                &text[after_span.start as usize..after_span.end as usize];
                            if after_text == "と" {
                                mark = Some(("と".to_string(), after_span));
                                next_idx += 1;
                            } else if after_text.starts_with('と') {
                                let to_len = 'と'.len_utf8() as u64;
                                mark = Some((
                                    "と".to_string(),
                                    Span::new(after_span.start, after_span.start + to_len)
                                        .expect("valid と span"),
                                ));
                                tokens[next_idx] =
                                    Span::new(after_span.start + to_len, after_span.end)
                                        .expect("valid remainder span");
                            }
                        }
                        if mark.is_some() {
                            let inner_analysis =
                                self.analyse_with_tokens(inner_tokens, text, language, morphology)?;
                            quoted_ccomps.push(QuotedComplement {
                                analysis: inner_analysis,
                                open: (piece.to_string(), open_span),
                                close: (close_mark.to_string(), close_span),
                                mark,
                            });
                            idx = next_idx;
                            continue;
                        }
                    }
                }
                outer_tokens.push(tokens[idx]);
                idx += 1;
            }
            tokens = outer_tokens;
        } else {
            // Non-Japanese morphology paths (e.g. Chinese `LexiconMorphology`,
            // Arabic `AffixMorphology`) still extract balanced direct quotes
            // (`"..."`, `“...”`, `«...»`, `「...」`, `『...』`) and parse each
            // quoted clause recursively with the same morphology.
            let mut outer_tokens: Vec<Span> = Vec::with_capacity(tokens.len());
            let mut idx = 0;
            while idx < tokens.len() {
                let piece = &text[tokens[idx].start as usize..tokens[idx].end as usize];
                let closer = match piece {
                    "\"" => Some("\""),
                    "“" => Some("”"),
                    "«" => Some("»"),
                    "「" => Some("」"),
                    "『" => Some("』"),
                    _ => None,
                };
                if let Some(close_mark) = closer {
                    let open_span = tokens[idx];
                    let mut depth = 1usize;
                    let mut j = idx + 1;
                    let mut found_close = None;
                    while j < tokens.len() {
                        let tok = &text[tokens[j].start as usize..tokens[j].end as usize];
                        if piece != close_mark && tok == piece {
                            depth += 1;
                        } else if tok == close_mark {
                            depth -= 1;
                            if depth == 0 {
                                found_close = Some(j);
                                break;
                            }
                        }
                        j += 1;
                    }
                    if let Some(close_idx) = found_close
                        && close_idx > idx + 1
                    {
                        let inner_tokens = tokens[idx + 1..close_idx].to_vec();
                        let close_span = tokens[close_idx];
                        if let Ok(inner_analysis) =
                            self.analyse_with_tokens(inner_tokens, text, language, morphology)
                        {
                            // Drop an immediately preceding reporting colon
                            // (`:` / `：`) so `我说：「我喜欢猫」` reads cleanly.
                            if let Some(&prev_span) = outer_tokens.last()
                                && matches!(
                                    &text[prev_span.start as usize..prev_span.end as usize],
                                    ":" | "："
                                )
                            {
                                outer_tokens.pop();
                            }
                            quoted_ccomps.push(QuotedComplement {
                                analysis: inner_analysis,
                                open: (piece.to_string(), open_span),
                                close: (close_mark.to_string(), close_span),
                                mark: None,
                            });
                            idx = close_idx + 1;
                            continue;
                        }
                    }
                }
                outer_tokens.push(tokens[idx]);
                idx += 1;
            }
            tokens = outer_tokens;
        }

        // In verb-last clauses, split around internal Japanese clause commas
        // (`、`) so subordinate clauses like `子供は本を読むから、家は大きい。`
        // morphologize cleanly on each side while rejecting commas that do not
        // follow a subordinator (`Sconj`) or converb (`VerbForm=Conv`).
        let mut words = Vec::new();
        let mut comma_after_word: Vec<usize> = Vec::new();
        if ClauseOrder::of(self.profile) == ClauseOrder::VerbLast {
            let mut run_start = 0usize;
            for i in 0..=tokens.len() {
                let is_comma = i < tokens.len()
                    && &text[tokens[i].start as usize..tokens[i].end as usize] == "、";
                if i == tokens.len() || is_comma {
                    if run_start < i {
                        let pieces: Vec<Piece> = tokens[run_start..i]
                            .iter()
                            .map(|span| Piece {
                                text: text[span.start as usize..span.end as usize].to_string(),
                                span: *span,
                            })
                            .collect();
                        for units in morphology.words(&pieces) {
                            words.push(self.morphemic_word(&units, morphology, language)?);
                        }
                    }
                    if is_comma {
                        if words.is_empty() || i + 1 >= tokens.len() {
                            return Err(LanguageError::new(
                                "unexpected clause comma `、` without surrounding clauses",
                            ));
                        }
                        comma_after_word.push(words.len() - 1);
                    }
                    run_start = i + 1;
                }
            }
        } else {
            let pieces: Vec<Piece> = tokens
                .iter()
                .map(|span| Piece {
                    text: text[span.start as usize..span.end as usize].to_string(),
                    span: *span,
                })
                .collect();
            for units in morphology.words(&pieces) {
                words.push(self.morphemic_word(&units, morphology, language)?);
            }
        }

        // Validate that every stripped internal `、` sits at a genuine
        // subordinate clause boundary (after an `Sconj` like `から`/`と`/`なら`
        // or after a `VerbForm=Conv` converb or converb + `に`).
        for &word_idx in &comma_after_word {
            let valid_boundary = words.get(word_idx).is_some_and(|w| {
                w.upos == UPos::Sconj
                    || (w.form == "と"
                        && word_idx > 0
                        && matches!(words[word_idx - 1].upos, UPos::Verb | UPos::Aux | UPos::Adj))
                    || w.features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.iter().any(|v| v.as_str() == "Conv")
                    })
                    || (w.form == "に"
                        && word_idx > 0
                        && words[word_idx - 1].features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values.iter().any(|v| v.as_str() == "Conv")
                        }))
            });
            if !valid_boundary {
                return Err(LanguageError::new(format!(
                    "unexpected clause comma `、` after {:?}",
                    words[word_idx].form
                )));
            }
        }

        let mut analysis = match ClauseOrder::of(self.profile) {
            ClauseOrder::VerbLast => self.particle_clause(words, punctuation, language)?,
            ClauseOrder::SubjectFirst | ClauseOrder::VerbInitial => {
                self.read(words, Vec::new(), punctuation, language)?
            }
        };

        attach_quoted_ccomps(
            &mut analysis,
            quoted_ccomps,
            ClauseOrder::of(self.profile) == ClauseOrder::VerbLast,
            self.catalog,
            language,
        )?;
        Ok(analysis)
    }

    /// Reads a nominal fragment using a morphological layer. A Japanese
    /// nominal predicate may also carry a copula without an explicit subject.
    /// Every morpheme must be accounted for; unknown trailing input is an error.
    pub fn analyse_fragment_with(
        &self,
        text: &str,
        language: &LanguageTag,
        morphology: &dyn Morphology,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let tree = DiscourseParser::parse(text, language)
            .map_err(|error| LanguageError::new(format!("the text cannot be read: {error}")))?;
        let sentence = single_sentence(&tree)?;
        let mut tokens: Vec<Span> = tree
            .subtree_ids(sentence)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
            .map(|id| tree.node(id).span)
            .filter(|span| {
                TokenKind::of_text(&text[span.start as usize..span.end as usize])
                    != TokenKind::Whitespace
            })
            .collect();
        let mut punctuation = Vec::new();
        while let Some(span) = tokens.last() {
            let piece = &text[span.start as usize..span.end as usize];
            if TokenKind::of_text(piece) != TokenKind::Symbol {
                break;
            }
            punctuation.push((piece.to_string(), *span));
            tokens.pop();
        }
        punctuation.reverse();
        let pieces: Vec<Piece> = tokens
            .iter()
            .map(|span| Piece {
                text: text[span.start as usize..span.end as usize].to_string(),
                span: *span,
            })
            .collect();
        let mut words = Vec::new();
        for units in morphology.words(&pieces) {
            let first_word = words.len();
            let features = morphology.features(&units);
            let mut cursor = 0;
            for morpheme in &units.morphemes {
                let [segment] = morpheme.segments.as_slice() else {
                    return Err(LanguageError::new(
                        "a discontinuous morpheme cannot be read as a nominal fragment",
                    ));
                };
                if segment.start != cursor || segment.end > units.form.len() {
                    return Err(LanguageError::new(
                        "morpheme spans do not cover the fragment",
                    ));
                }
                let form = units.form.get(segment.clone()).ok_or_else(|| {
                    LanguageError::new("morpheme does not end at a character boundary")
                })?;
                let span = Span::new(
                    units.span.start + segment.start as u64,
                    units.span.start + segment.end as u64,
                )
                .ok_or_else(|| LanguageError::new("invalid morpheme span"))?;
                words.push(self.word(form, language, Some(span))?);
                cursor = segment.end;
            }
            if cursor != units.form.len() {
                return Err(LanguageError::new("morphemes do not cover the fragment"));
            }
            if first_word < words.len() {
                merge_features(&mut words[first_word].features, features.clone())?;
                words[first_word].morphology_features = features;
            } else if !features.is_empty() {
                return Err(LanguageError::new(
                    "morphology returned grammatical features without a morpheme",
                ));
            }
        }
        if language.as_str() == "ja"
            && let Some(suffix) = words
                .iter()
                .enumerate()
                .position(|(i, word)| i > 0 && word.form == "目")
        {
            if suffix < 2
                || words[suffix - 2].upos != UPos::Num
                || words[suffix - 1].upos != UPos::Noun
                || (suffix >= 3 && words[suffix - 3].upos == UPos::Num)
            {
                return Err(LanguageError::new(
                    "the ordinal suffix needs a supported numeral and counter",
                ));
            }
            words[suffix - 2]
                .features
                .push(Feature::new(FeatureName::NUM_TYPE, FeatureValue::ORD));
            words.remove(suffix);
        }
        let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
        let mut nodes: Vec<SyntacticWord> = words
            .iter()
            .map(|word| SyntacticWord {
                form: word.form.clone(),
                lemma: Some(word.lemma.clone()),
                upos: word.upos,
                xpos: None,
                features: word.features.clone(),
                head: None,
                relation: "dep".parse().expect("a relation"),
                span: word.span,
                misc: None,
                concept: word.concept.clone(),
                morphemes: word.morphemes.clone(),
            })
            .collect();
        let mut at = 0;
        let root = self.noun_phrase(&words, &mut nodes, &mut at, language)?;
        nodes[root].head = None;
        nodes[root].relation = "root".parse().expect("a relation");
        if language.as_str() == "ja" && words.get(at).is_some_and(|word| word.lemma == "だ") {
            self.attach(&mut nodes, at, root, UniversalRelation::Cop);
            at += 1;
        }
        let analysis = self.finish(
            &forms,
            words.len(),
            nodes,
            at,
            root,
            punctuation,
            Vec::new(),
        )?;
        analysis.check()?;
        Ok(analysis)
    }

    pub(crate) fn analyse_single_word_with(
        &self,
        text: &str,
        language: &LanguageTag,
        morphology: &dyn Morphology,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let tree = DiscourseParser::parse(text, language)
            .map_err(|error| LanguageError::new(format!("the text cannot be read: {error}")))?;
        let sentence = single_sentence(&tree)?;
        let pieces: Vec<Piece> = tree
            .subtree_ids(sentence)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
            .map(|id| {
                let span = tree.node(id).span;
                Piece {
                    text: text[span.start as usize..span.end as usize].to_string(),
                    span,
                }
            })
            .filter(|piece| TokenKind::of_text(&piece.text) != TokenKind::Whitespace)
            .collect();
        let form: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
        if pieces.is_empty()
            || form != text
            || pieces
                .windows(2)
                .any(|pair| pair[0].span.end != pair[1].span.start)
        {
            return Err(LanguageError::new(
                "morphology cannot read multiple tokens as one isolated word",
            ));
        }
        let units = morphology.words(&pieces);
        let [units] = units.as_slice() else {
            return Err(LanguageError::new(
                "morphology did not return exactly one isolated word",
            ));
        };
        if units.pieces != pieces.len()
            || units.form != text
            || units.span.start != pieces[0].span.start
            || units.span.end != pieces[pieces.len() - 1].span.end
        {
            return Err(LanguageError::new(
                "morphology did not cover the isolated word exactly",
            ));
        }
        units.check()?;
        let word = self.morphemic_word(units, morphology, language)?;
        let analysis = DependencyAnalysis {
            words: vec![SyntacticWord {
                form: word.form,
                lemma: Some(word.lemma),
                upos: word.upos,
                xpos: None,
                features: word.features,
                head: None,
                relation: "root".parse::<DependencyRelation>()?,
                span: word.span,
                misc: None,
                concept: word.concept,
                morphemes: word.morphemes,
            }],
            multiword_tokens: Vec::new(),
        };
        analysis.check()?;
        Ok(analysis)
    }

    /// The lexicon's distinct-POS readings of each token, or the first token it
    /// does not have.
    ///
    /// A token the language fuses is read as the words it holds -- *del* is
    /// *de* and *el* -- and recorded as a multiword token, so the analysis says
    /// two words where the text wrote one.
    fn words_candidates(
        &self,
        tokens: &[(String, TokenKind, Span)],
        language: &LanguageTag,
    ) -> Result<(Vec<Vec<Word>>, Vec<MultiwordToken>), LanguageError> {
        let mut words = Vec::new();
        let mut multiword = Vec::new();
        let mut tok_idx = 0usize;
        while tok_idx < tokens.len() {
            let (form, kind, span) = &tokens[tok_idx];
            tok_idx += 1;
            // Albanian preposed adjective linking article (`i madh`, `e madhe`):
            // combine the two tokens into one multi-word adjective entry when
            // listed together in the Albanian lexicon.
            if language.as_str().split('-').next() == Some("sq")
                && *kind == TokenKind::Word
                && matches!(form.to_lowercase().as_str(), "i" | "e" | "të")
                && let Some((next_form, TokenKind::Word, next_span)) = tokens.get(tok_idx)
            {
                let combined = format!("{form} {next_form}");
                if self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && (entry.headword.eq_ignore_ascii_case(&combined)
                            || entry.matching_inflections(&combined).next().is_some())
                }) {
                    let merged_span = Span {
                        start: span.start,
                        end: next_span.end,
                    };
                    words.push(self.word_candidates(&combined, language, Some(merged_span))?);
                    tok_idx += 1;
                    continue;
                }
            }
            // Contiguous hyphenated lexicon words (`qu'est-ce`, Russian
            // `кто-то`/`кого-то`/`что-то`, etc.): the tokenizer splits `-` as
            // a symbol; recombine `<word>-<word>` when the hyphenated form
            // exists in the language's lexicon.
            if *kind == TokenKind::Word
                && let Some((hyphen, TokenKind::Symbol, hyphen_span)) = tokens.get(tok_idx)
                && hyphen == "-"
                && span.end == hyphen_span.start
                && let Some((part2, TokenKind::Word, part2_span)) = tokens.get(tok_idx + 1)
                && hyphen_span.end == part2_span.start
            {
                let combined = format!("{form}-{part2}");
                let in_lexicon = self.catalog.lexicon.iter().any(|entry| {
                    entry.language.is_compatible_with(language)
                        && (entry.headword.to_lowercase() == combined.to_lowercase()
                            || entry.matching_inflections(&combined).next().is_some())
                });
                if in_lexicon {
                    let merged_span = Span {
                        start: span.start,
                        end: part2_span.end,
                    };
                    let is_first = words.is_empty();
                    words.push(self.word_candidates_at(
                        &combined,
                        language,
                        Some(merged_span),
                        is_first,
                    )?);
                    tok_idx += 2;
                    continue;
                }
            }
            // Framing comma immediately after a sentence-initial non-interrogative
            // adverb in non-V2 languages (`However, the child reads the book.`,
            // `К сожалению, ребёнок спит.`, `Sin embargo, el niño lee el libro.`).
            if !self.profile.order.verb_second
                && *kind != TokenKind::Word
                && form == ","
                && words.len() == 1
                && tok_idx < tokens.len()
                && words[0].iter().any(|cand| {
                    cand.upos == UPos::Adv
                        && !cand.features.iter().any(|f| {
                            (f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| matches!(v.as_str(), "Int" | "Neg")))
                                || f.has(&FeatureName::DEGREE, &FeatureValue::EQU)
                        })
                })
            {
                continue;
            }
            if *kind != TokenKind::Word {
                return Err(LanguageError::new(format!(
                    "{form:?} is not a word, so it cannot be read as one"
                )));
            }
            if let Some(fusion) = self
                .profile
                .fusions
                .iter()
                .find(|fusion| fusion.token.eq_ignore_ascii_case(form))
            {
                if fusion.forms.is_empty() {
                    return Err(LanguageError::new(format!(
                        "fusion {form:?} has no component forms"
                    )));
                }
                let first = words.len();
                for part in &fusion.forms {
                    words.push(self.word_candidates(part, language, None)?);
                }
                multiword.push(MultiwordToken {
                    form: form.clone(),
                    first,
                    last: words.len() - 1,
                    span: Some(*span),
                    misc: None,
                });
                continue;
            }
            // French vowel elision (`n'est`, `n'était`, `n'aime`, ...): expand
            // `n'<stem>` into `["ne", <stem>]` when the whole token is not
            // listed directly in the lexicon.
            if language.as_str().split('-').next() == Some("fr")
                && let Some(rest) = form
                    .strip_prefix("n'")
                    .or_else(|| form.strip_prefix("N'"))
                    .or_else(|| form.strip_prefix("n\u{2019}"))
                    .or_else(|| form.strip_prefix("N\u{2019}"))
                && !rest.is_empty()
                && !self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && (entry.headword.eq_ignore_ascii_case(form)
                            || entry.matching_inflections(form).next().is_some())
                })
            {
                let first = words.len();
                words.push(self.word_candidates("ne", language, None)?);
                words.push(self.word_candidates(rest, language, None)?);
                multiword.push(MultiwordToken {
                    form: form.clone(),
                    first,
                    last: words.len() - 1,
                    span: Some(*span),
                    misc: None,
                });
                continue;
            }
            // French elided definite article (`l'homme`, `l'eau`, ...): expand
            // `l'<stem>` into `[le|la, <stem>]` so nominal agreement selects
            // the stem noun's gender.
            if language.as_str().split('-').next() == Some("fr")
                && let Some(rest) = form
                    .strip_prefix("l'")
                    .or_else(|| form.strip_prefix("L'"))
                    .or_else(|| form.strip_prefix("l\u{2019}"))
                    .or_else(|| form.strip_prefix("L\u{2019}"))
                && !rest.is_empty()
                && !self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && (entry.headword.eq_ignore_ascii_case(form)
                            || entry.matching_inflections(form).next().is_some())
                })
            {
                let first = words.len();
                let mut det_candidates = self.word_candidates("le", language, None)?;
                if let Ok(la_candidates) = self.word_candidates("la", language, None) {
                    det_candidates.extend(la_candidates);
                }
                words.push(det_candidates);
                words.push(self.word_candidates(rest, language, None)?);
                multiword.push(MultiwordToken {
                    form: form.clone(),
                    first,
                    last: words.len() - 1,
                    span: Some(*span),
                    misc: None,
                });
                continue;
            }
            // French pronoun/clitic vowel elision (`j'étais`, `m'aime`, `t'aime`)
            // and hyphenated affirmative imperative enclitics (`Vois-le`, `Vois-moi`).
            if language.as_str().split('-').next() == Some("fr")
                && !self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && (entry.headword.eq_ignore_ascii_case(form)
                            || entry.matching_inflections(form).next().is_some())
                })
            {
                let elided_pron = [
                    ("j'", "je"),
                    ("J'", "je"),
                    ("j\u{2019}", "je"),
                    ("J\u{2019}", "je"),
                    ("m'", "me"),
                    ("M'", "me"),
                    ("m\u{2019}", "me"),
                    ("M\u{2019}", "me"),
                    ("t'", "te"),
                    ("T'", "te"),
                    ("t\u{2019}", "te"),
                    ("T\u{2019}", "te"),
                    ("qu'", "que"),
                    ("Qu'", "que"),
                    ("qu\u{2019}", "que"),
                    ("Qu\u{2019}", "que"),
                    ("puisqu'", "puisque"),
                    ("Puisqu'", "puisque"),
                    ("puisqu\u{2019}", "puisque"),
                    ("Puisqu\u{2019}", "puisque"),
                ]
                .into_iter()
                .find_map(|(prefix, full)| {
                    form.strip_prefix(prefix)
                        .filter(|rest| !rest.is_empty())
                        .map(|rest| (full, rest))
                });
                if let Some((full_pron, rest)) = elided_pron {
                    let first = words.len();
                    words.push(self.word_candidates(full_pron, language, None)?);
                    words.push(self.word_candidates(rest, language, None)?);
                    multiword.push(MultiwordToken {
                        form: form.clone(),
                        first,
                        last: words.len() - 1,
                        span: Some(*span),
                        misc: None,
                    });
                    continue;
                }
                if let Some((verb_part, clitic_part)) = form.split_once('-')
                    && !verb_part.is_empty()
                    && matches!(
                        clitic_part.to_lowercase().as_str(),
                        "le" | "la" | "les" | "moi" | "toi" | "nous"
                    )
                {
                    let first = words.len();
                    words.push(self.word_candidates(verb_part, language, None)?);
                    words.push(self.word_candidates(clitic_part, language, None)?);
                    multiword.push(MultiwordToken {
                        form: form.clone(),
                        first,
                        last: words.len() - 1,
                        span: Some(*span),
                        misc: None,
                    });
                    continue;
                }
            }
            // Spanish infinitival enclitics (`verme`, `verte`, `vernos`, `verse`,
            // `verlo`, `dármelo`) split into `[infinitive, clitic...]` when the
            // stem is a known Spanish infinitive (`VerbForm=Inf`) in the catalog.
            if language.as_str().split('-').next() == Some("es")
                && !self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && (entry.headword.eq_ignore_ascii_case(form)
                            || entry.matching_inflections(form).next().is_some())
                })
            {
                const ES_CLITICS: &[&str] = &[
                    "nos", "los", "las", "les", "me", "te", "se", "os", "lo", "la", "le",
                ];
                let lower = form.to_lowercase();
                let is_es_inf = |stem: &str| {
                    self.catalog.lexicon.iter().any(|entry| {
                        entry.language == *language
                            && entry.upos == Some(UPos::Verb)
                            && entry.matching_inflections(stem).any(|inf| {
                                inf.features.iter().any(|f| {
                                    f.name == FeatureName::VERB_FORM
                                        && f.values.iter().any(|v| v.as_str() == "Inf")
                                })
                            })
                    })
                };
                let split_single = ES_CLITICS.iter().find_map(|&clitic| {
                    let stem = lower.strip_suffix(clitic)?;
                    if !stem.is_empty() && is_es_inf(stem) {
                        Some(vec![stem.to_string(), clitic.to_string()])
                    } else {
                        None
                    }
                });
                let split_double = if split_single.is_none() {
                    ES_CLITICS.iter().find_map(|&c2| {
                        let rest = lower.strip_suffix(c2)?;
                        ES_CLITICS.iter().find_map(|&c1| {
                            let accented_stem = rest.strip_suffix(c1)?;
                            let unaccented: String = accented_stem
                                .chars()
                                .map(|ch| match ch {
                                    'á' => 'a',
                                    'é' => 'e',
                                    'í' => 'i',
                                    other => other,
                                })
                                .collect();
                            if !unaccented.is_empty() && is_es_inf(&unaccented) {
                                Some(vec![unaccented, c1.to_string(), c2.to_string()])
                            } else {
                                None
                            }
                        })
                    })
                } else {
                    None
                };
                if let Some(parts) = split_single.or(split_double) {
                    let first = words.len();
                    for part in parts {
                        words.push(self.word_candidates(&part, language, None)?);
                    }
                    multiword.push(MultiwordToken {
                        form: form.clone(),
                        first,
                        last: words.len() - 1,
                        span: Some(*span),
                        misc: None,
                    });
                    continue;
                }
            }
            // Unambiguous English auxiliary/copula contractions (`doesn't`,
            // `don't`, `didn't`, `isn't`, `aren't`, `wasn't`, `weren't`,
            // `won't`, `can't`, `wouldn't`, `haven't`, `hasn't`, `hadn't`,
            // `mustn't`, `I'm`, `you're`, `we're`, `they're`, `I'll`..`they'll`,
            // `I've`..`they've`): split into their exact UD `MultiwordToken`
            // pair without guessing genuinely ambiguous contractions (`he's`,
            // `she's`, `I'd`, `he'd`).
            if language.as_str().split('-').next() == Some("en")
                && *kind == TokenKind::Word
                && (form.contains('\'') || form.contains('\u{2019}'))
            {
                let normalized = form.replace('\u{2019}', "'").to_lowercase();
                let split_pair: Option<(&str, &str)> = match normalized.as_str() {
                    "doesn't" => Some(("does", "not")),
                    "don't" => Some(("do", "not")),
                    "didn't" => Some(("did", "not")),
                    "isn't" => Some(("is", "not")),
                    "aren't" => Some(("are", "not")),
                    "wasn't" => Some(("was", "not")),
                    "weren't" => Some(("were", "not")),
                    "won't" => Some(("will", "not")),
                    "can't" => Some(("can", "not")),
                    "wouldn't" => Some(("would", "not")),
                    "shouldn't" => Some(("should", "not")),
                    "haven't" => Some(("have", "not")),
                    "hasn't" => Some(("has", "not")),
                    "hadn't" => Some(("had", "not")),
                    "mustn't" => Some(("must", "not")),
                    "i'm" => Some(("I", "am")),
                    "you're" => Some(("you", "are")),
                    "we're" => Some(("we", "are")),
                    "they're" => Some(("they", "are")),
                    "i'll" => Some(("I", "will")),
                    "you'll" => Some(("you", "will")),
                    "he'll" => Some(("he", "will")),
                    "she'll" => Some(("she", "will")),
                    "we'll" => Some(("we", "will")),
                    "they'll" => Some(("they", "will")),
                    "i've" => Some(("I", "have")),
                    "you've" => Some(("you", "have")),
                    "we've" => Some(("we", "have")),
                    "they've" => Some(("they", "have")),
                    _ => None,
                };
                if let Some((first_part, second_part)) = split_pair {
                    let first = words.len();
                    let is_first = words.is_empty();
                    words.push(self.word_candidates_at(first_part, language, None, is_first)?);
                    words.push(self.word_candidates(second_part, language, None)?);
                    multiword.push(MultiwordToken {
                        form: form.clone(),
                        first,
                        last: words.len() - 1,
                        span: Some(*span),
                        misc: None,
                    });
                    continue;
                }
            }
            // English Saxon genitive clitic `'s` (`child's`, `friend's`,
            // `baker's`): split `<noun>'s` (ASCII or typographic apostrophe)
            // into `[<noun>, "'s"]` ONLY when `<noun>` exists as a noun or
            // proper noun in the English catalog (never mis-splitting
            // pronominal contractions like `he's`, `it's`, `what's`).
            if language.as_str().split('-').next() == Some("en")
                && *kind == TokenKind::Word
                && let Some(stem) = form
                    .strip_suffix("'s")
                    .or_else(|| form.strip_suffix("\u{2019}s"))
                && !stem.is_empty()
                && self.catalog.lexicon.iter().any(|entry| {
                    entry.language == *language
                        && matches!(entry.upos, Some(UPos::Noun | UPos::Propn))
                        && (entry.headword.eq_ignore_ascii_case(stem)
                            || entry.matching_inflections(stem).next().is_some())
                })
            {
                let first = words.len();
                let is_first = words.is_empty();
                words.push(self.word_candidates_at(stem, language, None, is_first)?);
                words.push(self.word_candidates("'s", language, None)?);
                multiword.push(MultiwordToken {
                    form: form.clone(),
                    first,
                    last: words.len() - 1,
                    span: Some(*span),
                    misc: None,
                });
                continue;
            }
            let is_first = words.is_empty();
            words.push(self.word_candidates_at(form, language, Some(*span), is_first)?);
        }
        // French `what` (`ce que`/`ce qui` indirect, `qu'est-ce que`/`qu'est-ce qui` direct)
        // contextual disambiguation:
        // - `ce` takes `uast:ce_expl` ONLY immediately before `que`/`qui`.
        // - `qu'est-ce` takes `uast:quest_ce_expl` ONLY immediately before `que`/`qui`.
        // - `qui` takes `uast:what` ONLY immediately after `ce` or `qu'est-ce`.
        if language.as_str().split('-').next() == Some("fr") {
            let forms_lower: Vec<String> = words
                .iter()
                .map(|cands| {
                    cands
                        .first()
                        .map(|w| w.form.to_lowercase())
                        .unwrap_or_default()
                })
                .collect();
            for i in 0..words.len() {
                let is_qce = |s: &str| matches!(s, "qu'est-ce" | "qu\u{2019}est-ce");
                if forms_lower[i] == "ce" {
                    let before_que_or_qui = forms_lower
                        .get(i + 1)
                        .is_some_and(|next| matches!(next.as_str(), "que" | "qui"));
                    if before_que_or_qui {
                        words[i].retain(|w| {
                            w.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:ce_expl")
                        });
                    } else {
                        words[i].retain(|w| {
                            !w.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:ce_expl")
                        });
                    }
                } else if is_qce(&forms_lower[i]) {
                    let before_que_or_qui = forms_lower
                        .get(i + 1)
                        .is_some_and(|next| matches!(next.as_str(), "que" | "qui"));
                    if !before_que_or_qui {
                        words[i].clear();
                    }
                } else if forms_lower[i] == "qui" {
                    let after_ce_or_qce =
                        i > 0 && (forms_lower[i - 1] == "ce" || is_qce(&forms_lower[i - 1]));
                    if after_ce_or_qce {
                        words[i].retain(|w| {
                            w.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:what")
                        });
                    } else {
                        words[i].retain(|w| {
                            !w.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:what")
                        });
                    }
                } else if forms_lower[i] == "que"
                    && i > 0
                    && (forms_lower[i - 1] == "ce" || is_qce(&forms_lower[i - 1]))
                {
                    words[i].retain(|w| {
                        w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:what")
                    });
                }
            }
        }
        Ok((words, multiword))
    }

    /// One word, as the lexicon describes it (highest-priority reading).
    fn word(
        &self,
        form: &str,
        language: &LanguageTag,
        span: Option<Span>,
    ) -> Result<Word, LanguageError> {
        self.word_candidates(form, language, span)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "the lexicon has no {form:?} in {language}, so it cannot be read"
                ))
            })
    }

    /// All distinct-POS lexicon readings for `form`, preserving catalog order.
    fn word_candidates(
        &self,
        form: &str,
        language: &LanguageTag,
        span: Option<Span>,
    ) -> Result<Vec<Word>, LanguageError> {
        self.word_candidates_at(form, language, span, span.is_none_or(|s| s.start == 0))
    }

    fn word_candidates_at(
        &self,
        form: &str,
        language: &LanguageTag,
        span: Option<Span>,
        at_sentence_start: bool,
    ) -> Result<Vec<Word>, LanguageError> {
        let mut readings = Vec::new();
        let mut saw_match = false;
        let normalized_form;
        let lookup_form = if matches!(language.as_str().split('-').next(), Some("tr" | "az"))
            && form.contains('\u{0130}')
        {
            normalized_form = form.replace('\u{0130}', "i");
            normalized_form.as_str()
        } else {
            form
        };
        for (lexeme_index, lexeme) in self
            .catalog
            .lexicon
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.language == *language)
        {
            let Some(matched) = lexeme.match_word(lookup_form) else {
                continue;
            };
            saw_match = true;
            let Some(upos) = lexeme.upos else {
                continue;
            };
            let lexeme_concept = (lexeme.concepts.len() == 1).then(|| lexeme.concepts[0].clone());
            // German formal `Sie`/`Ihnen` is always capitalized; lowercase
            // `sie`/`ihnen` is never formal, and mid-sentence capitalized
            // `Sie`/`Ihnen` is unambiguously formal (not 3sg `she` or 3pl
            // `they`), while sentence-initial `Sie` preserves ambiguity when
            // plural verb agreement admits both `Sie` and `sie`.
            if language.as_str().split('-').next() == Some("de") && upos == UPos::Pron {
                let starts_upper = form.chars().next().is_some_and(char::is_uppercase);
                let is_formal_sie = lexeme_concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:you_formal");
                let is_lower_sie = lexeme_concept
                    .as_ref()
                    .is_some_and(|c| matches!(c.as_str(), "uast:she" | "uast:they"))
                    && matches!(form.to_lowercase().as_str(), "sie" | "ihnen");
                if is_formal_sie && !starts_upper {
                    continue;
                }
                if is_lower_sie && starts_upper && !at_sentence_start {
                    continue;
                }
            }
            // German orthography capitalizes all nouns (`Fragen`, `Namen`, `Essen`)
            // and never capitalizes verbs mid-sentence (`fragen`, `essen`).
            if language.as_str().split('-').next() == Some("de") {
                let starts_upper = form.chars().next().is_some_and(char::is_uppercase);
                let head_starts_upper = lexeme
                    .headword
                    .chars()
                    .next()
                    .is_some_and(char::is_uppercase);
                if upos == UPos::Noun && head_starts_upper && !starts_upper {
                    continue;
                }
                if upos == UPos::Verb && !head_starts_upper && starts_upper && !at_sentence_start {
                    continue;
                }
            }
            if readings.iter().any(|word: &Word| {
                word.upos == upos && (upos != UPos::Pron || word.concept == lexeme_concept)
            }) {
                continue;
            }
            let concept = if upos == UPos::Pron && lexeme_concept.is_some() {
                lexeme_concept
            } else {
                crate::translate::unique_concept_for_forms(
                    &self.catalog.lexicon,
                    Some(language),
                    &[form],
                    Some(upos),
                )
            };
            readings.push(Word {
                lexeme_index,
                form: form.to_string(),
                lemma: matched.headword,
                upos,
                features: matched.features,
                morphology_features: Vec::new(),
                span,
                concept,
                morphemes: Vec::new(),
            });
        }
        // When a 1st/2nd-person pronoun form (e.g. German `mich`/`uns`, French
        // `me`/`nous`, Spanish `me`/`nos`, Esperanto `min`/`nin`) matches both
        // a personal pronoun and the reflexive `uast:self` paradigm, keep the
        // personal reading during lexical lookup and let `resolve_reflexive_binding`
        // promote it to `uast:self` + `Reflex=Yes` when bound by a co-indexed
        // local clause subject.
        if readings.iter().any(|w| {
            w.upos == UPos::Pron
                && w.concept.as_ref().map(|c| c.as_str()) != Some("uast:self")
                && !w.features.iter().any(|f| f.name == FeatureName::REFLEX)
        }) {
            readings.retain(|w| {
                !(w.upos == UPos::Pron
                    && w.concept.as_ref().map(|c| c.as_str()) == Some("uast:self"))
            });
        }
        // Fallback: deterministic reverse `SuffixRule` analysis for productive
        // regular inflections (e.g. English `-ing` participles `reading`,
        // regular `-s`/`-es`/`-ies` plurals `houses`/`cities`, 3sg `-s`).
        // Every candidate is guarded against irregular overrides in the lexeme
        // and verified by forward `inflect_as` round-trip. When a surface form
        // matched a lexicon entry with no `upos` (`saw_match && readings.is_empty()`),
        // preserve that explicit missing-POS error instead of masking it.
        if (!saw_match || !readings.is_empty()) && !self.profile.suffixes.is_empty() {
            let form_lower = form.to_lowercase();
            let mut derived_by_upos: Vec<(UPos, Vec<Word>)> = Vec::new();
            for rule in &self.profile.suffixes {
                if rule.add.is_empty() || !form_lower.ends_with(rule.add.as_str()) {
                    continue;
                }
                let prefix = &form_lower[..form_lower.len() - rule.add.len()];
                if prefix.is_empty() {
                    continue;
                }
                let candidate_stems: Vec<String> = if rule.replace {
                    rule.endings
                        .iter()
                        .map(|ending| format!("{prefix}{ending}"))
                        .collect()
                } else {
                    vec![prefix.to_string()]
                };
                for (lexeme_index, lexeme) in self
                    .catalog
                    .lexicon
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.language == *language)
                {
                    let Some(upos) = lexeme.upos else {
                        continue;
                    };
                    if readings.iter().any(|word| word.upos == upos) || !rule.inflects(Some(upos)) {
                        continue;
                    }
                    let headword_lower = lexeme.headword.to_lowercase();
                    if !candidate_stems.contains(&headword_lower) {
                        continue;
                    }
                    // Guard 1: if the lexeme already lists an inflection for
                    // this exact feature bundle (e.g. `sit` -> `sitting`,
                    // `child` -> `children`), do not accept a regularized
                    // non-word like `*siting` or `*childs`.
                    let has_irregular_override = lexeme.inflections.iter().any(|infl| {
                        rule.features
                            .iter()
                            .all(|req| infl.features.iter().any(|own| own.covers(req)))
                    });
                    if has_irregular_override {
                        continue;
                    }
                    // Guard 2: forward inflection must deterministically
                    // reproduce `form` (case-insensitively).
                    let Some((generated, _)) = uast_core::inflect_as(
                        &lexeme.headword,
                        &rule.features,
                        Some(upos),
                        &self.profile.suffixes,
                    ) else {
                        continue;
                    };
                    if !generated.eq_ignore_ascii_case(form) {
                        continue;
                    }
                    let bucket = match derived_by_upos.iter_mut().find(|(u, _)| *u == upos) {
                        Some((_, bucket)) => bucket,
                        None => {
                            derived_by_upos.push((upos, Vec::new()));
                            &mut derived_by_upos.last_mut().expect("pushed").1
                        }
                    };
                    if bucket
                        .iter()
                        .any(|w| w.lemma == lexeme.headword && w.features == rule.features)
                    {
                        continue;
                    }
                    let concept = crate::translate::unique_concept_for_lemma_and_forms(
                        &self.catalog.lexicon,
                        Some(language),
                        Some(&lexeme.headword),
                        &[&lexeme.headword],
                        Some(upos),
                    );
                    bucket.push(Word {
                        lexeme_index,
                        form: form.to_string(),
                        lemma: lexeme.headword.clone(),
                        upos,
                        features: rule.features.clone(),
                        morphology_features: rule.features.clone(),
                        span,
                        concept,
                        morphemes: Vec::new(),
                    });
                }
            }
            for (_upos, mut candidates) in derived_by_upos {
                // Only accept unambiguous reverse de-inflections for a given UPos
                // (never guess between two distinct lemmas producing the same
                // regular suffix).
                if candidates.len() == 1 {
                    readings.push(candidates.pop().expect("single candidate"));
                }
            }
        }
        if !readings.is_empty() {
            return Ok(readings);
        }
        if saw_match {
            return Err(LanguageError::new(format!(
                "the lexicon does not say what part of speech {form:?} is"
            )));
        }
        Err(LanguageError::new(format!(
            "the lexicon has no {form:?} in {language}, so it cannot be read"
        )))
    }

    /// A word a morphological layer read: its lemma and class come from the
    /// layer, its features from both the lexicon and morphological layer, and
    /// its morphemes are kept, so the analysis says how the word was built
    /// rather than only what it is.
    fn morphemic_word(
        &self,
        units: &WordUnits,
        morphology: &dyn Morphology,
        language: &LanguageTag,
    ) -> Result<Word, LanguageError> {
        if let Some(reason) = morphology.ambiguity(units) {
            return Err(LanguageError::new(reason));
        }
        let lemma = morphology.lemma(units);
        let preferred_upos = units.upos();
        let matched = preferred_upos
            .and_then(|upos| {
                self.catalog
                    .lexicon
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.language == *language && entry.upos == Some(upos))
                    .find_map(|(index, entry)| {
                        entry
                            .match_word(&lemma)
                            .map(|matched| (index, entry, matched))
                    })
            })
            .or_else(|| {
                self.catalog
                    .lexicon
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.language == *language)
                    .find_map(|(index, entry)| {
                        entry
                            .match_word(&lemma)
                            .map(|matched| (index, entry, matched))
                    })
            });
        let Some((lexeme_index, lexeme, matched)) = matched else {
            return Err(LanguageError::new(format!(
                "the lexicon has no {lemma:?} in {language}, so {units:?} cannot be read"
            )));
        };
        let lemma = matched.headword.clone();
        let upos = lexeme.upos.ok_or_else(|| {
            LanguageError::new(format!(
                "the lexicon does not say what part of speech {lemma:?} is"
            ))
        })?;
        let morphology_features = morphology.features(units);
        let surface_readings: Vec<_> = lexeme
            .matching_inflections(&units.form)
            .map(|reading| reading.features.clone())
            .collect();
        let lexical_readings = if surface_readings.is_empty() {
            let mut features: Vec<uast_core::Feature> = Vec::new();
            // A normalized spelling may still inherit features invariant
            // across the lemma's paradigm, but not a citation-form value the
            // morphology has independently supplied.
            for feature in &matched.features {
                if morphology_features
                    .iter()
                    .any(|morphology| morphology.name == feature.name)
                    || features.iter().any(|own| own.name == feature.name)
                    || !lexeme
                        .inflections
                        .iter()
                        .all(|inflection| inflection.features.contains(feature))
                {
                    continue;
                }
                features.push(feature.clone());
            }
            vec![features]
        } else {
            surface_readings
        };
        let compatible = lexical_readings.iter().find_map(|reading| {
            let mut compatible = reading.clone();
            merge_features(&mut compatible, morphology_features.clone())
                .ok()
                .map(|()| compatible)
        });
        let features = match compatible {
            Some(features) => features,
            None => {
                let mut first = lexical_readings.first().cloned().ok_or_else(|| {
                    LanguageError::new(format!(
                        "the lexicon has no surface reading for {:?}",
                        units.form
                    ))
                })?;
                merge_features(&mut first, morphology_features.clone())?;
                first
            }
        };
        let has_surface_entry = self.catalog.lexicon.iter().any(|entry| {
            entry.language == *language
                && entry.headword == lemma
                && (entry.upos.is_none() || entry.upos == Some(upos))
                && entry.match_word(&units.form).is_some()
        });
        let concept = if has_surface_entry {
            crate::translate::unique_concept_for_lemma_and_forms(
                &self.catalog.lexicon,
                Some(language),
                Some(&lemma),
                &[&units.form],
                Some(upos),
            )
        } else {
            crate::translate::unique_concept_for_lemma_and_forms(
                &self.catalog.lexicon,
                Some(language),
                Some(&lemma),
                &[&lemma],
                Some(upos),
            )
        };
        Ok(Word {
            lexeme_index,
            form: units.form.clone(),
            lemma,
            upos,
            features,
            morphology_features,
            span: Some(units.span),
            concept,
            morphemes: units.morphemes.clone(),
        })
    }

    /// Reads a verb-final subordinate clause in a V2 language (such as German
    /// *weil der Hund den Mann sieht* or *weil das Haus groß ist*).
    fn v2_subordinate_clause(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        let start = *at;
        let saved_nodes = nodes.to_vec();
        let mut pre_modifiers = Vec::new();
        let mut leading_wh_adv = None;
        if words.get(*at).is_some_and(|w| {
            w.upos == UPos::Adv
                && w.features.iter().any(|f| {
                    f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Int")
                })
        }) {
            leading_wh_adv = Some(*at);
            pre_modifiers.push(*at);
            *at += 1;
        }
        let subject = self.noun_phrase_inner(words, nodes, at, language, true, false)?;
        let mut object = None;
        let mut obliques = Vec::new();
        while let Some(word) = words.get(*at) {
            match word.upos {
                UPos::Verb => {
                    let verb = *at;
                    *at += 1;
                    let finite_carrier = if words.get(*at).is_some_and(|next| {
                        next.upos == UPos::Aux
                            || (next.upos == UPos::Verb && is_xcomp_inf_verb(next))
                    }) {
                        *at
                    } else {
                        verb
                    };
                    let mut actual_subject = subject;
                    let mut actual_object = object;
                    if let Some(obj) = object
                        && words[subject].upos == UPos::Pron
                        && words[subject].features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Int")
                        })
                    {
                        let wh_cannot_be_subj = self
                            .nominal_case(words, nodes, subject, UniversalRelation::Nsubj, language)
                            .ok()
                            .flatten()
                            == Some(false);
                        let obj_is_nom_only = self
                            .nominal_case(words, nodes, obj, UniversalRelation::Nsubj, language)
                            .ok()
                            .flatten()
                            != Some(false)
                            && self
                                .nominal_case(words, nodes, obj, UniversalRelation::Obj, language)
                                .ok()
                                .flatten()
                                == Some(false);
                        let carrier_requires_plur = self
                            .catalog
                            .lexicon
                            .get(words[finite_carrier].lexeme_index)
                            .is_some_and(|entry| {
                                let matching: Vec<_> = entry
                                    .matching_inflections(&words[finite_carrier].form)
                                    .filter(|inf| {
                                        !inf.features.iter().any(|f| {
                                            f.name == FeatureName::VERB_FORM
                                                && f.values.iter().any(|v| v.as_str() == "Inf")
                                        })
                                    })
                                    .collect();
                                !matching.is_empty()
                                    && matching.iter().all(|inf| {
                                        inf.features.iter().any(|f| {
                                            f.name == FeatureName::NUMBER
                                                && f.values.contains(&FeatureValue::PLUR)
                                                && !f.values.contains(&FeatureValue::SING)
                                        })
                                    })
                            });
                        let wh_is_sing_only = words[subject].features.iter().any(|f| {
                            f.name == FeatureName::NUMBER
                                && f.values.contains(&FeatureValue::SING)
                                && !f.values.contains(&FeatureValue::PLUR)
                        });
                        if wh_cannot_be_subj
                            || obj_is_nom_only
                            || (carrier_requires_plur && wh_is_sing_only)
                        {
                            actual_subject = obj;
                            actual_object = Some(subject);
                        }
                    }
                    nodes[verb].head = None;
                    nodes[verb].relation = "root".parse().expect("a relation");
                    self.attach(nodes, actual_subject, verb, UniversalRelation::Nsubj);
                    if let Some(obj) = actual_object {
                        let rel = if is_become_verb(&words[verb]) {
                            UniversalRelation::Xcomp
                        } else {
                            UniversalRelation::Obj
                        };
                        self.attach(nodes, obj, verb, rel);
                    }
                    for obl in obliques {
                        self.attach(nodes, obl, verb, UniversalRelation::Obl);
                    }
                    for &modifier in &pre_modifiers {
                        self.attach(nodes, modifier, verb, UniversalRelation::Advmod);
                    }
                    // German verb-final modal/auxiliary cluster (`weil der Hund
                    // den Mann sehen kann`) or infinitival `Xcomp` under
                    // `wollen` (`weil der Hund das Haus sehen will`).
                    let clause_head = if words.get(*at).is_some_and(|next| next.upos == UPos::Aux) {
                        let aux = *at;
                        *at += 1;
                        self.license_aux_complement(words, nodes, aux, verb, language)?;
                        self.attach(nodes, aux, verb, UniversalRelation::Aux);
                        verb
                    } else if words
                        .get(*at)
                        .is_some_and(|next| next.upos == UPos::Verb && is_xcomp_inf_verb(next))
                    {
                        let want_verb = *at;
                        *at += 1;
                        self.require_infinitive_form(words, nodes, verb)?;
                        nodes[want_verb].head = None;
                        nodes[want_verb].relation = "root".parse().expect("a relation");
                        self.attach(nodes, actual_subject, want_verb, UniversalRelation::Nsubj);
                        for modifier in &pre_modifiers {
                            self.attach(nodes, *modifier, want_verb, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, verb, want_verb, UniversalRelation::Xcomp);
                        want_verb
                    } else {
                        verb
                    };
                    // Nested German verb-final `Ccomp` (`Das Kind weiß, dass der
                    // Hund denkt, dass das Haus groß ist.`, `Das Kind weiß, dass
                    // der Mann fragen will, wen der Hund sieht.`): attach the
                    // inner complement clause to the lexical `verb` (e.g.,
                    // `fragen` under `will`, or `weiß` directly) rather than
                    // leaving it for the outer matrix loop or attaching it to
                    // the control verb `will`.
                    loop {
                        if words.get(*at).is_some_and(|next| {
                            next.upos == UPos::Sconj && !self.is_adverbial_sconj(next)
                        }) {
                            let marker = *at;
                            *at += 1;
                            let reported =
                                self.v2_subordinate_clause(words, nodes, at, language)?;
                            self.predicate_agreement(words, nodes, reported, language)?;
                            self.attach(nodes, marker, reported, UniversalRelation::Mark);
                            self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                        } else if words.get(*at).is_some_and(|next| {
                            matches!(next.upos, UPos::Pron | UPos::Adv)
                                && next.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Int")
                                })
                        }) && *at + 1 < words.len()
                        {
                            let reported =
                                self.v2_subordinate_clause(words, nodes, at, language)?;
                            self.predicate_agreement(words, nodes, reported, language)?;
                            self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                        } else {
                            break;
                        }
                    }
                    return Ok(clause_head);
                }
                UPos::Adj
                    if words
                        .get(*at + 1)
                        .is_some_and(|next| next.upos == UPos::Verb && is_become_verb(next)) =>
                {
                    let adj = *at;
                    let verb = *at + 1;
                    *at += 2;
                    nodes[verb].head = None;
                    nodes[verb].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, verb, UniversalRelation::Nsubj);
                    self.attach(nodes, adj, verb, UniversalRelation::Xcomp);
                    for obl in obliques {
                        self.attach(nodes, obl, verb, UniversalRelation::Obl);
                    }
                    for &modifier in &pre_modifiers {
                        self.attach(nodes, modifier, verb, UniversalRelation::Advmod);
                    }
                    return Ok(verb);
                }
                UPos::Adj
                    if words
                        .get(*at + 1)
                        .is_some_and(|next| next.upos == UPos::Aux && !is_non_copula_aux(next)) =>
                {
                    let adj = *at;
                    let cop = *at + 1;
                    *at += 2;
                    nodes[adj].head = None;
                    nodes[adj].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, adj, UniversalRelation::Nsubj);
                    self.attach(nodes, cop, adj, UniversalRelation::Cop);
                    for modifier in pre_modifiers {
                        self.attach(nodes, modifier, adj, UniversalRelation::Advmod);
                    }
                    let has_equative = nodes.iter().any(|dep| {
                        dep.head == Some(adj)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                    });
                    let has_cmp = nodes[adj]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                        || nodes.iter().any(|dep| {
                            dep.head == Some(adj)
                                && dep.relation.relation == UniversalRelation::Advmod
                                && dep
                                    .features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                        });
                    if has_equative && has_cmp {
                        return Err(LanguageError::new(
                            "predicate adjective cannot combine comparative and equative degree",
                        ));
                    }
                    if nodes[adj]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                        && nodes.iter().any(|dep| {
                            dep.head == Some(adj)
                                && dep.relation.relation == UniversalRelation::Advmod
                                && (dep
                                    .features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                                    || dep
                                        .concept
                                        .as_ref()
                                        .is_some_and(|c| c.as_str() == "uast:more"))
                        })
                    {
                        return Err(LanguageError::new(
                            "predicate adjective cannot combine analytic and synthetic comparative degree",
                        ));
                    }
                    // German postfield comparison standard after verb-final copula
                    // (`Das Kind weiß, dass der Hund so groß ist wie das Haus.`,
                    // `Das Kind weiß, dass der Hund größer ist als das Haus.`).
                    let post_as_std = has_equative
                        && words.get(*at).is_some_and(|w| {
                            w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:as_standard")
                        });
                    let post_than = has_cmp
                        && words.get(*at).is_some_and(|w| {
                            w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:than")
                        });
                    if post_as_std {
                        nodes[*at].concept =
                            Some("uast:as_standard".parse().expect("uast:as_standard"));
                        let std_np =
                            self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                        self.attach(nodes, std_np, adj, UniversalRelation::Obl);
                    } else if post_than {
                        nodes[*at].concept = Some("uast:than".parse().expect("uast:than"));
                        let std_np =
                            self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                        self.attach(nodes, std_np, adj, UniversalRelation::Obl);
                    } else if has_equative {
                        return Err(LanguageError::new(
                            "equative predicate adjective requires an equative comparison standard",
                        ));
                    }
                    return Ok(adj);
                }
                UPos::Adj
                    if words.get(*at + 1).is_some_and(|next| {
                        next.upos == UPos::Adp
                            && next.concept.as_ref().is_some_and(|c| {
                                matches!(c.as_str(), "uast:than" | "uast:as_standard")
                            })
                    }) =>
                {
                    let adj = *at;
                    let has_equative = pre_modifiers.iter().any(|&m| {
                        words[m]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                    });
                    let has_cmp = words[adj]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                        || pre_modifiers.iter().any(|&m| {
                            words[m]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                        });
                    let is_as_std = words[*at + 1]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:as_standard");
                    if (is_as_std && !has_equative) || (!is_as_std && !has_cmp) {
                        return Err(LanguageError::new(
                            "comparative/equative standard marker does not match adjective degree",
                        ));
                    }
                    *at += 1;
                    let std_np =
                        self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                    if !words
                        .get(*at)
                        .is_some_and(|next| next.upos == UPos::Aux && !is_non_copula_aux(next))
                    {
                        return Err(LanguageError::new(
                            "expected verb-final copula after comparative/equative standard",
                        ));
                    }
                    let cop = *at;
                    *at += 1;
                    nodes[adj].head = None;
                    nodes[adj].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, adj, UniversalRelation::Nsubj);
                    self.attach(nodes, std_np, adj, UniversalRelation::Obl);
                    self.attach(nodes, cop, adj, UniversalRelation::Cop);
                    for modifier in pre_modifiers {
                        self.attach(nodes, modifier, adj, UniversalRelation::Advmod);
                    }
                    return Ok(adj);
                }
                UPos::Aux if object.is_some() && !is_non_copula_aux(word) => {
                    let pred = object.take().expect("checked");
                    let cop = *at;
                    *at += 1;
                    nodes[pred].head = None;
                    nodes[pred].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, pred, UniversalRelation::Nsubj);
                    self.attach(nodes, cop, pred, UniversalRelation::Cop);
                    for modifier in pre_modifiers {
                        self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                    }
                    return Ok(pred);
                }
                UPos::Aux
                    if object.is_none()
                        && !is_non_copula_aux(word)
                        && leading_wh_adv.is_some_and(|adv| {
                            words[adv]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:where")
                        }) =>
                {
                    let pred = leading_wh_adv.expect("checked");
                    let cop = *at;
                    *at += 1;
                    nodes[pred].head = None;
                    nodes[pred].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, pred, UniversalRelation::Nsubj);
                    self.attach(nodes, cop, pred, UniversalRelation::Cop);
                    for modifier in pre_modifiers {
                        if modifier != pred {
                            self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                        }
                    }
                    return Ok(pred);
                }
                UPos::Adp => {
                    obliques.push(self.adpositional_phrase(words, nodes, at, language)?);
                }
                UPos::Adv => {
                    pre_modifiers.push(*at);
                    *at += 1;
                }
                UPos::Part
                    if word
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY) =>
                {
                    pre_modifiers.push(*at);
                    *at += 1;
                }
                _ if object.is_none() && self.starts_noun_phrase(words, *at) => {
                    object = Some(self.noun_phrase_inner(words, nodes, at, language, true, false)?);
                }
                _ => break,
            }
        }
        // Restore state and fall back to standard `clause` when the subordinate
        // clause does not use verb-final order.
        *at = start;
        nodes.clone_from_slice(&saved_nodes);
        self.clause(words, nodes, at, true, language)
    }

    /// The clause: a subject, a copula or a verb, its complements, and the
    /// clauses coordinated with it.
    fn clause(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        with_subject: bool,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        self.clause_inner(words, nodes, at, with_subject, false, false, language)
    }

    fn clitic_inflection(&self, word: &Word) -> Option<Vec<Feature>> {
        if word.upos != UPos::Pron {
            return None;
        }
        if word
            .features
            .iter()
            .any(|feature| feature.name == FeatureName::CLITIC)
        {
            return Some(word.features.clone());
        }
        self.catalog
            .lexicon
            .get(word.lexeme_index)
            .and_then(|entry| {
                entry.matching_inflections(&word.form).find(|inf| {
                    inf.features
                        .iter()
                        .any(|feature| feature.name == FeatureName::CLITIC)
                })
            })
            .map(|inf| inf.features.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn clause_inner(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        with_subject: bool,
        is_question: bool,
        is_exclamation: bool,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        // A verb-initial clause opens with its predicate: there is no subject
        // to read before it, and the phrases after it are the subject and then
        // the object.
        if with_subject && self.profile.clause_order == ClauseOrder::VerbInitial {
            // Pre-predicate adverbial or negation modifiers (such as Spanish *no*
            // before *es*, or Russian *не* before *большая* / *видит*).
            let mut pre_modifiers = Vec::new();
            while words.get(*at).is_some_and(|word| {
                word.upos == UPos::Adv
                    || (word.upos == UPos::Part
                        && word
                            .features
                            .iter()
                            .any(|feature| feature.name == FeatureName::POLARITY))
            }) {
                pre_modifiers.push(*at);
                *at += 1;
            }
            let root = match words.get(*at).map(|word| word.upos) {
                Some(UPos::Verb) => self.verbal(words, nodes, at, None, language)?,
                Some(UPos::Aux) => {
                    // VSO copular/auxiliary clause (e.g. Irish `Tá an teach mór.`,
                    // `Níl an teach mór.`): the auxiliary/copula opens the clause,
                    // followed by the subject NP and then the predicate.
                    let cop = *at;
                    *at += 1;
                    let subject = if self.starts_noun_phrase(words, *at) {
                        Some(self.noun_phrase_inner(words, nodes, at, language, true, false)?)
                    } else {
                        None
                    };
                    match words.get(*at).map(|w| w.upos) {
                        Some(UPos::Adj) => {
                            let adj = *at;
                            *at += 1;
                            nodes[adj].head = None;
                            nodes[adj].relation = "root".parse().expect("a relation");
                            if let Some(subj) = subject {
                                self.attach(nodes, subj, adj, UniversalRelation::Nsubj);
                            }
                            self.attach(nodes, cop, adj, UniversalRelation::Cop);
                            adj
                        }
                        Some(UPos::Verb) => {
                            let verb = self.verbal(words, nodes, at, subject, language)?;
                            self.license_aux_complement(words, nodes, cop, verb, language)?;
                            self.attach(nodes, cop, verb, UniversalRelation::Aux);
                            verb
                        }
                        Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => {
                            let pred =
                                self.noun_phrase_after_predicate(words, nodes, at, language)?;
                            nodes[pred].head = None;
                            nodes[pred].relation = "root".parse().expect("a relation");
                            if let Some(subj) = subject {
                                self.attach(nodes, subj, pred, UniversalRelation::Nsubj);
                            }
                            self.attach(nodes, cop, pred, UniversalRelation::Cop);
                            pred
                        }
                        None => {
                            if let Some(pred) = subject {
                                nodes[pred].head = None;
                                nodes[pred].relation = "root".parse().expect("a relation");
                                self.attach(nodes, cop, pred, UniversalRelation::Cop);
                                pred
                            } else {
                                return Err(LanguageError::new(format!(
                                    "{:?} is followed by nothing that can be said of the subject",
                                    words[cop].form
                                )));
                            }
                        }
                        Some(other) => {
                            return Err(LanguageError::new(format!(
                                "{:?} ({other:?}) cannot serve as a VSO predicate after {:?}",
                                words[*at].form, words[cop].form
                            )));
                        }
                    }
                }
                Some(UPos::Adj) if !self.profile.predicate.needs_a_verb() => {
                    let pred = *at;
                    *at += 1;
                    nodes[pred].head = None;
                    nodes[pred].relation = "root".parse().expect("a relation");
                    if self.starts_noun_phrase(words, *at) {
                        let subj = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                        self.attach(nodes, subj, pred, UniversalRelation::Nsubj);
                    }
                    pred
                }
                Some(upos) => {
                    return Err(LanguageError::new(format!(
                        "{:?} is a {upos:?}, where the verb a verb-initial clause opens with belongs",
                        words[*at].form
                    )));
                }
                None => {
                    return Err(LanguageError::new(
                        "the sentence ends before the verb it opens with",
                    ));
                }
            };
            for modifier in pre_modifiers {
                self.attach(nodes, modifier, root, UniversalRelation::Advmod);
            }
            return Ok(root);
        }
        // Direct French `qu'est-ce qui` / `qu'est-ce que` (`Qu'est-ce qui voit
        // la maison?`, `Qu'est-ce qui est grand?`, `Qu'est-ce que le chien voit?`,
        // `Qu'est-ce qu'il lit?`): only valid in direct questions (`is_question`).
        let fr_quest_ce = if with_subject
            && language.as_str().split('-').next() == Some("fr")
            && words.get(*at).is_some_and(|w| {
                w.concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:quest_ce_expl")
            })
            && words.get(*at + 1).is_some_and(|w| {
                w.concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:what")
            }) {
            if !is_question {
                return Err(LanguageError::new(
                    "French `qu'est-ce qui`/`qu'est-ce que` requires a direct question",
                ));
            }
            let qce = *at;
            let wh = *at + 1;
            self.attach(nodes, qce, wh, UniversalRelation::Expl);
            *at += 1;
            Some((qce, wh))
        } else {
            None
        };
        let mut leading_int_advs = Vec::new();
        let v2_wh_before_aux = self.profile.order.verb_second
            && words.get(*at).is_some_and(|word| {
                word.upos == UPos::Adv
                    && word.features.iter().any(|feature| {
                        feature.name == FeatureName::PRON_TYPE
                            && feature.values.iter().any(|value| value.as_str() == "Int")
                    })
            })
            && words
                .get(*at + 1)
                .is_some_and(|next| next.upos == UPos::Aux);
        if with_subject && (!self.profile.order.verb_second || v2_wh_before_aux) {
            while words.get(*at).is_some_and(|word| {
                word.upos == UPos::Adv
                    && word.features.iter().any(|feature| {
                        feature.name == FeatureName::PRON_TYPE
                            && feature.values.iter().any(|value| value.as_str() == "Int")
                    })
            }) {
                leading_int_advs.push(*at);
                *at += 1;
            }
        }
        // Locative copular `where`-clauses (`Where is the house?`, `Where was
        // the house?`, `Wo ist das Haus?`, `Où est la maison?`, `¿Dónde está la
        // casa?`, `Kie estas la domo?`, `Где дом?`, `Где был дом?`, and embedded
        // `where the house is` / `где дом` / `kie la domo estas`).
        if with_subject
            && leading_int_advs.len() == 1
            && words[leading_int_advs[0]]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:where")
        {
            let where_idx = leading_int_advs[0];
            let is_loc_or_cop_aux = |w: &Word| {
                w.upos == UPos::Aux
                    && (!is_non_copula_aux(w)
                        || w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:loc_copula"))
            };
            let ends_clause = |words: &[Word], pos: usize| {
                words
                    .get(pos)
                    .is_none_or(|w| matches!(w.upos, UPos::Punct | UPos::Cconj | UPos::Sconj))
            };
            // Shape 1: `where + Cop + Nsubj` (`Where is the house?`, `Wo ist
            // das Haus?`, `Où est la maison?`, `¿Dónde está la casa?`, `Где
            // был дом?`, `Kie estas la domo?`).
            if words.get(*at).is_some_and(is_loc_or_cop_aux)
                && self.starts_noun_phrase(words, *at + 1)
            {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let cop = *at;
                *at += 1;
                if let Ok(subject) = self.noun_phrase_inner(words, nodes, at, language, true, false)
                    && ends_clause(words, *at)
                {
                    nodes[where_idx].head = None;
                    nodes[where_idx].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, where_idx, UniversalRelation::Nsubj);
                    self.attach(nodes, cop, where_idx, UniversalRelation::Cop);
                    add_mood_int(&mut nodes[where_idx].features);
                    return Ok(where_idx);
                }
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
            // Shape 2: `where + Nsubj + [Cop]` (`The child knows where the
            // house is.`, `Где дом?`, `Ребёнок знает, где дом.`, `Ребёнок знает,
            // где дом был.`, `La infano scias kie la domo estas.`).
            if self.starts_noun_phrase(words, *at) {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                if let Ok(subject) = self.noun_phrase(words, nodes, at, language) {
                    if words.get(*at).is_some_and(is_loc_or_cop_aux) && ends_clause(words, *at + 1)
                    {
                        let cop = *at;
                        *at += 1;
                        nodes[where_idx].head = None;
                        nodes[where_idx].relation = "root".parse().expect("a relation");
                        self.attach(nodes, subject, where_idx, UniversalRelation::Nsubj);
                        self.attach(nodes, cop, where_idx, UniversalRelation::Cop);
                        add_mood_int(&mut nodes[where_idx].features);
                        return Ok(where_idx);
                    } else if !self.profile.predicate.needs_a_verb() && ends_clause(words, *at) {
                        nodes[where_idx].head = None;
                        nodes[where_idx].relation = "root".parse().expect("a relation");
                        self.attach(nodes, subject, where_idx, UniversalRelation::Nsubj);
                        add_mood_int(&mut nodes[where_idx].features);
                        return Ok(where_idx);
                    }
                }
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
            // Shape 3: inverted `wh-adv + intransitive Verb + Nsubj` (`Куда
            // идёт собака?`, `Où va le chien?`, `¿Adónde va el perro?`).
            if !self.profile.order.verb_second
                && words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Verb && self.valency_of(w, language) == Some(false)
                })
                && self.starts_noun_phrase(words, *at + 1)
            {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let verb_idx = *at;
                *at += 1;
                if let Ok(subject) = self.noun_phrase_inner(words, nodes, at, language, true, false)
                    && ends_clause(words, *at)
                {
                    nodes[verb_idx].head = None;
                    nodes[verb_idx].relation = "root".parse().expect("a relation");
                    self.attach(nodes, subject, verb_idx, UniversalRelation::Nsubj);
                    for &adv in &leading_int_advs {
                        self.attach(nodes, adv, verb_idx, UniversalRelation::Advmod);
                    }
                    add_mood_int(&mut nodes[verb_idx].features);
                    return Ok(verb_idx);
                }
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Also handle non-`where` directional `whither` inverted questions
        // (`Куда идёт собака?`, `¿Adónde va el perro?`).
        if with_subject
            && !self.profile.order.verb_second
            && leading_int_advs.len() == 1
            && words[leading_int_advs[0]]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:whither")
            && words.get(*at).is_some_and(|w| {
                w.upos == UPos::Verb && self.valency_of(w, language) == Some(false)
            })
            && self.starts_noun_phrase(words, *at + 1)
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            let verb_idx = *at;
            *at += 1;
            let ends_clause = words
                .get(*at)
                .is_none_or(|w| matches!(w.upos, UPos::Punct | UPos::Cconj | UPos::Sconj));
            if let Ok(subject) = self.noun_phrase_inner(words, nodes, at, language, true, false)
                && (ends_clause
                    || words
                        .get(*at)
                        .is_none_or(|w| matches!(w.upos, UPos::Punct | UPos::Cconj | UPos::Sconj)))
            {
                nodes[verb_idx].head = None;
                nodes[verb_idx].relation = "root".parse().expect("a relation");
                self.attach(nodes, subject, verb_idx, UniversalRelation::Nsubj);
                self.attach(
                    nodes,
                    leading_int_advs[0],
                    verb_idx,
                    UniversalRelation::Advmod,
                );
                add_mood_int(&mut nodes[verb_idx].features);
                return Ok(verb_idx);
            }
            *at = saved_at;
            nodes.clone_from_slice(&saved_nodes);
        }
        // Fronted interrogative object pronouns (`What does the dog see?`,
        // `Was kann der Hund sehen?`, `Что собака видит?`, `Kion la hundo vidas?`).
        let is_int_pron_word = |word: &Word| {
            word.upos == UPos::Pron
                && word.features.iter().any(|f| {
                    f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Int")
                })
        };
        let is_modal_or_do_aux = |word: &Word| {
            word.upos == UPos::Aux
                && !self.profile.null_subject.allows(&word.features)
                && (is_non_copula_aux(word)
                    || matches!(
                        word.lemma.as_str(),
                        "do" | "can"
                            | "could"
                            | "will"
                            | "would"
                            | "shall"
                            | "should"
                            | "may"
                            | "might"
                            | "must"
                    ))
        };
        let mut leading_int_obj: Option<usize> = None;
        let is_int_det_word = |w: &Word| {
            w.upos == UPos::Det
                && w.features.iter().any(|f| {
                    f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Int")
                })
        };
        if with_subject
            && leading_int_advs.is_empty()
            && words.get(*at).is_some_and(is_int_pron_word)
            && ((words.get(*at + 1).is_some_and(is_modal_or_do_aux)
                && self.starts_noun_phrase(words, *at + 2))
                || (fr_quest_ce.is_some()
                    && words[*at].lemma == "que"
                    && self.starts_noun_phrase(words, *at + 1)))
        {
            leading_int_obj = Some(*at);
            *at += 1;
        } else if with_subject
            && leading_int_advs.is_empty()
            && words.get(*at).is_some_and(is_int_det_word)
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            if let Ok(wh_np) = self.noun_phrase(words, nodes, at, language)
                && words.get(*at).is_some_and(is_modal_or_do_aux)
                && self.starts_noun_phrase(words, *at + 1)
            {
                leading_int_obj = Some(wh_np);
            } else {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Subject-auxiliary inversion for yes/no and wh-questions in
        // non-null-subject languages (such as English and German):
        // *Is the house big?*, *Why is the house not big?*, *Does the child read
        // the book?*, *Ist das Haus groß?*, *Kann der Hund den Mann sehen?*,
        // *Warum kann der Hund den Mann sehen?*.
        // Null-subject languages (such as Spanish *Es grande.* / *Es la casa.*)
        // keep their normal null-subject copular reading.
        if with_subject
            && !(language.as_str().split('-').next() == Some("eo") && !is_question)
            && words.get(*at).is_some_and(|word| {
                word.upos == UPos::Aux && !self.profile.null_subject.allows(&word.features)
            })
            && self.starts_noun_phrase(words, *at + 1)
        {
            let aux = *at;
            *at += 1;
            // Only a copular auxiliary (*is/are/was/were*) can introduce a
            // predicative adjective directly after the subject; modal and `do`
            // auxiliaries (*can/could/do/does/did*) require a following verb,
            // so postpositive adjectives on the subject (*Can the child present
            // read the book?*) remain part of the subject NP.
            let is_copular_aux = words[aux].concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                || (!is_non_copula_aux(&words[aux])
                    && !matches!(
                        words[aux].lemma.as_str(),
                        "do" | "can"
                            | "could"
                            | "will"
                            | "would"
                            | "shall"
                            | "should"
                            | "may"
                            | "might"
                            | "must"
                    ));
            let subject =
                self.noun_phrase_inner(words, nodes, at, language, is_copular_aux, false)?;
            let mut post_subject_modifiers = Vec::new();
            while words.get(*at).is_some_and(|word| {
                word.upos == UPos::Adv
                    || (word.upos == UPos::Part
                        && word
                            .features
                            .iter()
                            .any(|feature| feature.name == FeatureName::POLARITY))
            }) {
                post_subject_modifiers.push(*at);
                *at += 1;
            }
            let root = if self.profile.order.verb_second
                && let Some(verb) = self.v2_modal_bracket(
                    words,
                    nodes,
                    at,
                    aux,
                    Some(subject),
                    &post_subject_modifiers,
                    language,
                )? {
                verb
            } else {
                match words.get(*at).map(|word| word.upos) {
                    Some(UPos::Verb) => {
                        let verb = self.verbal(words, nodes, at, Some(subject), language)?;
                        self.license_aux_complement(words, nodes, aux, verb, language)?;
                        self.attach(nodes, aux, verb, UniversalRelation::Aux);
                        for modifier in post_subject_modifiers {
                            self.attach(nodes, modifier, verb, UniversalRelation::Advmod);
                        }
                        verb
                    }
                    Some(UPos::Aux)
                        if words[*at]
                            .concept
                            .as_ref()
                            .is_some_and(|c| *c == uast_core::ConceptId::COPULA) =>
                    {
                        let inner_cop = *at;
                        let pred = self.copular(words, nodes, at, Some(subject), language)?;
                        self.license_aux_complement(words, nodes, aux, inner_cop, language)?;
                        self.attach(nodes, aux, pred, UniversalRelation::Aux);
                        for modifier in post_subject_modifiers {
                            self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                        }
                        pred
                    }
                    Some(UPos::Adj) => {
                        let adj = *at;
                        *at += 1;
                        nodes[adj].head = None;
                        nodes[adj].relation = "root".parse().expect("a relation");
                        self.attach(nodes, subject, adj, UniversalRelation::Nsubj);
                        self.attach(nodes, aux, adj, UniversalRelation::Cop);
                        for modifier in post_subject_modifiers {
                            self.attach(nodes, modifier, adj, UniversalRelation::Advmod);
                        }
                        self.parse_adjective_xcomp(words, nodes, at, adj, language)?;
                        adj
                    }
                    Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => {
                        let pred = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                        nodes[pred].head = None;
                        nodes[pred].relation = "root".parse().expect("a relation");
                        self.attach(nodes, subject, pred, UniversalRelation::Nsubj);
                        self.attach(nodes, aux, pred, UniversalRelation::Cop);
                        for modifier in post_subject_modifiers {
                            self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                        }
                        pred
                    }
                    _ => {
                        return Err(LanguageError::new(format!(
                            "{:?} is followed by nothing that can be said of the subject",
                            words[aux].form
                        )));
                    }
                }
            };
            add_mood_int(&mut nodes[root].features);
            for adv in leading_int_advs {
                self.attach(nodes, adv, root, UniversalRelation::Advmod);
            }
            if let Some(wh_obj) = leading_int_obj {
                let target = if is_xcomp_inf_verb(&words[root]) {
                    nodes
                        .iter()
                        .enumerate()
                        .find_map(|(idx, dep)| {
                            (dep.head == Some(root)
                                && dep.relation.relation == UniversalRelation::Xcomp
                                && dep.upos == UPos::Verb)
                                .then_some(idx)
                        })
                        .unwrap_or(root)
                } else {
                    root
                };
                if nodes.iter().any(|dep| {
                    dep.head == Some(target) && dep.relation.relation == UniversalRelation::Obj
                }) {
                    return Err(LanguageError::new(format!(
                        "fronted interrogative object {:?} duplicates an explicit object",
                        words[wh_obj].form
                    )));
                }
                self.attach(nodes, wh_obj, target, UniversalRelation::Obj);
            }
            return Ok(root);
        }
        // Verb-first polar questions in V2 languages (e.g. German
        // `Sieht der Hund das Haus?`, `Lesen sie das Buch?`, `Lesen Sie das Buch?`):
        // require an explicit question mark (`is_question`) so formal V1
        // imperatives (`Lesen Sie das Buch.`) are never misclassified as questions.
        if with_subject
            && is_question
            && self.profile.order.verb_second
            && words.get(*at).is_some_and(|word| {
                word.upos == UPos::Verb
                    && !self.profile.null_subject.allows(&word.features)
                    && self
                        .catalog
                        .lexicon
                        .get(word.lexeme_index)
                        .is_none_or(|entry| {
                            !entry.matching_inflections(&word.form).any(|inf| {
                                inf.features.iter().any(|f| {
                                    f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp")
                                })
                            })
                        })
            })
            && self.starts_noun_phrase(words, *at + 1)
        {
            let root = self.verbal(words, nodes, at, None, language)?;
            if !nodes.iter().any(|dep| {
                dep.head == Some(root) && dep.relation.relation == UniversalRelation::Nsubj
            }) {
                return Err(LanguageError::new(format!(
                    "verb-first question headed by {:?} requires an overt subject",
                    words[root].form
                )));
            }
            add_mood_int(&mut nodes[root].features);
            for adv in leading_int_advs {
                self.attach(nodes, adv, root, UniversalRelation::Advmod);
            }
            if let Some(wh_obj) = leading_int_obj {
                let target = if is_xcomp_inf_verb(&words[root]) {
                    nodes
                        .iter()
                        .enumerate()
                        .find_map(|(idx, dep)| {
                            (dep.head == Some(root)
                                && dep.relation.relation == UniversalRelation::Xcomp
                                && dep.upos == UPos::Verb)
                                .then_some(idx)
                        })
                        .unwrap_or(root)
                } else {
                    root
                };
                if nodes.iter().any(|dep| {
                    dep.head == Some(target) && dep.relation.relation == UniversalRelation::Obj
                }) {
                    return Err(LanguageError::new(format!(
                        "fronted interrogative object {:?} duplicates an explicit object",
                        words[wh_obj].form
                    )));
                }
                self.attach(nodes, wh_obj, target, UniversalRelation::Obj);
            }
            return Ok(root);
        }
        let starts_clitic_only = words.get(*at).is_some_and(|word| {
            word.upos == UPos::Pron
                && word.features.iter().any(|f| f.name == FeatureName::CLITIC)
                && !self
                    .catalog
                    .lexicon
                    .get(word.lexeme_index)
                    .is_some_and(|entry| {
                        entry
                            .matching_inflections(&word.form)
                            .any(|inf| !inf.features.iter().any(|f| f.name == FeatureName::CLITIC))
                    })
        });
        let mut opening = None;
        let mut ru_poss_root = None;
        // Inverted object `wh`-questions (`Was sieht der Hund?`, `Wen sieht der
        // Hund?`, `Wem hilft das Kind?`, `Что видит собака?`, `Кого видит
        // собака?`, `Кому помогает ребёнок?`, `Кем управляет человек?`,
        // `Que voit le chien ?`, `¿Qué ve el perro?`, `¿A quién ve el perro?`).
        if with_subject
            && leading_int_obj.is_none()
            && leading_int_advs.is_empty()
            && fr_quest_ce.is_none()
        {
            let lang_base = language.as_str().split('-').next().unwrap_or("");
            let es_personal_a_wh = lang_base == "es"
                && words
                    .get(*at)
                    .is_some_and(|w| w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case("a"))
                && words.get(*at + 1).is_some_and(is_int_pron_word)
                && words.get(*at + 2).is_some_and(|w| w.upos == UPos::Verb)
                && self.starts_noun_phrase(words, *at + 3);
            let bare_wh_verb_np = !es_personal_a_wh
                && words.get(*at).is_some_and(is_int_pron_word)
                && words.get(*at + 1).is_some_and(|w| w.upos == UPos::Verb)
                && self.starts_noun_phrase(words, *at + 2);
            let wh_det_np_verb_np = !es_personal_a_wh
                && !bare_wh_verb_np
                && words.get(*at).is_some_and(is_int_det_word);
            if es_personal_a_wh || bare_wh_verb_np || wh_det_np_verb_np {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let parsed_wh = if es_personal_a_wh {
                    Some((Some(*at), *at + 1, *at + 2))
                } else if bare_wh_verb_np {
                    Some((None, *at, *at + 1))
                } else if let Ok(wh_np) = self.noun_phrase(words, nodes, at, language)
                    && words.get(*at).is_some_and(|w| w.upos == UPos::Verb)
                    && self.starts_noun_phrase(words, *at + 1)
                {
                    Some((None, wh_np, *at))
                } else {
                    None
                };
                if let Some((adp_opt, wh_idx, verb_idx)) = parsed_wh {
                    let is_ru_like_verb = lang_base == "ru"
                        && (matches!(words[verb_idx].lemma.as_str(), "нравиться" | "нужен")
                            || words[verb_idx]
                                .concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need")));
                    if !is_ru_like_verb {
                        *at = verb_idx + 1;
                        if let Ok(post_np) =
                            self.noun_phrase_after_predicate(words, nodes, at, language)
                        {
                            let verb_requires_plur = self
                                .catalog
                                .lexicon
                                .get(words[verb_idx].lexeme_index)
                                .is_some_and(|entry| {
                                    let matching: Vec<_> = entry
                                        .matching_inflections(&words[verb_idx].form)
                                        .filter(|inf| {
                                            !inf.features.iter().any(|f| {
                                                f.name == FeatureName::VERB_FORM
                                                    && f.values.iter().any(|v| v.as_str() == "Inf")
                                            })
                                        })
                                        .collect();
                                    !matching.is_empty()
                                        && matching.iter().all(|inf| {
                                            inf.features.iter().any(|f| {
                                                f.name == FeatureName::NUMBER
                                                    && f.values.contains(&FeatureValue::PLUR)
                                                    && !f.values.contains(&FeatureValue::SING)
                                            })
                                        })
                                });
                            let wh_is_sing_only = words[wh_idx].features.iter().any(|f| {
                                f.name == FeatureName::NUMBER
                                    && f.values.contains(&FeatureValue::SING)
                                    && !f.values.contains(&FeatureValue::PLUR)
                            });
                            let agreement_forces_obj = verb_requires_plur && wh_is_sing_only;
                            let wh_is_obj = if adp_opt.is_some() || agreement_forces_obj {
                                true
                            } else if lang_base == "fr" {
                                words[wh_idx]
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:what")
                                    && !words[wh_idx].form.eq_ignore_ascii_case("qui")
                            } else if lang_base == "es" {
                                words[wh_idx]
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:what")
                            } else if matches!(lang_base, "de" | "ru" | "eo") {
                                let wh_cannot_be_subj = self
                                    .nominal_case(
                                        words,
                                        nodes,
                                        wh_idx,
                                        UniversalRelation::Nsubj,
                                        language,
                                    )
                                    .ok()
                                    .flatten()
                                    == Some(false);
                                let post_is_nom_only = self
                                    .nominal_case(
                                        words,
                                        nodes,
                                        post_np,
                                        UniversalRelation::Nsubj,
                                        language,
                                    )
                                    .ok()
                                    .flatten()
                                    != Some(false)
                                    && self
                                        .nominal_case(
                                            words,
                                            nodes,
                                            post_np,
                                            UniversalRelation::Obj,
                                            language,
                                        )
                                        .ok()
                                        .flatten()
                                        == Some(false);
                                wh_cannot_be_subj || post_is_nom_only
                            } else {
                                false
                            };
                            if wh_is_obj {
                                nodes[verb_idx].head = None;
                                nodes[verb_idx].relation = "root".parse().expect("a relation");
                                if let Some(adp_idx) = adp_opt {
                                    nodes[adp_idx].concept =
                                        Some("uast:personal_a".parse().expect("uast:personal_a"));
                                    self.attach(nodes, adp_idx, wh_idx, UniversalRelation::Case);
                                }
                                self.attach(nodes, wh_idx, verb_idx, UniversalRelation::Obj);
                                self.attach(nodes, post_np, verb_idx, UniversalRelation::Nsubj);
                                while *at < words.len() {
                                    if words[*at].upos == UPos::Adp {
                                        let obl = self.adpositional_phrase_after_predicate(
                                            words, nodes, at, language,
                                        )?;
                                        self.attach(nodes, obl, verb_idx, UniversalRelation::Obl);
                                    } else if words[*at].upos == UPos::Adv {
                                        let adv = *at;
                                        *at += 1;
                                        self.attach(
                                            nodes,
                                            adv,
                                            verb_idx,
                                            UniversalRelation::Advmod,
                                        );
                                    } else {
                                        break;
                                    }
                                }
                                add_mood_int(&mut nodes[verb_idx].features);
                                ru_poss_root = Some(verb_idx);
                            }
                        }
                    }
                }
                if ru_poss_root.is_none() {
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                }
            }
        }
        // Spanish `wh`-stimulus `gustar` questions (`¿Qué te gusta?`, `¿Qué no
        // te gusta?`, `¿Qué le gusta al niño?`, `¿Qué no le gusta al niño?`):
        // must run before generic fronted `wh`-object extraction so the
        // following dative clitic (`te`/`me`/`nos`/`les`/`le`) is not mistaken
        // for a nominative pronoun subject.
        if with_subject
            && ru_poss_root.is_none()
            && leading_int_obj.is_none()
            && language.as_str().split('-').next() == Some("es")
            && words.get(*at).is_some_and(is_int_pron_word)
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            let wh_idx = *at;
            let maybe_neg = words.get(*at + 1).is_some_and(|w| {
                w.upos == UPos::Part && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
            });
            let clitic_pos = if maybe_neg { *at + 2 } else { *at + 1 };
            let verb_pos = clitic_pos + 1;
            if words.get(verb_pos).is_some_and(|w| {
                w.upos == UPos::Verb
                    && (w.lemma.as_str() == "gustar"
                        || w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:like"))
            }) && let Some(clitic_word) = words.get(clitic_pos)
                && let Some(clitic_feats) = self.clitic_inflection(clitic_word)
            {
                let is_dat_clitic = clitic_word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:dat_clitic");
                let has_dat = clitic_feats.iter().any(|f| {
                    f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Dat")
                });
                let is_reflex = clitic_feats.iter().any(|f| f.name.as_str() == "Reflex");
                if has_dat && !is_reflex {
                    *at = verb_pos + 1;
                    let mut ok = true;
                    nodes[verb_pos].head = None;
                    nodes[verb_pos].relation = "root".parse().expect("a relation");
                    if maybe_neg {
                        self.attach(nodes, wh_idx + 1, verb_pos, UniversalRelation::Advmod);
                    }
                    self.attach(nodes, wh_idx, verb_pos, UniversalRelation::Obj);
                    if is_dat_clitic {
                        if words.get(*at).is_some_and(|w| {
                            w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case("a")
                        }) {
                            let adp_idx = *at;
                            if let Ok(experiencer) =
                                self.adpositional_phrase_after_predicate(words, nodes, at, language)
                            {
                                let exp_is_plur = nodes[experiencer].features.iter().any(|f| {
                                    f.name == FeatureName::NUMBER
                                        && f.values.iter().any(|v| v.as_str() == "Plur")
                                }) || nodes.iter().any(|dep| {
                                    dep.head == Some(experiencer)
                                        && dep.relation.relation == UniversalRelation::Conj
                                });
                                let clitic_is_plur = clitic_feats.iter().any(|f| {
                                    f.name == FeatureName::NUMBER
                                        && f.values.iter().any(|v| v.as_str() == "Plur")
                                });
                                if exp_is_plur != clitic_is_plur {
                                    return Err(LanguageError::new(format!(
                                        "Spanish dative doubling clitic {:?} disagrees in number with experiencer {:?}",
                                        words[clitic_pos].form, words[experiencer].form
                                    )));
                                }
                                nodes[adp_idx].concept =
                                    Some("uast:dat_a".parse().expect("uast:dat_a"));
                                self.attach(nodes, clitic_pos, verb_pos, UniversalRelation::Expl);
                                self.attach(nodes, experiencer, verb_pos, UniversalRelation::Nsubj);
                            } else {
                                ok = false;
                            }
                        } else {
                            ok = false;
                        }
                    } else {
                        nodes[clitic_pos].features = clitic_feats;
                        self.attach(nodes, clitic_pos, verb_pos, UniversalRelation::Nsubj);
                    }
                    if ok {
                        if is_question {
                            add_mood_int(&mut nodes[verb_pos].features);
                        }
                        ru_poss_root = Some(verb_pos);
                    }
                }
            }
            if ru_poss_root.is_none() {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Non-inverted fronted object `wh`-questions (`Kion la hundo vidas?`,
        // `Kiun la hundo vidas?`, `Что собака видит?`, `Кого собака видит?`).
        if with_subject
            && ru_poss_root.is_none()
            && leading_int_obj.is_none()
            && !self.profile.order.verb_second
            && words.get(*at).is_some_and(is_int_pron_word)
            // French `ce qui` / `qu'est-ce qui` is always the subject, and bare
            // `qui` followed by an object clitic (`Qui me voit?`) is also the
            // subject; bare `qui` followed by an overt subject (`Qui tu vois?`,
            // `L'enfant sait qui le chien veut voir.`) is a fronted object.
            && !(language.as_str().split('-').next() == Some("fr")
                && words[*at].form.eq_ignore_ascii_case("qui")
                && (fr_quest_ce.is_some()
                    || (*at > 0 && words[*at - 1].form.eq_ignore_ascii_case("ce"))
                    || words.get(*at + 1).is_some_and(|next| {
                        next.upos == UPos::Pron && self.clitic_inflection(next).is_some()
                    })))
            && match words.get(*at + 1).map(|w| w.upos) {
                Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => true,
                Some(UPos::Adj) => words
                    .get(*at + 2)
                    .is_some_and(|w| matches!(w.upos, UPos::Noun | UPos::Propn)),
                _ => false,
            }
        {
            leading_int_obj = Some(*at);
            *at += 1;
        } else if with_subject
            && ru_poss_root.is_none()
            && leading_int_obj.is_none()
            && !self.profile.order.verb_second
            && words.get(*at).is_some_and(is_int_det_word)
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            if let Ok(wh_np) = self.noun_phrase(words, nodes, at, language)
                && match words.get(*at).map(|w| w.upos) {
                    Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => true,
                    Some(UPos::Adj) => words
                        .get(*at + 1)
                        .is_some_and(|w| matches!(w.upos, UPos::Noun | UPos::Propn)),
                    _ => false,
                }
            {
                leading_int_obj = Some(wh_np);
            } else {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Russian locative-existential possession (`У собаки есть дом.`,
        // `У собаки нет дома.`, `У ребёнка была книга.`, `У ребёнка не было
        // книги.`, `У собаки будет дом.`, `У меня есть книга.`): analyzes
        // directly into the shared `uast:have` semantic representation with
        // possessor as `Nsubj` (carrying `Case` adp `у` = `uast:poss_adp`) and
        // possessee as `Obj`.
        if with_subject
            && language.as_str().split('-').next() == Some("ru")
            && words
                .get(*at)
                .is_some_and(|w| w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case("у"))
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            if let Ok(possessor) = self.adpositional_phrase(words, nodes, at, language) {
                let maybe_neg = words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Part
                        && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                });
                let verb_pos = if maybe_neg { *at + 1 } else { *at };
                if words.get(verb_pos).is_some_and(|w| {
                    w.upos == UPos::Verb
                        && w.lemma.as_str() != "иметь"
                        && w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:have")
                }) {
                    let neg_idx = if maybe_neg {
                        let i = *at;
                        *at += 1;
                        Some(i)
                    } else {
                        None
                    };
                    let verb = *at;
                    *at += 1;
                    if let Some(neg) = neg_idx {
                        let vform = words[verb].form.to_lowercase();
                        if !matches!(vform.as_str(), "было" | "будет") {
                            return Err(LanguageError::new(format!(
                                "Russian negated possession requires `нет`, `не было`, or `не будет`, not `не {}`",
                                words[verb].form
                            )));
                        }
                        self.attach(nodes, neg, verb, UniversalRelation::Advmod);
                    }
                    nodes[verb].head = None;
                    nodes[verb].relation = "root".parse().expect("a relation");
                    self.attach(nodes, possessor, verb, UniversalRelation::Nsubj);
                    if !self.starts_noun_phrase(words, *at) {
                        return Err(LanguageError::new(format!(
                            "Russian possessive {:?} requires a possessee noun phrase",
                            words[verb].form
                        )));
                    }
                    let possessee = self.noun_phrase(words, nodes, at, language)?;
                    self.attach(nodes, possessee, verb, UniversalRelation::Obj);
                    if is_question {
                        add_mood_int(&mut nodes[verb].features);
                    }
                    ru_poss_root = Some(verb);
                }
            }
            if ru_poss_root.is_none() {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Spanish dative-experiencer `gustar` with prepositional `a` + doubling
        // clitic `le`/`les` (`Al niño le gusta el libro.`, `Al niño no le gusta
        // el libro.`, `A los niños les gustan los libros.`, `A él le gusta el
        // libro.`, `¿A quién le gusta el libro?`), as well as `wh`-stimulus
        // questions (`¿Qué te gusta?`, `¿Qué le gusta al niño?`).
        if with_subject
            && ru_poss_root.is_none()
            && language.as_str().split('-').next() == Some("es")
            && words
                .get(*at)
                .is_some_and(|w| w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case("a"))
        {
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            let adp_idx = *at;
            if let Ok(experiencer) = self.adpositional_phrase(words, nodes, at, language) {
                let maybe_neg = words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Part
                        && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                });
                let clitic_pos = if maybe_neg { *at + 1 } else { *at };
                let verb_pos = clitic_pos + 1;
                if words.get(clitic_pos).is_some_and(|w| {
                    w.upos == UPos::Pron
                        && w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:dat_clitic")
                }) && words.get(verb_pos).is_some_and(|w| {
                    w.upos == UPos::Verb
                        && (w.lemma.as_str() == "gustar"
                            || w.concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like"))
                }) {
                    let exp_is_plur = nodes[experiencer].features.iter().any(|f| {
                        f.name == FeatureName::NUMBER
                            && f.values.iter().any(|v| v.as_str() == "Plur")
                    }) || nodes.iter().any(|dep| {
                        dep.head == Some(experiencer)
                            && dep.relation.relation == UniversalRelation::Conj
                    });
                    let clitic_is_plur = words[clitic_pos].features.iter().any(|f| {
                        f.name == FeatureName::NUMBER
                            && f.values.iter().any(|v| v.as_str() == "Plur")
                    });
                    if exp_is_plur != clitic_is_plur {
                        return Err(LanguageError::new(format!(
                            "Spanish dative doubling clitic {:?} disagrees in number with experiencer {:?}",
                            words[clitic_pos].form, words[experiencer].form
                        )));
                    }
                    let neg_idx = if maybe_neg {
                        let i = *at;
                        *at += 1;
                        Some(i)
                    } else {
                        None
                    };
                    let clitic_idx = *at;
                    *at += 1;
                    let verb = *at;
                    *at += 1;
                    nodes[adp_idx].concept = Some("uast:dat_a".parse().expect("uast:dat_a"));
                    nodes[verb].head = None;
                    nodes[verb].relation = "root".parse().expect("a relation");
                    self.attach(nodes, experiencer, verb, UniversalRelation::Nsubj);
                    if let Some(neg) = neg_idx {
                        self.attach(nodes, neg, verb, UniversalRelation::Advmod);
                    }
                    self.attach(nodes, clitic_idx, verb, UniversalRelation::Expl);
                    if !self.starts_noun_phrase(words, *at) {
                        return Err(LanguageError::new(format!(
                            "Spanish {:?} requires a stimulus noun phrase",
                            words[verb].form
                        )));
                    }
                    let stimulus = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                    self.attach(nodes, stimulus, verb, UniversalRelation::Obj);
                    while *at < words.len() {
                        if words[*at].upos == UPos::Adp {
                            let obl = self
                                .adpositional_phrase_after_predicate(words, nodes, at, language)?;
                            self.attach(nodes, obl, verb, UniversalRelation::Obl);
                        } else if words[*at].upos == UPos::Adv {
                            let adv = *at;
                            *at += 1;
                            self.attach(nodes, adv, verb, UniversalRelation::Advmod);
                        } else {
                            break;
                        }
                    }
                    if is_question {
                        add_mood_int(&mut nodes[verb].features);
                    }
                    ru_poss_root = Some(verb);
                }
            }
            if ru_poss_root.is_none() {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Cross-lingual existential clauses (`uast:exist`):
        // - EN: `There is/are/was/were [not] <NP> [<PP>]*`
        // - RU: `[<PP>] (есть | нет | [не] был/была/было/были/будет/будут) <NP> [<PP>]*`
        // - DE: `Es gibt/gab [nicht] <NP> [<PP>]*`
        // - FR: `Il [n'] y a/avait [pas] <NP> [<PP>]*`
        // - ES: `[No] hay/había/habrá <NP> [<PP>]*`
        // - EO: `[Ne] estas/estis/estos <NP> [<PP>]*`
        if with_subject && ru_poss_root.is_none() {
            let lang_base = language.as_str().split('-').next().unwrap_or("");
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            let exist_concept: uast_core::ConceptId = "uast:exist".parse().expect("uast:exist");
            match lang_base {
                "en" if words
                    .get(*at)
                    .is_some_and(|w| w.form.eq_ignore_ascii_case("there"))
                    && words
                        .get(*at + 1)
                        .is_some_and(|w| w.upos == UPos::Aux && w.lemma == "be") =>
                {
                    let expl = *at;
                    let verb = *at + 1;
                    *at += 2;
                    let neg_idx = if words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Part
                            && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                    }) {
                        let i = *at;
                        *at += 1;
                        Some(i)
                    } else {
                        None
                    };
                    if self.starts_noun_phrase(words, *at)
                        && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                    {
                        nodes[expl].upos = UPos::Pron;
                        nodes[expl].lemma = Some("there".to_string());
                        nodes[expl].concept =
                            Some("uast:there_expl".parse().expect("uast:there_expl"));
                        nodes[verb].head = None;
                        nodes[verb].relation = "root".parse().expect("a relation");
                        nodes[verb].concept = Some(exist_concept.clone());
                        self.attach(nodes, expl, verb, UniversalRelation::Expl);
                        if let Some(n) = neg_idx {
                            self.attach(nodes, n, verb, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, theme, verb, UniversalRelation::Obj);
                        while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                            if let Ok(obl) =
                                self.adpositional_phrase_after_predicate(words, nodes, at, language)
                            {
                                self.attach(nodes, obl, verb, UniversalRelation::Obl);
                            } else {
                                break;
                            }
                        }
                        if is_question {
                            add_mood_int(&mut nodes[verb].features);
                        }
                        ru_poss_root = Some(verb);
                    }
                }
                "ru" => {
                    let mut leading_obl = None;
                    if words
                        .get(*at)
                        .is_some_and(|w| w.upos == UPos::Adp && !w.lemma.eq_ignore_ascii_case("у"))
                        && let Ok(obl) = self.adpositional_phrase(words, nodes, at, language)
                    {
                        leading_obl = Some(obl);
                    }
                    let maybe_neg = words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Part
                            && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                    });
                    let verb_pos = if maybe_neg { *at + 1 } else { *at };
                    if words
                        .get(verb_pos)
                        .is_some_and(|w| w.upos == UPos::Verb && w.lemma.as_str() == "есть")
                    {
                        let neg_idx = if maybe_neg {
                            let i = *at;
                            *at += 1;
                            Some(i)
                        } else {
                            None
                        };
                        let verb = *at;
                        *at += 1;
                        if self.starts_noun_phrase(words, *at)
                            && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                        {
                            nodes[verb].head = None;
                            nodes[verb].relation = "root".parse().expect("a relation");
                            nodes[verb].concept = Some(exist_concept.clone());
                            if let Some(n) = neg_idx {
                                self.attach(nodes, n, verb, UniversalRelation::Advmod);
                            }
                            if let Some(obl) = leading_obl {
                                self.attach(nodes, obl, verb, UniversalRelation::Obl);
                            }
                            self.attach(nodes, theme, verb, UniversalRelation::Obj);
                            while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                                if let Ok(obl) = self
                                    .adpositional_phrase_after_predicate(words, nodes, at, language)
                                {
                                    self.attach(nodes, obl, verb, UniversalRelation::Obl);
                                } else {
                                    break;
                                }
                            }
                            if is_question {
                                add_mood_int(&mut nodes[verb].features);
                            }
                            ru_poss_root = Some(verb);
                        }
                    }
                }
                "de" if words
                    .get(*at)
                    .is_some_and(|w| w.form.eq_ignore_ascii_case("es"))
                    && words
                        .get(*at + 1)
                        .is_some_and(|w| w.upos == UPos::Verb && w.lemma == "geben") =>
                {
                    let expl = *at;
                    let verb = *at + 1;
                    *at += 2;
                    let neg_idx = if words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Part
                            && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                    }) {
                        let i = *at;
                        *at += 1;
                        Some(i)
                    } else {
                        None
                    };
                    if self.starts_noun_phrase(words, *at)
                        && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                    {
                        nodes[expl].upos = UPos::Pron;
                        nodes[expl].lemma = Some("es".to_string());
                        nodes[expl].concept =
                            Some("uast:exist_expl".parse().expect("uast:exist_expl"));
                        nodes[verb].head = None;
                        nodes[verb].relation = "root".parse().expect("a relation");
                        nodes[verb].concept = Some(exist_concept.clone());
                        self.attach(nodes, expl, verb, UniversalRelation::Expl);
                        if let Some(n) = neg_idx {
                            self.attach(nodes, n, verb, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, theme, verb, UniversalRelation::Obj);
                        while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                            if let Ok(obl) =
                                self.adpositional_phrase_after_predicate(words, nodes, at, language)
                            {
                                self.attach(nodes, obl, verb, UniversalRelation::Obl);
                            } else {
                                break;
                            }
                        }
                        if is_question {
                            add_mood_int(&mut nodes[verb].features);
                        }
                        ru_poss_root = Some(verb);
                    }
                }
                "fr" if words
                    .get(*at)
                    .is_some_and(|w| w.form.eq_ignore_ascii_case("il")) =>
                {
                    let expl_il = *at;
                    let mut p = *at + 1;
                    let ne_idx = if words.get(p).is_some_and(|w| {
                        w.form.eq_ignore_ascii_case("ne") || w.form.eq_ignore_ascii_case("n'")
                    }) {
                        let i = p;
                        p += 1;
                        Some(i)
                    } else {
                        None
                    };
                    if words
                        .get(p)
                        .is_some_and(|w| w.form.eq_ignore_ascii_case("y"))
                        && words.get(p + 1).is_some_and(|w| {
                            w.lemma == "avoir" && matches!(w.upos, UPos::Verb | UPos::Aux)
                        })
                    {
                        let expl_y = p;
                        let verb = p + 1;
                        *at = p + 2;
                        let pas_idx = if words.get(*at).is_some_and(|w| {
                            w.form.eq_ignore_ascii_case("pas")
                                && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                        }) {
                            let i = *at;
                            *at += 1;
                            Some(i)
                        } else {
                            None
                        };
                        if self.starts_noun_phrase(words, *at)
                            && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                        {
                            nodes[expl_il].upos = UPos::Pron;
                            nodes[expl_il].lemma = Some("il".to_string());
                            nodes[expl_il].concept =
                                Some("uast:exist_expl".parse().expect("uast:exist_expl"));
                            nodes[expl_y].upos = UPos::Pron;
                            nodes[expl_y].lemma = Some("y".to_string());
                            nodes[expl_y].concept = Some(
                                "uast:exist_loc_clitic"
                                    .parse()
                                    .expect("uast:exist_loc_clitic"),
                            );
                            nodes[verb].upos = UPos::Verb;
                            nodes[verb].head = None;
                            nodes[verb].relation = "root".parse().expect("a relation");
                            nodes[verb].concept = Some(exist_concept.clone());
                            self.attach(nodes, expl_il, verb, UniversalRelation::Expl);
                            self.attach(nodes, expl_y, verb, UniversalRelation::Expl);
                            if let Some(ne) = ne_idx {
                                self.attach(nodes, ne, verb, UniversalRelation::Advmod);
                            }
                            if let Some(pas) = pas_idx {
                                self.attach(nodes, pas, verb, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, theme, verb, UniversalRelation::Obj);
                            while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                                if let Ok(obl) = self
                                    .adpositional_phrase_after_predicate(words, nodes, at, language)
                                {
                                    self.attach(nodes, obl, verb, UniversalRelation::Obl);
                                } else {
                                    break;
                                }
                            }
                            if is_question {
                                add_mood_int(&mut nodes[verb].features);
                            }
                            ru_poss_root = Some(verb);
                        }
                    }
                }
                "es" => {
                    let maybe_neg = words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Part
                            && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                    });
                    let verb_pos = if maybe_neg { *at + 1 } else { *at };
                    if words.get(verb_pos).is_some_and(|w| {
                        matches!(w.form.to_lowercase().as_str(), "hay" | "había" | "habrá")
                    }) {
                        let neg_idx = if maybe_neg {
                            let i = *at;
                            *at += 1;
                            Some(i)
                        } else {
                            None
                        };
                        let verb = *at;
                        *at += 1;
                        if self.starts_noun_phrase(words, *at)
                            && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                        {
                            nodes[verb].upos = UPos::Verb;
                            nodes[verb].lemma = Some("haber".to_string());
                            nodes[verb].head = None;
                            nodes[verb].relation = "root".parse().expect("a relation");
                            nodes[verb].concept = Some(exist_concept.clone());
                            if let Some(n) = neg_idx {
                                self.attach(nodes, n, verb, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, theme, verb, UniversalRelation::Obj);
                            while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                                if let Ok(obl) = self
                                    .adpositional_phrase_after_predicate(words, nodes, at, language)
                                {
                                    self.attach(nodes, obl, verb, UniversalRelation::Obl);
                                } else {
                                    break;
                                }
                            }
                            if is_question {
                                add_mood_int(&mut nodes[verb].features);
                            }
                            ru_poss_root = Some(verb);
                        }
                    }
                }
                "eo" => {
                    let maybe_neg = words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Part
                            && w.features.iter().any(|f| f.name == FeatureName::POLARITY)
                    });
                    let verb_pos = if maybe_neg { *at + 1 } else { *at };
                    if words
                        .get(verb_pos)
                        .is_some_and(|w| w.upos == UPos::Aux && w.lemma == "esti")
                    {
                        let neg_idx = if maybe_neg {
                            let i = *at;
                            *at += 1;
                            Some(i)
                        } else {
                            None
                        };
                        let verb = *at;
                        *at += 1;
                        if self.starts_noun_phrase(words, *at)
                            && let Ok(theme) = self.noun_phrase(words, nodes, at, language)
                            && matches!(words[theme].upos, UPos::Noun | UPos::Propn)
                        {
                            nodes[verb].head = None;
                            nodes[verb].relation = "root".parse().expect("a relation");
                            nodes[verb].concept = Some(exist_concept.clone());
                            if let Some(n) = neg_idx {
                                self.attach(nodes, n, verb, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, theme, verb, UniversalRelation::Obj);
                            while words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                                if let Ok(obl) = self
                                    .adpositional_phrase_after_predicate(words, nodes, at, language)
                                {
                                    self.attach(nodes, obl, verb, UniversalRelation::Obl);
                                } else {
                                    break;
                                }
                            }
                            if is_question {
                                add_mood_int(&mut nodes[verb].features);
                            }
                            ru_poss_root = Some(verb);
                        }
                    }
                }
                _ => {}
            }
            if ru_poss_root.is_none() {
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
        }
        // Sentence-initial clause-framing adverb in non-V2 languages
        // (`However, the child reads the book.`, `Probably the child reads
        // the book.`, `К сожалению, ребёнок спит.`, `Sin embargo, el niño lee
        // el libro.`, `Cependant l'enfant lit le livre.`).
        let mut leading_advs = Vec::new();
        if ru_poss_root.is_none()
            && with_subject
            && !self.profile.order.verb_second
            && words.get(*at).is_some_and(|w| {
                w.upos == UPos::Adv
                    && !w.features.iter().any(|f| {
                        (f.name == FeatureName::PRON_TYPE
                            && f.values.iter().any(|v| matches!(v.as_str(), "Int" | "Neg")))
                            || f.has(&FeatureName::DEGREE, &FeatureValue::EQU)
                    })
            })
            && self.starts_noun_phrase(words, *at + 1)
        {
            leading_advs.push(*at);
            *at += 1;
        }
        let subject = if ru_poss_root.is_some() {
            None
        } else if with_subject && !starts_clitic_only && self.starts_noun_phrase(words, *at) {
            let start = *at;
            let noun = self.noun_phrase(words, nodes, at, language)?;
            // This positional reader cannot assign a fronted object's role.
            // Case that contradicts its subject slot must not be overwritten.
            if self.profile.order.verb_second
                && self.nominal_case(words, nodes, noun, UniversalRelation::Nsubj, language)?
                    == Some(false)
            {
                return Err(LanguageError::new(format!(
                    "the opening noun phrase {:?} has no subject-case reading; case-marked non-subject openings in verb-second clauses are not supported",
                    words[start].form
                )));
            }
            Some(noun)
        } else if with_subject
            && self.profile.order.verb_second
            && words
                .get(*at)
                .is_some_and(|word| matches!(word.upos, UPos::Adv | UPos::Adp))
        {
            // A verb-second clause may open with any one constituent: read it,
            // let the verb follow, and hang it on the verb once there is one.
            let (constituent, relation) = if words[*at].upos == UPos::Adv {
                let adverb = *at;
                *at += 1;
                (adverb, UniversalRelation::Advmod)
            } else {
                (
                    self.adpositional_phrase(words, nodes, at, language)?,
                    UniversalRelation::Obl,
                )
            };
            opening = Some((constituent, relation));
            None
        } else if with_subject {
            // No subject to read. A language that marks it on the verb allows
            // that; one that does not requires the subject it did not find.
            // Skip any leading pre-predicate negation/adverbial modifiers (for
            // example, Spanish *No vengo.* or *No es grande.*) before checking
            // the finite verb or copula.
            let mut lookahead = *at;
            while words.get(lookahead).is_some_and(|word| {
                word.upos == UPos::Adv
                    || (word.upos == UPos::Part
                        && word
                            .features
                            .iter()
                            .any(|feature| feature.name == FeatureName::POLARITY))
                    || (word.upos == UPos::Pron
                        && word
                            .features
                            .iter()
                            .any(|feature| feature.name == FeatureName::CLITIC))
            }) {
                lookahead += 1;
            }
            let allowed = words.get(lookahead).is_some_and(|word| {
                let starts_like_command = !self.profile.orthography.cased
                    || is_exclamation
                    || word.form.chars().next().is_some_and(char::is_uppercase)
                    || words
                        .iter()
                        .any(|w| w.upos == UPos::Punct && matches!(w.form.as_str(), "!" | "！"));
                let is_ru_postposed_short_pass = language.as_str().split('-').next() == Some("ru")
                    && word.upos == UPos::Verb
                    && word
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                    && word
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS))
                    && words.get(lookahead + 1..).is_some_and(|rest| {
                        rest.iter()
                            .any(|w| matches!(w.upos, UPos::Noun | UPos::Propn | UPos::Pron))
                    });
                is_ru_postposed_short_pass
                    || (matches!(word.upos, UPos::Verb | UPos::Aux)
                        && (self.profile.null_subject.allows(&word.features)
                            || (starts_like_command
                                && self.catalog.lexicon.get(word.lexeme_index).is_some_and(
                                    |entry| {
                                        entry.matching_inflections(&word.form).any(|inf| {
                                            self.profile.null_subject.allows(&inf.features)
                                        })
                                    },
                                ))))
            });
            if !allowed {
                let found = words
                    .get(*at)
                    .map(|word| format!("{:?} is a {:?}", word.form, word.upos))
                    .unwrap_or_else(|| "the sentence ends".to_string());
                return Err(LanguageError::new(format!(
                    "a noun phrase was expected, and {found}"
                )));
            }
            // When a non-pro-drop language licenses a subjectless verb solely
            // through `Mood=Imp` (`Read the book!`, `Lies das Buch!`, `Lis le
            // livre!`, `Читай книгу!`), narrow the verb's features to its
            // imperative reading before reading complements so German/English
            // homographs (`read`, `lis`) do not keep finite/infinitive readings.
            if !self.profile.null_subject.allows(&[])
                && words.get(lookahead).is_some_and(|w| w.upos == UPos::Verb)
                && let Some(entry) = self.catalog.lexicon.get(words[lookahead].lexeme_index)
                && let Some(imp_inf) =
                    entry
                        .matching_inflections(&words[lookahead].form)
                        .find(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::MOOD
                                    && f.values.iter().any(|v| v.as_str() == "Imp")
                            })
                        })
            {
                nodes[lookahead].features = imp_inf.features.clone();
            }
            None
        } else {
            None
        };
        // Pre-predicate adverbial or negation modifiers (such as Spanish *no*
        // before *es*, or Russian *не* / *бы* before *большая* / *видела*).
        let mut pre_modifiers = leading_advs;
        let mut pre_cnd: Option<usize> = None;
        let mut pre_clitics: Vec<(usize, Vec<Feature>)> = Vec::new();
        if ru_poss_root.is_none() {
            while let Some(word) = words.get(*at) {
                if is_cnd_part(word) && pre_cnd.is_none() {
                    pre_cnd = Some(*at);
                    *at += 1;
                } else if word.upos == UPos::Adv
                    || (word.upos == UPos::Part
                        && word
                            .features
                            .iter()
                            .any(|feature| feature.name == FeatureName::POLARITY))
                {
                    let mod_idx = *at;
                    pre_modifiers.push(mod_idx);
                    *at += 1;
                    if words[mod_idx]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                        && words.get(*at).is_some_and(|next| {
                            next.upos == UPos::Part
                                && next
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:emp_zhe")
                        })
                    {
                        self.attach(nodes, *at, mod_idx, UniversalRelation::Discourse);
                        *at += 1;
                    }
                } else {
                    break;
                }
            }
            // Pre-verbal object clitics (e.g. French `L'enfant le voit.`,
            // `L'enfant nous voit.`, `L'enfant ne le voit pas.`, `Ne le vois pas!`).
            while let Some(word) = words.get(*at) {
                if let Some(clitic_feats) = self.clitic_inflection(word) {
                    pre_clitics.push((*at, clitic_feats));
                    *at += 1;
                } else {
                    break;
                }
            }
        }
        let root = if let Some(verb) = ru_poss_root {
            verb
        } else {
            match words.get(*at).map(|word| word.upos) {
                Some(UPos::Aux) => {
                    if !pre_clitics.is_empty() {
                        return Err(LanguageError::new(
                            "object clitic cannot precede a modal or copula directly",
                        ));
                    }
                    self.copular(words, nodes, at, subject, language)?
                }
                Some(UPos::Verb) => {
                    // A bare participle or gerund (`The child running.`) cannot
                    // head an independent finite clause without a licensing
                    // auxiliary — except in Russian (`Predicate::Bare`), where
                    // short-form past passive participles (`Книга написана
                    // человеком.`) form the present passive with zero copula.
                    let is_bare_nonfinite = words[*at].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values
                                .iter()
                                .any(|v| matches!(v.as_str(), "Part" | "Ger"))
                    });
                    let is_ru_bare_short_pass_part = language.as_str().split('-').next()
                        == Some("ru")
                        && words[*at]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                        && words[*at]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS));
                    if is_bare_nonfinite && !is_ru_bare_short_pass_part {
                        return Err(LanguageError::new(format!(
                            "non-finite verb form {:?} cannot head a finite clause without an auxiliary",
                            words[*at].form
                        )));
                    }
                    let verb = self.verbal(words, nodes, at, subject, language)?;
                    if is_ru_bare_short_pass_part
                        && subject.is_none()
                        && !nodes.iter().any(|dep| {
                            dep.head == Some(verb)
                                && dep.relation.relation == UniversalRelation::Nsubj
                        })
                    {
                        return Err(LanguageError::new(format!(
                            "Russian short passive participle {:?} requires an explicit subject",
                            words[verb].form
                        )));
                    }
                    let is_es_gustar = language.as_str().split('-').next() == Some("es")
                        && (words[verb].lemma.as_str() == "gustar"
                            || words[verb]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like"));
                    if is_es_gustar {
                        let already_has_obj = nodes.iter().any(|dep| {
                            dep.head == Some(verb)
                                && dep.relation.relation == UniversalRelation::Obj
                        });
                        if pre_clitics.len() != 1 || (subject.is_some() && already_has_obj) {
                            return Err(LanguageError::new(format!(
                                "Spanish {:?} requires a dative clitic experiencer (`me`/`te`/`nos`) or `a ... le/les`",
                                words[verb].form
                            )));
                        }
                        let (clitic, clitic_feats) = pre_clitics.into_iter().next().unwrap();
                        let is_dat_clitic = words[clitic]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:dat_clitic");
                        let has_dat = clitic_feats.iter().any(|f| {
                            f.name == FeatureName::CASE
                                && f.values.iter().any(|v| v.as_str() == "Dat")
                        });
                        let is_reflex = clitic_feats.iter().any(|f| f.name.as_str() == "Reflex");
                        if is_dat_clitic || !has_dat || is_reflex {
                            return Err(LanguageError::new(format!(
                                "Spanish {:?} requires an unambiguous dative pronominal experiencer clitic, not {:?}",
                                words[verb].form, words[clitic].form
                            )));
                        }
                        // Fronted nominative stimulus (`El libro me gusta.`,
                        // `Los libros nos gustan.`, `El libro no me gusta.`):
                        // normalize opening NP from `Nsubj` -> `Obj` (stimulus)
                        // and attach the dative clitic as `Nsubj` (experiencer).
                        if let Some(fronted_stim) = subject {
                            nodes[fronted_stim].relation = DependencyRelation {
                                relation: UniversalRelation::Obj,
                                subtype: None,
                            };
                        }
                        nodes[clitic].features = clitic_feats;
                        self.attach(nodes, clitic, verb, UniversalRelation::Nsubj);
                    } else if !pre_clitics.is_empty() {
                        let already_has_obj = nodes.iter().any(|dep| {
                            dep.head == Some(verb)
                                && dep.relation.relation == UniversalRelation::Obj
                        });
                        let already_has_iobj = nodes.iter().any(|dep| {
                            dep.head == Some(verb)
                                && dep.relation.relation == UniversalRelation::Iobj
                        });
                        if already_has_obj {
                            let single_dat_clitic = pre_clitics.len() == 1
                                && is_ditransitive_verb(&words[verb])
                                && !already_has_iobj
                                && pre_clitics[0].1.iter().any(|f| {
                                    f.name == FeatureName::CASE
                                        && f.values.iter().any(|v| v.as_str() == "Dat")
                                });
                            if single_dat_clitic {
                                let (clitic, clitic_feats) =
                                    pre_clitics.into_iter().next().unwrap();
                                nodes[clitic].features = clitic_feats;
                                self.attach(nodes, clitic, verb, UniversalRelation::Iobj);
                            } else {
                                return Err(LanguageError::new(format!(
                                    "verb {:?} already governs a direct object alongside a pre-verbal clitic",
                                    words[verb].form
                                )));
                            }
                        } else {
                            let count = pre_clitics.len();
                            for (pos, (clitic, clitic_feats)) in pre_clitics.into_iter().enumerate()
                            {
                                nodes[clitic].features = clitic_feats;
                                let rel = if count > 1 && pos == 0 {
                                    UniversalRelation::Iobj
                                } else {
                                    UniversalRelation::Obj
                                };
                                self.attach(nodes, clitic, verb, rel);
                            }
                        }
                    }
                    verb
                }
                // A clause-final copula in a subject-first language (e.g. Hausa
                // `Gida babba ne.`, Coptic `Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲡⲉ.` / `Ⲡⲓ ⲏⲓ ⲛⲓϣϯ ⲁⲛ ⲡⲉ.`):
                // predicate precedes its optional post-predicate negator and `Cop` auxiliary.
                Some(UPos::Adj | UPos::Noun | UPos::Propn)
                    if self.follows_its_head(UniversalRelation::Cop)
                        && (words.get(*at + 1).is_some_and(|next| {
                            next.upos == UPos::Aux && !is_non_copula_aux(next)
                        }) || (words.get(*at + 1).is_some_and(|next| {
                            next.upos == UPos::Part
                                && next
                                    .features
                                    .iter()
                                    .any(|f| f.name == FeatureName::POLARITY)
                        }) && words.get(*at + 2).is_some_and(|next| {
                            next.upos == UPos::Aux && !is_non_copula_aux(next)
                        }))) =>
                {
                    let predicate = *at;
                    let neg_opt = if words[*at + 1].upos == UPos::Part {
                        Some(*at + 1)
                    } else {
                        None
                    };
                    let cop = if neg_opt.is_some() { *at + 2 } else { *at + 1 };
                    *at = cop + 1;
                    nodes[predicate].head = None;
                    nodes[predicate].relation = "root".parse().expect("a relation");
                    if let Some(subject) = subject {
                        self.attach(nodes, subject, predicate, UniversalRelation::Nsubj);
                    }
                    if let Some(neg) = neg_opt {
                        self.attach(nodes, neg, predicate, UniversalRelation::Advmod);
                    }
                    self.attach(nodes, cop, predicate, UniversalRelation::Cop);
                    predicate
                }
                // A bare locative/adpositional predicate (`Собака в доме.`): the
                // governed noun is root with its `Case` adposition and subject.
                Some(UPos::Adp) if !self.profile.predicate.needs_a_verb() => {
                    let predicate =
                        self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                    nodes[predicate].head = None;
                    nodes[predicate].relation = "root".parse().expect("a relation");
                    if let Some(subject) = subject {
                        self.attach(nodes, subject, predicate, UniversalRelation::Nsubj);
                    }
                    predicate
                }
                // A bare predicate: the adjective that closed the subject's phrase
                // says what the subject is, and is the clause's root with the
                // subject hanging from it. There is no verb because the language
                // writes none in the present tense.
                Some(UPos::Adj | UPos::Noun | UPos::Propn)
                    if !self.profile.predicate.needs_a_verb() =>
                {
                    let predicate = *at;
                    *at += 1;
                    nodes[predicate].head = None;
                    nodes[predicate].relation = "root".parse().expect("a relation");
                    let cop = UniversalRelation::Cop;
                    if let Some(subject) = subject {
                        self.attach(nodes, subject, predicate, UniversalRelation::Nsubj);
                    }
                    let _ = cop;
                    // Comparative or equative standard after a bare predicate adjective:
                    // `uast:than` (`bigger than`), `uast:as_standard` (`такая же большая, как дом`),
                    // or a Russian bare genitive NP (`Дом больше книги.`).
                    if words[predicate].upos == UPos::Adj {
                        let equative_mod = pre_modifiers.iter().copied().find(|&m| {
                            words[m]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                                || self.has_lexicon_concept(&words[m], "uast:equative_as")
                        });
                        let has_strict_equative = pre_modifiers.iter().any(|&m| {
                            words[m]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                        });
                        let has_cmp = nodes[predicate]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                            || pre_modifiers.iter().any(|&m| {
                                words[m]
                                    .features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                                    || self.has_lexicon_concept(&words[m], "uast:more")
                            });
                        let is_than_adp = has_cmp
                            && words.get(*at).is_some_and(|w| {
                                w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:than")
                            });
                        let is_as_std_adp = equative_mod.is_some()
                            && words.get(*at).is_some_and(|w| {
                                w.upos == UPos::Adp
                                    && self.has_lexicon_concept(w, "uast:as_standard")
                            });
                        let is_ru_cmp_gen = language.as_str().split('-').next() == Some("ru")
                            && nodes[predicate]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                            && self.starts_noun_phrase(words, *at);
                        if has_cmp && has_strict_equative {
                            return Err(LanguageError::new(
                                "predicate adjective cannot combine comparative and equative degree",
                            ));
                        }
                        if nodes[predicate]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                            && pre_modifiers.iter().any(|&m| {
                                words[m]
                                    .features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                                    || self.has_lexicon_concept(&words[m], "uast:more")
                            })
                        {
                            return Err(LanguageError::new(
                                "predicate adjective cannot combine analytic and synthetic comparative degree",
                            ));
                        }
                        if is_than_adp {
                            nodes[*at].concept = Some("uast:than".parse().expect("uast:than"));
                            let std_np = self
                                .adpositional_phrase_after_predicate(words, nodes, at, language)?;
                            self.attach(nodes, std_np, predicate, UniversalRelation::Obl);
                            if let Some(eq_idx) = equative_mod
                                && nodes[eq_idx].concept.is_none()
                                && self.has_lexicon_concept(&words[eq_idx], "uast:also")
                            {
                                nodes[eq_idx].concept =
                                    Some("uast:also".parse().expect("uast:also"));
                            }
                        } else if !has_cmp && is_as_std_adp {
                            if let Some(eq_idx) = equative_mod {
                                nodes[eq_idx].concept =
                                    Some("uast:equative_as".parse().expect("uast:equative_as"));
                                let equ_feat = Feature::new(FeatureName::DEGREE, FeatureValue::EQU);
                                if !nodes[eq_idx].features.contains(&equ_feat) {
                                    nodes[eq_idx].features.push(equ_feat);
                                }
                            }
                            nodes[*at].concept =
                                Some("uast:as_standard".parse().expect("uast:as_standard"));
                            let std_np = self
                                .adpositional_phrase_after_predicate(words, nodes, at, language)?;
                            self.attach(nodes, std_np, predicate, UniversalRelation::Obl);
                        } else if is_ru_cmp_gen {
                            let std_np =
                                self.noun_phrase_after_predicate(words, nodes, at, language)?;
                            self.attach(nodes, std_np, predicate, UniversalRelation::Obl);
                        } else if has_strict_equative {
                            return Err(LanguageError::new(
                                "equative predicate adjective requires an equative comparison standard",
                            ));
                        } else if let Some(eq_idx) = equative_mod
                            && nodes[eq_idx].concept.is_none()
                            && self.has_lexicon_concept(&words[eq_idx], "uast:also")
                        {
                            nodes[eq_idx].concept = Some("uast:also".parse().expect("uast:also"));
                        }
                        self.parse_adjective_xcomp(words, nodes, at, predicate, language)?;
                    }
                    // Post-predicate negation particle in SubjectFirst bare-predicate
                    // languages (e.g. Tumbuka `Nyumba njikuru yayi.`).
                    if words.get(*at).is_some_and(|w| {
                        matches!(w.upos, UPos::Part | UPos::Adv)
                            && w.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|v| v.as_str() == "Neg")
                            })
                    }) {
                        self.attach(nodes, *at, predicate, UniversalRelation::Advmod);
                        *at += 1;
                    }
                    predicate
                }
                Some(upos) => {
                    return Err(LanguageError::new(format!(
                        "{:?} is a {upos:?}, where a verb or a copula belongs",
                        words[*at].form
                    )));
                }
                None => {
                    return Err(LanguageError::new(format!(
                        "the sentence ends before a predicate{}",
                        match subject {
                            Some(subject) => format!(" after {:?}", words[subject].form),
                            None => String::new(),
                        }
                    )));
                }
            }
        };

        if let Some((constituent, relation)) = opening {
            self.attach(nodes, constituent, root, relation);
        }
        for adv in leading_int_advs {
            self.attach(nodes, adv, root, UniversalRelation::Advmod);
            add_mood_int(&mut nodes[root].features);
        }
        if let Some(wh_obj) = leading_int_obj {
            // Under a control verb with an infinitival `Xcomp` (`Who does the
            // dog want to help?`, `The child knows who the dog wants to help.`),
            // the fronted interrogative object is the argument of the `Xcomp`
            // verb (`help`), not the control verb (`wants`).
            let xcomp_target = if is_xcomp_inf_verb(&words[root]) {
                nodes.iter().enumerate().find_map(|(idx, dep)| {
                    (dep.head == Some(root)
                        && dep.relation.relation == UniversalRelation::Xcomp
                        && dep.upos == UPos::Verb)
                        .then_some(idx)
                })
            } else {
                None
            };
            let ccomp_children: Vec<usize> = nodes
                .iter()
                .enumerate()
                .filter_map(|(idx, dep)| {
                    (dep.head == Some(root) && dep.relation.relation == UniversalRelation::Ccomp)
                        .then_some(idx)
                })
                .collect();
            let target = if let Some(x_idx) = xcomp_target {
                x_idx
            } else if !ccomp_children.is_empty() {
                // Long-distance extraction out of a finite complement (`Qui tu
                // sais que je vois?`): resolve against the complement verb's
                // open object slot rather than misattaching to the matrix verb.
                let open_ccomp_target = if ccomp_children.len() == 1 {
                    let ccomp_root = ccomp_children[0];
                    let inner = if is_xcomp_inf_verb(&words[ccomp_root]) {
                        nodes
                            .iter()
                            .enumerate()
                            .find_map(|(idx, dep)| {
                                (dep.head == Some(ccomp_root)
                                    && dep.relation.relation == UniversalRelation::Xcomp
                                    && dep.upos == UPos::Verb)
                                    .then_some(idx)
                            })
                            .unwrap_or(ccomp_root)
                    } else {
                        ccomp_root
                    };
                    let has_obj = nodes.iter().any(|dep| {
                        dep.head == Some(inner) && dep.relation.relation == UniversalRelation::Obj
                    });
                    let inner_is_passive = nodes[inner]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS));
                    (nodes[inner].upos == UPos::Verb
                        && !has_obj
                        && (!inner_is_passive || is_ditransitive_verb(&words[inner]))
                        && self.valency_of(&words[inner], language) == Some(true))
                    .then_some(inner)
                } else {
                    None
                };
                open_ccomp_target.ok_or_else(|| {
                    LanguageError::new(format!(
                        "fronted interrogative object {:?} cannot attach to matrix verb {:?} governing a finite complement",
                        words[wh_obj].form, words[root].form
                    ))
                })?
            } else {
                root
            };
            if nodes[target].upos != UPos::Verb
                || self.valency_of(&words[target], language) == Some(false)
            {
                return Err(LanguageError::new(format!(
                    "non-transitive predicate {:?} cannot govern fronted direct object {:?}",
                    words[target].form, words[wh_obj].form
                )));
            }
            if nodes[target]
                .features
                .iter()
                .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS))
                && !is_ditransitive_verb(&words[target])
            {
                return Err(LanguageError::new(format!(
                    "passive verb {:?} cannot govern fronted direct object {:?}",
                    words[target].form, words[wh_obj].form
                )));
            }
            if nodes.iter().any(|dep| {
                dep.head == Some(target) && dep.relation.relation == UniversalRelation::Obj
            }) {
                return Err(LanguageError::new(format!(
                    "fronted interrogative object {:?} duplicates an explicit object",
                    words[wh_obj].form
                )));
            }
            self.attach(nodes, wh_obj, target, UniversalRelation::Obj);
            add_mood_int(&mut nodes[root].features);
        }
        let also_concept: uast_core::ConceptId = "uast:also".parse().expect("uast:also");
        for modifier in pre_modifiers {
            let is_also = words[modifier].concept.as_ref() == Some(&also_concept)
                || (nodes[modifier].concept.is_none()
                    && self.has_lexicon_concept(&words[modifier], "uast:also")
                    && !nodes[modifier]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU)));
            if let Some(subj) = subject
                && is_also
            {
                if nodes[modifier].concept.is_none() {
                    nodes[modifier].concept = Some(also_concept.clone());
                }
                self.attach(nodes, modifier, subj, UniversalRelation::Advmod);
            } else {
                self.attach(nodes, modifier, root, UniversalRelation::Advmod);
            }
        }
        if let Some(cnd_idx) = pre_cnd {
            let already_has_cnd = nodes.iter().any(|dep| {
                dep.head == Some(root)
                    && dep.relation.relation == UniversalRelation::Aux
                    && dep
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:cnd_part")
            });
            if already_has_cnd {
                return Err(LanguageError::new(format!(
                    "duplicate conditional particle {:?}",
                    words[cnd_idx].form
                )));
            }
            let has_past_carrier = (nodes[root].upos == UPos::Verb
                && nodes[root].features.iter().any(|f| {
                    f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
                }))
                || nodes.iter().any(|dep| {
                    dep.head == Some(root)
                        && dep.relation.relation == UniversalRelation::Cop
                        && dep.features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        })
                });
            if !has_past_carrier {
                return Err(LanguageError::new(format!(
                    "conditional particle {:?} requires a past-tense verb or copula",
                    words[cnd_idx].form
                )));
            }
            self.attach(nodes, cnd_idx, root, UniversalRelation::Aux);
        }
        if fr_quest_ce.is_some() {
            add_mood_int(&mut nodes[root].features);
        }

        // Coordination: a conjunction joins another clause to this one, and
        // the later clause hangs from the first as `conj`. Preserve direct-question
        // context across coordinated questions (e.g. French `Qu'est-ce qui voit
        // la maison et qu'est-ce qui lit le livre?`).
        while words.get(*at).is_some_and(|word| word.upos == UPos::Cconj) {
            let conjunction = *at;
            *at += 1;
            let other = self.clause_inner(
                words,
                nodes,
                at,
                true,
                is_question,
                is_exclamation,
                language,
            )?;
            self.attach(nodes, conjunction, other, UniversalRelation::Cc);
            self.attach(nodes, other, root, UniversalRelation::Conj);
        }
        Ok(root)
    }

    /// What the lexicon says the word governs, when it says anything. A word
    /// the lexicon does not have is unknown, not intransitive.
    fn valency_of(&self, word: &Word, _language: &LanguageTag) -> Option<bool> {
        self.catalog
            .lexicon
            .get(word.lexeme_index)
            .and_then(|entry| entry.valency.takes_an_object())
    }

    /// Whether the word at `at` can open a noun phrase.
    fn starts_noun_phrase(&self, words: &[Word], at: usize) -> bool {
        words.get(at).is_some_and(|word| {
            matches!(
                word.upos,
                UPos::Det | UPos::Num | UPos::Adj | UPos::Noun | UPos::Propn | UPos::Pron
            ) || (word.upos == UPos::Adv
                && word.features.iter().any(|f| {
                    f.name == FeatureName::DEGREE
                        && f.values.iter().any(|v| matches!(v.as_str(), "Cmp" | "Sup"))
                })
                && words.get(at + 1).is_some_and(|next| next.upos == UPos::Adj))
        })
    }

    /// A copula and what is said of the subject: the predicate is the root and
    /// the copula hangs from it, as the dependency layer wants it.
    fn copular(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        subject: Option<usize>,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        let copula = *at;
        *at += 1;
        // Post-copula conditional particle (Russian `Дом был бы большой.`,
        // `Собака была бы в доме.`): requires a past-tense copula.
        let post_copula_cnd = if words.get(*at).is_some_and(is_cnd_part) {
            let cop_is_past = words[copula].features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
            });
            if !cop_is_past {
                return Err(LanguageError::new(format!(
                    "conditional particle {:?} requires a past-tense copula, not {:?}",
                    words[*at].form, words[copula].form
                )));
            }
            let cnd = *at;
            *at += 1;
            Some(cnd)
        } else {
            None
        };
        // Post-copula adverbial or negation modifiers (such as English *not* in
        // *is not big*, or German *nicht* in *ist nicht groß*).
        let mut post_copula_modifiers = Vec::new();
        while words.get(*at).is_some_and(|word| {
            word.upos == UPos::Adv
                || (word.upos == UPos::Part
                    && word
                        .features
                        .iter()
                        .any(|feature| feature.name == FeatureName::POLARITY))
        }) {
            let mod_idx = *at;
            post_copula_modifiers.push(mod_idx);
            *at += 1;
            if words[mod_idx]
                .features
                .iter()
                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                && words.get(*at).is_some_and(|next| {
                    next.upos == UPos::Part
                        && next
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:emp_zhe")
                })
            {
                self.attach(nodes, *at, mod_idx, UniversalRelation::Discourse);
                *at += 1;
            }
        }
        if self.profile.order.verb_second
            && let Some(verb) = self.v2_modal_bracket(
                words,
                nodes,
                at,
                copula,
                subject,
                &post_copula_modifiers,
                language,
            )?
        {
            return Ok(verb);
        }
        // Pre-infinitive object clitics after a modal (e.g. French
        // `L'enfant peut le voir.`, `L'enfant peut nous voir.`,
        // `L'enfant ne peut pas le voir.`).
        let mut pre_inf_clitics: Vec<(usize, Vec<Feature>)> = Vec::new();
        let saved_before_clitics = *at;
        while let Some(word) = words.get(*at) {
            if let Some(clitic_feats) = self.clitic_inflection(word) {
                pre_inf_clitics.push((*at, clitic_feats));
                *at += 1;
            } else {
                break;
            }
        }
        if !pre_inf_clitics.is_empty() && words.get(*at).map(|w| w.upos) != Some(UPos::Verb) {
            pre_inf_clitics.clear();
            *at = saved_before_clitics;
        }
        let predicate = match words.get(*at).map(|word| word.upos) {
            Some(UPos::Verb) => {
                // Auxiliary/modal + optional negation/adverbial + lexical verb:
                // *does not see*, *did not read*, *can read*, *is reading*,
                // *was not reading*.
                // In languages whose normal modal negation stands *before* the
                // modal (e.g. Chinese `不能看`, Indonesian `tidak bisa melihat`,
                // Russian `не может видеть`, Spanish `no puede ver`), a negator
                // placed *after* a modal (`能不看`, `bisa tidak melihat`) scopes
                // over the complement verb rather than the modal itself. Refuse
                // that distinct scope honestly until complement-scope negation
                // is represented separately.
                let is_modal_aux = is_modal_or_future_aux(&words[copula]);
                let has_post_modal_neg = post_copula_modifiers.iter().any(|&m| {
                    words[m].features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
                });
                if is_modal_aux && has_post_modal_neg && neg_precedes_aux(self.profile) {
                    return Err(LanguageError::new(
                        "negation scoping over a modal complement rather than the modal itself is not yet supported",
                    ));
                }
                let verb = self.verbal(words, nodes, at, subject, language)?;
                if !pre_inf_clitics.is_empty() {
                    let already_has_obj = nodes.iter().any(|dep| {
                        dep.head == Some(verb) && dep.relation.relation == UniversalRelation::Obj
                    });
                    if already_has_obj {
                        return Err(LanguageError::new(format!(
                            "verb {:?} already governs a direct object alongside a pre-infinitive clitic",
                            words[verb].form
                        )));
                    }
                    let count = pre_inf_clitics.len();
                    for (pos, (clitic, clitic_feats)) in pre_inf_clitics.into_iter().enumerate() {
                        nodes[clitic].features = clitic_feats;
                        let rel = if count > 1 && pos == 0 {
                            UniversalRelation::Iobj
                        } else {
                            UniversalRelation::Obj
                        };
                        self.attach(nodes, clitic, verb, rel);
                    }
                }
                self.license_aux_complement(words, nodes, copula, verb, language)?;
                if subject.is_none()
                    && has_post_modal_neg
                    && words[copula]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:do_aux")
                {
                    nodes[copula].features =
                        vec![Feature::new(FeatureName::MOOD, FeatureValue::IMP)];
                    nodes[verb].features.retain(|f| {
                        f.name != FeatureName::VERB_FORM
                            && f.name != FeatureName::TENSE
                            && f.name != FeatureName::MOOD
                    });
                    nodes[verb]
                        .features
                        .push(Feature::new(FeatureName::MOOD, FeatureValue::IMP));
                }
                self.attach(nodes, copula, verb, UniversalRelation::Aux);
                if let Some(cnd_idx) = post_copula_cnd {
                    self.attach(nodes, cnd_idx, verb, UniversalRelation::Aux);
                }
                for modifier in post_copula_modifiers {
                    self.attach(nodes, modifier, verb, UniversalRelation::Advmod);
                }
                return Ok(verb);
            }
            Some(UPos::Aux)
                if words[*at].concept.as_ref().is_some_and(|c| {
                    *c == uast_core::ConceptId::COPULA || c.as_str() == "uast:loc_copula"
                }) =>
            {
                // Modal/future auxiliary + infinitive copula + predicate
                // (e.g. English *will be big*, *will not be big*, *can be big*).
                let inner_cop = *at;
                let pred = self.copular(words, nodes, at, subject, language)?;
                self.license_aux_complement(words, nodes, copula, inner_cop, language)?;
                self.attach(nodes, copula, pred, UniversalRelation::Aux);
                if let Some(cnd_idx) = post_copula_cnd {
                    self.attach(nodes, cnd_idx, pred, UniversalRelation::Aux);
                }
                for modifier in post_copula_modifiers {
                    self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                }
                return Ok(pred);
            }
            Some(UPos::Adj)
                if !((self.profile.predicate.needs_a_verb()
                    && !matches!(language.as_str().split('-').next(), Some("id" | "ms")))
                    && is_non_copula_aux(&words[copula])) =>
            {
                let adjective = *at;
                *at += 1;
                // Comparative or equative standard after a predicative adjective:
                // `uast:than` (`bigger than the book`), `uast:as_standard`
                // (`as big as the house`, `so groß wie das Haus`, `aussi grand
                // que la maison`, `tan grande como la casa`, `tiel granda kiel
                // la domo`, `была такая же большая, как дом`), or a Russian bare
                // genitive NP (`Дом был больше книги.`).
                let equative_mod = post_copula_modifiers.iter().copied().find(|&m| {
                    words[m]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                        || self.has_lexicon_concept(&words[m], "uast:equative_as")
                });
                let has_strict_equative = post_copula_modifiers.iter().any(|&m| {
                    words[m]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                });
                let has_cmp = nodes[adjective]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                    || post_copula_modifiers.iter().any(|&m| {
                        words[m]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                            || self.has_lexicon_concept(&words[m], "uast:more")
                    });
                let is_than_adp = has_cmp
                    && words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:than")
                    });
                let is_as_std_adp = equative_mod.is_some()
                    && words.get(*at).is_some_and(|w| {
                        w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:as_standard")
                    });
                let is_ru_cmp_gen = language.as_str().split('-').next() == Some("ru")
                    && nodes[adjective]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                    && self.starts_noun_phrase(words, *at);
                if has_cmp && has_strict_equative {
                    return Err(LanguageError::new(
                        "predicate adjective cannot combine comparative and equative degree",
                    ));
                }
                if nodes[adjective]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                    && post_copula_modifiers.iter().any(|&m| {
                        words[m]
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                            || self.has_lexicon_concept(&words[m], "uast:more")
                    })
                {
                    return Err(LanguageError::new(
                        "predicate adjective cannot combine analytic and synthetic comparative degree",
                    ));
                }
                if is_than_adp {
                    nodes[*at].concept = Some("uast:than".parse().expect("uast:than"));
                    let std_np =
                        self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                    self.attach(nodes, std_np, adjective, UniversalRelation::Obl);
                    if let Some(eq_idx) = equative_mod
                        && nodes[eq_idx].concept.is_none()
                        && self.has_lexicon_concept(&words[eq_idx], "uast:also")
                    {
                        nodes[eq_idx].concept = Some("uast:also".parse().expect("uast:also"));
                    }
                } else if !has_cmp && is_as_std_adp {
                    if let Some(eq_idx) = equative_mod {
                        nodes[eq_idx].concept =
                            Some("uast:equative_as".parse().expect("uast:equative_as"));
                        let equ_feat = Feature::new(FeatureName::DEGREE, FeatureValue::EQU);
                        if !nodes[eq_idx].features.contains(&equ_feat) {
                            nodes[eq_idx].features.push(equ_feat);
                        }
                    }
                    nodes[*at].concept =
                        Some("uast:as_standard".parse().expect("uast:as_standard"));
                    let std_np =
                        self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                    self.attach(nodes, std_np, adjective, UniversalRelation::Obl);
                } else if is_ru_cmp_gen {
                    let std_np = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                    self.attach(nodes, std_np, adjective, UniversalRelation::Obl);
                } else if has_strict_equative {
                    return Err(LanguageError::new(
                        "equative predicate adjective requires an equative comparison standard",
                    ));
                } else if let Some(eq_idx) = equative_mod
                    && nodes[eq_idx].concept.is_none()
                    && self.has_lexicon_concept(&words[eq_idx], "uast:also")
                {
                    nodes[eq_idx].concept = Some("uast:also".parse().expect("uast:also"));
                }
                self.parse_adjective_xcomp(words, nodes, at, adjective, language)?;
                adjective
            }
            Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num)
                if !(self.profile.predicate.needs_a_verb()
                    && is_non_copula_aux(&words[copula])) =>
            {
                self.noun_phrase_after_predicate(words, nodes, at, language)?
            }
            Some(UPos::Adp)
                if !(self.profile.predicate.needs_a_verb()
                    && is_non_copula_aux(&words[copula])) =>
            {
                self.adpositional_phrase_after_predicate(words, nodes, at, language)?
            }
            _ => {
                return Err(LanguageError::new(format!(
                    "{:?} is followed by nothing that can be said of the subject",
                    words[copula].form
                )));
            }
        };
        nodes[predicate].head = None;
        nodes[predicate].relation = "root".parse().expect("a relation");
        if let Some(subject) = subject {
            self.attach(nodes, subject, predicate, UniversalRelation::Nsubj);
        }
        let aux_relation = if (!self.profile.predicate.needs_a_verb()
            || matches!(language.as_str().split('-').next(), Some("id" | "ms")))
            && is_non_copula_aux(&words[copula])
        {
            UniversalRelation::Aux
        } else {
            UniversalRelation::Cop
        };
        self.attach(nodes, copula, predicate, aux_relation);
        if let Some(cnd_idx) = post_copula_cnd {
            self.attach(nodes, cnd_idx, predicate, UniversalRelation::Aux);
        }
        for modifier in post_copula_modifiers {
            self.attach(nodes, modifier, predicate, UniversalRelation::Advmod);
        }
        // Post-predicate negation particle in SubjectFirst copular languages
        // (e.g. Sango `Da ayeke kota pepe.`).
        if words.get(*at).is_some_and(|w| {
            w.upos == UPos::Part
                && w.features.iter().any(|f| {
                    f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
                })
        }) {
            self.attach(nodes, *at, predicate, UniversalRelation::Advmod);
            *at += 1;
        }
        Ok(predicate)
    }

    /// Parses an optional infinitival `Xcomp` complement after a predicative
    /// adjective (`ready`/`happy`): English `to read ...`, Russian/Esperanto
    /// bare infinitive (`читать ...`, `legi ...`), French `à`/`de` + infinitive,
    /// Spanish `para`/`de` + infinitive, and German `... zu lesen`.
    fn parse_adjective_xcomp(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        adjective: usize,
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        if (!is_xcomp_inf_adj(&words[adjective]) && !is_marked_xcomp_verb(&words[adjective]))
            || *at >= words.len()
        {
            return Ok(());
        }
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        let adj_concept = words[adjective]
            .concept
            .as_ref()
            .map(|c| c.as_str())
            .unwrap_or("");
        if lang_base == "en" {
            if !words.get(*at).is_some_and(is_inf_to_part) {
                return Ok(());
            }
            let to_idx = *at;
            *at += 1;
            match words.get(*at).map(|w| w.upos) {
                Some(UPos::Verb) => {
                    let xcomp = self.verbal(words, nodes, at, None, language)?;
                    self.require_infinitive_form(words, nodes, xcomp)?;
                    self.attach(nodes, to_idx, xcomp, UniversalRelation::Mark);
                    self.attach(nodes, xcomp, adjective, UniversalRelation::Xcomp);
                }
                Some(UPos::Aux)
                    if words[*at].concept.as_ref() == Some(&uast_core::ConceptId::COPULA) =>
                {
                    let cop_idx = *at;
                    self.require_infinitive_form(words, nodes, cop_idx)?;
                    let xcomp = self.copular(words, nodes, at, None, language)?;
                    self.attach(nodes, to_idx, xcomp, UniversalRelation::Mark);
                    self.attach(nodes, xcomp, adjective, UniversalRelation::Xcomp);
                }
                _ => {
                    return Err(LanguageError::new(
                        "expected an infinitive verb or copula after `to`",
                    ));
                }
            }
            return Ok(());
        }
        if matches!(lang_base, "ru" | "eo") {
            if words.get(*at).is_some_and(|w| w.upos == UPos::Verb) {
                let xcomp = self.verbal(words, nodes, at, None, language)?;
                self.require_infinitive_form(words, nodes, xcomp)?;
                self.attach(nodes, xcomp, adjective, UniversalRelation::Xcomp);
            }
            return Ok(());
        }
        if matches!(lang_base, "fr" | "es") {
            let expected_marker = match (lang_base, adj_concept) {
                ("fr", "uast:ready" | "uast:begin" | "uast:learn") => "à",
                (
                    "fr",
                    "uast:happy" | "uast:try" | "uast:decide" | "uast:forget" | "uast:promise"
                    | "uast:plan",
                ) => "de",
                ("es", "uast:ready") => "para",
                ("es", "uast:begin" | "uast:learn") => "a",
                ("es", "uast:happy") => "de",
                _ => return Ok(()),
            };
            if words.get(*at).is_some_and(|w| {
                w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case(expected_marker)
            }) && words.get(*at + 1).is_some_and(|w| w.upos == UPos::Verb)
            {
                let mark_idx = *at;
                *at += 1;
                let xcomp = self.verbal(words, nodes, at, None, language)?;
                self.require_infinitive_form(words, nodes, xcomp)?;
                self.attach(nodes, mark_idx, xcomp, UniversalRelation::Mark);
                self.attach(nodes, xcomp, adjective, UniversalRelation::Xcomp);
            }
            return Ok(());
        }
        if lang_base == "de" {
            // German extraposed `zu`-infinitive: `[complements...] zu <InfVerb|sein>`
            // (e.g. `Das Kind ist bereit, das Buch zu lesen.`, `Das Kind ist
            // bereit, das Buch dem Kind zu geben.`, `Das Kind ist froh, groß zu sein.`).
            // Stop the lookahead at clause boundaries (`Cconj`/`Sconj` or a
            // finite verb) so a later coordinated clause's `zu`-infinitive is
            // never stolen by an earlier standalone adjective.
            let mut has_zu_inf = false;
            for j in *at..words.len() {
                if matches!(words[j].upos, UPos::Cconj | UPos::Sconj) {
                    break;
                }
                if words[j].upos == UPos::Verb
                    && !words[j].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.contains(&uast_core::FeatureValue::INF)
                    })
                {
                    break;
                }
                if is_inf_to_part(&words[j])
                    && words.get(j + 1).is_some_and(|v| {
                        v.upos == UPos::Verb
                            || (v.upos == UPos::Aux
                                && v.concept.as_ref() == Some(&uast_core::ConceptId::COPULA))
                    })
                {
                    has_zu_inf = true;
                    break;
                }
            }
            if !has_zu_inf {
                return Ok(());
            }
            let mut pre_obls: Vec<usize> = Vec::new();
            let mut pre_advs: Vec<usize> = Vec::new();
            let mut pre_nps: Vec<usize> = Vec::new();
            let mut pre_pred_adj: Option<usize> = None;
            while *at < words.len() && !is_inf_to_part(&words[*at]) {
                match words[*at].upos {
                    UPos::Adp => {
                        let obl =
                            self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                        pre_obls.push(obl);
                    }
                    UPos::Part | UPos::Adv => {
                        pre_advs.push(*at);
                        *at += 1;
                    }
                    UPos::Adj
                        if pre_pred_adj.is_none()
                            && words.get(*at + 1).is_some_and(is_inf_to_part) =>
                    {
                        pre_pred_adj = Some(*at);
                        *at += 1;
                    }
                    _ if self.starts_noun_phrase(words, *at) => {
                        let np = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                        pre_nps.push(np);
                    }
                    _ => break,
                }
            }
            if !words.get(*at).is_some_and(is_inf_to_part) {
                return Err(LanguageError::new(
                    "expected German infinitive particle `zu` in extraposed infinitive clause",
                ));
            }
            let zu_idx = *at;
            *at += 1;
            // A nominal or locative predicate (`ein Kind zu sein`, `im Haus zu
            // sein`) takes the copula the way an adjective does.
            if pre_pred_adj.is_none()
                && words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Aux && w.concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                })
            {
                pre_pred_adj = pre_nps.pop().or_else(|| pre_obls.pop());
            }
            if let Some(pred_adj) = pre_pred_adj
                && words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Aux && w.concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                })
            {
                let cop_idx = *at;
                *at += 1;
                self.require_infinitive_form(words, nodes, cop_idx)?;
                self.attach(nodes, cop_idx, pred_adj, UniversalRelation::Cop);
                self.attach(nodes, zu_idx, pred_adj, UniversalRelation::Mark);
                for adv in pre_advs {
                    self.attach(nodes, adv, pred_adj, UniversalRelation::Advmod);
                }
                for obl in pre_obls {
                    self.attach(nodes, obl, pred_adj, UniversalRelation::Obl);
                }
                self.attach(nodes, pred_adj, adjective, UniversalRelation::Xcomp);
                return Ok(());
            }
            if !words.get(*at).is_some_and(|w| w.upos == UPos::Verb) {
                return Err(LanguageError::new(
                    "expected an infinitive verb after German `zu`",
                ));
            }
            let inf_verb = *at;
            *at += 1;
            self.require_infinitive_form(words, nodes, inf_verb)?;
            self.attach(nodes, zu_idx, inf_verb, UniversalRelation::Mark);
            for adv in pre_advs {
                self.attach(nodes, adv, inf_verb, UniversalRelation::Advmod);
            }
            for obl in pre_obls {
                self.attach(nodes, obl, inf_verb, UniversalRelation::Obl);
            }
            if pre_nps.len() == 2 && is_ditransitive_verb(&words[inf_verb]) {
                let first_not_dat =
                    self.nominal_case(words, nodes, pre_nps[0], UniversalRelation::Iobj, language)?
                        == Some(false);
                let second_not_dat =
                    self.nominal_case(words, nodes, pre_nps[1], UniversalRelation::Iobj, language)?
                        == Some(false);
                if first_not_dat && !second_not_dat {
                    self.attach(nodes, pre_nps[1], inf_verb, UniversalRelation::Iobj);
                    self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Obj);
                } else {
                    self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Iobj);
                    self.attach(nodes, pre_nps[1], inf_verb, UniversalRelation::Obj);
                }
            } else if pre_nps.len() == 1 {
                self.attach(nodes, pre_nps[0], inf_verb, UniversalRelation::Obj);
            } else if !pre_nps.is_empty() {
                return Err(LanguageError::new(
                    "too many noun phrases before German `zu`-infinitive",
                ));
            }
            self.attach(nodes, inf_verb, adjective, UniversalRelation::Xcomp);
        }
        Ok(())
    }

    /// A verb, its subject and its complements: an object, a prepositional
    /// phrase, or a clause it reports.
    fn verbal(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        subject: Option<usize>,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        let verb = *at;
        *at += 1;
        nodes[verb].head = None;
        nodes[verb].relation = "root".parse().expect("a relation");
        if let Some(subject) = subject {
            self.attach(nodes, subject, verb, UniversalRelation::Nsubj);
        }
        // Post-verbal conditional particle (Russian `Собака видела бы дом.`,
        // `Собака не видела бы дом.`): requires a past-tense verb.
        if words.get(*at).is_some_and(is_cnd_part) {
            let verb_is_past = words[verb].features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
            });
            if !verb_is_past {
                return Err(LanguageError::new(format!(
                    "conditional particle {:?} requires a past-tense verb, not {:?}",
                    words[*at].form, words[verb].form
                )));
            }
            let cnd = *at;
            *at += 1;
            self.attach(nodes, cnd, verb, UniversalRelation::Aux);
        }
        // A verb-initial clause has no subject before the verb, so the one it
        // finds after it fills this slot and the phrase after that is the
        // object; every other shape starts with the object slot empty too.
        let mut subject = subject;
        let mut indirect_object = None;
        let mut object = None;
        let mut cause_theme: Option<usize> = None;
        let mut pending_pred_adj: Option<usize> = None;
        let is_copula_aux_word = |w: &Word| {
            w.upos == UPos::Aux
                && w.concept.as_ref().is_some_and(|c| {
                    *c == uast_core::ConceptId::COPULA || c.as_str() == "uast:loc_copula"
                })
        };
        let is_neg_word = |w: &Word| {
            matches!(w.upos, UPos::Part | UPos::Adv)
                && w.features.iter().any(|f| {
                    f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
                })
        };
        loop {
            // Negated infinitival `Xcomp` complement after a non-V2 control
            // verb (`Собака хочет не видеть дом.`, `The dog wants not to see
            // the house.`, `Le chien veut ne pas voir la maison.`, `El perro
            // quiere no ver la casa.`, `La hundo volas ne vidi la domon.`).
            // In French, bipartite `ne ... pas` on the matrix verb leaves
            // postverbal `pas` (without `Clitic=Yes`) on the matrix verb while
            // `ne [pas]` before the infinitive attaches to the complement.
            if is_xcomp_inf_verb(&words[verb])
                && !self.profile.order.verb_second
                && object.is_none()
                && words.get(*at).is_some_and(is_neg_word)
            {
                let lang_base = language.as_str().split('-').next().unwrap_or("");
                let starts_comp_neg = lang_base != "fr"
                    || words[*at]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::CLITIC);
                if starts_comp_neg {
                    let mut neg_end = *at + 1;
                    if lang_base == "fr"
                        && words.get(neg_end).is_some_and(|w| {
                            is_neg_word(w)
                                && !w.features.iter().any(|f| f.name == FeatureName::CLITIC)
                        })
                    {
                        neg_end += 1;
                    }
                    let mut probe = neg_end;
                    if lang_base == "en"
                        && words.get(probe).is_some_and(is_inf_to_part)
                        && words
                            .get(probe + 1)
                            .is_some_and(|w| w.upos == UPos::Verb || is_copula_aux_word(w))
                    {
                        let neg_indices: Vec<usize> = (*at..neg_end).collect();
                        *at = neg_end;
                        let to_idx = *at;
                        *at += 1;
                        let xcomp = if words[*at].upos == UPos::Verb {
                            let x = self.verbal(words, nodes, at, None, language)?;
                            self.require_infinitive_form(words, nodes, x)?;
                            x
                        } else {
                            let cop_idx = *at;
                            self.require_infinitive_form(words, nodes, cop_idx)?;
                            self.copular(words, nodes, at, None, language)?
                        };
                        for neg_idx in neg_indices {
                            self.attach(nodes, neg_idx, xcomp, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, to_idx, xcomp, UniversalRelation::Mark);
                        self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                        object = Some(xcomp);
                        continue;
                    } else if lang_base != "en" {
                        let clitic_start = probe;
                        while words
                            .get(probe)
                            .is_some_and(|w| self.clitic_inflection(w).is_some())
                        {
                            probe += 1;
                        }
                        if words.get(probe).is_some_and(|w| w.upos == UPos::Verb) {
                            let neg_indices: Vec<usize> = (*at..neg_end).collect();
                            *at = clitic_start;
                            let mut clitic_run: Vec<(usize, Vec<Feature>)> = Vec::new();
                            while *at < probe {
                                if let Some(clitic_feats) = self.clitic_inflection(&words[*at]) {
                                    clitic_run.push((*at, clitic_feats));
                                }
                                *at += 1;
                            }
                            let xcomp = self.verbal(words, nodes, at, None, language)?;
                            self.require_infinitive_form(words, nodes, xcomp)?;
                            for (position, (clitic, clitic_feats)) in clitic_run.iter().enumerate()
                            {
                                nodes[*clitic].features = clitic_feats.clone();
                                let relation = if clitic_run.len() > 1 && position == 0 {
                                    UniversalRelation::Iobj
                                } else {
                                    UniversalRelation::Obj
                                };
                                self.attach(nodes, *clitic, xcomp, relation);
                            }
                            for neg_idx in neg_indices {
                                self.attach(nodes, neg_idx, xcomp, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                            object = Some(xcomp);
                            continue;
                        } else if clitic_start == probe
                            && words.get(probe).is_some_and(is_copula_aux_word)
                        {
                            let neg_indices: Vec<usize> = (*at..neg_end).collect();
                            *at = probe;
                            let cop_idx = *at;
                            self.require_infinitive_form(words, nodes, cop_idx)?;
                            let xcomp = self.copular(words, nodes, at, None, language)?;
                            for neg_idx in neg_indices {
                                self.attach(nodes, neg_idx, xcomp, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                            object = Some(xcomp);
                            continue;
                        }
                    }
                }
            }
            // Russian Wackernagel `ли` indirect polar question (`Ребёнок
            // спрашивает, видит ли собака дом.`, `Ребёнок спрашивает, большой ли
            // дом.`, `Ребёнок спрашивает, был ли дом большой.`, `Ребёнок
            // спрашивает, не видит ли собака дом.`).
            if language.as_str().split('-').next() == Some("ru") && object.is_none() {
                let is_ru_li = |w: &Word| {
                    w.upos == UPos::Sconj
                        && w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:whether")
                };
                let neg_then_li = words.get(*at).is_some_and(is_neg_word)
                    && words.get(*at + 2).is_some_and(is_ru_li);
                let direct_li = words.get(*at + 1).is_some_and(is_ru_li);
                if neg_then_li || direct_li {
                    let saved_at = *at;
                    let saved_nodes = nodes.to_vec();
                    let neg_opt = if neg_then_li {
                        let n = *at;
                        *at += 1;
                        Some(n)
                    } else {
                        None
                    };
                    let parsed_ccomp: Result<usize, LanguageError> = match words
                        .get(*at)
                        .map(|w| w.upos)
                    {
                        Some(UPos::Verb) => {
                            let sub_verb = *at;
                            let li_idx = *at + 1;
                            *at += 2;
                            nodes[sub_verb].head = None;
                            nodes[sub_verb].relation = "root".parse().expect("a relation");
                            if let Some(neg) = neg_opt {
                                self.attach(nodes, neg, sub_verb, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, li_idx, sub_verb, UniversalRelation::Mark);
                            let mut sub_nps: Vec<usize> = Vec::new();
                            while *at < words.len() {
                                if words[*at].upos == UPos::Adp {
                                    let obl = self.adpositional_phrase_after_predicate(
                                        words, nodes, at, language,
                                    )?;
                                    self.attach(nodes, obl, sub_verb, UniversalRelation::Obl);
                                } else if words[*at].upos == UPos::Adv {
                                    let adv = *at;
                                    *at += 1;
                                    self.attach(nodes, adv, sub_verb, UniversalRelation::Advmod);
                                } else if sub_nps.len() < 2 && self.starts_noun_phrase(words, *at) {
                                    let np = self
                                        .noun_phrase_after_predicate(words, nodes, at, language)?;
                                    sub_nps.push(np);
                                } else {
                                    break;
                                }
                            }
                            match sub_nps.as_slice() {
                                [np1] => {
                                    self.attach(nodes, *np1, sub_verb, UniversalRelation::Nsubj);
                                }
                                [np1, np2] => {
                                    let np1_cannot_be_subj = self.nominal_case(
                                        words,
                                        nodes,
                                        *np1,
                                        UniversalRelation::Nsubj,
                                        language,
                                    )? == Some(false);
                                    let np2_can_be_subj = self.nominal_case(
                                        words,
                                        nodes,
                                        *np2,
                                        UniversalRelation::Nsubj,
                                        language,
                                    )? != Some(false);
                                    if np1_cannot_be_subj && np2_can_be_subj {
                                        self.attach(
                                            nodes,
                                            *np2,
                                            sub_verb,
                                            UniversalRelation::Nsubj,
                                        );
                                        self.attach(nodes, *np1, sub_verb, UniversalRelation::Obj);
                                    } else {
                                        self.attach(
                                            nodes,
                                            *np1,
                                            sub_verb,
                                            UniversalRelation::Nsubj,
                                        );
                                        self.attach(nodes, *np2, sub_verb, UniversalRelation::Obj);
                                    }
                                }
                                _ => {}
                            }
                            Ok(sub_verb)
                        }
                        Some(UPos::Adj) => {
                            let sub_adj = *at;
                            let li_idx = *at + 1;
                            *at += 2;
                            let sub_subj = self.noun_phrase(words, nodes, at, language)?;
                            nodes[sub_adj].head = None;
                            nodes[sub_adj].relation = "root".parse().expect("a relation");
                            if let Some(neg) = neg_opt {
                                self.attach(nodes, neg, sub_adj, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, li_idx, sub_adj, UniversalRelation::Mark);
                            self.attach(nodes, sub_subj, sub_adj, UniversalRelation::Nsubj);
                            while *at < words.len() && words[*at].upos == UPos::Adv {
                                let adv = *at;
                                *at += 1;
                                self.attach(nodes, adv, sub_adj, UniversalRelation::Advmod);
                            }
                            Ok(sub_adj)
                        }
                        Some(UPos::Aux) if is_copula_aux_word(&words[*at]) => {
                            let sub_cop = *at;
                            let li_idx = *at + 1;
                            *at += 2;
                            let sub_subj = self.noun_phrase(words, nodes, at, language)?;
                            let pred = if words.get(*at).is_some_and(|w| w.upos == UPos::Adj) {
                                let a = *at;
                                *at += 1;
                                a
                            } else if words.get(*at).is_some_and(|w| w.upos == UPos::Adp) {
                                self.adpositional_phrase_after_predicate(
                                    words, nodes, at, language,
                                )?
                            } else {
                                return Err(LanguageError::new(
                                    "expected a predicate after Russian `был ли` subject",
                                ));
                            };
                            nodes[pred].head = None;
                            nodes[pred].relation = "root".parse().expect("a relation");
                            if let Some(neg) = neg_opt {
                                self.attach(nodes, neg, pred, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, sub_cop, pred, UniversalRelation::Cop);
                            self.attach(nodes, li_idx, pred, UniversalRelation::Mark);
                            self.attach(nodes, sub_subj, pred, UniversalRelation::Nsubj);
                            while *at < words.len() && words[*at].upos == UPos::Adv {
                                let adv = *at;
                                *at += 1;
                                self.attach(nodes, adv, pred, UniversalRelation::Advmod);
                            }
                            Ok(pred)
                        }
                        Some(UPos::Aux) => {
                            let sub_aux = *at;
                            let li_idx = *at + 1;
                            *at += 2;
                            let sub_subj = self.noun_phrase(words, nodes, at, language)?;
                            if !words.get(*at).is_some_and(|w| w.upos == UPos::Verb) {
                                return Err(LanguageError::new(
                                    "expected an infinitive verb after Russian modal `ли` subject",
                                ));
                            }
                            let sub_verb = *at;
                            *at += 1;
                            nodes[sub_verb].head = None;
                            nodes[sub_verb].relation = "root".parse().expect("a relation");
                            self.license_aux_complement(words, nodes, sub_aux, sub_verb, language)?;
                            if let Some(neg) = neg_opt {
                                self.attach(nodes, neg, sub_verb, UniversalRelation::Advmod);
                            }
                            self.attach(nodes, sub_aux, sub_verb, UniversalRelation::Aux);
                            self.attach(nodes, li_idx, sub_verb, UniversalRelation::Mark);
                            self.attach(nodes, sub_subj, sub_verb, UniversalRelation::Nsubj);
                            let mut sub_obj = None;
                            while *at < words.len() {
                                if words[*at].upos == UPos::Adp {
                                    let obl = self.adpositional_phrase_after_predicate(
                                        words, nodes, at, language,
                                    )?;
                                    self.attach(nodes, obl, sub_verb, UniversalRelation::Obl);
                                } else if words[*at].upos == UPos::Adv {
                                    let adv = *at;
                                    *at += 1;
                                    self.attach(nodes, adv, sub_verb, UniversalRelation::Advmod);
                                } else if sub_obj.is_none() && self.starts_noun_phrase(words, *at) {
                                    let np = self
                                        .noun_phrase_after_predicate(words, nodes, at, language)?;
                                    self.attach(nodes, np, sub_verb, UniversalRelation::Obj);
                                    sub_obj = Some(np);
                                } else {
                                    break;
                                }
                            }
                            Ok(sub_verb)
                        }
                        _ => Err(LanguageError::new("unexpected Russian `ли` focus")),
                    };
                    if let Ok(reported) = parsed_ccomp {
                        self.predicate_agreement(words, nodes, reported, language)?;
                        self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                        object = Some(reported);
                        continue;
                    }
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                }
            }
            // Indirect `wh`-complement clauses (`The child knows who sees the
            // house.`, `The child knows what the dog sees.`, `Das Kind weiß,
            // wer das Haus sieht.`, `Das Kind weiß, was der Hund sieht.`,
            // `Ребёнок знает, кто видит дом.`, `El niño sabe a quién ve el
            // perro.`, `La infano scias kion la hundo vidas.`).
            if object.is_none() {
                let is_wh_opener_tok = |w: &Word| {
                    matches!(w.upos, UPos::Pron | UPos::Adv)
                        && w.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Int")
                        })
                };
                let es_a_wh_ccomp = language.as_str().split('-').next() == Some("es")
                    && words
                        .get(*at)
                        .is_some_and(|w| w.upos == UPos::Adp && w.lemma.eq_ignore_ascii_case("a"))
                    && words.get(*at + 1).is_some_and(is_wh_opener_tok)
                    && *at + 2 < words.len();
                let fr_ce_wh_ccomp = language.as_str().split('-').next() == Some("fr")
                    && words.get(*at).is_some_and(|w| {
                        w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:ce_expl")
                    })
                    && words.get(*at + 1).is_some_and(is_wh_opener_tok)
                    && *at + 2 < words.len();
                let is_fr_bare_what = language.as_str().split('-').next() == Some("fr")
                    && words
                        .get(*at)
                        .and_then(|w| w.concept.as_ref())
                        .is_some_and(|c| c.as_str() == "uast:what");
                let is_ccomp_taking_verb = words[verb].concept.as_ref().is_some_and(|c| {
                    matches!(
                        c.as_str(),
                        "uast:know"
                            | "uast:ask"
                            | "uast:think"
                            | "uast:say"
                            | "uast:tell"
                            | "uast:see"
                            | "uast:hear"
                    )
                });
                let is_wh_adv_on_non_ccomp_verb =
                    words.get(*at).is_some_and(|w| w.upos == UPos::Adv) && !is_ccomp_taking_verb;
                let bare_wh_ccomp = !es_a_wh_ccomp
                    && !fr_ce_wh_ccomp
                    && !is_fr_bare_what
                    && !is_wh_adv_on_non_ccomp_verb
                    && words.get(*at).is_some_and(is_wh_opener_tok)
                    && *at + 1 < words.len();
                if es_a_wh_ccomp || fr_ce_wh_ccomp || bare_wh_ccomp {
                    let saved_at = *at;
                    let saved_nodes = nodes.to_vec();
                    let fr_ce_pair = if fr_ce_wh_ccomp {
                        let ce_idx = *at;
                        let wh_idx = *at + 1;
                        *at += 1;
                        Some((ce_idx, wh_idx))
                    } else {
                        None
                    };
                    let parsed = if self.profile.order.verb_second {
                        self.v2_subordinate_clause(words, nodes, at, language)
                    } else {
                        self.clause(words, nodes, at, true, language)
                    };
                    if let Ok(reported) = parsed
                        && (nodes[reported].upos == UPos::Verb
                            || nodes.iter().any(|dep| {
                                dep.head == Some(reported)
                                    && matches!(
                                        dep.relation.relation,
                                        UniversalRelation::Cop | UniversalRelation::Nsubj
                                    )
                            }))
                    {
                        if let Some((ce_idx, wh_idx)) = fr_ce_pair {
                            self.attach(nodes, ce_idx, wh_idx, UniversalRelation::Expl);
                        }
                        // Embedded indirect `wh`-clauses are declarative
                        // complements (`Ccomp`), not matrix questions, so
                        // strip clause-level `Mood=Int` before agreement.
                        for feature in &mut nodes[reported].features {
                            if feature.name == FeatureName::MOOD {
                                feature.values.retain(|v| v.as_str() != "Int");
                            }
                        }
                        nodes[reported].features.retain(|f| !f.values.is_empty());
                        if self
                            .predicate_agreement(words, nodes, reported, language)
                            .is_ok()
                        {
                            self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                            object = Some(reported);
                            continue;
                        }
                    }
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                }
            }
            // Subject-control phasal/conative verbs (`begin`/`try`/`decide`)
            // taking an extraposed German `zu`-infinitive (`Das Kind beginnt,
            // das Buch zu lesen.`) or French/Spanish prepositional infinitive
            // (`L'enfant commence à lire le livre.`, `L'enfant essaie de lire
            // le livre.`, `El niño empieza a leer el libro.`).
            if object.is_none()
                && is_marked_xcomp_verb(&words[verb])
                && matches!(
                    language.as_str().split('-').next(),
                    Some("de" | "fr" | "es")
                )
                && !words.get(*at).is_some_and(is_neg_word)
            {
                let before = *at;
                self.parse_adjective_xcomp(words, nodes, at, verb, language)?;
                if *at > before {
                    if let Some(xcomp_idx) = nodes.iter().position(|n| {
                        n.head == Some(verb) && n.relation.relation == UniversalRelation::Xcomp
                    }) {
                        object = Some(xcomp_idx);
                    }
                    continue;
                }
            }
            match words.get(*at).map(|word| word.upos) {
                Some(UPos::Adp) => {
                    let adp_idx = *at;
                    let phrase =
                        self.adpositional_phrase_after_predicate(words, nodes, at, language)?;
                    // Spanish personal `a` before a human direct object
                    // (`ver al hombre`, `ver a la niña`) and Hebrew definite
                    // object marker `את` (`ראה את הבית`) mark `Obj`, not `Obl`.
                    let is_spanish_personal_a = language.as_str().split('-').next() == Some("es")
                        && object.is_none()
                        && self.valency_of(&words[verb], language) == Some(true)
                        && words[adp_idx].lemma.eq_ignore_ascii_case("a")
                        && !(is_ditransitive_verb(&words[verb])
                            && self.starts_noun_phrase(words, *at))
                        && words[phrase].features.iter().any(|f| {
                            f.name.as_str() == "Animacy"
                                && f.values.iter().any(|v| v.as_str() == "Hum")
                        });
                    let phrase_is_definite = nodes[phrase].upos == UPos::Propn
                        || nodes[phrase].features.iter().any(|f| {
                            f.name == FeatureName::DEFINITE
                                && f.values.iter().any(|v| v.as_str() == "Def")
                        })
                        || nodes.iter().any(|dep| {
                            dep.head == Some(phrase)
                                && dep.relation.relation == UniversalRelation::Det
                                && (dep.concept.as_ref()
                                    == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                                    || dep.features.iter().any(|f| {
                                        (f.name == FeatureName::DEFINITE
                                            && f.values.iter().any(|v| v.as_str() == "Def"))
                                            || f.name == FeatureName::POSS
                                    }))
                        });
                    let is_hebrew_et = language.as_str().split('-').next() == Some("he")
                        && object.is_none()
                        && self.valency_of(&words[verb], language) == Some(true)
                        && words[adp_idx].lemma == "את"
                        && phrase_is_definite;
                    if is_spanish_personal_a {
                        nodes[adp_idx].concept =
                            Some("uast:personal_a".parse().expect("uast:personal_a"));
                        self.attach(nodes, phrase, verb, UniversalRelation::Obj);
                        object = Some(phrase);
                    } else if is_hebrew_et {
                        nodes[adp_idx].concept = Some(
                            "uast:direct_object_marker"
                                .parse()
                                .expect("uast:direct_object_marker"),
                        );
                        self.attach(nodes, phrase, verb, UniversalRelation::Obj);
                        object = Some(phrase);
                    } else {
                        self.attach(nodes, phrase, verb, UniversalRelation::Obl);
                    }
                }
                Some(UPos::Sconj) => {
                    // Adverbial subordinators (`because`, `when`, `if`, `after`, `without`,
                    // `although`, `while`, `whereas`) attach as `advcl` at clause level rather
                    // than as a verb's reported `ccomp` complement (`that`). Polar-question `if`
                    // ambiguity is checked after quote attachment in
                    // `reject_ambiguous_polar_if`.
                    if self.is_adverbial_sconj(&words[*at]) {
                        break;
                    }
                    let marker = *at;
                    *at += 1;
                    let reported = if self.profile.order.verb_second {
                        self.v2_subordinate_clause(words, nodes, at, language)?
                    } else {
                        self.clause(words, nodes, at, true, language)?
                    };
                    self.predicate_agreement(words, nodes, reported, language)?;
                    // When a complementizer (`Sconj`) is homographic with an
                    // interrogative pronoun (`PronType=Int`, e.g., Russian `что`
                    // = `"that"` vs `"what"`), and the embedded clause is an
                    // active strictly transitive verb with no object
                    // (`Ребёнок знает, что собака видит.`), reject the `Sconj`
                    // reading so `try_word_readings` takes the `PronType=Int`
                    // indirect `wh`-object reading instead.
                    let marker_lower = words[marker].form.to_lowercase();
                    let lang_base = language.as_str().split('-').next();
                    // French bare `que` is a direct-question interrogative only
                    // (indirect "what" requires `ce que`), so `L'enfant sait
                    // que le chien lit.` must stay declarative `Sconj`.
                    let marker_has_wh_reading = lang_base != Some("fr")
                        && self.catalog.lexicon.iter().any(|entry| {
                            entry.language.as_str().split('-').next() == lang_base
                                && entry.upos == Some(UPos::Pron)
                                && entry.inflections.iter().any(|inf| {
                                    inf.form.to_lowercase() == marker_lower
                                        && inf.features.iter().any(|f| {
                                            f.name == FeatureName::PRON_TYPE
                                                && f.values.iter().any(|v| v.as_str() == "Int")
                                        })
                                })
                        });
                    if marker_has_wh_reading
                        && nodes[reported].upos == UPos::Verb
                        && self.valency_of(&words[reported], language) == Some(true)
                        && !nodes[reported].features.iter().any(|f| {
                            f.name == FeatureName::VOICE
                                && f.values.iter().any(|v| v.as_str() == "Pass")
                        })
                        && !nodes.iter().any(|dep| {
                            dep.head == Some(reported)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Obj
                                        | UniversalRelation::Ccomp
                                        | UniversalRelation::Xcomp
                                )
                        })
                    {
                        return Err(LanguageError::new(
                            "complementizer homograph leaves transitive embedded verb without an object",
                        ));
                    }
                    self.attach(nodes, marker, reported, UniversalRelation::Mark);
                    self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                }
                Some(UPos::Pron)
                    if is_xcomp_inf_verb(&words[verb])
                        && !self.profile.order.verb_second
                        && object.is_none()
                        && language.as_str().split('-').next() != Some("en")
                        && self.clitic_inflection(&words[*at]).is_some()
                        && {
                            let mut probe = *at;
                            while probe < words.len()
                                && self.clitic_inflection(&words[probe]).is_some()
                            {
                                probe += 1;
                            }
                            words.get(probe).is_some_and(|next| next.upos == UPos::Verb)
                        } =>
                {
                    let mut run: Vec<(usize, Vec<Feature>)> = Vec::new();
                    while let Some(word) = words.get(*at) {
                        if let Some(clitic_feats) = self.clitic_inflection(word) {
                            run.push((*at, clitic_feats));
                            *at += 1;
                        } else {
                            break;
                        }
                    }
                    let xcomp = self.verbal(words, nodes, at, None, language)?;
                    self.require_infinitive_form(words, nodes, xcomp)?;
                    for (position, (clitic, clitic_feats)) in run.iter().enumerate() {
                        nodes[*clitic].features = clitic_feats.clone();
                        let relation = if run.len() > 1 && position == 0 {
                            UniversalRelation::Iobj
                        } else {
                            UniversalRelation::Obj
                        };
                        self.attach(nodes, *clitic, xcomp, relation);
                    }
                    self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                    object = Some(xcomp);
                }
                Some(UPos::Pron)
                    if words[*at]
                        .features
                        .iter()
                        .any(|feature| feature.name == FeatureName::CLITIC)
                        || (self.clitic_inflection(&words[*at]).is_some()
                            && nodes[verb].features.iter().any(|f| {
                                (f.name == FeatureName::VERB_FORM
                                    && f.values.iter().any(|v| matches!(v.as_str(), "Inf" | "Ger")))
                                    || (f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp"))
                            })) =>
                {
                    let mut run: Vec<(usize, Vec<Feature>)> = Vec::new();
                    while let Some(word) = words.get(*at) {
                        if let Some(clitic_feats) = self.clitic_inflection(word) {
                            run.push((*at, clitic_feats));
                            *at += 1;
                        } else {
                            break;
                        }
                    }
                    let lang_base = language.as_str().split('-').next().unwrap_or("");
                    let single_clitic_is_iobj = run.len() == 1
                        && indirect_object.is_none()
                        && is_ditransitive_verb(&words[verb])
                        && {
                            let mut look = *at;
                            while words.get(look).is_some_and(|w| w.upos == UPos::Adv) {
                                look += 1;
                            }
                            self.starts_noun_phrase(words, look)
                        };
                    for (position, (clitic, clitic_feats)) in run.iter().enumerate() {
                        nodes[*clitic].features = clitic_feats.clone();
                        // Spanish writes the dative first: "me lo da", "dámelo",
                        // "dárselo". A single clitic on a ditransitive verb
                        // followed by an explicit direct-object NP (`darme el
                        // libro`) fills `Iobj`.
                        let relation = if (run.len() > 1 && position == 0) || single_clitic_is_iobj
                        {
                            UniversalRelation::Iobj
                        } else {
                            UniversalRelation::Obj
                        };
                        // Spanish spurious `se` before a 3rd-person accusative
                        // clitic (`dárselo`) stands for non-reflexive dative
                        // `le`/`les` (unknown recipient gender/number), not
                        // reflexive `uast:self`.
                        if lang_base == "es"
                            && relation == UniversalRelation::Iobj
                            && run.len() > 1
                            && words[*clitic].form.eq_ignore_ascii_case("se")
                        {
                            nodes[*clitic].features.retain(|f| {
                                f.name != FeatureName::REFLEX && f.name != FeatureName::CASE
                            });
                            nodes[*clitic]
                                .features
                                .push("Case=Dat".parse().expect("Case=Dat"));
                            nodes[*clitic].concept = None;
                        } else if relation == UniversalRelation::Iobj {
                            nodes[*clitic]
                                .features
                                .retain(|f| f.name != FeatureName::CASE);
                            nodes[*clitic]
                                .features
                                .push("Case=Dat".parse().expect("Case=Dat"));
                        }
                        self.attach(nodes, *clitic, verb, relation);
                        if relation == UniversalRelation::Iobj {
                            indirect_object = Some(*clitic);
                        } else {
                            object = Some(*clitic);
                        }
                    }
                    // Postverbal enclitics on a subjectless finite verb (such as
                    // Spanish `Dámelo.`) license its imperative reading rather
                    // than the homographic 3sg indicative.
                    let is_nonfinite_verb = nodes[verb].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.iter().any(|v| matches!(v.as_str(), "Inf" | "Ger"))
                    });
                    if subject.is_none()
                        && !is_nonfinite_verb
                        && let Some(entry) = self.catalog.lexicon.get(words[verb].lexeme_index)
                        && let Some(imp_inf) =
                            entry.matching_inflections(&words[verb].form).find(|inf| {
                                inf.features.iter().any(|f| {
                                    f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp")
                                })
                            })
                    {
                        nodes[verb].features = imp_inf.features.clone();
                    }
                }
                // Sentence-final question particle (e.g. Chinese `吗`) closes
                // the clause at clause level as `discourse`, not as a verbal
                // `compound`.
                Some(UPos::Part)
                    if words[*at]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:q_particle")
                        || words[*at].features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Int")
                        }) =>
                {
                    break;
                }
                // Post-verbal negation particle (`pas` in French `ne voit pas`).
                Some(UPos::Part)
                    if words[*at]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY) =>
                {
                    self.attach(nodes, *at, verb, UniversalRelation::Advmod);
                    *at += 1;
                }
                // English infinitive marker `to` + infinitival `Xcomp`
                // (`The dog wants to see the house.`, `The dog wants to be big.`).
                Some(UPos::Part)
                    if is_inf_to_part(&words[*at])
                        && is_xcomp_inf_verb(&words[verb])
                        && object.is_none() =>
                {
                    let to_idx = *at;
                    *at += 1;
                    match words.get(*at).map(|w| w.upos) {
                        Some(UPos::Verb) => {
                            let xcomp = self.verbal(words, nodes, at, None, language)?;
                            self.require_infinitive_form(words, nodes, xcomp)?;
                            self.attach(nodes, to_idx, xcomp, UniversalRelation::Mark);
                            self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                            object = Some(xcomp);
                        }
                        Some(UPos::Aux)
                            if words[*at].concept.as_ref()
                                == Some(&uast_core::ConceptId::COPULA) =>
                        {
                            let cop_idx = *at;
                            self.require_infinitive_form(words, nodes, cop_idx)?;
                            let xcomp = self.copular(words, nodes, at, None, language)?;
                            self.attach(nodes, to_idx, xcomp, UniversalRelation::Mark);
                            self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                            object = Some(xcomp);
                        }
                        _ => {
                            return Err(LanguageError::new(
                                "expected an infinitive verb or copula after `to`",
                            ));
                        }
                    }
                }
                // Analytic causative + infinitival `Xcomp`:
                // - German V2 (`Der Mann lässt den Hund laufen.`,
                //   `Der Mann lässt das Kind das Buch lesen.`)
                // - English / Russian / Esperanto (`The man makes the dog run.`,
                //   `Человек заставляет ребёнка читать книгу.`,
                //   `La viro igas la infanon legi la libron.`)
                // - French / Spanish (`L'homme fait courir le chien.`,
                //   `L'homme fait lire le livre à l'enfant.`,
                //   `El hombre hace leer el libro al niño.`).
                Some(UPos::Verb) if self.has_lexicon_concept(&words[verb], "uast:cause") => {
                    let lang_base = language.as_str().split('-').next().unwrap_or("");
                    let cause_concept: uast_core::ConceptId =
                        "uast:cause".parse().expect("uast:cause");
                    if self.profile.order.verb_second {
                        let inf_verb = *at;
                        *at += 1;
                        self.require_infinitive_form(words, nodes, inf_verb)?;
                        if let Some(theme) = cause_theme.take() {
                            self.attach(nodes, theme, inf_verb, UniversalRelation::Obj);
                        }
                        for node in nodes.iter_mut() {
                            if node.head == Some(verb)
                                && matches!(
                                    node.relation.relation,
                                    UniversalRelation::Obl | UniversalRelation::Iobj
                                )
                            {
                                node.head = Some(inf_verb);
                            }
                        }
                        self.attach(nodes, inf_verb, verb, UniversalRelation::Xcomp);
                        nodes[verb].concept = Some(cause_concept);
                        break;
                    } else if matches!(lang_base, "fr" | "es") && object.is_none() {
                        let xcomp = self.verbal(words, nodes, at, None, language)?;
                        self.require_infinitive_form(words, nodes, xcomp)?;
                        self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                        nodes[verb].concept = Some(cause_concept);
                        // Hoist the causee from `xcomp` up onto `faire`/`hacer`:
                        // - Transitive `xcomp` (`lire le livre à l'enfant`): an
                        //   `Iobj` or `à`/`a`-marked `Obl` becomes `Iobj` of `verb`.
                        // - Intransitive `xcomp` (`courir le chien`): if `verbal`
                        //   attached a post-infinitive NP as `Obj` of `xcomp`,
                        //   hoist it to `Obj` of `verb`.
                        let xcomp_has_obj = nodes.iter().any(|n| {
                            n.head == Some(xcomp) && n.relation.relation == UniversalRelation::Obj
                        });
                        if xcomp_has_obj {
                            if let Some(causee_idx) = (0..nodes.len()).find(|&idx| {
                                nodes[idx].head == Some(xcomp)
                                    && (nodes[idx].relation.relation == UniversalRelation::Iobj
                                        || (nodes[idx].relation.relation == UniversalRelation::Obl
                                            && nodes.iter().any(|c| {
                                                c.head == Some(idx)
                                                    && c.relation.relation
                                                        == UniversalRelation::Case
                                                    && c.lemma.as_deref().is_some_and(|l| {
                                                        matches!(
                                                            l.to_lowercase().as_str(),
                                                            "à" | "a"
                                                        )
                                                    })
                                            })))
                            }) {
                                nodes[causee_idx].head = Some(verb);
                                nodes[causee_idx].relation = DependencyRelation {
                                    relation: UniversalRelation::Iobj,
                                    subtype: None,
                                };
                                indirect_object = Some(causee_idx);
                            } else if self.valency_of(&words[xcomp], language) == Some(false)
                                && let Some(causee_idx) = (0..nodes.len()).find(|&idx| {
                                    nodes[idx].head == Some(xcomp)
                                        && nodes[idx].relation.relation == UniversalRelation::Obj
                                })
                            {
                                nodes[causee_idx].head = Some(verb);
                                object = Some(causee_idx);
                            }
                        }
                    } else if object.is_some() {
                        let xcomp = self.verbal(words, nodes, at, None, language)?;
                        self.require_infinitive_form(words, nodes, xcomp)?;
                        self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                        nodes[verb].concept = Some(cause_concept);
                        break;
                    } else {
                        break;
                    }
                }
                // Bare infinitive `Xcomp` after a control verb:
                // - German V2 bracket (`Der Hund will das Haus sehen.`,
                //   `Der Hund will das Haus nicht sehen.`, `Will der Hund das Haus sehen?`)
                // - Russian/French/Spanish/Esperanto (`Собака хочет видеть дом.`,
                //   `Le chien veut voir la maison.`, `El perro quiere ver la casa.`,
                //   `La hundo volas vidi la domon.`).
                Some(UPos::Verb) if is_xcomp_inf_verb(&words[verb]) => {
                    if self.profile.order.verb_second {
                        let inf_verb = *at;
                        *at += 1;
                        self.require_infinitive_form(words, nodes, inf_verb)?;
                        if let Some(obj) = object.take() {
                            self.attach(nodes, obj, inf_verb, UniversalRelation::Obj);
                        }
                        if let Some(iobj) = indirect_object.take() {
                            self.attach(nodes, iobj, inf_verb, UniversalRelation::Iobj);
                        }
                        for node in nodes.iter_mut() {
                            if node.head == Some(verb)
                                && matches!(
                                    node.relation.relation,
                                    UniversalRelation::Obl | UniversalRelation::Iobj
                                )
                            {
                                node.head = Some(inf_verb);
                            }
                        }
                        self.attach(nodes, inf_verb, verb, UniversalRelation::Xcomp);
                        break;
                    } else if language.as_str().split('-').next() != Some("en") && object.is_none()
                    {
                        let xcomp = self.verbal(words, nodes, at, None, language)?;
                        self.require_infinitive_form(words, nodes, xcomp)?;
                        self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                        object = Some(xcomp);
                    } else {
                        break;
                    }
                }
                Some(UPos::Aux)
                    if is_xcomp_inf_verb(&words[verb])
                        && self.profile.order.verb_second
                        && is_copula_aux_word(&words[*at]) =>
                {
                    let cop_idx = *at;
                    *at += 1;
                    self.require_infinitive_form(words, nodes, cop_idx)?;
                    let obl_indices: Vec<usize> = nodes
                        .iter()
                        .enumerate()
                        .filter_map(|(i, node)| {
                            (node.head == Some(verb)
                                && node.relation.relation == UniversalRelation::Obl)
                                .then_some(i)
                        })
                        .collect();
                    if let Some(adj) = pending_pred_adj.take() {
                        if !obl_indices.is_empty() {
                            return Err(LanguageError::new(
                                "ambiguous attachment of oblique phrase between control verb and copular adjective predicate",
                            ));
                        }
                        self.attach(nodes, cop_idx, adj, UniversalRelation::Cop);
                        self.attach(nodes, adj, verb, UniversalRelation::Xcomp);
                        break;
                    } else if obl_indices.len() == 1 {
                        let obl_idx = obl_indices[0];
                        nodes[obl_idx].relation.relation = UniversalRelation::Xcomp;
                        self.attach(nodes, cop_idx, obl_idx, UniversalRelation::Cop);
                        break;
                    } else if obl_indices.len() > 1 {
                        return Err(LanguageError::new(
                            "ambiguous attachment of multiple oblique phrases before infinitive copula",
                        ));
                    } else {
                        return Err(LanguageError::new(format!(
                            "infinitive copula {:?} requires a predicate before it",
                            words[cop_idx].form
                        )));
                    }
                }
                Some(UPos::Aux)
                    if is_xcomp_inf_verb(&words[verb])
                        && object.is_none()
                        && language.as_str().split('-').next() != Some("en")
                        && !self.profile.order.verb_second
                        && is_copula_aux_word(&words[*at]) =>
                {
                    let cop_idx = *at;
                    self.require_infinitive_form(words, nodes, cop_idx)?;
                    let xcomp = self.copular(words, nodes, at, None, language)?;
                    self.attach(nodes, xcomp, verb, UniversalRelation::Xcomp);
                    object = Some(xcomp);
                }
                // A separable particle belongs to the verb that left it here:
                // "Der Hund steht auf."
                Some(UPos::Part) => {
                    self.attach(nodes, *at, verb, UniversalRelation::Compound);
                    *at += 1;
                }
                Some(UPos::Adj)
                    if object.is_none()
                        && pending_pred_adj.is_none()
                        && is_xcomp_inf_verb(&words[verb])
                        && self.profile.order.verb_second
                        && words.get(*at + 1).is_some_and(is_copula_aux_word) =>
                {
                    let adj = *at;
                    *at += 1;
                    pending_pred_adj = Some(adj);
                }
                Some(UPos::Adj)
                    if object.is_none()
                        && is_become_verb(&words[verb])
                        && !words
                            .get(*at + 1)
                            .is_some_and(|next| matches!(next.upos, UPos::Noun | UPos::Propn)) =>
                {
                    let adj = *at;
                    *at += 1;
                    self.attach(nodes, adj, verb, UniversalRelation::Xcomp);
                    object = Some(adj);
                }
                Some(
                    UPos::Det
                    | UPos::Noun
                    | UPos::Propn
                    | UPos::Pron
                    | UPos::Adj
                    | UPos::Num
                    | UPos::Adv,
                ) if (object.is_none() || indirect_object.is_none() || subject.is_none())
                    && (words[*at].upos != UPos::Adj
                        || words.get(*at + 1).is_some_and(|next| {
                            matches!(next.upos, UPos::Noun | UPos::Propn | UPos::Adj)
                        }))
                    && (words[*at].upos != UPos::Adv
                        || (self.starts_noun_phrase(words, *at)
                            && words.get(*at + 2).is_some_and(|after_adj| {
                                matches!(
                                    after_adj.upos,
                                    UPos::Noun | UPos::Propn | UPos::Adj | UPos::Num
                                )
                            }))) =>
                {
                    let start = *at;
                    let saved_nodes = if object.is_some() {
                        Some(nodes.to_vec())
                    } else {
                        None
                    };
                    let nominal = self.noun_phrase_after_predicate(words, nodes, at, language)?;
                    let verb_initial = self.profile.clause_order == ClauseOrder::VerbInitial;
                    let verb_object_subject = verb_initial && {
                        let obj_rank = self
                            .profile
                            .order
                            .rules
                            .iter()
                            .find(|r| {
                                r.relation == UniversalRelation::Obj
                                    && r.side == uast_core::Side::After
                                    && r.when.is_empty()
                                    && r.when_head.is_empty()
                            })
                            .map(|r| r.rank);
                        let subj_rank = self
                            .profile
                            .order
                            .rules
                            .iter()
                            .find(|r| {
                                r.relation == UniversalRelation::Nsubj
                                    && r.side == uast_core::Side::After
                                    && r.when.is_empty()
                                    && r.when_head.is_empty()
                            })
                            .map(|r| r.rank);
                        matches!((obj_rank, subj_rank), (Some(o), Some(s)) if o < s)
                    };
                    if object.is_some() {
                        if subject.is_none()
                            && (verb_object_subject
                                || (self.nominal_case(
                                    words,
                                    nodes,
                                    nominal,
                                    UniversalRelation::Nsubj,
                                    language,
                                )? == Some(true)
                                    && self.nominal_case(
                                        words,
                                        nodes,
                                        nominal,
                                        UniversalRelation::Obj,
                                        language,
                                    )? != Some(true)))
                        {
                            self.attach(nodes, nominal, verb, UniversalRelation::Nsubj);
                            subject = Some(nominal);
                            continue;
                        }
                        let has_iobj_case = self
                            .profile
                            .case
                            .iter()
                            .any(|(r, _)| *r == UniversalRelation::Iobj);
                        let is_dative = has_iobj_case
                            && self.nominal_case(
                                words,
                                nodes,
                                nominal,
                                UniversalRelation::Iobj,
                                language,
                            )? == Some(true)
                            && self.nominal_case(
                                words,
                                nodes,
                                nominal,
                                UniversalRelation::Obj,
                                language,
                            )? != Some(true);
                        if is_dative {
                            self.attach(nodes, nominal, verb, UniversalRelation::Iobj);
                            indirect_object = Some(nominal);
                            continue;
                        }
                        if self.has_lexicon_concept(&words[verb], "uast:cause")
                            && self.profile.order.verb_second
                            && cause_theme.is_none()
                        {
                            cause_theme = Some(nominal);
                            continue;
                        }
                        *at = start;
                        if let Some(saved) = saved_nodes {
                            nodes.clone_from_slice(&saved);
                        }
                        break;
                    }
                    // A noun phrase the verb did not expect may be its subject,
                    // standing after it because the clause opened with
                    // something else: "Heute sieht der Hund den Mann." The case
                    // says which it is; with no case to read, the subject is
                    // the first of them in a language that opens with the verb
                    // (Arabic *يقرأ الطفل الكتاب*) and the object comes first in
                    // one that does not, as in English and Spanish.
                    // A verb-initial language may drop its subject, and a lone
                    // phrase after the verb could then be either a subject that
                    // came after it or the object of the dropped subject.
                    // Position alone cannot tell them apart; what follows can,
                    // and so can the verb's valency:
                    //
                    // - with another phrase behind this one, this is the
                    //   subject and that one the object (*يقرأ الطفل الكتاب*,
                    //   "the child reads the book");
                    // - a transitive verb with nothing behind it takes this
                    //   phrase as the object it governs (*يقرأ الكتاب*, "he
                    //   reads the book").
                    //
                    // An intransitive verb, or one the lexicon does not
                    // describe, keeps the reading that the phrase is the
                    // subject, which is what a clause that opened with its verb
                    // looks like when its subject follows.
                    // `noun_phrase` advanced `*at` past this phrase; a noun
                    // phrase starting there is one more, which makes this one
                    // the subject. A phrase that starts is not read here, only
                    // its first word looked at.
                    let more_follows = self.starts_noun_phrase(words, *at);
                    let nom_check = self.nominal_case(
                        words,
                        nodes,
                        nominal,
                        UniversalRelation::Nsubj,
                        language,
                    )?;
                    let nominative = nom_check == Some(true);
                    let non_nominative = nom_check == Some(false);
                    let dropped_subject = verb_initial
                        && self.profile.null_subject.allows(&nodes[verb].features)
                        && !more_follows
                        && !nominative
                        && self.valency_of(&words[verb], language) == Some(true);
                    let verb_is_imperative = nodes[verb].features.iter().any(|f| {
                        f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Imp")
                    });
                    let verb_is_infinitive = nodes[verb].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)
                    });
                    if subject.is_none()
                        && !verb_is_imperative
                        && !verb_is_infinitive
                        && !dropped_subject
                        && !non_nominative
                        && !(verb_object_subject && object.is_none() && more_follows)
                        && (verb_initial || nominative)
                    {
                        self.attach(nodes, nominal, verb, UniversalRelation::Nsubj);
                        // A verb-initial clause takes its subject first and its
                        // object next, so the subject fills the slot rather than
                        // being the subject *instead of* an object.
                        subject = Some(nominal);
                    } else if is_become_verb(&words[verb]) {
                        self.attach(nodes, nominal, verb, UniversalRelation::Xcomp);
                        object = Some(nominal);
                    } else if more_follows
                        && indirect_object.is_none()
                        && !matches!(
                            language.as_str().split('-').next(),
                            Some("eo" | "fr" | "es")
                        )
                        && (is_ditransitive_verb(&words[verb])
                            || self.nominal_case(
                                words,
                                nodes,
                                nominal,
                                UniversalRelation::Iobj,
                                language,
                            )? == Some(true))
                        && self.nominal_case(
                            words,
                            nodes,
                            nominal,
                            UniversalRelation::Iobj,
                            language,
                        )? != Some(false)
                    {
                        self.attach(nodes, nominal, verb, UniversalRelation::Iobj);
                        indirect_object = Some(nominal);
                    } else if nodes[verb].features.iter().any(|f| {
                        f.name == FeatureName::VOICE
                            && f.values.iter().any(|v| v.as_str() == "Pass")
                    }) && nodes[nominal].features.iter().any(|f| {
                        f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Ins")
                    }) && !nodes[nominal].features.iter().any(|f| {
                        f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Acc")
                    }) {
                        self.attach(nodes, nominal, verb, UniversalRelation::Obl);
                    } else if nodes[verb].features.iter().any(|f| {
                        f.name == FeatureName::VOICE
                            && f.values.iter().any(|v| v.as_str() == "Pass")
                    }) && !is_ditransitive_verb(&words[verb])
                        && !self
                            .catalog
                            .lexicon
                            .get(words[verb].lexeme_index)
                            .is_some_and(|lex| {
                                lex.matching_inflections(&words[verb].form).any(|inf| {
                                    !inf.features.iter().any(|f| {
                                        f.name == FeatureName::VOICE
                                            && f.values.iter().any(|v| v.as_str() == "Pass")
                                    })
                                })
                            })
                    {
                        return Err(LanguageError::new(format!(
                            "passive verb {:?} cannot take direct object {:?}",
                            words[verb].form, words[nominal].form
                        )));
                    } else {
                        let verb_governs_dative_obj =
                            language.as_str().split('-').next().is_some_and(|base| {
                                crate::governs_dative_object(
                                    base,
                                    words[verb].concept.as_ref(),
                                    Some(words[verb].lemma.as_str()),
                                )
                            });
                        if self.profile.order.verb_second
                            && self.nominal_case(
                                words,
                                nodes,
                                nominal,
                                if verb_governs_dative_obj {
                                    UniversalRelation::Iobj
                                } else {
                                    UniversalRelation::Obj
                                },
                                language,
                            )? == Some(false)
                        {
                            return Err(LanguageError::new(format!(
                                "{:?} has no object-case reading, but the subject slot is already filled",
                                words[start].form
                            )));
                        }
                        self.attach(nodes, nominal, verb, UniversalRelation::Obj);
                        object = Some(nominal);
                    }
                }
                // Post-verbal adverbs and degree+manner adverbials (`slowly`,
                // `more quietly`, French `pas`). A negation adverb (`Polarity=Neg`)
                // attaches directly to the verb rather than folding onto a
                // following manner adverb.
                Some(UPos::Adv) => {
                    let first = *at;
                    *at += 1;
                    let first_is_neg = words[first].features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            || (f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Neg"))
                    });
                    if !first_is_neg && words.get(*at).is_some_and(|next| next.upos == UPos::Adv) {
                        let head_adv = *at;
                        *at += 1;
                        self.attach(nodes, first, head_adv, UniversalRelation::Advmod);
                        self.attach(nodes, head_adv, verb, UniversalRelation::Advmod);
                    } else {
                        self.attach(nodes, first, verb, UniversalRelation::Advmod);
                    }
                }
                _ => break,
            }
        }
        if let Some(adj) = pending_pred_adj {
            return Err(LanguageError::new(format!(
                "predicate adjective {:?} under control verb requires a following infinitive copula",
                words[adj].form
            )));
        }
        // Russian stimulus-first `нравиться` / `нужен` (`Книга нравится ребёнку.`,
        // `Книга нужна ребёнку.`, `Я нравлюсь ребёнку.`): normalize both surface
        // orders to the shared semantic tree (`Nsubj` = dative experiencer,
        // `Obj` = nominative stimulus).
        if language.as_str().split('-').next() == Some("ru")
            && (matches!(words[verb].lemma.as_str(), "нравиться" | "нужен")
                || words[verb]
                    .concept
                    .as_ref()
                    .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need")))
            && let (Some(subj), Some(obj)) = (subject, object)
            && self.nominal_case(words, nodes, subj, UniversalRelation::Iobj, language)?
                == Some(false)
            && self.nominal_case(words, nodes, obj, UniversalRelation::Iobj, language)?
                != Some(false)
        {
            nodes[subj].relation = DependencyRelation {
                relation: UniversalRelation::Obj,
                subtype: None,
            };
            nodes[obj].relation = DependencyRelation {
                relation: UniversalRelation::Nsubj,
                subtype: None,
            };
        }
        // Polysemous `make`/`faire`/`hacer` carries both `uast:make` and
        // `uast:cause`; when no causative `Xcomp` attached, resolve to lexical
        // `uast:make`.
        if nodes[verb].concept.is_none()
            && self.has_lexicon_concept(&words[verb], "uast:make")
            && self.has_lexicon_concept(&words[verb], "uast:cause")
        {
            nodes[verb].concept = Some("uast:make".parse().expect("uast:make"));
        }
        Ok(verb)
    }

    /// Parses a verb-second sentence bracket after a finite modal/auxiliary
    /// (`Der Hund kann den Mann [nicht] sehen.`, `Mit dem Mann kann der Hund
    /// das Haus sehen.`), where middle-field subjects (after a fronted
    /// constituent), objects, obliques, and negation precede the clause-final
    /// infinitive verb. Restores `at` and `nodes` and returns `Ok(None)` if no
    /// infinitive verb terminates the bracket (e.g. copular `Das Haus ist groß.`).
    #[allow(clippy::too_many_arguments)]
    fn v2_modal_bracket(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        aux: usize,
        mut subject: Option<usize>,
        post_aux_modifiers: &[usize],
        language: &LanguageTag,
    ) -> Result<Option<usize>, LanguageError> {
        let saved_at = *at;
        let saved_nodes = nodes.to_vec();
        let mut object = None;
        let mut pred_adj: Option<usize> = None;
        let mut obliques = Vec::new();
        let mut modifiers: Vec<usize> = post_aux_modifiers.to_vec();
        while let Some(word) = words.get(*at) {
            match word.upos {
                UPos::Verb => {
                    let verb = *at;
                    *at += 1;
                    nodes[verb].head = None;
                    nodes[verb].relation = "root".parse().expect("a relation");
                    if let Some(subj) = subject {
                        self.attach(nodes, subj, verb, UniversalRelation::Nsubj);
                    }
                    if let Some(obj) = object {
                        let obj_rel = if language.as_str().split('-').next().is_some_and(|base| {
                            crate::governs_dative_object(
                                base,
                                words[verb].concept.as_ref(),
                                Some(words[verb].lemma.as_str()),
                            )
                        }) {
                            UniversalRelation::Iobj
                        } else {
                            UniversalRelation::Obj
                        };
                        if self
                            .nominal_case(words, nodes, obj, obj_rel, language)
                            .ok()
                            .flatten()
                            == Some(false)
                        {
                            break;
                        }
                        self.attach(nodes, obj, verb, UniversalRelation::Obj);
                    }
                    for obl in obliques {
                        self.attach(nodes, obl, verb, UniversalRelation::Obl);
                    }
                    for modifier in modifiers {
                        self.attach(nodes, modifier, verb, UniversalRelation::Advmod);
                    }
                    self.license_aux_complement(words, nodes, aux, verb, language)?;
                    self.attach(nodes, aux, verb, UniversalRelation::Aux);
                    return Ok(Some(verb));
                }
                UPos::Aux
                    if is_non_copula_aux(&words[aux])
                        && word.concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
                        && (pred_adj.is_some() || (subject.is_some() && object.is_some())) =>
                {
                    if pred_adj.is_none()
                        && let Some(pred_nom) = object
                        && self
                            .nominal_case(
                                words,
                                nodes,
                                pred_nom,
                                UniversalRelation::Nsubj,
                                language,
                            )
                            .ok()
                            .flatten()
                            == Some(false)
                    {
                        break;
                    }
                    let cop = *at;
                    *at += 1;
                    let pred = pred_adj.or(object).expect("predicate present");
                    nodes[pred].head = None;
                    nodes[pred].relation = "root".parse().expect("a relation");
                    if let Some(subj) = subject {
                        self.attach(nodes, subj, pred, UniversalRelation::Nsubj);
                    }
                    for obl in obliques {
                        self.attach(nodes, obl, pred, UniversalRelation::Obl);
                    }
                    for modifier in modifiers {
                        self.attach(nodes, modifier, pred, UniversalRelation::Advmod);
                    }
                    self.license_aux_complement(words, nodes, aux, cop, language)?;
                    self.attach(nodes, cop, pred, UniversalRelation::Cop);
                    self.attach(nodes, aux, pred, UniversalRelation::Aux);
                    return Ok(Some(pred));
                }
                UPos::Adj
                    if pred_adj.is_none()
                        && !words.get(*at + 1).is_some_and(|next| {
                            matches!(next.upos, UPos::Noun | UPos::Propn | UPos::Adj)
                        }) =>
                {
                    pred_adj = Some(*at);
                    *at += 1;
                }
                UPos::Adp => {
                    if let Ok(obl) = self.adpositional_phrase(words, nodes, at, language) {
                        obliques.push(obl);
                    } else {
                        break;
                    }
                }
                UPos::Adv => {
                    modifiers.push(*at);
                    *at += 1;
                }
                UPos::Part
                    if word
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY) =>
                {
                    modifiers.push(*at);
                    *at += 1;
                }
                _ if (subject.is_none() || object.is_none())
                    && self.starts_noun_phrase(words, *at) =>
                {
                    let Ok(nominal) =
                        self.noun_phrase_inner(words, nodes, at, language, true, false)
                    else {
                        break;
                    };
                    let nominative = self
                        .nominal_case(words, nodes, nominal, UniversalRelation::Nsubj, language)
                        .ok()
                        .flatten()
                        == Some(true);
                    if subject.is_none() && nominative {
                        subject = Some(nominal);
                    } else if object.is_none() {
                        object = Some(nominal);
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        *at = saved_at;
        nodes.clone_from_slice(&saved_nodes);
        Ok(None)
    }

    /// Ensures that `words[target]` has an infinitive (`VerbForm=Inf`) reading
    /// in the catalog and narrows `nodes[target].features` to that reading.
    fn require_infinitive_form(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        target: usize,
    ) -> Result<(), LanguageError> {
        let Some(lexeme) = self.catalog.lexicon.get(words[target].lexeme_index) else {
            return Err(LanguageError::new(format!(
                "expected an infinitive form for {:?}",
                words[target].form
            )));
        };
        let inf_reading = lexeme
            .matching_inflections(&words[target].form)
            .find(|inf| {
                inf.features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)
                })
            });
        let Some(inf_reading) = inf_reading else {
            return Err(LanguageError::new(format!(
                "{:?} is not an infinitive form",
                words[target].form
            )));
        };
        nodes[target].features = inf_reading.features.clone();
        Ok(())
    }

    /// Validates an auxiliary + lexical verb combination:
    /// - English `do` / modals (`can`, `will`, `shall`, `may`, `must`) and
    ///   cross-lingual `uast:can_modal` modals (`мочь`, `können`, `poder`,
    ///   `pouvoir`) license an infinitive (`VerbForm=Inf`);
    /// - English progressive `be` (`am`/`is`/`are`/`was`/`were`) licenses a
    ///   present participle (`Tense=Pres`, `VerbForm=Part`, e.g. `is reading`)
    ///   and records `Aspect=Prog` on the lexical verb.
    fn license_aux_complement(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        aux: usize,
        verb: usize,
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        if words[aux]
            .concept
            .as_ref()
            .is_some_and(|c| c.as_str() == "uast:have_aux")
        {
            let entry = self.catalog.lexicon.get(words[verb].lexeme_index);
            let perf_part = entry.and_then(|lexeme| {
                let is_part = |inf: &&uast_core::Inflection| {
                    inf.features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::PART)
                    })
                };
                let has_voice = |inf: &&uast_core::Inflection| {
                    inf.features.iter().any(|f| f.name == FeatureName::VOICE)
                };
                lexeme
                    .matching_inflections(&words[verb].form)
                    .find(|inf| {
                        is_part(inf)
                            && !has_voice(inf)
                            && inf.features.iter().any(|f| {
                                f.name == FeatureName::ASPECT
                                    && f.values.iter().any(|v| v.as_str() == "Perf")
                            })
                    })
                    .or_else(|| {
                        lexeme.matching_inflections(&words[verb].form).find(|inf| {
                            is_part(inf)
                                && !has_voice(inf)
                                && inf.features.iter().any(|f| {
                                    f.name == FeatureName::TENSE
                                        && f.values.iter().any(|v| v.as_str() == "Past")
                                })
                        })
                    })
                    .or_else(|| {
                        lexeme.matching_inflections(&words[verb].form).find(|inf| {
                            is_part(inf)
                                && inf.features.iter().any(|f| {
                                    f.name == FeatureName::TENSE
                                        && f.values.iter().any(|v| v.as_str() == "Past")
                                })
                        })
                    })
            });
            let Some(part_inf) = perf_part else {
                return Err(LanguageError::new(format!(
                    "perfect auxiliary {:?} requires a past participle, not {:?}",
                    words[aux].form, words[verb].form
                )));
            };
            let fell_back_to_passive = part_inf
                .features
                .iter()
                .any(|f| f.name == FeatureName::VOICE);
            // Only strip default passive agreement when falling back from an
            // unmarked masculine singular form; preserve overt feminine/plural
            // object agreement in French (`que le chien a vue`).
            let overt_french_agreement = lang_base == "fr"
                && part_inf.features.iter().any(|f| {
                    (f.name == FeatureName::GENDER && f.values.iter().any(|v| v.as_str() == "Fem"))
                        || (f.name == FeatureName::NUMBER
                            && f.values.iter().any(|v| v.as_str() == "Plur"))
                });
            let mut feats: Vec<Feature> = part_inf
                .features
                .iter()
                .filter(|f| {
                    f.name != FeatureName::VOICE
                        && (!fell_back_to_passive
                            || overt_french_agreement
                            || !matches!(f.name.as_str(), "Gender" | "Number"))
                })
                .cloned()
                .collect();
            let perf: Feature = "Aspect=Perf".parse().expect("Aspect=Perf");
            if !feats.contains(&perf) {
                feats.push(perf);
            }
            nodes[verb].features = feats;
            return Ok(());
        }
        if lang_base != "en" {
            let entry = self.catalog.lexicon.get(words[verb].lexeme_index);
            let is_passive_aux = words[aux].concept.as_ref().is_some_and(|c| {
                *c == uast_core::ConceptId::COPULA
                    || matches!(c.as_str(), "uast:pass_aux" | "uast:will_aux")
            });
            let pass_part_inf = is_passive_aux
                .then(|| {
                    entry.and_then(|lexeme| {
                        lexeme.matching_inflections(&words[verb].form).find(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::VERB_FORM
                                    && f.values.contains(&FeatureValue::PART)
                            }) && inf.features.iter().any(|f| {
                                (f.name == FeatureName::TENSE
                                    && f.values.iter().any(|v| v.as_str() == "Past"))
                                    || (f.name == FeatureName::VOICE
                                        && f.values.iter().any(|v| v.as_str() == "Pass"))
                            })
                        })
                    })
                })
                .flatten();
            if let Some(part_inf) = pass_part_inf {
                if !is_ditransitive_verb(&words[verb])
                    && nodes.iter().any(|dep| {
                        dep.head == Some(verb) && dep.relation.relation == UniversalRelation::Obj
                    })
                {
                    return Err(LanguageError::new(format!(
                        "passive participle {:?} cannot govern a direct object",
                        words[verb].form
                    )));
                }
                nodes[verb].features = part_inf.features.clone();
                let pass: Feature = "Voice=Pass".parse().expect("Voice=Pass");
                if !nodes[verb].features.contains(&pass) {
                    nodes[verb].features.push(pass.clone());
                }
                if lang_base == "de" && words[aux].lemma == "werden" {
                    let is_past_aux = words[aux].form.to_lowercase().starts_with("wurd");
                    nodes[aux]
                        .features
                        .retain(|f| f.name != FeatureName::TENSE && f.name != FeatureName::VOICE);
                    nodes[aux].features.push(
                        if is_past_aux {
                            "Tense=Past"
                        } else {
                            "Tense=Pres"
                        }
                        .parse()
                        .expect("Tense"),
                    );
                    nodes[aux].features.push(pass);
                }
                return Ok(());
            }
            if lang_base == "es"
                && (words[aux].lemma == "estar"
                    || words[aux]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:loc_copula"))
            {
                let ger_reading = entry.and_then(|lexeme| {
                    lexeme.matching_inflections(&words[verb].form).find(|inf| {
                        inf.features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values.contains(&FeatureValue::GER)
                        })
                    })
                });
                let Some(ger_inf) = ger_reading else {
                    return Err(LanguageError::new(format!(
                        "Spanish auxiliary {:?} requires a gerund or past participle, not {:?}",
                        words[aux].form, words[verb].form
                    )));
                };
                nodes[verb].features = ger_inf.features.clone();
                let prog: Feature = "Aspect=Prog".parse().expect("Aspect=Prog");
                if !nodes[verb].features.contains(&prog) {
                    nodes[verb].features.push(prog);
                }
                return Ok(());
            }
            let is_modal = is_modal_or_future_aux(&words[aux]);
            if !is_modal || !self.profile.inflects.contains(&FeatureName::VERB_FORM) {
                return Ok(());
            }
            let has_inf = entry.is_some_and(|lexeme| {
                lexeme.matching_inflections(&words[verb].form).any(|inf| {
                    inf.features.iter().any(|feature| {
                        feature.name == FeatureName::VERB_FORM
                            && feature.values.contains(&FeatureValue::INF)
                    })
                })
            });
            if !has_inf {
                return Err(LanguageError::new(format!(
                    "modal {:?} requires an infinitive verb, not {:?}",
                    words[aux].form, words[verb].form
                )));
            }
            nodes[verb].features.retain(|feature| {
                !matches!(
                    feature.name.as_str(),
                    "Tense" | "Person" | "Number" | "Mood" | "VerbForm"
                )
            });
            nodes[verb]
                .features
                .push(Feature::new(FeatureName::VERB_FORM, FeatureValue::INF));
            return Ok(());
        }
        if words[aux].lemma == "be"
            || words[aux].concept.as_ref() == Some(&uast_core::ConceptId::COPULA)
        {
            let entry = self.catalog.lexicon.get(words[verb].lexeme_index);
            let is_present_participle = nodes[verb].features.iter().any(|f| {
                f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::PART)
            }) && nodes[verb].features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Pres")
            });
            if is_present_participle {
                let prog: Feature = "Aspect=Prog".parse().expect("Aspect=Prog");
                if !nodes[verb].features.contains(&prog) {
                    nodes[verb].features.push(prog);
                }
                return Ok(());
            }
            let past_part = entry.and_then(|lexeme| {
                lexeme.matching_inflections(&words[verb].form).find(|inf| {
                    inf.features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::PART)
                    }) && inf.features.iter().any(|f| {
                        (f.name == FeatureName::TENSE
                            && f.values.iter().any(|v| v.as_str() == "Past"))
                            || (f.name == FeatureName::VOICE
                                && f.values.iter().any(|v| v.as_str() == "Pass"))
                    })
                })
            });
            if let Some(part_inf) = past_part {
                if !is_ditransitive_verb(&words[verb])
                    && nodes.iter().any(|dep| {
                        dep.head == Some(verb) && dep.relation.relation == UniversalRelation::Obj
                    })
                {
                    return Err(LanguageError::new(format!(
                        "passive participle {:?} cannot govern a direct object",
                        words[verb].form
                    )));
                }
                nodes[verb].features = part_inf.features.clone();
                let pass: Feature = "Voice=Pass".parse().expect("Voice=Pass");
                if !nodes[verb].features.contains(&pass) {
                    nodes[verb].features.push(pass.clone());
                }
                return Ok(());
            }
            return Err(LanguageError::new(format!(
                "auxiliary {:?} requires a present participle (-ing) or past participle, not {:?}",
                words[aux].form, words[verb].form
            )));
        }
        let licenses_inf = matches!(
            words[aux].lemma.as_str(),
            "do" | "can"
                | "could"
                | "will"
                | "would"
                | "shall"
                | "should"
                | "may"
                | "might"
                | "must"
        ) || is_modal_or_future_aux(&words[aux]);
        if !licenses_inf {
            return Ok(());
        }
        let entry = self.catalog.lexicon.get(words[verb].lexeme_index);
        let has_explicit_inf = entry.is_some_and(|lexeme| {
            lexeme.matching_inflections(&words[verb].form).any(|inf| {
                inf.features.iter().any(|feature| {
                    feature.name == FeatureName::VERB_FORM
                        && feature.values.contains(&FeatureValue::INF)
                })
            })
        });
        let matches_citation_or_spelling =
            words[verb].form.eq_ignore_ascii_case(&words[verb].lemma)
                || entry.is_some_and(|lexeme| {
                    lexeme
                        .spellings
                        .iter()
                        .any(|s| s.form.eq_ignore_ascii_case(&words[verb].form))
                });
        if !has_explicit_inf && !matches_citation_or_spelling {
            return Err(LanguageError::new(format!(
                "{:?} requires a bare infinitive, not inflected {:?}",
                words[aux].form, words[verb].form
            )));
        }
        nodes[verb].features.retain(|feature| {
            !matches!(
                feature.name.as_str(),
                "Tense" | "Person" | "Number" | "Mood" | "VerbForm"
            )
        });
        nodes[verb]
            .features
            .push(Feature::new(FeatureName::VERB_FORM, FeatureValue::INF));
        Ok(())
    }

    /// Whether a phrase's case-marked words admit this role together with the
    /// noun's agreement. No case evidence is different from a conflicting case.
    fn nominal_case(
        &self,
        words: &[Word],
        nodes: &[SyntacticWord],
        noun: usize,
        relation: UniversalRelation,
        language: &LanguageTag,
    ) -> Result<Option<bool>, LanguageError> {
        let Some((_, case)) = self.profile.case.iter().find(|(role, _)| *role == relation) else {
            return Ok(None);
        };
        let (marked, candidates) =
            self.nominal_readings(words, nodes, noun, language, Some(case))?;
        Ok(marked.then(|| NominalReading::admits(&candidates, &self.profile.agreement.marked)))
    }

    fn nominal_readings(
        &self,
        words: &[Word],
        nodes: &[SyntacticWord],
        noun: usize,
        language: &LanguageTag,
        case: Option<&Feature>,
    ) -> Result<(bool, NominalCandidates), LanguageError> {
        let mut marked = false;
        let mut candidates = Vec::new();
        let is_ru_paucal_gen = language.as_str().split('-').next() == Some("ru")
            && matches!(
                nodes[noun].relation.relation,
                UniversalRelation::Nsubj | UniversalRelation::Obj
            )
            && !nodes.iter().any(|dep| {
                dep.head == Some(noun)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
            })
            && case.is_some_and(|c| {
                c.name == FeatureName::CASE && c.values.iter().any(|v| v.as_str() == "Gen")
            })
            && nodes.iter().any(|dep| {
                dep.head == Some(noun)
                    && dep.relation.relation == UniversalRelation::Nummod
                    && dep.concept.as_ref().is_some_and(|c| {
                        matches!(c.as_str(), "uast:two" | "uast:three" | "uast:four")
                    })
            });
        let is_es_stressed_a_fem_noun = language.as_str().split('-').next() == Some("es")
            && matches!(
                nodes[noun]
                    .lemma
                    .as_deref()
                    .unwrap_or(nodes[noun].form.as_str())
                    .to_lowercase()
                    .as_str(),
                "agua" | "águila" | "alma" | "arma" | "área" | "hacha"
            );
        for index in std::iter::once(noun).chain((0..nodes.len()).filter(|index| {
            nodes[*index].head == Some(noun)
                && self.profile.agreement.agrees(&nodes[*index].relation)
                && !(is_ru_paucal_gen && nodes[*index].relation.relation == UniversalRelation::Amod)
                && !(is_es_stressed_a_fem_noun
                    && nodes[*index].relation.relation == UniversalRelation::Det
                    && nodes[*index].form.eq_ignore_ascii_case("el"))
        })) {
            let word = &nodes[index];
            let entry = self
                .catalog
                .lexicon
                .get(words[index].lexeme_index)
                .ok_or_else(|| {
                    LanguageError::new(format!(
                        "no lexicon entry for {:?} while checking its case",
                        word.form
                    ))
                })?;
            let mut readings: Vec<_> = entry
                .matching_inflections(&word.form)
                .map(|reading| reading.features.clone())
                .collect();
            if readings.is_empty() {
                readings.push(word.features.clone());
            }
            if let Some(case) = case {
                marked |= readings
                    .iter()
                    .flatten()
                    .any(|feature| feature.name == case.name)
                    || words[index]
                        .morphology_features
                        .iter()
                        .any(|feature| feature.name == case.name);
            }
            let readings = readings
                .into_iter()
                .filter_map(|mut reading| {
                    for constraint in &words[index].morphology_features {
                        if let Some(own) = reading
                            .iter_mut()
                            .find(|feature| feature.name == constraint.name)
                        {
                            *own = own.intersection(constraint)?;
                        } else {
                            reading.push(constraint.clone());
                        }
                    }
                    if let Some(case) = case
                        && let Some(own) =
                            reading.iter_mut().find(|feature| feature.name == case.name)
                    {
                        *own = own.intersection(case)?;
                    }
                    Some(reading)
                })
                .collect();
            candidates.push((index, readings));
        }
        Ok((marked, candidates))
    }

    /// A noun phrase: determiners, numbers and adjectives before a noun,
    /// adjectives after it, a relative clause that narrows it, and phrases
    /// coordinated with it. Returns the index of the first noun.
    fn noun_phrase(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        self.noun_phrase_inner(words, nodes, at, language, false, false)
    }

    fn noun_phrase_after_predicate(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        self.noun_phrase_inner(words, nodes, at, language, false, true)
    }

    fn noun_phrase_inner(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
        stop_before_predicative_adj: bool,
        after_predicate: bool,
    ) -> Result<usize, LanguageError> {
        let mut before = Vec::new();
        let mut degree_mods: Vec<(usize, usize)> = Vec::new();
        while let Some(word) = words.get(*at) {
            match word.upos {
                UPos::Det | UPos::Num => {
                    before.push(*at);
                    *at += 1;
                }
                UPos::Adj
                    if !word.features.iter().any(|f| {
                        f.name.as_str() == "Variant"
                            && f.values.iter().any(|v| v.as_str() == "Short")
                    }) =>
                {
                    before.push(*at);
                    *at += 1;
                }
                UPos::Adv
                    if word.features.iter().any(|f| {
                        f.name == FeatureName::DEGREE
                            && f.values.iter().any(|v| matches!(v.as_str(), "Cmp" | "Sup"))
                    }) && words
                        .get(*at + 1)
                        .is_some_and(|next| next.upos == UPos::Adj) =>
                {
                    let adv = *at;
                    let adj = *at + 1;
                    before.push(adj);
                    degree_mods.push((adv, adj));
                    *at += 2;
                }
                _ => break,
            }
        }
        if !words.get(*at).is_some_and(|word| {
            matches!(word.upos, UPos::Noun | UPos::Propn)
                || (word.upos == UPos::Pron
                    && !word.features.iter().any(|f| {
                        f.name == FeatureName::PRON_TYPE
                            && f.values.iter().all(|v| v.as_str() == "Rel")
                    }))
        }) {
            let found = words
                .get(*at)
                .map(|word| format!("{:?} is a {:?}", word.form, word.upos))
                .unwrap_or_else(|| "the sentence ends".to_string());
            return Err(LanguageError::new(format!(
                "a noun phrase was expected, and {found}"
            )));
        }
        let noun = *at;
        *at += 1;
        for index in before {
            let relation = match words[index].upos {
                UPos::Det => UniversalRelation::Det,
                UPos::Num => UniversalRelation::Nummod,
                _ => UniversalRelation::Amod,
            };
            self.attach(nodes, index, noun, relation);
        }
        for (adv, adj) in degree_mods {
            self.attach(nodes, adv, adj, UniversalRelation::Advmod);
        }
        // English pre-nominal Saxon genitive (`the child's dog`, `the friend's
        // big house`, `the child's friend's house`): attach the possessor NP
        // plus `'s` (`Case` with `uast:of`) as `Nmod` under the possessed head.
        if language.as_str().split('-').next() == Some("en")
            && words
                .get(*at)
                .is_some_and(|w| w.upos == UPos::Part && w.lemma == "'s")
        {
            let gen_idx = *at;
            let saved_at = *at;
            let saved_nodes = nodes.to_vec();
            *at += 1;
            if let Ok(head_np) = self.noun_phrase_inner(
                words,
                nodes,
                at,
                language,
                stop_before_predicative_adj,
                after_predicate,
            ) {
                nodes[gen_idx].concept = Some("uast:of".parse().expect("uast:of"));
                self.attach(nodes, gen_idx, noun, UniversalRelation::Case);
                self.attach(nodes, noun, head_np, UniversalRelation::Nmod);
                return Ok(head_np);
            }
            *at = saved_at;
            nodes.clone_from_slice(&saved_nodes);
        }
        while let Some(word) = words.get(*at) {
            // What may follow a noun is the language's to say: an adjective in
            // Spanish, and a determiner too in a language whose determiner is
            // postnominal -- Indonesian *kucing itu*. The table answers for the
            // relation, so the same sentence reads differently per language
            // without the reader naming any of them.
            //
            // A language with a bare predicate puts an adjective after its noun
            // as the predicate, not as a modifier: Russian's «Книга большая»
            // says what the book is, and an adjective with nothing after it
            // closes the phrase so the clause can make it the root. Likewise,
            // in an inverted copular question (*Is the house big?*), stop
            // before a predicative adjective so the clause can take it as root.
            let ends_the_clause = matches!(word.upos, UPos::Adj)
                && ((!after_predicate
                    && !self.profile.predicate.needs_a_verb()
                    && !words.get(*at + 1).is_some_and(|next| {
                        matches!(
                            next.upos,
                            UPos::Noun | UPos::Propn | UPos::Num | UPos::Det | UPos::Pron
                        )
                    }))
                    || (self.follows_its_head(UniversalRelation::Cop)
                        && (words.get(*at + 1).is_some_and(|next| {
                            next.upos == UPos::Aux && !is_non_copula_aux(next)
                        }) || (words.get(*at + 1).is_some_and(|next| {
                            next.upos == UPos::Part
                                && next
                                    .features
                                    .iter()
                                    .any(|f| f.name == FeatureName::POLARITY)
                        }) && words.get(*at + 2).is_some_and(|next| {
                            next.upos == UPos::Aux && !is_non_copula_aux(next)
                        }))))
                    || (stop_before_predicative_adj
                        && (!self.follows_its_head(UniversalRelation::Amod)
                            || !words.get(*at + 1).is_some_and(|next| {
                                matches!(
                                    next.upos,
                                    UPos::Verb
                                        | UPos::Adj
                                        | UPos::Noun
                                        | UPos::Propn
                                        | UPos::Num
                                        | UPos::Det
                                        | UPos::Pron
                                        | UPos::Adv
                                        | UPos::Part
                                )
                            }))));
            let starts_next_prenominal_np = matches!(word.upos, UPos::Adj)
                && !self.follows_its_head(UniversalRelation::Amod)
                && words.get(*at + 1).is_some_and(|next| {
                    matches!(next.upos, UPos::Adj | UPos::Noun | UPos::Propn | UPos::Num)
                });
            if ends_the_clause || starts_next_prenominal_np {
                break;
            }
            // Post-nominal French repeated-article superlative (`la maison la
            // plus grande`): definite article + `plus` + adjective forms an
            // unambiguous superlative modifier on the preceding noun. Keep
            // `plus`'s lexicon concept (`uast:more`) with `Degree=Sup` so both
            // same-language realization (`fr->fr`) and cross-lingual transfer
            // preserve the superlative reading cleanly.
            if self.follows_its_head(UniversalRelation::Amod)
                && word.upos == UPos::Det
                && word.concept.as_ref() == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                && words.get(*at + 1).is_some_and(|adv| {
                    adv.upos == UPos::Adv
                        && adv
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:more")
                })
                && words.get(*at + 2).is_some_and(|adj| adj.upos == UPos::Adj)
            {
                let det = *at;
                let adv = *at + 1;
                let adj = *at + 2;
                let sup_feat: Feature = "Degree=Sup".parse().expect("Degree=Sup");
                nodes[adv]
                    .features
                    .retain(|f| f.name != FeatureName::DEGREE);
                nodes[adv].features.push(sup_feat);
                self.attach(nodes, adj, noun, UniversalRelation::Amod);
                self.attach(nodes, det, adj, UniversalRelation::Det);
                self.attach(nodes, adv, adj, UniversalRelation::Advmod);
                *at += 3;
                continue;
            }
            // Post-nominal Romance degree modifier + adjective (e.g. Spanish
            // `la casa más grande`, `una casa más grande`, `la casa más grande
            // que el libro`). An explicit `uast:than` standard or indefinite
            // determiner marks `Degree=Cmp`; a definite Spanish NP with no
            // comparative standard marks `Degree=Sup`.
            if self.follows_its_head(UniversalRelation::Amod)
                && word.upos == UPos::Adv
                && word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:more")
                && words.get(*at + 1).is_some_and(|adj| adj.upos == UPos::Adj)
            {
                let adv = *at;
                let adj = *at + 1;
                if words[adj]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                {
                    return Err(LanguageError::new(
                        "attributive adjective cannot combine analytic and synthetic comparative degree",
                    ));
                }
                *at += 2;
                let has_than = words.get(*at).is_some_and(|w| {
                    w.upos == UPos::Adp && self.has_lexicon_concept(w, "uast:than")
                });
                let noun_has_def_det = nodes.iter().any(|dep| {
                    dep.head == Some(noun)
                        && dep.relation.relation == UniversalRelation::Det
                        && (dep.concept.as_ref() == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                            || dep.features.iter().any(|f| {
                                f.name == FeatureName::DEFINITE
                                    && f.values.iter().any(|v| v.as_str() == "Def")
                            }))
                });
                let lang_base = language.as_str().split('-').next().unwrap_or("");
                let deg_feat: Feature = if !has_than && noun_has_def_det && lang_base == "es" {
                    // Spanish `la casa más grande` without an explicit standard
                    // (`que ...`) is genuinely ambiguous between comparative
                    // ("the bigger house") and superlative ("the biggest house").
                    "Degree=Cmp,Sup".parse().expect("Degree=Cmp,Sup")
                } else {
                    "Degree=Cmp".parse().expect("Degree=Cmp")
                };
                nodes[adv]
                    .features
                    .retain(|f| f.name != FeatureName::DEGREE);
                nodes[adv].features.push(deg_feat);
                self.attach(nodes, adj, noun, UniversalRelation::Amod);
                self.attach(nodes, adv, adj, UniversalRelation::Advmod);
                if has_than {
                    nodes[*at].concept = Some("uast:than".parse().expect("uast:than"));
                    let std_np = self.adpositional_phrase_inner(
                        words,
                        nodes,
                        at,
                        language,
                        after_predicate,
                    )?;
                    self.attach(nodes, std_np, adj, UniversalRelation::Obl);
                }
                continue;
            }
            let is_syncretic_adv = word.upos == UPos::Adj
                && !self.follows_its_head(UniversalRelation::Amod)
                && self.catalog.lexicon.iter().any(|entry| {
                    entry.language.is_compatible_with(language)
                        && entry.upos == Some(UPos::Adv)
                        && entry
                            .inflections
                            .iter()
                            .any(|inf| inf.form.eq_ignore_ascii_case(&word.form))
                });
            let relation = match word.upos {
                UPos::Adj if !is_syncretic_adv => UniversalRelation::Amod,
                UPos::Num => UniversalRelation::Nummod,
                UPos::Det if self.follows_its_head(UniversalRelation::Det) => {
                    UniversalRelation::Det
                }
                _ => break,
            };
            self.attach(nodes, *at, noun, relation);
            *at += 1;
        }

        // Post-nominal possessive / genitive modifier (`Nmod`):
        // - Analytic `of` / `de` / `von` (`the dog of the child`, `le chien de
        //   l'enfant`, `el perro del niño`, `der Hund von dem Kind`, `la hundo
        //   de la infano`), guarding German `von` from passive agents (`Wird
        //   das Buch von dem Kind gelesen?`).
        // - Russian bare-genitive `Nmod` (`собака ребёнка`, `дом друга`, `книга
        //   учителя`), guarding ditransitive `Dat` + animate `Acc,Gen` objects.
        loop {
            let lang_base = language.as_str().split('-').next().unwrap_or("");
            if let Some(adp_word) = words.get(*at)
                && adp_word.upos == UPos::Adp
                && self.has_lexicon_concept(adp_word, "uast:of")
                && self.follows_its_head(UniversalRelation::Nmod)
            {
                let de_passive_von = lang_base == "de"
                    && adp_word.lemma == "von"
                    && words.iter().any(|w| {
                        w.features
                            .iter()
                            .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS))
                            || (w.upos == UPos::Verb
                                && w.features
                                    .iter()
                                    .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART)))
                    });
                let eo_passive_de = lang_base == "eo"
                    && adp_word.lemma == "de"
                    && words.iter().any(|w| {
                        w.features
                            .iter()
                            .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS))
                    });
                if !de_passive_von
                    && !eo_passive_de
                    && words.get(*at + 1).is_some_and(|next| {
                        matches!(
                            next.upos,
                            UPos::Det
                                | UPos::Num
                                | UPos::Adj
                                | UPos::Noun
                                | UPos::Propn
                                | UPos::Pron
                        )
                    })
                {
                    let saved_at = *at;
                    let saved_nodes = nodes.to_vec();
                    let adp_idx = *at;
                    *at += 1;
                    if let Ok(poss_np) = self.noun_phrase_inner(
                        words,
                        nodes,
                        at,
                        language,
                        stop_before_predicative_adj,
                        after_predicate,
                    ) {
                        nodes[adp_idx].concept = Some("uast:of".parse().expect("uast:of"));
                        self.attach(nodes, adp_idx, poss_np, UniversalRelation::Case);
                        self.attach(nodes, poss_np, noun, UniversalRelation::Nmod);
                        continue;
                    }
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                }
            }
            if lang_base == "ru"
                && words[noun].upos != UPos::Pron
                && !words[noun].features.iter().any(|f| {
                    f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Dat")
                })
                && words.get(*at).is_some_and(|next| {
                    matches!(next.upos, UPos::Noun | UPos::Propn | UPos::Adj)
                        && next.features.iter().any(|f| {
                            f.name == FeatureName::CASE
                                && f.values.iter().any(|v| v.as_str() == "Gen")
                                && !f
                                    .values
                                    .iter()
                                    .any(|v| matches!(v.as_str(), "Nom" | "Dat" | "Ins" | "Loc"))
                        })
                })
            {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                if let Ok(poss_np) = self.noun_phrase_inner(
                    words,
                    nodes,
                    at,
                    language,
                    stop_before_predicative_adj,
                    after_predicate,
                ) && words[poss_np].features.iter().any(|f| {
                    f.name == FeatureName::CASE
                        && f.values.iter().any(|v| v.as_str() == "Gen")
                        && !f
                            .values
                            .iter()
                            .any(|v| matches!(v.as_str(), "Nom" | "Dat" | "Ins" | "Loc"))
                }) {
                    self.attach(nodes, poss_np, noun, UniversalRelation::Nmod);
                    continue;
                }
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
            if lang_base == "de"
                && words[noun].upos != UPos::Pron
                && !words[noun].features.iter().any(|f| {
                    f.name == FeatureName::CASE
                        && f.values.iter().any(|v| v.as_str() == "Dat")
                        && !f.values.iter().any(|v| matches!(v.as_str(), "Nom" | "Acc"))
                })
                && words.get(*at).is_some_and(|next| {
                    next.upos == UPos::Det
                        && matches!(
                            next.form.to_lowercase().as_str(),
                            "des" | "eines" | "der" | "einer"
                        )
                })
            {
                let det_idx = *at;
                let det_unambiguous_gen =
                    matches!(words[det_idx].form.to_lowercase().as_str(), "des" | "eines");
                let clause_has_ditransitive = words.iter().any(|w| {
                    w.upos == UPos::Verb
                        && (self.has_lexicon_concept(w, "uast:give")
                            || self.has_lexicon_concept(w, "uast:send"))
                });
                if det_unambiguous_gen || !clause_has_ditransitive {
                    let saved_at = *at;
                    let saved_nodes = nodes.to_vec();
                    if let Ok(poss_np) = self.noun_phrase_inner(
                        words,
                        nodes,
                        at,
                        language,
                        stop_before_predicative_adj,
                        after_predicate,
                    ) {
                        let poss_has_gen = words[poss_np].features.iter().any(|f| {
                            f.name == FeatureName::CASE
                                && f.values.iter().any(|v| v.as_str() == "Gen")
                        });
                        let det_fem_or_plur_agrees = det_unambiguous_gen
                            || words[poss_np].features.iter().any(|f| {
                                (f.name == FeatureName::GENDER
                                    && f.values.iter().any(|v| v.as_str() == "Fem"))
                                    || (f.name == FeatureName::NUMBER
                                        && f.values.iter().any(|v| v.as_str() == "Plur"))
                            });
                        if poss_has_gen && det_fem_or_plur_agrees {
                            nodes[poss_np]
                                .features
                                .retain(|f| f.name != FeatureName::CASE);
                            nodes[poss_np]
                                .features
                                .push("Case=Gen".parse().expect("Case=Gen"));
                            nodes[det_idx]
                                .features
                                .retain(|f| f.name != FeatureName::CASE);
                            nodes[det_idx]
                                .features
                                .push("Case=Gen".parse().expect("Case=Gen"));
                            self.attach(nodes, poss_np, noun, UniversalRelation::Nmod);
                            continue;
                        }
                    }
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                }
            }
            // Pre-predicate prepositional nominal modifier (`Nmod`):
            // e.g. `The book on the table is red.`, `Книга на столе красная.`,
            // `Das Buch auf dem Tisch ist rot.`, `Le livre sur la table est
            // rouge.`, `El libro sobre la mesa es rojo.`, `La libro sur la
            // tablo estas ruĝa.`. Guarded to `!after_predicate` (avoiding
            // silent resolution of post-verbal PP-attachment ambiguity) and
            // requiring a predicate token (`Verb`, `Aux`, or `Adj`) later in
            // the clause so bare Russian locative predicates (`Книга на столе.`)
            // remain locative predicates rather than `Nmod`.
            if !after_predicate
                && self.follows_its_head(UniversalRelation::Nmod)
                && let Some(adp_word) = words.get(*at)
                && adp_word.upos == UPos::Adp
                && !self.has_lexicon_concept(adp_word, "uast:of")
                && !self.has_lexicon_concept(adp_word, "uast:than")
                && !self.has_lexicon_concept(adp_word, "uast:as_standard")
                && !self.has_lexicon_concept(adp_word, "uast:by_agent")
                && words.get(*at + 1).is_some_and(|next| {
                    matches!(
                        next.upos,
                        UPos::Det | UPos::Num | UPos::Adj | UPos::Noun | UPos::Propn | UPos::Pron
                    )
                })
            {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let adp_idx = *at;
                *at += 1;
                if let Ok(pp_np) = self.noun_phrase_inner(
                    words,
                    nodes,
                    at,
                    language,
                    stop_before_predicative_adj,
                    after_predicate,
                ) && words[*at..]
                    .iter()
                    .any(|w| matches!(w.upos, UPos::Verb | UPos::Aux | UPos::Adj))
                {
                    self.attach(nodes, adp_idx, pp_np, UniversalRelation::Case);
                    self.attach(nodes, pp_np, noun, UniversalRelation::Nmod);
                    continue;
                }
                *at = saved_at;
                nodes.clone_from_slice(&saved_nodes);
            }
            break;
        }

        loop {
            // A relative clause narrows the noun: the marker is the subject of
            // the clause when none follows it, and its object when one does.
            if words.get(*at).is_some_and(|word| {
                !word.features.iter().any(|f| {
                    f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Int")
                }) && (self.profile.relatives.contains(&word.lemma)
                    || self.profile.relatives.contains(&word.form.to_lowercase()))
            }) {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let marker = *at;
                *at += 1;
                if self.profile.order.verb_second {
                    // German/Dutch verb-final relative clause (`der das Haus
                    // sieht`, `das der Hund sieht`). When the candidate marker
                    // is homophonous with a definite article (`der`/`die`/`das`
                    // with `UPos::Det`) and immediately precedes a noun
                    // (`Kann der Hund das Haus sehen?`), it is the determiner
                    // of a following argument NP, not a relative pronoun.
                    if words[marker].upos == UPos::Det
                        && words
                            .get(marker + 1)
                            .is_some_and(|next| next.upos == UPos::Noun)
                    {
                        *at = saved_at;
                        nodes.clone_from_slice(&saved_nodes);
                        break;
                    }
                    let mut inner_np: Option<usize> = None;
                    let mut pred_adj: Option<usize> = None;
                    let mut obliques = Vec::new();
                    let mut mods = Vec::new();
                    let mut found_verb: Option<usize> = None;
                    let mut found_cop: Option<usize> = None;
                    while let Some(w) = words.get(*at) {
                        match w.upos {
                            UPos::Verb => {
                                let has_finite =
                                    self.catalog.lexicon.get(w.lexeme_index).is_none_or(|lex| {
                                        lex.matching_inflections(&w.form).any(|inf| {
                                            !inf.features.iter().any(|f| {
                                                f.name == FeatureName::VERB_FORM
                                                    && f.values.iter().any(|v| {
                                                        matches!(v.as_str(), "Inf" | "Part" | "Ger")
                                                    })
                                            })
                                        })
                                    });
                                if has_finite {
                                    found_verb = Some(*at);
                                    *at += 1;
                                }
                                break;
                            }
                            UPos::Aux
                                if w.concept.as_ref() == Some(&uast_core::ConceptId::COPULA) =>
                            {
                                let has_finite =
                                    self.catalog.lexicon.get(w.lexeme_index).is_none_or(|lex| {
                                        lex.matching_inflections(&w.form).any(|inf| {
                                            !inf.features.iter().any(|f| {
                                                f.name == FeatureName::VERB_FORM
                                                    && f.values.iter().any(|v| {
                                                        matches!(v.as_str(), "Inf" | "Part" | "Ger")
                                                    })
                                            })
                                        })
                                    });
                                if has_finite {
                                    found_cop = Some(*at);
                                    *at += 1;
                                }
                                break;
                            }
                            UPos::Adj if pred_adj.is_none() && inner_np.is_none() => {
                                pred_adj = Some(*at);
                                *at += 1;
                            }
                            UPos::Adp => {
                                if let Ok(obl) =
                                    self.adpositional_phrase(words, nodes, at, language)
                                {
                                    obliques.push(obl);
                                } else {
                                    break;
                                }
                            }
                            UPos::Adv => {
                                mods.push(*at);
                                *at += 1;
                            }
                            UPos::Part
                                if w.features.iter().any(|f| f.name == FeatureName::POLARITY) =>
                            {
                                mods.push(*at);
                                *at += 1;
                            }
                            _ if inner_np.is_none()
                                && pred_adj.is_none()
                                && self.starts_noun_phrase(words, *at) =>
                            {
                                if let Ok(np) =
                                    self.noun_phrase_inner(words, nodes, at, language, true, false)
                                {
                                    inner_np = Some(np);
                                } else {
                                    break;
                                }
                            }
                            _ => break,
                        }
                    }
                    if let Some(cop) = found_cop
                        && let Some(pred) = pred_adj.or(inner_np)
                    {
                        nodes[marker].upos = UPos::Pron;
                        nodes[marker].concept =
                            Some("uast:rel_pron".parse().expect("uast:rel_pron"));
                        if !nodes[marker]
                            .features
                            .iter()
                            .any(|f| f.name == FeatureName::PRON_TYPE)
                        {
                            nodes[marker]
                                .features
                                .push(Feature::new(FeatureName::PRON_TYPE, FeatureValue::REL));
                        }
                        if !self.relative_verb_agrees_with(words, nodes, cop, noun, language)? {
                            return Err(LanguageError::new(format!(
                                "relative copula {:?} does not agree with antecedent {:?}",
                                words[cop].form, words[noun].form
                            )));
                        }
                        self.attach(nodes, marker, pred, UniversalRelation::Nsubj);
                        self.attach(nodes, cop, pred, UniversalRelation::Cop);
                        for obl in obliques {
                            self.attach(nodes, obl, pred, UniversalRelation::Obl);
                        }
                        for m in mods {
                            self.attach(nodes, m, pred, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, pred, noun, UniversalRelation::Acl);
                        continue;
                    }
                    if let Some(relative) = found_verb {
                        nodes[marker].upos = UPos::Pron;
                        nodes[marker].concept =
                            Some("uast:rel_pron".parse().expect("uast:rel_pron"));
                        if !nodes[marker]
                            .features
                            .iter()
                            .any(|f| f.name == FeatureName::PRON_TYPE)
                        {
                            nodes[marker]
                                .features
                                .push(Feature::new(FeatureName::PRON_TYPE, FeatureValue::REL));
                        }
                        if let Some(np) = inner_np {
                            let marker_can_be_nom = self.nominal_case(
                                words,
                                nodes,
                                marker,
                                UniversalRelation::Nsubj,
                                language,
                            )? != Some(false);
                            let np_can_be_acc = self.nominal_case(
                                words,
                                nodes,
                                np,
                                UniversalRelation::Obj,
                                language,
                            )? != Some(false);
                            let np_can_be_nom = self.nominal_case(
                                words,
                                nodes,
                                np,
                                UniversalRelation::Nsubj,
                                language,
                            )? != Some(false);
                            let marker_can_be_acc = self.nominal_case(
                                words,
                                nodes,
                                marker,
                                UniversalRelation::Obj,
                                language,
                            )? != Some(false);
                            let verb_agrees_with_antecedent = self.relative_verb_agrees_with(
                                words, nodes, relative, noun, language,
                            )?;
                            let verb_agrees_with_np = self
                                .relative_verb_agrees_with(words, nodes, relative, np, language)?;
                            let marker_as_subj =
                                marker_can_be_nom && np_can_be_acc && verb_agrees_with_antecedent;
                            let np_as_subj =
                                np_can_be_nom && marker_can_be_acc && verb_agrees_with_np;
                            match (marker_as_subj, np_as_subj) {
                                (true, false) => {
                                    self.attach(nodes, marker, relative, UniversalRelation::Nsubj);
                                    self.attach(nodes, np, relative, UniversalRelation::Obj);
                                }
                                (false, true) => {
                                    self.attach(nodes, np, relative, UniversalRelation::Nsubj);
                                    self.attach(nodes, marker, relative, UniversalRelation::Obj);
                                }
                                (true, true) => {
                                    return Err(LanguageError::new(format!(
                                        "ambiguous subject/object assignment in relative clause headed by {:?}",
                                        words[relative].form
                                    )));
                                }
                                (false, false) => {
                                    return Err(LanguageError::new(format!(
                                        "neither subject nor object role satisfies case and agreement in relative clause headed by {:?}",
                                        words[relative].form
                                    )));
                                }
                            }
                        } else {
                            if !self
                                .relative_verb_agrees_with(words, nodes, relative, noun, language)?
                            {
                                return Err(LanguageError::new(format!(
                                    "relative verb {:?} does not agree with antecedent {:?}",
                                    words[relative].form, words[noun].form
                                )));
                            }
                            self.attach(nodes, marker, relative, UniversalRelation::Nsubj);
                        }
                        for obl in obliques {
                            self.attach(nodes, obl, relative, UniversalRelation::Obl);
                        }
                        for m in mods {
                            self.attach(nodes, m, relative, UniversalRelation::Advmod);
                        }
                        self.attach(nodes, relative, noun, UniversalRelation::Acl);
                        continue;
                    }
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                    break;
                }
                if !nodes[marker]
                    .features
                    .iter()
                    .any(|feature| feature.name == FeatureName::PRON_TYPE)
                {
                    nodes[marker]
                        .features
                        .push(Feature::new(FeatureName::PRON_TYPE, FeatureValue::REL));
                }
                if nodes[marker].concept.is_none() {
                    nodes[marker].concept = Some("uast:rel_pron".parse().expect("uast:rel_pron"));
                }
                let with_subject = words.get(*at).is_some_and(|word| {
                    matches!(
                        word.upos,
                        UPos::Det | UPos::Pron | UPos::Noun | UPos::Propn | UPos::Adj | UPos::Num
                    )
                });
                let relative = self.clause(words, nodes, at, with_subject, language)?;
                // What the marker is depends on what the clause already has. A
                // subject of its own settles it: the marker is the object. A
                // verb that governs an object of its own leaves the marker as
                // the subject. With neither, the lexicon decides -- a
                // transitive verb with nothing to govern takes the marker as
                // its object ("la casa que compré"), an intransitive one
                // cannot; and when the lexicon does not say, a first or second
                // person verb at least rules the marker out as the subject.
                let governs_an_object = nodes.iter().any(|node| {
                    node.head == Some(relative) && node.relation.relation == UniversalRelation::Obj
                });
                let is_passive = nodes[relative].features.iter().any(|f| {
                    f.name == FeatureName::VOICE && f.values.iter().any(|v| v.as_str() == "Pass")
                });
                let valency = self.valency_of(&words[relative], language);
                let person_rules_it_out =
                    valency.is_none() && is_first_or_second_person(&words[relative]);
                let relation = if with_subject {
                    UniversalRelation::Obj
                } else if governs_an_object || is_passive {
                    UniversalRelation::Nsubj
                } else if valency == Some(true) || person_rules_it_out {
                    UniversalRelation::Obj
                } else {
                    UniversalRelation::Nsubj
                };
                self.attach(nodes, marker, relative, relation);
                self.attach(nodes, relative, noun, UniversalRelation::Acl);
                continue;
            }
            // Coordination: "the cat and the dog". In a language that marks
            // with particles, the marker before the second noun is written
            // before it and belongs to it -- 山梨県 + と + 静岡県 -- while the
            // marker after that noun is the second noun's own: 静岡県 + に.
            // In verb-last particle languages (Japanese `と`), only consume
            // `Cconj` as NP coordination when another noun phrase follows
            // (`山梨県と静岡県`); otherwise leave `と` to `particle_clause_inner`
            // so comitative `犬と走る` parses as `Obl` + `Case` (`uast:with`).
            if words.get(*at).is_some_and(|word| {
                word.upos == UPos::Cconj
                    && word.concept.as_ref().map(|c| c.as_str()) != Some("uast:but")
            }) && !words.get(*at + 1).is_some_and(|w| {
                w.concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:quest_ce_expl")
            }) && (ClauseOrder::of(self.profile) != ClauseOrder::VerbLast
                || self.starts_noun_phrase(words, *at + 1))
            {
                let saved_at = *at;
                let saved_nodes = nodes.to_vec();
                let conjunction = *at;
                *at += 1;
                let other = self.noun_phrase_inner(
                    words,
                    nodes,
                    at,
                    language,
                    stop_before_predicative_adj,
                    after_predicate,
                )?;
                let followed_by_clause_pred = after_predicate
                    && words.get(*at).is_some_and(|next| {
                        matches!(next.upos, UPos::Verb | UPos::Aux)
                            || (next.upos == UPos::Part
                                && next
                                    .features
                                    .iter()
                                    .any(|f| f.name == FeatureName::POLARITY))
                            || (next.upos == UPos::Pron && self.clitic_inflection(next).is_some())
                            || (!self.profile.predicate.needs_a_verb() && next.upos == UPos::Adj)
                    });
                if followed_by_clause_pred {
                    *at = saved_at;
                    nodes.clone_from_slice(&saved_nodes);
                    break;
                }
                self.attach(nodes, conjunction, other, UniversalRelation::Cc);
                // 静岡県に: in a language that marks its phrases with
                // particles, the particle right after the second noun marks
                // that noun, not the phrase the two make. English's "on" after
                // "and the cat" is the preposition of the next phrase, and is
                // left where the positional reader expects it.
                let next = *at;
                if self.profile.case_marking.marks()
                    && words.get(next).is_some_and(|word| word.upos == UPos::Adp)
                {
                    self.attach(nodes, next, other, UniversalRelation::Case);
                    *at += 1;
                }
                self.attach(nodes, other, noun, UniversalRelation::Conj);
                continue;
            }
            break;
        }
        Ok(noun)
    }

    /// The words as nodes, read as one clause.
    fn read(
        &self,
        words: Vec<Word>,
        multiword_tokens: Vec<MultiwordToken>,
        punctuation: Vec<(String, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
        let mut nodes: Vec<SyntacticWord> = words
            .iter()
            .map(|word| SyntacticWord {
                form: word.form.clone(),
                lemma: Some(word.lemma.clone()),
                upos: word.upos,
                xpos: None,
                features: word.features.clone(),
                head: None,
                relation: "dep".parse().expect("a relation"),
                span: word.span,
                misc: None,
                concept: word.concept.clone(),
                morphemes: word.morphemes.clone(),
            })
            .collect();

        let is_question = punctuation
            .iter()
            .any(|(mark, _)| matches!(mark.as_str(), "?" | "？" | "؟"));
        let is_exclamation = punctuation
            .iter()
            .any(|(mark, _)| matches!(mark.as_str(), "!" | "！"));
        let mut at = 0;
        let root = self.clause_inner(
            &words,
            &mut nodes,
            &mut at,
            true,
            is_question,
            is_exclamation,
            language,
        )?;
        self.predicate_agreement(&words, &mut nodes, root, language)?;
        while words.get(at).is_some_and(|word| word.upos == UPos::Sconj) {
            let mark = at;
            at += 1;
            let sconj_cnd = if language.as_str().split('-').next() == Some("ru")
                && words.get(at).is_some_and(is_cnd_part)
            {
                let c = at;
                at += 1;
                Some(c)
            } else {
                None
            };
            let is_without = words[mark]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:without")
                || words[mark].lemma.eq_ignore_ascii_case("without");
            let is_after_gerund = (words[mark]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:after")
                || words[mark].lemma.eq_ignore_ascii_case("after"))
                && words.get(at).is_some_and(|w| {
                    w.upos == UPos::Verb
                        && w.features.iter().any(|f| {
                            f.name == FeatureName::VERB_FORM
                                && f.values
                                    .iter()
                                    .any(|v| matches!(v.as_str(), "Part" | "Ger"))
                        })
                });
            let is_in_order_to = words[mark]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:in_order_to");
            if is_in_order_to && is_xcomp_inf_adj(&words[root]) {
                return Err(LanguageError::new(
                    "purpose clause cannot replace an adjective's governed infinitival complement",
                ));
            }
            let sub = if is_without || is_after_gerund {
                self.gerund_clause(&words, &mut nodes, &mut at, language)?
            } else if is_in_order_to {
                self.purpose_inf_clause(&words, &mut nodes, &mut at, language)?
            } else if self.profile.order.verb_second {
                self.v2_subordinate_clause(&words, &mut nodes, &mut at, language)?
            } else {
                self.clause(&words, &mut nodes, &mut at, true, language)?
            };
            self.predicate_agreement(&words, &mut nodes, sub, language)?;
            if let Some(cnd_idx) = sconj_cnd {
                let has_past_carrier = nodes[sub].features.iter().any(|f| {
                    f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
                }) || nodes.iter().any(|dep| {
                    dep.head == Some(sub)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Cop | UniversalRelation::Aux
                        )
                        && dep.features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        })
                });
                let already_has_cnd = nodes.iter().any(|dep| {
                    dep.head == Some(sub)
                        && dep
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:cnd_part")
                });
                if !has_past_carrier || already_has_cnd {
                    return Err(LanguageError::new(
                        "Russian conditional particle `бы` after subordinator requires a single past-tense carrier",
                    ));
                }
                self.attach(&mut nodes, cnd_idx, sub, UniversalRelation::Aux);
            }
            if language.as_str().split('-').next() == Some("ru")
                && words[mark]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:while")
                && clause_is_negated(&nodes, sub)
                && promote_russian_poka_ne_to_until(&mut nodes, sub)?
            {
                nodes[mark].concept = Some("uast:until".parse().expect("uast:until"));
            }
            // When `when` (`uast:when_sconj`, e.g. EN `when`, RU `когда`, FR
            // `quand`, EO `kiam`) immediately follows an objectless `ask`/`know`
            // matrix verb (`The child asks when the dog reads the book.`,
            // `Ребёнок знает, когда собака читает книгу.`), reject the temporal
            // `Advcl` reading when the token also has an interrogative `Adv`
            // reading so `try_word_readings` parses it as an indirect `wh` `Ccomp`.
            if words[mark]
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:when_sconj")
                && nodes[root].upos == UPos::Verb
                && words[root]
                    .concept
                    .as_ref()
                    .is_some_and(|c| matches!(c.as_str(), "uast:ask" | "uast:know"))
                && !nodes.iter().any(|dep| {
                    dep.head == Some(root)
                        && matches!(
                            dep.relation.relation,
                            UniversalRelation::Obj
                                | UniversalRelation::Ccomp
                                | UniversalRelation::Xcomp
                        )
                })
            {
                let mark_lower = words[mark].form.to_lowercase();
                let lang_base = language.as_str().split('-').next();
                let has_int_adv = self.catalog.lexicon.iter().any(|entry| {
                    entry.language.as_str().split('-').next() == lang_base
                        && entry.upos == Some(UPos::Adv)
                        && entry.inflections.iter().any(|inf| {
                            inf.form.to_lowercase() == mark_lower
                                && inf.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Int")
                                })
                        })
                });
                if has_int_adv {
                    return Err(LanguageError::new(
                        "temporal `when` after objectless `ask`/`know` parses as indirect interrogative `Ccomp`",
                    ));
                }
            }
            self.attach(&mut nodes, mark, sub, UniversalRelation::Mark);
            self.attach(&mut nodes, sub, root, UniversalRelation::Advcl);
        }
        // Sentence-final question particles in SVO languages (e.g. Chinese `吗`)
        // attach to the clause root as `discourse` and mark `Mood=Int`.
        if words.get(at).is_some_and(|word| {
            word.upos == UPos::Part
                && (word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:q_particle")
                    || word.features.iter().any(|f| {
                        f.name == FeatureName::PRON_TYPE
                            && f.values.iter().any(|v| v.as_str() == "Int")
                    }))
        }) {
            let particle = at;
            at += 1;
            self.attach(&mut nodes, particle, root, UniversalRelation::Discourse);
            add_mood_int(&mut nodes[root].features);
        }
        self.case_from_relation(&words, &mut nodes, language)?;
        // Disambiguate two-way directional vs stative prepositions (`ru` `в`,
        // `de` `in`, `eo` `en`, `fr` `dans`, `es` `a`) and directional `where`
        // (`uast:where` modifying `uast:go` -> `uast:whither`) from resolved
        // nominal case and motion-verb semantics.
        {
            let lang_base = language.as_str().split('-').next().unwrap_or("");
            let into_concept: uast_core::ConceptId = "uast:into".parse().expect("uast:into");
            let in_concept: uast_core::ConceptId = "uast:in".parse().expect("uast:in");
            let whither_concept: uast_core::ConceptId =
                "uast:whither".parse().expect("uast:whither");
            let subj_concord_concept: uast_core::ConceptId =
                "uast:subj_concord".parse().expect("uast:subj_concord");
            let source_has_subj_concord = self.catalog.lexicon.iter().any(|entry| {
                entry.language.is_compatible_with(language)
                    && entry.concepts.contains(&subj_concord_concept)
            });
            let source_has_whither = self.catalog.lexicon.iter().any(|entry| {
                entry.language.is_compatible_with(language)
                    && entry.concepts.contains(&whither_concept)
            });
            for idx in 0..nodes.len() {
                if source_has_subj_concord
                    && nodes[idx].upos == UPos::Aux
                    && nodes[idx].concept.is_none()
                {
                    if nodes[idx].relation.relation == UniversalRelation::Cop {
                        nodes[idx].concept = Some(uast_core::ConceptId::COPULA);
                    } else if nodes[idx].relation.relation == UniversalRelation::Aux {
                        nodes[idx].concept = Some(subj_concord_concept.clone());
                        if let Some(head_idx) = nodes[idx].head
                            && nodes[head_idx].upos == UPos::Verb
                            && let Some(aux_tense) = nodes[idx]
                                .features
                                .iter()
                                .find(|f| f.name == FeatureName::TENSE)
                                .cloned()
                        {
                            nodes[head_idx]
                                .features
                                .retain(|f| f.name != FeatureName::TENSE);
                            nodes[head_idx].features.push(aux_tense);
                        }
                    }
                }
                if !source_has_whither
                    && nodes[idx].upos == UPos::Adv
                    && nodes[idx]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:where")
                    && nodes[idx].relation.relation == UniversalRelation::Advmod
                    && nodes[idx].head.is_some_and(|h| {
                        nodes[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:go")
                    })
                {
                    nodes[idx].concept = Some(whither_concept.clone());
                }
                if nodes[idx].relation.relation != UniversalRelation::Case
                    || nodes[idx].upos != UPos::Adp
                {
                    continue;
                }
                let Some(owner) = nodes[idx].head else {
                    continue;
                };
                let adp_lemma = nodes[idx]
                    .lemma
                    .as_deref()
                    .unwrap_or(&nodes[idx].form)
                    .to_lowercase();
                let is_two_way_case = (lang_base == "ru"
                    && matches!(adp_lemma.as_str(), "в" | "во"))
                    || (lang_base == "de" && adp_lemma == "in")
                    || (lang_base == "eo" && adp_lemma == "en");
                if is_two_way_case {
                    let static_val = match lang_base {
                        "ru" => "Loc",
                        "de" => "Dat",
                        "eo" => "Nom",
                        _ => "",
                    };
                    let mut acc_possible = true;
                    let mut static_possible = true;
                    let mut saw_case = false;
                    for (j, dep) in nodes.iter().enumerate() {
                        let in_np = j == owner
                            || (dep.head == Some(owner)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Det | UniversalRelation::Amod
                                ));
                        if !in_np {
                            continue;
                        }
                        if let Some(cf) = dep.features.iter().find(|f| f.name == FeatureName::CASE)
                        {
                            saw_case = true;
                            if !cf.values.iter().any(|v| v.as_str() == "Acc") {
                                acc_possible = false;
                            }
                            if !cf.values.iter().any(|v| v.as_str() == static_val) {
                                static_possible = false;
                            }
                        }
                    }
                    if saw_case && acc_possible && !static_possible {
                        nodes[idx].concept = Some(into_concept.clone());
                    } else if saw_case && static_possible && !acc_possible {
                        nodes[idx].concept = Some(in_concept.clone());
                    }
                } else if lang_base == "fr" && adp_lemma == "dans" {
                    let on_go = nodes[owner].head.is_some_and(|h| {
                        nodes[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:go")
                    });
                    nodes[idx].concept = Some(if on_go {
                        into_concept.clone()
                    } else {
                        in_concept.clone()
                    });
                } else if lang_base == "es"
                    && adp_lemma == "a"
                    && nodes[owner].relation.relation == UniversalRelation::Obl
                {
                    nodes[idx].concept = Some("uast:to".parse().expect("uast:to"));
                } else if (lang_base == "de" && adp_lemma == "über")
                    || (lang_base == "es" && adp_lemma == "sobre")
                {
                    // Only assign topic `uast:about` when `über` (+ Acc in German)
                    // or `sobre` governs an `Obl` on a topic-taking predicate
                    // (`speak`/`think`/`know`/`read`/`ask`/`learn`/`say`).
                    // Spatial/copular uses (`El gato está sobre el libro.`,
                    // `Das Kind ist über dem Hund.`) keep spatial meaning or
                    // stay unresolved rather than becoming speech topics.
                    let on_topic_verb = nodes[owner].relation.relation == UniversalRelation::Obl
                        && nodes[owner].head.is_some_and(|h| {
                            nodes[h].concept.as_ref().is_some_and(|c| {
                                matches!(
                                    c.as_str(),
                                    "uast:speak"
                                        | "uast:think"
                                        | "uast:know"
                                        | "uast:read"
                                        | "uast:ask"
                                        | "uast:learn"
                                        | "uast:say"
                                )
                            })
                        });
                    if lang_base == "de" {
                        let mut acc_possible = true;
                        let mut dat_possible = true;
                        let mut saw_case = false;
                        for (j, dep) in nodes.iter().enumerate() {
                            let in_np = j == owner
                                || (dep.head == Some(owner)
                                    && matches!(
                                        dep.relation.relation,
                                        UniversalRelation::Det | UniversalRelation::Amod
                                    ));
                            if !in_np {
                                continue;
                            }
                            if let Some(cf) =
                                dep.features.iter().find(|f| f.name == FeatureName::CASE)
                            {
                                saw_case = true;
                                if !cf.values.iter().any(|v| v.as_str() == "Acc") {
                                    acc_possible = false;
                                }
                                if !cf.values.iter().any(|v| v.as_str() == "Dat") {
                                    dat_possible = false;
                                }
                            }
                        }
                        if on_topic_verb && (!saw_case || acc_possible) {
                            nodes[idx].concept = Some("uast:about".parse().expect("uast:about"));
                        } else if saw_case && dat_possible && !acc_possible {
                            nodes[idx].concept = Some("uast:over".parse().expect("uast:over"));
                        }
                    } else if on_topic_verb {
                        nodes[idx].concept = Some("uast:about".parse().expect("uast:about"));
                    } else if nodes[owner].relation.relation == UniversalRelation::Root
                        || nodes[owner].head.is_none()
                        || nodes.iter().any(|dep| {
                            dep.head == Some(owner)
                                && dep.relation.relation == UniversalRelation::Cop
                        })
                    {
                        nodes[idx].concept = Some("uast:on".parse().expect("uast:on"));
                    }
                } else if matches!(lang_base, "fr" | "es") && adp_lemma == "de" {
                    if nodes[owner].relation.relation == UniversalRelation::Nmod {
                        nodes[idx].concept = Some("uast:of".parse().expect("uast:of"));
                    } else if nodes[owner].relation.relation == UniversalRelation::Obl
                        && nodes[owner].head.is_some_and(|h| {
                            nodes[h].concept.as_ref().is_some_and(|c| {
                                matches!(c.as_str(), "uast:go" | "uast:come" | "uast:run")
                            })
                        })
                    {
                        nodes[idx].concept = Some("uast:from".parse().expect("uast:from"));
                    }
                } else if (lang_base == "de" && adp_lemma == "von")
                    || (lang_base == "eo" && adp_lemma == "de")
                {
                    if nodes[owner].relation.relation == UniversalRelation::Nmod {
                        nodes[idx].concept = Some("uast:of".parse().expect("uast:of"));
                    } else if nodes[owner].relation.relation == UniversalRelation::Obl {
                        nodes[idx].concept = Some("uast:by_agent".parse().expect("uast:by_agent"));
                    }
                }
            }
        }
        // Normalize prepositional recipients (`to the child`, `à l'enfant`,
        // `al niño`, `al la infano`) on ditransitive verbs (`uast:give`) from
        // `Obl` to `Iobj` so double-object (`gives the child the book`,
        // `даёт ребёнку книгу`, `gibt dem Kind das Buch`) and prepositional
        // ditransitives share a single canonical semantic frame.
        {
            let recipient_promotes: Vec<usize> = (0..nodes.len())
                .filter(|&owner| {
                    if nodes[owner].relation.relation != UniversalRelation::Obl {
                        return false;
                    }
                    let Some(verb_idx) = nodes[owner].head else {
                        return false;
                    };
                    if !is_ditransitive_verb(&words[verb_idx]) {
                        return false;
                    }
                    let already_has_iobj = nodes.iter().any(|dep| {
                        dep.head == Some(verb_idx)
                            && dep.relation.relation == UniversalRelation::Iobj
                    });
                    if already_has_iobj {
                        return false;
                    }
                    nodes.iter().any(|dep| {
                        dep.head == Some(owner)
                            && dep.relation.relation == UniversalRelation::Case
                            && dep
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:to")
                    })
                })
                .collect();
            for owner in recipient_promotes {
                nodes[owner].relation.relation = UniversalRelation::Iobj;
            }
        }
        // Spanish `ser listo` means "clever/smart", whereas only `estar listo`
        // means "ready" (`uast:ready`); clear `uast:ready` when `listo` takes
        // `ser` (`ConceptId::COPULA`) rather than `estar` (`uast:loc_copula`).
        if language.as_str().split('-').next() == Some("es") {
            let clear_ser_listo: Vec<usize> = (0..nodes.len())
                .filter(|&idx| {
                    nodes[idx].upos == UPos::Adj
                        && nodes[idx].lemma.as_deref() == Some("listo")
                        && nodes[idx]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:ready")
                        && nodes.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Cop
                                && dep.lemma.as_deref() == Some("ser")
                        })
                })
                .collect();
            for idx in clear_ser_listo {
                nodes[idx].concept = Some("uast:clever".parse().expect("uast:clever"));
            }
        }
        self.resolve_reflexive_binding(&mut nodes)?;
        self.normalize_modal_negation_semantics(&mut nodes, language);
        self.finish(
            &forms,
            words.len(),
            nodes,
            at,
            root,
            punctuation,
            multiword_tokens,
        )
    }

    /// Resolves each noun phrase jointly after roles are known, retaining
    /// parser-added features and refusing contradictory or ambiguous agreement.
    fn case_from_relation(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        let base_lang = language.as_str().split('-').next();
        // Resolve polysemous additive/equative adverbs (e.g. French `aussi`
        // carrying both `uast:also` and `uast:equative_as`) to `uast:also`
        // whenever they were not licensed as equative (`Degree=Equ`) with an
        // equative standard.
        for idx in 0..nodes.len() {
            if nodes[idx].concept.is_none()
                && nodes[idx].relation.relation == UniversalRelation::Advmod
                && self.has_lexicon_concept(&words[idx], "uast:also")
                && self.has_lexicon_concept(&words[idx], "uast:equative_as")
            {
                nodes[idx].concept = Some("uast:also".parse().expect("uast:also"));
            }
        }
        let gen_case: Feature = "Case=Gen".parse().expect("Case=Gen");
        let dat_case: Feature = "Case=Dat".parse().expect("Case=Dat");
        let ins_case: Feature = "Case=Ins".parse().expect("Case=Ins");
        let par_case: Feature = "Case=Par".parse().expect("Case=Par");
        let nom_case: Feature = "Case=Nom".parse().expect("Case=Nom");
        let erg_case: Feature = "Case=Erg".parse().expect("Case=Erg");
        let ind_def: Feature = "Definite=Ind".parse().expect("Definite=Ind");
        // Reject redundant negation particle alongside inherently negative
        // Russian predicative modal `нельзя` (`*Собаке не нельзя видеть дом.`).
        if base_lang == Some("ru") {
            for (idx, node) in nodes.iter().enumerate() {
                if node.relation.relation == UniversalRelation::Aux
                    && node.lemma.as_deref() == Some("нельзя")
                    && let Some(head) = node.head
                {
                    let has_extra_neg = nodes.iter().enumerate().any(|(j, dep)| {
                        j != idx
                            && (dep.head == Some(head) || dep.head == Some(idx))
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|v| v.as_str() == "Neg")
                            })
                    });
                    if has_extra_neg {
                        return Err(LanguageError::new(
                            "Russian `нельзя` is already negative and cannot take a second `не`",
                        ));
                    }
                }
            }
        }
        for noun in 0..nodes.len() {
            if self.profile.agreement.agrees(&nodes[noun].relation) {
                continue;
            }
            let is_ergative_verb = (matches!(base_lang, Some("eu" | "bo"))
                && nodes[noun]
                    .head
                    .is_some_and(|head| nodes[head].upos == UPos::Verb))
                || (base_lang == Some("kl")
                    && nodes[noun].head.is_some_and(|head| {
                        nodes[head].upos == UPos::Verb
                            && (nodes.iter().any(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Obj
                            }) || self
                                .catalog
                                .lexicon
                                .get(words[head].lexeme_index)
                                .is_some_and(|lex| lex.valency == uast_core::Valency::Transitive))
                    }));
            let is_georgian_past_verb = matches!(base_lang, Some("ka" | "ne"))
                && nodes[noun].head.is_some_and(|head| {
                    nodes[head].upos == UPos::Verb
                        && nodes[head].features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        })
                });
            let head_is_negated = nodes[noun].head.is_some_and(|head| {
                nodes[head].features.iter().any(|f| {
                    f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
                }) || nodes.iter().any(|dep| {
                    dep.head == Some(head)
                        && dep.features.iter().any(|f| {
                            f.name == FeatureName::POLARITY
                                && f.values.iter().any(|v| v.as_str() == "Neg")
                        })
                })
            });
            let is_gen_negated_obj = matches!(base_lang, Some("pl" | "lt"))
                && nodes[noun].relation.relation == UniversalRelation::Obj
                && head_is_negated;
            let is_par_negated_obj = base_lang == Some("fi")
                && nodes[noun].relation.relation == UniversalRelation::Obj
                && head_is_negated;
            // Turkish differential object marking: definite/specific objects take
            // overt accusative (`kitabı`), while bare indefinite objects stay
            // unmarked (`kitap`, `Case=Nom` form with `Definite=Ind`).
            let is_turkish_unmarked_obj = base_lang == Some("tr")
                && nodes[noun].relation.relation == UniversalRelation::Obj
                && self
                    .catalog
                    .lexicon
                    .get(words[noun].lexeme_index)
                    .is_some_and(|entry| {
                        let matching: Vec<_> =
                            entry.matching_inflections(&nodes[noun].form).collect();
                        !matching.is_empty()
                            && !matching.iter().any(|infl| {
                                infl.features.iter().any(|f| {
                                    f.name == FeatureName::CASE
                                        && f.values.iter().any(|v| v.as_str() == "Acc")
                                })
                            })
                            && matching.iter().any(|infl| {
                                infl.features.iter().any(|f| {
                                    f.name == FeatureName::CASE
                                        && f.values.iter().any(|v| v.as_str() == "Nom")
                                })
                            })
                    });
            let is_ru_cmp_gen_obl = base_lang == Some("ru")
                && nodes[noun].relation.relation == UniversalRelation::Obl
                && !nodes.iter().any(|dep| {
                    dep.head == Some(noun) && dep.relation.relation == UniversalRelation::Case
                })
                && nodes[noun].head.is_some_and(|head| {
                    nodes[head].upos == UPos::Adj
                        && nodes[head].features.iter().any(|f| {
                            f.name == FeatureName::DEGREE
                                && f.values.iter().any(|v| v.as_str() == "Cmp")
                        })
                });
            let is_de_als_obl = nodes[noun].relation.relation == UniversalRelation::Obl
                && nodes.iter().any(|dep| {
                    dep.head == Some(noun)
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.concept.as_ref().is_some_and(|c| {
                            (base_lang == Some("de")
                                && matches!(c.as_str(), "uast:than" | "uast:as_standard"))
                                || (base_lang == Some("ru") && c.as_str() == "uast:as_standard")
                        })
                });
            // Resolve coordinated nominal (`Conj`) to its coordination head so
            // dative-experiencer modals (`Собаке и ребёнку можно видеть дом.`)
            // govern every conjunct uniformly.
            let mut role_node = noun;
            let mut steps = 0;
            while steps < nodes.len()
                && nodes[role_node].relation.relation == UniversalRelation::Conj
                && let Some(h) = nodes[role_node].head
                && h < nodes.len()
                && matches!(nodes[h].upos, UPos::Noun | UPos::Propn | UPos::Pron)
            {
                role_node = h;
                steps += 1;
            }
            let is_ru_gen_obj_verb = base_lang == Some("ru")
                && nodes[role_node].relation.relation == UniversalRelation::Obj
                && nodes[role_node].head.is_some_and(|head| {
                    crate::governs_genitive_object(
                        "ru",
                        nodes[head].concept.as_ref(),
                        nodes[head].lemma.as_deref(),
                    )
                });
            let is_ru_have_head = base_lang == Some("ru")
                && nodes[role_node].relation.relation == UniversalRelation::Obj
                && nodes[role_node].head.is_some_and(|head| {
                    nodes[head].lemma.as_deref() != Some("иметь")
                        && nodes[head]
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist"))
                });
            let is_ru_have_neg_obj = is_ru_have_head && head_is_negated;
            let is_ru_have_aff_obj = is_ru_have_head && !head_is_negated;
            let is_ru_like_subj = nodes[role_node].relation.relation == UniversalRelation::Nsubj
                && nodes[role_node].head.is_some_and(|head| {
                    let h = &nodes[head];
                    (base_lang == Some("ru")
                        && (h
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                            || matches!(h.lemma.as_deref(), Some("нравиться" | "нужен"))))
                        || (base_lang == Some("es")
                            && (h
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                                || h.lemma.as_deref() == Some("gustar")))
                });
            let is_ru_like_obj = nodes[role_node].relation.relation == UniversalRelation::Obj
                && nodes[role_node].head.is_some_and(|head| {
                    let h = &nodes[head];
                    (base_lang == Some("eo")
                        && h.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:exist"))
                        || (base_lang == Some("ru")
                            && (h
                                .concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                                || matches!(h.lemma.as_deref(), Some("нравиться" | "нужен"))))
                        || (base_lang == Some("es")
                            && (h
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                                || h.lemma.as_deref() == Some("gustar")))
                });
            let is_dat_obj_verb = base_lang.is_some_and(|base| {
                nodes[role_node].relation.relation == UniversalRelation::Obj
                    && nodes[role_node].head.is_some_and(|head| {
                        crate::governs_dative_object(
                            base,
                            nodes[head].concept.as_ref(),
                            nodes[head].lemma.as_deref(),
                        )
                    })
            });
            let is_ru_ins_obj_verb = base_lang == Some("ru")
                && nodes[role_node].relation.relation == UniversalRelation::Obj
                && nodes[role_node].head.is_some_and(|head| {
                    crate::governs_instrumental_object(
                        "ru",
                        nodes[head].concept.as_ref(),
                        nodes[head].lemma.as_deref(),
                    )
                });
            let is_ce_dat_subj = matches!(base_lang, Some("ce" | "inh" | "av" | "lez"))
                && nodes[noun].relation.relation == UniversalRelation::Nsubj
                && nodes[noun].head.is_some_and(|head| {
                    nodes[head].upos == UPos::Verb
                        && (nodes[head]
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:see")
                            || matches!(
                                nodes[head].lemma.as_deref(),
                                Some("га" | "бихьизе" | "акун")
                            ))
                });
            let is_ce_erg_subj = matches!(base_lang, Some("ce" | "inh" | "av" | "lez"))
                && !is_ce_dat_subj
                && nodes[noun].relation.relation == UniversalRelation::Nsubj
                && nodes[noun]
                    .head
                    .is_some_and(|head| nodes[head].upos == UPos::Verb);
            let is_ru_dative_experiencer_subj = base_lang == Some("ru")
                && nodes[role_node].relation.relation == UniversalRelation::Nsubj
                && nodes[role_node].head.is_some_and(|head| {
                    nodes.iter().any(|dep| {
                        dep.head == Some(head)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.lemma.as_deref().is_some_and(|l| {
                                matches!(l, "можно" | "нельзя" | "нужно" | "следует")
                            })
                    })
                });
            let case_adp_owner = if nodes.iter().any(|dep| {
                dep.head == Some(noun)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
            }) {
                Some(noun)
            } else if role_node != noun
                && nodes.iter().any(|dep| {
                    dep.head == Some(role_node)
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.upos == UPos::Adp
                })
            {
                Some(role_node)
            } else {
                None
            };
            let has_case_adp = case_adp_owner.is_some();
            if base_lang == Some("ru")
                && nodes[noun].upos == UPos::Pron
                && matches!(nodes[noun].lemma.as_deref(), Some("он" | "она" | "они"))
            {
                let is_pre_form = nodes[noun].features.iter().any(|f| {
                    f.name.as_str() == "PrepCase" && f.values.iter().any(|v| v.as_str() == "Pre")
                });
                let is_nom_form = matches!(
                    nodes[noun].form.to_lowercase().as_str(),
                    "он" | "она" | "они"
                );
                if has_case_adp && !is_pre_form && !is_nom_form {
                    return Err(LanguageError::new(format!(
                        "Russian 3rd-person pronoun {:?} after a preposition requires epenthetic `н-` form",
                        nodes[noun].form
                    )));
                }
                if !has_case_adp && is_pre_form {
                    return Err(LanguageError::new(format!(
                        "Russian prepositional pronoun {:?} requires a governing preposition",
                        nodes[noun].form
                    )));
                }
            }
            let ru_num_dep = (base_lang == Some("ru")
                && !has_case_adp
                && !is_ru_dative_experiencer_subj
                && !is_ru_like_subj
                && !is_ru_gen_obj_verb
                && !is_ru_have_neg_obj
                && !is_dat_obj_verb
                && !is_ru_ins_obj_verb
                && matches!(
                    nodes[noun].relation.relation,
                    UniversalRelation::Nsubj | UniversalRelation::Obj
                ))
            .then(|| {
                nodes.iter().enumerate().find_map(|(dep_idx, dep)| {
                    (dep.head == Some(noun)
                        && dep.relation.relation == UniversalRelation::Nummod
                        && dep.concept.as_ref().is_some_and(|c| {
                            matches!(
                                c.as_str(),
                                "uast:two" | "uast:three" | "uast:four" | "uast:five"
                            )
                        }))
                    .then_some(dep_idx)
                })
            })
            .flatten();
            let adp_case = base_lang.and_then(|lb| {
                let owner = case_adp_owner?;
                nodes.iter().find_map(|dep| {
                    (dep.head == Some(owner)
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.upos == UPos::Adp)
                        .then(|| {
                            let adp_lemma =
                                dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase();
                            crate::realizer::adposition_allowed_cases(lb, &adp_lemma)
                        })
                        .flatten()
                })
            });
            let is_ru_num_gen = ru_num_dep.is_some();
            let case = if is_gen_negated_obj
                || is_ru_cmp_gen_obl
                || is_ru_num_gen
                || is_ru_gen_obj_verb
                || is_ru_have_neg_obj
            {
                Some(&gen_case)
            } else if is_ru_ins_obj_verb {
                Some(&ins_case)
            } else if is_ru_dative_experiencer_subj
                || is_ru_like_subj
                || is_dat_obj_verb
                || is_ce_dat_subj
            {
                Some(&dat_case)
            } else if is_par_negated_obj {
                Some(&par_case)
            } else if (is_georgian_past_verb || is_ergative_verb || is_ce_erg_subj)
                && nodes[noun].relation.relation == UniversalRelation::Nsubj
            {
                Some(&erg_case)
            } else if (is_georgian_past_verb
                && nodes[noun].relation.relation == UniversalRelation::Obj)
                || is_turkish_unmarked_obj
                || is_de_als_obl
                || is_ru_have_aff_obj
                || is_ru_like_obj
            {
                Some(&nom_case)
            } else if let Some(ref governed) = adp_case {
                Some(governed)
            } else {
                self.profile
                    .case
                    .iter()
                    .find(|(relation, _)| *relation == nodes[role_node].relation.relation)
                    .map(|(_, case)| case)
            };
            if case.is_none() && !matches!(nodes[noun].upos, UPos::Noun | UPos::Propn | UPos::Pron)
            {
                continue;
            }
            let (marked, candidates) = self.nominal_readings(words, nodes, noun, language, case)?;
            let mut resolve_marked = self.profile.agreement.marked.clone();
            if base_lang == Some("ru") && !resolve_marked.contains(&FeatureName::ANIMACY) {
                resolve_marked.push(FeatureName::ANIMACY);
            }
            let reading = match NominalReading::resolve(&candidates, &resolve_marked) {
                Ok(Some(reading)) => reading,
                Ok(None) => {
                    return Err(LanguageError::new(match case {
                        Some(case) => {
                            format!(
                                "no jointly agreeing {case} reading of {:?}",
                                nodes[noun].form
                            )
                        }
                        None => {
                            format!("no jointly agreeing reading of {:?}", nodes[noun].form)
                        }
                    }));
                }
                Err(_) if !marked => continue,
                Err(error) => return Err(error),
            };
            reading.apply(nodes, words);
            if let Some(num_idx) = ru_num_dep {
                let acc_case: Feature = "Case=Acc".parse().expect("Case=Acc");
                let num_concept = nodes[num_idx]
                    .concept
                    .as_ref()
                    .map(|c| c.as_str())
                    .unwrap_or("");
                let is_paucal = matches!(num_concept, "uast:two" | "uast:three" | "uast:four");
                let noun_entry = self.catalog.lexicon.get(words[noun].lexeme_index);
                let num_entry = self.catalog.lexicon.get(words[num_idx].lexeme_index);
                let noun_has_gen_sing = noun_entry.is_some_and(|entry| {
                    entry.matching_inflections(&nodes[noun].form).any(|inf| {
                        inf.features.iter().any(|f| f.covers(&gen_case))
                            && inf.features.iter().any(|f| {
                                f.name == FeatureName::NUMBER
                                    && f.values.contains(&FeatureValue::SING)
                            })
                    })
                });
                let noun_has_gen_plur = noun_entry.is_some_and(|entry| {
                    entry.matching_inflections(&nodes[noun].form).any(|inf| {
                        inf.features.iter().any(|f| f.covers(&gen_case))
                            && inf.features.iter().any(|f| {
                                f.name == FeatureName::NUMBER
                                    && f.values.contains(&FeatureValue::PLUR)
                            })
                    })
                });
                let is_direct_obj = nodes[noun].relation.relation == UniversalRelation::Obj
                    && !is_ru_have_aff_obj
                    && !is_ru_like_obj;
                let required_num_case = if is_direct_obj { &acc_case } else { &nom_case };
                let is_gen_of_neg_count = is_direct_obj
                    && head_is_negated
                    && noun_has_gen_plur
                    && num_entry.is_some_and(|num_lex| {
                        num_lex
                            .matching_inflections(&nodes[num_idx].form)
                            .any(|inf| inf.features.iter().any(|f| f.covers(&gen_case)))
                    });
                if is_gen_of_neg_count {
                    // Russian genitive of negation (`Собака не видит пяти домов.`,
                    // `Собака не видит двух домов.`, `Собака не видит двух больших домов.`):
                    // numeral, noun, and any attributive adjectives stand in genitive plural.
                    let plur_feat = Feature::new(FeatureName::NUMBER, FeatureValue::PLUR);
                    let amods: Vec<usize> = (0..nodes.len())
                        .filter(|&i| {
                            nodes[i].head == Some(noun)
                                && nodes[i].relation.relation == UniversalRelation::Amod
                                && nodes[i].upos == UPos::Adj
                        })
                        .collect();
                    for amod_idx in amods {
                        if let Some(amod_lex) =
                            self.catalog.lexicon.get(words[amod_idx].lexeme_index)
                        {
                            let marks_case = amod_lex.inflections.iter().any(|inf| {
                                inf.features.iter().any(|f| f.name == FeatureName::CASE)
                            });
                            let marks_number = amod_lex.inflections.iter().any(|inf| {
                                inf.features.iter().any(|f| f.name == FeatureName::NUMBER)
                            });
                            if !marks_case && !marks_number {
                                // Indeclinable/invariant adjective (e.g. `побольше`, `беж`):
                                // retain its unmarked reading without demanding Case/Number.
                                continue;
                            }
                            let has_gen_plur = amod_lex
                                .matching_inflections(&nodes[amod_idx].form)
                                .any(|inf| {
                                    (!marks_case
                                        || inf.features.iter().any(|f| f.covers(&gen_case)))
                                        && (!marks_number
                                            || inf.features.iter().any(|f| f.covers(&plur_feat)))
                                });
                            if !has_gen_plur {
                                return Err(LanguageError::new(format!(
                                    "Russian genitive-of-negation adjective {:?} must be genitive plural",
                                    nodes[amod_idx].form
                                )));
                            }
                            if marks_case {
                                nodes[amod_idx]
                                    .features
                                    .retain(|f| f.name != FeatureName::CASE);
                                nodes[amod_idx].features.push(gen_case.clone());
                            }
                            if marks_number {
                                nodes[amod_idx]
                                    .features
                                    .retain(|f| f.name != FeatureName::NUMBER);
                                nodes[amod_idx].features.push(plur_feat.clone());
                            }
                        }
                    }
                    nodes[num_idx]
                        .features
                        .retain(|f| f.name != FeatureName::CASE);
                    nodes[num_idx].features.push(gen_case.clone());
                    nodes[noun]
                        .features
                        .retain(|f| f.name != FeatureName::NUMBER);
                    nodes[noun].features.push(plur_feat);
                } else if is_paucal {
                    let noun_is_animate = nodes[noun].features.iter().any(|f| {
                        f.name == FeatureName::ANIMACY
                            && f.values.iter().any(|v| v.as_str() == "Anim")
                    }) || noun_entry.is_some_and(|entry| {
                        entry.inflections.iter().any(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::ANIMACY
                                    && f.values.iter().any(|v| v.as_str() == "Anim")
                            })
                        })
                    });
                    if is_direct_obj && noun_is_animate {
                        // Russian animate accusative paucal (`двух детей`, `трёх собак`)
                        // requires the animate-accusative numeral (`двух`/`трёх`/`четырёх`)
                        // + genitive plural noun (`детей`/`собак`), rejecting inanimate
                        // `*два ребёнка`.
                        let num_is_anim_acc = num_entry.is_some_and(|num_lex| {
                            num_lex
                                .matching_inflections(&nodes[num_idx].form)
                                .any(|inf| {
                                    inf.features.iter().any(|f| {
                                        f.name == FeatureName::ANIMACY
                                            && f.values.iter().any(|v| v.as_str() == "Anim")
                                    }) && inf.features.iter().any(|f| f.covers(&acc_case))
                                })
                        });
                        if !num_is_anim_acc || !noun_has_gen_plur {
                            return Err(LanguageError::new(format!(
                                "Russian animate accusative with paucal numeral {:?} requires genitive numeral and genitive plural noun, not {:?}",
                                nodes[num_idx].form, nodes[noun].form
                            )));
                        }
                    } else {
                        let num_matches_role = num_entry.is_some_and(|num_lex| {
                            num_lex
                                .matching_inflections(&nodes[num_idx].form)
                                .any(|inf| {
                                    inf.features.iter().any(|f| f.covers(required_num_case))
                                        && !inf.features.iter().any(|f| {
                                            f.name == FeatureName::ANIMACY
                                                && f.values.iter().any(|v| v.as_str() == "Anim")
                                        })
                                })
                        });
                        if !num_matches_role {
                            return Err(LanguageError::new(format!(
                                "Russian numeral {:?} does not match required {required_num_case} for {:?}",
                                nodes[num_idx].form, nodes[noun].form
                            )));
                        }
                        if !noun_has_gen_sing {
                            return Err(LanguageError::new(format!(
                                "Russian paucal numeral {:?} requires genitive singular, not {:?}",
                                nodes[num_idx].form, nodes[noun].form
                            )));
                        }
                    }
                    // Validate attributive adjectives modifying a Russian paucal
                    // counted noun (`два больших дома`, `две большие/больших книги`):
                    // they take plural genitive (or plural nominative for feminine).
                    let noun_is_fem = nodes[noun].features.iter().any(|f| {
                        f.name == FeatureName::GENDER
                            && f.values.iter().any(|v| v.as_str() == "Fem")
                    });
                    for amod_idx in 0..nodes.len() {
                        if nodes[amod_idx].head == Some(noun)
                            && nodes[amod_idx].relation.relation == UniversalRelation::Amod
                        {
                            let amod_valid = self
                                .catalog
                                .lexicon
                                .get(words[amod_idx].lexeme_index)
                                .is_some_and(|entry| {
                                    entry
                                        .matching_inflections(&nodes[amod_idx].form)
                                        .any(|inf| {
                                            let is_plur = inf.features.iter().any(|f| {
                                                f.name == FeatureName::NUMBER
                                                    && f.values.contains(&FeatureValue::PLUR)
                                            });
                                            let ok_case = inf.features.iter().any(|f| {
                                                f.covers(&gen_case)
                                                    || (noun_is_fem && f.covers(&nom_case))
                                            });
                                            is_plur && ok_case
                                        })
                                });
                            if !amod_valid {
                                return Err(LanguageError::new(format!(
                                    "Russian paucal modifier {:?} must be plural genitive for {:?}",
                                    nodes[amod_idx].form, nodes[noun].form
                                )));
                            }
                            nodes[amod_idx]
                                .features
                                .retain(|f| f.name != FeatureName::NUMBER);
                            nodes[amod_idx]
                                .features
                                .push(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR));
                        }
                    }
                    if let Some(num_lex) = num_entry
                        && let Some(noun_gender) = nodes[noun]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::GENDER)
                    {
                        let form_marks_gender = num_lex
                            .matching_inflections(&nodes[num_idx].form)
                            .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::GENDER));
                        if form_marks_gender
                            && !num_lex
                                .matching_inflections(&nodes[num_idx].form)
                                .any(|inf| {
                                    inf.features.iter().any(|f| f.covers(required_num_case))
                                        && inf.features.iter().any(|f| f.covers(noun_gender))
                                })
                        {
                            return Err(LanguageError::new(format!(
                                "Russian numeral {:?} does not agree in gender with {:?}",
                                nodes[num_idx].form, nodes[noun].form
                            )));
                        }
                    }
                    // Semantically, `два дома` / `две книги` is plural even though
                    // Russian spells the counted noun in genitive singular.
                    nodes[noun]
                        .features
                        .retain(|f| f.name != FeatureName::NUMBER);
                    nodes[noun]
                        .features
                        .push(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR));
                } else {
                    let num_matches_role = num_entry.is_some_and(|num_lex| {
                        num_lex
                            .matching_inflections(&nodes[num_idx].form)
                            .any(|inf| inf.features.iter().any(|f| f.covers(required_num_case)))
                    });
                    if !num_matches_role {
                        return Err(LanguageError::new(format!(
                            "Russian numeral {:?} does not match required {required_num_case} for {:?}",
                            nodes[num_idx].form, nodes[noun].form
                        )));
                    }
                    if !noun_has_gen_plur {
                        return Err(LanguageError::new(format!(
                            "Russian numeral {:?} requires genitive plural, not {:?}",
                            nodes[num_idx].form, nodes[noun].form
                        )));
                    }
                }
            } else if base_lang == Some("ru")
                && let Some(oblique_num_idx) =
                    nodes.iter().enumerate().find_map(|(dep_idx, dep)| {
                        (dep.head == Some(noun)
                            && dep.relation.relation == UniversalRelation::Nummod
                            && dep.concept.as_ref().is_some_and(|c| {
                                matches!(
                                    c.as_str(),
                                    "uast:two" | "uast:three" | "uast:four" | "uast:five"
                                )
                            }))
                        .then_some(dep_idx)
                    })
                && let Some(noun_case) = nodes[noun]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::CASE)
                    .cloned()
            {
                let num_agrees = self
                    .catalog
                    .lexicon
                    .get(words[oblique_num_idx].lexeme_index)
                    .is_some_and(|num_lex| {
                        num_lex
                            .matching_inflections(&nodes[oblique_num_idx].form)
                            .any(|inf| inf.features.iter().any(|f| f.covers(&noun_case)))
                    });
                let noun_is_plur = nodes[noun].features.iter().any(|f| {
                    f.name == FeatureName::NUMBER && f.values.contains(&FeatureValue::PLUR)
                });
                if !num_agrees || !noun_is_plur {
                    return Err(LanguageError::new(format!(
                        "Russian oblique numeral {:?} must agree in {noun_case} with plural noun {:?}",
                        nodes[oblique_num_idx].form, nodes[noun].form
                    )));
                }
                nodes[oblique_num_idx]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
                nodes[oblique_num_idx].features.push(noun_case);
            }
            if is_turkish_unmarked_obj
                && !nodes[noun]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::DEFINITE)
            {
                nodes[noun].features.push(ind_def.clone());
            }
        }
        // Validate Russian short-form passive participle gender/number agreement
        // with its subject (`*Книга написан человеком.`, `*Книга была написан
        // человеком.`), respecting additive vs disjunctive coordination (`Дом или
        // кот найден.`) and quantified neuter singular agreement (`Пять книг
        // найдено.`).
        if base_lang == Some("ru") {
            for (verb_idx, verb) in nodes.iter().enumerate() {
                let is_pass_part = verb.upos == UPos::Verb
                    && verb
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VERB_FORM, &FeatureValue::PART))
                    && verb
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS));
                if !is_pass_part {
                    continue;
                }
                let Some(subj_idx) = nodes.iter().position(|dep| {
                    dep.head == Some(verb_idx) && dep.relation.relation == UniversalRelation::Nsubj
                }) else {
                    continue;
                };
                let verb_num = verb.features.iter().find(|f| f.name == FeatureName::NUMBER);
                let verb_gender = verb.features.iter().find(|f| f.name == FeatureName::GENDER);
                let conjuncts: Vec<usize> = nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(j, dep)| {
                        (dep.head == Some(subj_idx)
                            && dep.relation.relation == UniversalRelation::Conj)
                            .then_some(j)
                    })
                    .collect();
                if !conjuncts.is_empty() {
                    let saw_additive = conjuncts.iter().any(|&c_idx| {
                        nodes.iter().any(|dep| {
                            dep.head == Some(c_idx)
                                && dep.relation.relation == UniversalRelation::Cc
                                && (dep.concept.as_ref().map(|c| c.as_str()) == Some("uast:and")
                                    || dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase()
                                        == "и")
                        })
                    });
                    if saw_additive {
                        let plur = Feature::new(FeatureName::NUMBER, FeatureValue::PLUR);
                        if let Some(vn) = verb_num
                            && plur.intersection(vn).is_none()
                        {
                            return Err(LanguageError::new(format!(
                                "Russian passive participle {:?} must be plural for coordinated subject",
                                verb.form
                            )));
                        }
                    } else {
                        let verb_is_plur =
                            verb_num.is_some_and(|n| n.values.contains(&FeatureValue::PLUR));
                        if !verb_is_plur {
                            let matches_any_disjunct = std::iter::once(subj_idx)
                                .chain(conjuncts.iter().copied())
                                .any(|d_idx| {
                                    let dn = nodes[d_idx]
                                        .features
                                        .iter()
                                        .find(|f| f.name == FeatureName::NUMBER);
                                    let dg = nodes[d_idx]
                                        .features
                                        .iter()
                                        .find(|f| f.name == FeatureName::GENDER);
                                    let num_ok = match (dn, verb_num) {
                                        (Some(a), Some(b)) => a.intersection(b).is_some(),
                                        _ => true,
                                    };
                                    let gen_ok = match (dg, verb_gender) {
                                        (Some(a), Some(b)) => a.intersection(b).is_some(),
                                        _ => true,
                                    };
                                    num_ok && gen_ok
                                });
                            if !matches_any_disjunct {
                                return Err(LanguageError::new(format!(
                                    "Russian passive participle {:?} disagrees with disjunctive subject",
                                    verb.form
                                )));
                            }
                        }
                    }
                    continue;
                }
                // Russian uncoordinated quantified subjects (`Пять книг найдено.`,
                // `Две книги найдено.`) license neuter singular agreement alongside
                // plural, while coordinated subjects (`Пять книг и собака найдены.`)
                // require plural agreement above.
                let subj_has_nummod = nodes.iter().any(|dep| {
                    dep.head == Some(subj_idx) && dep.relation.relation == UniversalRelation::Nummod
                });
                let verb_is_neut_sing = verb_num
                    .is_some_and(|n| n.values.contains(&FeatureValue::SING))
                    && verb_gender.is_some_and(|g| g.values.iter().any(|v| v.as_str() == "Neut"));
                if subj_has_nummod && verb_is_neut_sing {
                    continue;
                }
                let subj_num = nodes[subj_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::NUMBER);
                let subj_gender = nodes[subj_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::GENDER);
                if let (Some(sn), Some(vn)) = (subj_num, verb_num)
                    && sn.intersection(vn).is_none()
                {
                    return Err(LanguageError::new(format!(
                        "Russian passive participle {:?} disagrees in Number with subject {:?}",
                        verb.form, nodes[subj_idx].form
                    )));
                }
                if let (Some(sg), Some(vg)) = (subj_gender, verb_gender)
                    && sg.intersection(vg).is_none()
                {
                    return Err(LanguageError::new(format!(
                        "Russian passive participle {:?} disagrees in Gender with subject {:?}",
                        verb.form, nodes[subj_idx].form
                    )));
                }
            }
        }
        Ok(())
    }

    /// Disambiguates deontic negation scope in the shared semantic layer:
    /// - Prohibition (`□¬P ≡ ¬◊P`): English `must not` / `may not`, Russian
    ///   `не должен`, French `ne doit pas`, Spanish `no debe`, Esperanto
    ///   `ne devas`, and German `darf ... nicht` all normalize to
    ///   `uast:prohibit_modal`.
    /// - Lack of obligation (`¬□P`): German `muss ... nicht` normalizes to
    ///   `uast:lack_obligation_modal` so it is never conflated with prohibition.
    fn normalize_modal_negation_semantics(
        &self,
        nodes: &mut [SyntacticWord],
        language: &LanguageTag,
    ) {
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        let prohibit: uast_core::ConceptId =
            "uast:prohibit_modal".parse().expect("uast:prohibit_modal");
        let lack_obligation: uast_core::ConceptId = "uast:lack_obligation_modal"
            .parse()
            .expect("uast:lack_obligation_modal");
        let may_not_ambiguous: uast_core::ConceptId = "uast:may_not_ambiguous"
            .parse()
            .expect("uast:may_not_ambiguous");
        for idx in 0..nodes.len() {
            if nodes[idx].relation.relation != UniversalRelation::Aux {
                continue;
            }
            let Some(head) = nodes[idx].head else {
                continue;
            };
            let clause_negated = nodes.iter().any(|dep| {
                (dep.head == Some(head) || dep.head == Some(idx))
                    && dep.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
            });
            if !clause_negated {
                continue;
            }
            match nodes[idx].concept.as_ref().map(|c| c.as_str()) {
                Some("uast:must_modal") => {
                    nodes[idx].concept = Some(if lang_base == "de" {
                        lack_obligation.clone()
                    } else {
                        prohibit.clone()
                    });
                }
                Some("uast:may_modal") => {
                    nodes[idx].concept = Some(if lang_base == "de" {
                        prohibit.clone()
                    } else {
                        may_not_ambiguous.clone()
                    });
                }
                Some("uast:need_modal") if lang_base == "ru" => {
                    nodes[idx].concept = Some(lack_obligation.clone());
                }
                _ => {}
            }
        }
    }

    /// Principle A/B reflexive binding: promotes 1st/2nd-person object pronouns
    /// coreferent with their local clause subject (`Ich sehe mich.`, `Je me vois.`,
    /// `Yo me veo.`, `Mi vidas min.`, `Wir sehen uns.`) to `uast:self` + `Reflex=Yes`,
    /// and validates that explicit reflexive pronouns agree in Person/Number with
    /// their local subject (`*I see himself.`, `*The dog sees myself.`).
    fn resolve_reflexive_binding(&self, nodes: &mut [SyntacticWord]) -> Result<(), LanguageError> {
        let reflex_feat: Feature = "Reflex=Yes".parse().expect("Reflex=Yes");
        let self_concept: uast_core::ConceptId = "uast:self".parse().expect("uast:self");
        for idx in 0..nodes.len() {
            if nodes[idx].upos != UPos::Pron
                || !matches!(
                    nodes[idx].relation.relation,
                    UniversalRelation::Obj | UniversalRelation::Iobj | UniversalRelation::Obl
                )
            {
                continue;
            }
            let Some(verb_idx) = nodes[idx].head else {
                continue;
            };
            let Some(subj_idx) = controlling_subject(nodes, verb_idx) else {
                continue;
            };
            let mut subj_conjuncts = Vec::new();
            let mut subj_stack = vec![subj_idx];
            while let Some(curr) = subj_stack.pop() {
                for (c_idx, dep) in nodes.iter().enumerate() {
                    if dep.head == Some(curr)
                        && dep.relation.relation == UniversalRelation::Conj
                        && !subj_conjuncts.contains(&c_idx)
                    {
                        subj_conjuncts.push(c_idx);
                        subj_stack.push(c_idx);
                    }
                }
            }
            let subj_has_and_conj = subj_conjuncts.iter().any(|&c_idx| {
                nodes.iter().any(|cc| {
                    cc.head == Some(c_idx)
                        && cc.relation.relation == UniversalRelation::Cc
                        && (cc.concept.as_ref().map(|c| c.as_str()) == Some("uast:and")
                            || matches!(
                                cc.lemma
                                    .as_deref()
                                    .unwrap_or(&cc.form)
                                    .to_lowercase()
                                    .as_str(),
                                "and" | "und" | "y" | "e" | "et" | "и" | "kaj"
                            ))
                })
            });
            let subj_person = if subj_has_and_conj {
                let mut best_rank: Option<u8> = None;
                for c_idx in std::iter::once(subj_idx).chain(subj_conjuncts.iter().copied()) {
                    let rank = if matches!(nodes[c_idx].upos, UPos::Noun | UPos::Propn) {
                        Some(3)
                    } else {
                        nodes[c_idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                            .and_then(|f| f.values.first())
                            .and_then(|v| match v.as_str() {
                                "1" => Some(1),
                                "2" => Some(2),
                                "3" => Some(3),
                                _ => None,
                            })
                    };
                    if let Some(r) = rank {
                        best_rank = Some(best_rank.map_or(r, |b| b.min(r)));
                    }
                }
                best_rank.map(|r| match r {
                    1 => Feature::new(FeatureName::PERSON, FeatureValue::FIRST),
                    2 => Feature::new(FeatureName::PERSON, FeatureValue::SECOND),
                    _ => Feature::new(FeatureName::PERSON, FeatureValue::THIRD),
                })
            } else if matches!(nodes[subj_idx].upos, UPos::Noun | UPos::Propn) {
                Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD))
            } else {
                nodes[subj_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                    .cloned()
            };
            let subj_number = if subj_has_and_conj {
                Some(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR))
            } else {
                nodes[subj_idx]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                    .cloned()
            };
            let is_reflex = nodes[idx].concept.as_ref() == Some(&self_concept)
                || nodes[idx]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::REFLEX);
            if is_reflex {
                if let Some(ref sp) = subj_person
                    && let Some(rp) = nodes[idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::PERSON)
                    && rp.intersection(sp).is_none()
                {
                    return Err(LanguageError::new(format!(
                        "reflexive pronoun {:?} disagrees in Person with clause subject {:?}",
                        nodes[idx].form, nodes[subj_idx].form
                    )));
                }
                if let Some(ref sn) = subj_number
                    && let Some(rn) = nodes[idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::NUMBER)
                    && rn.intersection(sn).is_none()
                {
                    return Err(LanguageError::new(format!(
                        "reflexive pronoun {:?} disagrees in Number with clause subject {:?}",
                        nodes[idx].form, nodes[subj_idx].form
                    )));
                }
                continue;
            }
            // Promote 1st/2nd-person non-reflexive object pronoun to reflexive
            // when its (Person, Number) matches the local clause subject.
            let obj_person = nodes[idx]
                .features
                .iter()
                .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                .cloned();
            let obj_number = nodes[idx]
                .features
                .iter()
                .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                .cloned();
            let is_1st_or_2nd = obj_person
                .as_ref()
                .is_some_and(|p| p.values.iter().any(|v| matches!(v.as_str(), "1" | "2")));
            if is_1st_or_2nd
                && obj_person == subj_person
                && (obj_number == subj_number || obj_number.is_none())
            {
                nodes[idx].concept = Some(self_concept.clone());
                if !nodes[idx].features.contains(&reflex_feat) {
                    nodes[idx].features.push(reflex_feat.clone());
                }
            }
        }
        Ok(())
    }

    /// Resolves predicate features against the subject they agree with.
    fn predicate_agreement(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        predicate: usize,
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        let predicate_is_nonfinite = nodes[predicate].features.iter().any(|feature| {
            feature.name == FeatureName::VERB_FORM
                && feature
                    .values
                    .iter()
                    .any(|value| matches!(value.as_str(), "Inf" | "Part" | "Ger"))
        });
        let is_invariant_cmp_adj = nodes[predicate].upos == UPos::Adj
            && matches!(language.as_str().split('-').next(), Some("ru" | "de"))
            && nodes[predicate].features.iter().any(|f| {
                f.name == FeatureName::DEGREE && f.values.iter().any(|v| v.as_str() == "Cmp")
            });
        let predicate_agrees = !predicate_is_nonfinite
            && !is_invariant_cmp_adj
            && self
                .profile
                .agreement
                .from_dependent
                .iter()
                .any(|(relation, upos)| {
                    *relation == UniversalRelation::Nsubj && *upos == nodes[predicate].upos
                });
        if !predicate_agrees && nodes[predicate].upos == UPos::Adj {
            nodes[predicate]
                .features
                .retain(|feature| !self.profile.agreement.marked.contains(&feature.name));
        }
        let target = if predicate_agrees {
            Some(predicate)
        } else {
            nodes.iter().position(|word| {
                word.head == Some(predicate)
                    && matches!(
                        word.relation.relation,
                        UniversalRelation::Cop | UniversalRelation::Aux
                    )
                    && self
                        .profile
                        .agreement
                        .from_dependent
                        .iter()
                        .any(|(relation, upos)| {
                            *relation == UniversalRelation::Nsubj && *upos == word.upos
                        })
            })
        };
        let Some(target) = target else { return Ok(()) };
        let is_ru_have = language.as_str().split('-').next() == Some("ru")
            && nodes[predicate].lemma.as_deref() != Some("иметь")
            && nodes[predicate]
                .concept
                .as_ref()
                .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist"));
        if is_ru_have {
            let is_negated = nodes[predicate].features.iter().any(|f| {
                f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
            }) || nodes.iter().any(|dep| {
                dep.head == Some(predicate)
                    && dep.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
            });
            let is_pres = nodes[predicate].features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Pres")
            });
            if is_negated || is_pres {
                return Ok(());
            }
        }
        let lang_base_ag = language.as_str().split('-').next();
        let is_ru_like = (lang_base_ag == Some("ru")
            && (nodes[predicate]
                .concept
                .as_ref()
                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                || matches!(
                    nodes[predicate].lemma.as_deref(),
                    Some("нравиться" | "нужен")
                )))
            || (lang_base_ag == Some("es")
                && (nodes[predicate]
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:like")
                    || nodes[predicate].lemma.as_deref() == Some("gustar")));
        let agrees_with_obj = is_ru_have || is_ru_like;
        let Some(subject) = nodes.iter().position(|word| {
            word.head == Some(predicate)
                && word.relation.relation
                    == if agrees_with_obj {
                        UniversalRelation::Obj
                    } else {
                        UniversalRelation::Nsubj
                    }
        }) else {
            return Ok(());
        };
        if nodes.iter().any(|word| {
            word.head == Some(subject) && word.relation.relation == UniversalRelation::Conj
        }) {
            // Coordinated subjects still validate predicate number agreement:
            // additive coordination (`and`/`и`/`und`/`et`/`y`/`kaj`) requires
            // plural (`Number=Plur`), while disjunctive coordination (`or`/...)
            // between uniformly singular conjuncts requires `Number=Sing`.
            let mut conjuncts = Vec::new();
            let mut stack = vec![subject];
            while let Some(curr) = stack.pop() {
                for (idx, dep) in nodes.iter().enumerate() {
                    if dep.head == Some(curr)
                        && dep.relation.relation == UniversalRelation::Conj
                        && !conjuncts.contains(&idx)
                    {
                        conjuncts.push(idx);
                        stack.push(idx);
                    }
                }
            }
            let saw_additive = conjuncts.iter().any(|&c_idx| {
                nodes.iter().any(|dep| {
                    dep.head == Some(c_idx)
                        && dep.relation.relation == UniversalRelation::Cc
                        && (dep.concept.as_ref().map(|c| c.as_str()) == Some("uast:and")
                            || matches!(
                                dep.lemma
                                    .as_deref()
                                    .unwrap_or(&dep.form)
                                    .to_lowercase()
                                    .as_str(),
                                "and" | "und" | "y" | "e" | "et" | "и" | "kaj"
                            ))
                })
            });
            let saw_disjunctive = !saw_additive
                && conjuncts.iter().any(|&c_idx| {
                    nodes.iter().any(|dep| {
                        dep.head == Some(c_idx)
                            && dep.relation.relation == UniversalRelation::Cc
                            && (dep.concept.as_ref().map(|c| c.as_str()) == Some("uast:or")
                                || matches!(
                                    dep.lemma
                                        .as_deref()
                                        .unwrap_or(&dep.form)
                                        .to_lowercase()
                                        .as_str(),
                                    "or" | "oder" | "o" | "ou" | "или" | "aŭ"
                                ))
                    })
                });
            let expected_number = if saw_additive {
                Some(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR))
            } else if saw_disjunctive {
                let mut common: Option<Feature> = None;
                let mut uniform = true;
                for idx in std::iter::once(subject).chain(conjuncts.iter().copied()) {
                    let num = nodes[idx]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                        .cloned();
                    match (&common, num) {
                        (_, None) => {
                            uniform = false;
                            break;
                        }
                        (None, Some(n)) => common = Some(n),
                        (Some(c), Some(n)) if c != &n => {
                            uniform = false;
                            break;
                        }
                        _ => {}
                    }
                }
                if uniform { common } else { None }
            } else {
                None
            };
            let expected_person: Option<Feature> = if saw_disjunctive {
                // Disjunctive coordination (`You or the dog sees the house.`,
                // `Am I or the dog big?`) follows nearest-conjunct person
                // agreement relative to the agreeing verb/auxiliary.
                let nearest = std::iter::once(subject)
                    .chain(conjuncts.iter().copied())
                    .min_by_key(|&idx| idx.abs_diff(target))
                    .unwrap_or(subject);
                if matches!(nodes[nearest].upos, UPos::Noun | UPos::Propn) {
                    Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD))
                } else {
                    nodes[nearest]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                        .cloned()
                }
            } else {
                let mut highest_person: Option<u8> = None;
                for idx in std::iter::once(subject).chain(conjuncts.iter().copied()) {
                    let p = if matches!(nodes[idx].upos, UPos::Noun | UPos::Propn) {
                        Some(3)
                    } else {
                        nodes[idx]
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                            .and_then(|f| f.values.first())
                            .and_then(|v| match v.as_str() {
                                "1" => Some(1),
                                "2" => Some(2),
                                "3" => Some(3),
                                _ => None,
                            })
                    };
                    if let Some(rank) = p {
                        highest_person = Some(highest_person.map_or(rank, |best| best.min(rank)));
                    }
                }
                highest_person.map(|rank| match rank {
                    1 => Feature::new(FeatureName::PERSON, FeatureValue::FIRST),
                    2 => Feature::new(FeatureName::PERSON, FeatureValue::SECOND),
                    _ => Feature::new(FeatureName::PERSON, FeatureValue::THIRD),
                })
            };
            if let Some(expected_number) = expected_number
                && self.profile.agreement.marked.contains(&FeatureName::NUMBER)
                && let Some(entry) = self.catalog.lexicon.get(words[target].lexeme_index)
            {
                let require_finite = !predicate_is_nonfinite
                    && nodes[target].upos == UPos::Verb
                    && !nodes.iter().any(|dep| {
                        dep.head == Some(target) && dep.relation.relation == UniversalRelation::Aux
                    });
                let explicit_copula = nodes.iter().any(|word| {
                    word.head == Some(predicate) && word.relation.relation == UniversalRelation::Cop
                });
                let mut matching: Vec<_> = entry
                    .matching_inflections(&words[target].form)
                    .filter(|inf| {
                        let finite_ok = !require_finite
                            || !inf.features.iter().any(|f| {
                                (f.name == FeatureName::VERB_FORM
                                    && f.values
                                        .iter()
                                        .any(|v| matches!(v.as_str(), "Inf" | "Part" | "Ger")))
                                    || (f.name == FeatureName::MOOD
                                        && f.values.iter().any(|v| v.as_str() == "Imp"))
                            });
                        finite_ok
                            && inf
                                .features
                                .iter()
                                .find(|f| f.name == FeatureName::NUMBER)
                                .is_none_or(|num| num.covers(&expected_number))
                            && expected_person.as_ref().is_none_or(|ep| {
                                inf.features
                                    .iter()
                                    .find(|f| f.name == FeatureName::PERSON)
                                    .is_none_or(|p| p.covers(ep))
                            })
                    })
                    .map(|inf| inf.features.clone())
                    .collect();
                if explicit_copula && language.as_str().split('-').next() == Some("ru") {
                    for reading in &mut matching {
                        if let Some(case) = reading
                            .iter_mut()
                            .find(|feature| feature.name == FeatureName::CASE)
                        {
                            case.values.retain(|value| {
                                *value == FeatureValue::NOM || *value == FeatureValue::INS
                            });
                        }
                    }
                    matching.retain(|reading| {
                        reading
                            .iter()
                            .find(|feature| feature.name == FeatureName::CASE)
                            .is_none_or(|case| !case.values.is_empty())
                    });
                }
                let has_surface_entries = entry
                    .matching_inflections(&words[target].form)
                    .next()
                    .is_some();
                if matching.is_empty() && has_surface_entries {
                    return Err(LanguageError::new(format!(
                        "predicate {:?} does not agree in {expected_number} with coordinated subject",
                        words[target].form
                    )));
                }
                let pred_cases: Vec<Feature> = matching
                    .iter()
                    .filter_map(|r| r.iter().find(|f| f.name == FeatureName::CASE).cloned())
                    .collect();
                // Agreeing equative modifiers on coordinated-subject predicate
                // adjectives (e.g. Russian `Собака и ребёнок были такими же большими, как дом.`)
                // must agree in Number with the coordinated subject and in Case
                // with the predicate adjective.
                if nodes[target].upos == UPos::Adj {
                    for dep_idx in 0..nodes.len() {
                        let is_agreeing_eq = nodes[dep_idx].head == Some(target)
                            && nodes[dep_idx].relation.relation == UniversalRelation::Advmod
                            && nodes[dep_idx]
                                .features
                                .iter()
                                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU));
                        if !is_agreeing_eq {
                            continue;
                        }
                        if let Some(eq_entry) =
                            self.catalog.lexicon.get(words[dep_idx].lexeme_index)
                            && eq_entry.inflections.iter().any(|inf| {
                                inf.features.iter().any(|f| {
                                    f.name == FeatureName::GENDER || f.name == FeatureName::NUMBER
                                })
                            })
                        {
                            let mut eq_readings: Vec<Vec<Feature>> = eq_entry
                                .matching_inflections(&words[dep_idx].form)
                                .map(|inf| inf.features.clone())
                                .collect();
                            eq_readings.retain(|reading| {
                                reading
                                    .iter()
                                    .find(|f| f.name == FeatureName::NUMBER)
                                    .is_none_or(|num| num.covers(&expected_number))
                            });
                            if !pred_cases.is_empty() {
                                eq_readings.retain(|reading| {
                                    reading
                                        .iter()
                                        .find(|f| f.name == FeatureName::CASE)
                                        .is_none_or(|c| {
                                            pred_cases.iter().any(|pc| pc.intersection(c).is_some())
                                        })
                                });
                            }
                            if eq_readings.is_empty() {
                                return Err(LanguageError::new(
                                    "equative modifier does not match the predicate adjective's case or number",
                                ));
                            }
                            if let Some(eq_best) = eq_readings.into_iter().next() {
                                nodes[dep_idx].features = eq_best;
                            }
                        }
                    }
                }
                if let Some(best) = matching
                    .drain(..)
                    .find(|feats| feats.iter().any(|f| f.covers(&expected_number)))
                {
                    nodes[target].features = best;
                }
            }
            return Ok(());
        }
        let erg_case: Feature = "Case=Erg".parse().expect("Case=Erg");
        let gen_case: Feature = "Case=Gen".parse().expect("Case=Gen");
        let is_ru_num_subject = language.as_str().split('-').next() == Some("ru")
            && nodes.iter().any(|dep| {
                dep.head == Some(subject)
                    && dep.relation.relation == UniversalRelation::Nummod
                    && dep.concept.as_ref().is_some_and(|c| {
                        matches!(
                            c.as_str(),
                            "uast:two" | "uast:three" | "uast:four" | "uast:five"
                        )
                    })
            });
        let is_georgian_past_verb =
            matches!(language.as_str().split('-').next(), Some("ka" | "ne"))
                && nodes[predicate].upos == UPos::Verb
                && nodes[predicate].features.iter().any(|f| {
                    f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
                });
        let is_ergative_verb = (matches!(language.as_str().split('-').next(), Some("eu" | "bo"))
            && nodes[predicate].upos == UPos::Verb)
            || (language.as_str().split('-').next() == Some("kl")
                && nodes[predicate].upos == UPos::Verb
                && nodes.iter().any(|dep| {
                    dep.head == Some(predicate) && dep.relation.relation == UniversalRelation::Obj
                }));
        let dat_case: Feature = "Case=Dat".parse().expect("Case=Dat");
        let nom_case: Feature = "Case=Nom".parse().expect("Case=Nom");
        let is_ru_dative_modal_subject = language.as_str().split('-').next() == Some("ru")
            && nodes.iter().any(|dep| {
                dep.head == Some(predicate)
                    && dep.relation.relation == UniversalRelation::Aux
                    && dep
                        .lemma
                        .as_deref()
                        .is_some_and(|l| matches!(l, "можно" | "нельзя" | "нужно" | "следует"))
            });
        let subject_case = if is_ru_dative_modal_subject {
            Some(&dat_case)
        } else if is_ru_num_subject {
            Some(&gen_case)
        } else if agrees_with_obj {
            Some(&nom_case)
        } else if is_georgian_past_verb || is_ergative_verb {
            Some(&erg_case)
        } else {
            self.profile
                .case
                .iter()
                .find(|(relation, _)| *relation == nodes[subject].relation.relation)
                .map(|(_, case)| case)
        };
        let (_, mut candidates) =
            self.nominal_readings(words, nodes, subject, language, subject_case)?;
        if is_ru_num_subject
            && let Some((_, subj_readings)) = candidates.iter_mut().find(|(idx, _)| *idx == subject)
        {
            for reading in subj_readings.iter_mut() {
                reading.retain(|f| f.name != FeatureName::NUMBER);
                reading.push(Feature::new(FeatureName::NUMBER, FeatureValue::PLUR));
            }
        }
        let entry = self
            .catalog
            .lexicon
            .get(words[target].lexeme_index)
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "no lexicon entry for {:?} while resolving predicate agreement",
                    words[target].form
                ))
            })?;
        let mut readings: Vec<_> = entry
            .matching_inflections(&words[target].form)
            .map(|reading| reading.features.clone())
            .collect();
        if readings.is_empty() {
            readings.push(nodes[target].features.clone());
        }
        readings.retain_mut(|reading| {
            merge_features(reading, words[target].morphology_features.clone()).is_ok()
        });
        // A finite main verb with an explicit subject (no licensing auxiliary)
        // cannot take an infinitive (`VerbForm=Inf`) or imperative (`Mood=Imp`)
        // reading: e.g. English `She read the book.` narrows `read` to
        // `Tense=Past` rather than leaving it ambiguous with bare infinitive.
        if !predicate_is_nonfinite
            && nodes[target].upos == UPos::Verb
            && !nodes.iter().any(|dep| {
                dep.head == Some(target) && dep.relation.relation == UniversalRelation::Aux
            })
        {
            let finite_readings: Vec<_> = readings
                .iter()
                .filter(|reading| {
                    !reading.iter().any(|f| {
                        (f.name == FeatureName::VERB_FORM
                            && f.values
                                .iter()
                                .any(|v| matches!(v.as_str(), "Inf" | "Part" | "Ger")))
                            || (f.name == FeatureName::MOOD
                                && f.values.iter().any(|v| v.as_str() == "Imp"))
                    })
                })
                .cloned()
                .collect();
            if !finite_readings.is_empty() {
                readings = finite_readings;
            }
        }
        // Common/proper nouns are inherently 3rd person, and personal pronouns
        // carry their explicit `Person` feature: narrow a person-inflecting
        // verb or auxiliary so 1st/2nd person forms (`am`, 1sg `read`, 2sg
        // `are`) cannot falsely agree with a 3rd-person subject (`*The child
        // are reading`, `She read the book.` -> `Tense=Past`).
        let subject_person = if matches!(nodes[subject].upos, UPos::Noun | UPos::Propn) {
            Some(Feature::new(FeatureName::PERSON, FeatureValue::THIRD))
        } else {
            nodes[subject]
                .features
                .iter()
                .find(|feature| feature.name == FeatureName::PERSON)
                .cloned()
        };
        if let Some(subject_person) = subject_person {
            readings.retain_mut(|reading| {
                if let Some(person) = reading
                    .iter_mut()
                    .find(|feature| feature.name == FeatureName::PERSON)
                {
                    let Some(narrowed) = person.intersection(&subject_person) else {
                        return false;
                    };
                    *person = narrowed;
                }
                true
            });
            // When a numberless pronoun (e.g. English `you` = `Person=2`) has
            // explicit person-matched rows on the predicate, prefer those over
            // personless fallback rows (like `Number=Plur, Tense=Pres`) that
            // would otherwise create spurious agreement ambiguity.
            if nodes[subject].upos == UPos::Pron
                && nodes[subject]
                    .features
                    .iter()
                    .find(|feature| feature.name == FeatureName::NUMBER)
                    .is_none_or(|feature| feature.values.len() > 1)
            {
                let person_matched: Vec<_> = readings
                    .iter()
                    .filter(|reading| {
                        reading
                            .iter()
                            .any(|feature| feature.name == FeatureName::PERSON)
                    })
                    .cloned()
                    .collect();
                if !person_matched.is_empty() {
                    readings = person_matched;
                }
            }
            if readings.is_empty() {
                return Err(LanguageError::new(
                    "the predicate has no person reading agreeing with its subject",
                ));
            }
        }
        let explicit_copula = nodes.iter().any(|word| {
            word.head == Some(predicate) && word.relation.relation == UniversalRelation::Cop
        });
        if explicit_copula && language.as_str() == "ru" {
            for reading in &mut readings {
                if let Some(case) = reading
                    .iter_mut()
                    .find(|feature| feature.name == FeatureName::CASE)
                {
                    case.values
                        .retain(|value| *value == FeatureValue::NOM || *value == FeatureValue::INS);
                }
            }
            readings.retain(|reading| {
                reading
                    .iter()
                    .find(|feature| feature.name == FeatureName::CASE)
                    .is_none_or(|case| !case.values.is_empty())
            });
            if readings.is_empty() {
                return Err(LanguageError::new(
                    "the copular predicate has no nominative or instrumental reading",
                ));
            }
            // Narrow `readings` by subject agreement (`Gender`/`Number`) before
            // checking whether the predicate's remaining case is ambiguous: for
            // Russian `большой` (Masc Sing Nom vs. Fem Sing Ins), a feminine
            // subject like `Книга` uniquely selects `Case=Ins`.
            let subject_readings = candidates.first().map(|(_, list)| list.as_slice());
            let agrees_with_subject = |reading: &[Feature]| -> bool {
                let Some(subject_readings) = subject_readings else {
                    return true;
                };
                subject_readings.iter().any(|subj| {
                    self.profile
                        .agreement
                        .marked
                        .iter()
                        .filter(|name| **name != FeatureName::CASE)
                        .all(|name| {
                            match (
                                subj.iter().find(|f| &f.name == name),
                                reading.iter().find(|f| &f.name == name),
                            ) {
                                (Some(a), Some(b)) => a.intersection(b).is_some(),
                                _ => true,
                            }
                        })
                })
            };
            readings.retain(|reading| agrees_with_subject(reading));
            let cases: Vec<_> = readings
                .iter()
                .filter_map(|reading| {
                    reading
                        .iter()
                        .find(|feature| feature.name == FeatureName::CASE)
                        .cloned()
                })
                .collect();
            if cases.iter().any(|case| case.values.len() > 1)
                || cases
                    .first()
                    .is_some_and(|first| cases.iter().any(|case| case != first))
                || (!cases.is_empty() && cases.len() != readings.len())
            {
                for reading in &mut readings {
                    reading.retain(|feature| feature.name != FeatureName::CASE);
                }
            }
        }
        if is_ru_num_subject && !explicit_copula && nodes[target].upos == UPos::Adj {
            let nom_case = Feature::new(FeatureName::CASE, FeatureValue::NOM);
            readings.retain(|reading| {
                reading
                    .iter()
                    .find(|feature| feature.name == FeatureName::CASE)
                    .is_none_or(|case| case.covers(&nom_case))
            });
            if readings.is_empty() {
                return Err(LanguageError::new(
                    "the predicate has no nominative reading agreeing with its numeral subject",
                ));
            }
        }
        let pred_cases: Vec<Feature> = readings
            .iter()
            .filter_map(|r| r.iter().find(|f| f.name == FeatureName::CASE).cloned())
            .collect();
        candidates.push((target, readings));
        // Agreeing equative modifiers on predicate adjectives (e.g. Russian
        // `Собака такая же большая, как дом.` / `Собака была такой же большой, как дом.`)
        // must agree with the subject in Gender/Number and with the predicate
        // adjective in Case (Nom or Ins).
        if nodes[target].upos == UPos::Adj {
            for (dep_idx, dep) in nodes.iter().enumerate() {
                if dep.head == Some(target)
                    && dep.relation.relation == UniversalRelation::Advmod
                    && dep
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::EQU))
                    && let Some(entry) = self.catalog.lexicon.get(words[dep_idx].lexeme_index)
                    && entry.inflections.iter().any(|inf| {
                        inf.features
                            .iter()
                            .any(|f| f.name == FeatureName::GENDER || f.name == FeatureName::NUMBER)
                    })
                {
                    let mut eq_readings: Vec<Vec<Feature>> = entry
                        .matching_inflections(&words[dep_idx].form)
                        .map(|inf| inf.features.clone())
                        .collect();
                    if !pred_cases.is_empty() {
                        eq_readings.retain(|reading| {
                            reading
                                .iter()
                                .find(|f| f.name == FeatureName::CASE)
                                .is_none_or(|c| {
                                    pred_cases.iter().any(|pc| pc.intersection(c).is_some())
                                })
                        });
                    }
                    if eq_readings.is_empty() {
                        return Err(LanguageError::new(
                            "equative modifier does not match the predicate adjective's case",
                        ));
                    }
                    candidates.push((dep_idx, eq_readings));
                }
            }
        }
        let agreement_features: Vec<_> = self
            .profile
            .agreement
            .marked
            .iter()
            .filter(|name| (!explicit_copula && !is_ru_num_subject) || **name != FeatureName::CASE)
            .cloned()
            .collect();
        let reading =
            NominalReading::resolve(&candidates, &agreement_features)?.ok_or_else(|| {
                LanguageError::new("the predicate has no reading agreeing with its subject")
            })?;
        reading.apply(nodes, words);
        Ok(())
    }

    /// A clause whose roles come from the particles and not from place: every
    /// phrase before the predicate, which is last.
    ///
    /// Each phrase is a noun phrase followed by its marker -- 富士山は is a noun
    /// and the topic は, which makes it the subject; 日本に is a noun and the
    /// dative に, which makes it a place. A phrase marked by nothing is read by
    /// its place, the way the positional reader reads English: the first is the
    /// subject, the next a place, and then an object. The predicate comes last
    /// and may be a copula -- である, だ -- with a noun before it, which is the
    /// predicate nominal.
    /// General case/positional SOV clause reader for verb-final languages that
    /// do not require explicit Japanese/Korean-style particles on every phrase
    /// (such as Turkish, Hindi, Persian, and other Indo-Aryan/Turkic languages).
    fn sov_clause(
        &self,
        words: Vec<Word>,
        punctuation: Vec<(String, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        if words.is_empty() {
            return Err(LanguageError::new("an empty SOV clause cannot be read"));
        }
        let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
        let mut nodes: Vec<SyntacticWord> = words
            .iter()
            .map(|word| SyntacticWord {
                form: word.form.clone(),
                lemma: Some(word.lemma.clone()),
                upos: word.upos,
                xpos: None,
                features: word.features.clone(),
                head: None,
                relation: "dep".parse().expect("a relation"),
                span: word.span,
                misc: None,
                concept: word.concept.clone(),
                morphemes: word.morphemes.clone(),
            })
            .collect();

        let mut tail = words.len();
        let mut trailing_cop: Option<usize> = None;
        let mut post_pred_mods: Vec<usize> = Vec::new();

        // 1. Optional clause-final copula/auxiliary (e.g. Hindi `है`, `था`).
        if tail > 1
            && (words[tail - 1].upos == UPos::Aux
                || (words[tail - 1].upos == UPos::Verb
                    && words[tail - 1]
                        .concept
                        .as_ref()
                        .is_some_and(|c| *c == uast_core::ConceptId::COPULA)))
        {
            tail -= 1;
            trailing_cop = Some(tail);
        }

        // 2. Optional negation/adverb immediately before the final copula or at
        //    clause end after a predicate adjective or copula (e.g. Hindi
        //    `बड़ा नहीं है`, Turkish `büyük değil`, Mizo `In lian ni lo.`).
        while tail > 1
            && words[tail - 1].upos == UPos::Part
            && words[tail - 1]
                .features
                .iter()
                .any(|f| f.name == FeatureName::POLARITY)
        {
            tail -= 1;
            post_pred_mods.push(tail);
        }

        // 2b. Clause-final copula immediately preceding a post-copular negator
        //     (e.g. Mizo `In lian ni lo.`).
        if trailing_cop.is_none()
            && tail > 1
            && (words[tail - 1].upos == UPos::Aux
                || (words[tail - 1].upos == UPos::Verb
                    && words[tail - 1]
                        .concept
                        .as_ref()
                        .is_some_and(|c| *c == uast_core::ConceptId::COPULA)))
        {
            tail -= 1;
            trailing_cop = Some(tail);
        }

        // 3. The predicate head right before any trailing copula/negator.
        if tail == 0 {
            return Err(LanguageError::new("the SOV clause has no predicate"));
        }
        let has_pre_pred_cop = !self.follows_its_head(UniversalRelation::Cop)
            && words[..tail.saturating_sub(1)]
                .iter()
                .any(|w| w.upos == UPos::Aux);
        let mut predicate_post_amods: Vec<usize> = Vec::new();
        let mut nominal_predicate = false;
        let mut root = match words[tail - 1].upos {
            UPos::Verb => {
                tail -= 1;
                tail
            }
            UPos::Adj => {
                // In post-nominal-adjective SOV copular languages (e.g. Hiri
                // Motu `Tau be natuna bada.`, Zaza `Camêrd doman pîl o.`), a
                // clause-final adjective immediately following a predicate noun
                // modifies that predicate noun when an earlier subject nominal
                // is present.
                if self.follows_its_head(UniversalRelation::Amod)
                    && (trailing_cop.is_some() || has_pre_pred_cop)
                    && tail >= 2
                    && matches!(words[tail - 2].upos, UPos::Noun | UPos::Propn)
                    && words[..tail - 2]
                        .iter()
                        .any(|w| matches!(w.upos, UPos::Noun | UPos::Propn | UPos::Pron))
                {
                    predicate_post_amods.push(tail - 1);
                    tail -= 2;
                    tail
                } else {
                    tail -= 1;
                    tail
                }
            }
            UPos::Noun | UPos::Propn
                if trailing_cop.is_some()
                    || has_pre_pred_cop
                    || !post_pred_mods.is_empty()
                    || (!self.profile.predicate.needs_a_verb()
                        && tail >= 2
                        && words[..tail - 1]
                            .iter()
                            .any(|w| matches!(w.upos, UPos::Noun | UPos::Propn | UPos::Pron))) =>
            {
                // Keep the final predicate noun inside `0..tail` while parsing
                // noun phrases so prenominal modifiers of the predicate noun
                // (e.g. Crimean Tatar `Адам кучюк бала.` = "The man is a small
                // child.") attach to the predicate noun rather than the subject.
                nominal_predicate = true;
                tail - 1
            }
            _ => {
                return Err(LanguageError::new(format!(
                    "expected a verb-final predicate in SOV clause, found {:?}",
                    words[tail - 1].form
                )));
            }
        };

        // 4. Optional pre-predicate negation/adverbial modifiers (e.g. Hindi
        //    `नहीं` before a lexical verb: `कुत्ता घर नहीं देखता है।`).
        let mut pre_pred_mods: Vec<usize> = Vec::new();
        while !nominal_predicate
            && tail > 0
            && (words[tail - 1].upos == UPos::Part
                && words[tail - 1]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::POLARITY))
        {
            tail -= 1;
            pre_pred_mods.push(tail);
        }

        // 5. Read leading adverbs, postpositional `Obl` phrases, and core NPs
        //    from `0..tail`.
        let mut at = 0usize;
        let mut leading_mods: Vec<usize> = Vec::new();
        let mut pre_pred_cops: Vec<usize> = Vec::new();
        let mut core_nps: Vec<usize> = Vec::new();
        let mut obliques: Vec<usize> = Vec::new();
        while at < tail {
            if words[at].upos == UPos::Adv
                || (words[at].upos == UPos::Part
                    && words[at]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY))
            {
                leading_mods.push(at);
                at += 1;
                continue;
            }
            if matches!(
                words[at].upos,
                UPos::Det | UPos::Num | UPos::Adj | UPos::Noun | UPos::Propn | UPos::Pron
            ) {
                let np = self.noun_phrase_after_predicate(
                    &words[..tail],
                    &mut nodes,
                    &mut at,
                    language,
                )?;
                if at < tail && words[at].upos == UPos::Adp {
                    let adp = at;
                    at += 1;
                    self.attach(&mut nodes, adp, np, UniversalRelation::Case);
                    obliques.push(np);
                } else {
                    core_nps.push(np);
                }
                continue;
            }
            if words[at].upos == UPos::Aux
                && !self.follows_its_head(UniversalRelation::Cop)
                && (nominal_predicate || words[root].upos != UPos::Verb)
            {
                pre_pred_cops.push(at);
                at += 1;
                continue;
            }
            return Err(LanguageError::new(format!(
                "unexpected {:?} in SOV clause before predicate {:?}",
                words[at].form, words[root].form
            )));
        }
        if nominal_predicate {
            let Some(pred_np) = core_nps.pop() else {
                return Err(LanguageError::new(
                    "SOV nominal predicate clause has no predicate noun phrase",
                ));
            };
            if !matches!(words[pred_np].upos, UPos::Noun | UPos::Propn) {
                return Err(LanguageError::new(format!(
                    "expected a nominal predicate in SOV clause, found {:?}",
                    words[pred_np].form
                )));
            }
            root = pred_np;
            if trailing_cop.is_none()
                && pre_pred_cops.is_empty()
                && post_pred_mods.is_empty()
                && core_nps.is_empty()
            {
                return Err(LanguageError::new(format!(
                    "bare nominal SOV predicate {:?} requires an explicit subject",
                    words[root].form
                )));
            }
        }
        for cop in pre_pred_cops {
            self.attach(&mut nodes, cop, root, UniversalRelation::Cop);
        }
        // Validate nominal predicate case: in case-marking SOV languages where
        // subjects/predicates take nominative (e.g. Crimean Tatar `бала` vs.
        // accusative `баланы`, Shor `пала` vs. `паланы`), reject an accusative
        // object masquerading as a bare/copular nominal predicate.
        if matches!(words[root].upos, UPos::Noun | UPos::Propn)
            && self.nominal_case(&words, &nodes, root, UniversalRelation::Nsubj, language)?
                == Some(false)
        {
            return Err(LanguageError::new(format!(
                "nominal predicate {:?} does not carry predicate (nominative) case",
                words[root].form
            )));
        }

        // Assign Subject / Object roles from SOV order + valency.
        match core_nps.as_slice() {
            [] => {
                if !self.profile.null_subject.allows(&nodes[root].features) {
                    return Err(LanguageError::new(format!(
                        "SOV clause {:?} requires an explicit subject",
                        words[root].form
                    )));
                }
            }
            [only] => {
                let base_lang = language.as_str().split('-').next();
                // Resolve polysemous additive/equative adverbs (e.g. French `aussi`
                // carrying both `uast:also` and `uast:equative_as`) to `uast:also`
                // whenever they were not licensed as equative (`Degree=Equ`) with an
                // equative standard.
                for idx in 0..nodes.len() {
                    if nodes[idx].concept.is_none()
                        && nodes[idx].relation.relation == UniversalRelation::Advmod
                        && self.has_lexicon_concept(&words[idx], "uast:also")
                        && self.has_lexicon_concept(&words[idx], "uast:equative_as")
                    {
                        nodes[idx].concept = Some("uast:also".parse().expect("uast:also"));
                    }
                }
                let is_ka_past = matches!(base_lang, Some("ka" | "ne"))
                    && words[root].upos == UPos::Verb
                    && nodes[root].features.iter().any(|f| {
                        f.name == FeatureName::TENSE
                            && f.values.iter().any(|v| v.as_str() == "Past")
                    });
                let is_obj_only = if matches!(base_lang, Some("eu" | "kl" | "bo"))
                    && words[root].upos == UPos::Verb
                {
                    nodes[*only].features.iter().any(|f| {
                        f.name == FeatureName::CASE
                            && f.values.iter().any(|v| v.as_str() == "Abs")
                            && !f.values.iter().any(|v| v.as_str() == "Erg")
                    })
                } else if is_ka_past {
                    nodes[*only].features.iter().any(|f| {
                        f.name == FeatureName::CASE
                            && f.values.iter().any(|v| v.as_str() == "Nom")
                            && !f.values.iter().any(|v| v.as_str() == "Erg")
                    })
                } else if base_lang == Some("ka") && words[root].upos == UPos::Verb {
                    nodes[*only].features.iter().any(|f| {
                        f.name == FeatureName::CASE
                            && f.values.iter().any(|v| v.as_str() == "Dat")
                            && !f.values.iter().any(|v| v.as_str() == "Nom")
                    })
                } else {
                    nodes[*only].features.iter().any(|f| {
                        f.name == FeatureName::CASE
                            && f.values.iter().any(|v| v.as_str() == "Acc")
                            && !f.values.iter().any(|v| v.as_str() == "Nom")
                    })
                };
                if is_obj_only
                    && words[root].upos == UPos::Verb
                    && self.profile.null_subject.allows(&nodes[root].features)
                {
                    self.attach(&mut nodes, *only, root, UniversalRelation::Obj);
                } else {
                    // In pro-drop SOV languages with Nom/Acc case syncretism (e.g.
                    // Sanskrit neuter `पुस्तकम्` or Latin plural `canēs`), a single
                    // noun before a transitive verb is genuinely ambiguous between
                    // subject and direct object (`पुस्तकम् पठति`). Refuse rather
                    // than silently committing to `nsubj`.
                    if words[root].upos == UPos::Verb
                        && self.profile.null_subject.allows(&nodes[root].features)
                        && self.valency_of(&words[root], language) == Some(true)
                        && !matches!(base_lang, Some("eu" | "kl" | "bo" | "ka" | "ne"))
                        && let Some(only_lex) = self.catalog.lexicon.get(words[*only].lexeme_index)
                    {
                        let matches_nom =
                            only_lex
                                .matching_inflections(&words[*only].form)
                                .any(|inf| {
                                    inf.features
                                        .iter()
                                        .any(|f| f.has(&FeatureName::CASE, &FeatureValue::NOM))
                                });
                        let matches_acc =
                            only_lex
                                .matching_inflections(&words[*only].form)
                                .any(|inf| {
                                    inf.features
                                        .iter()
                                        .any(|f| f.has(&FeatureName::CASE, &FeatureValue::ACC))
                                });
                        if matches_nom && matches_acc {
                            return Err(LanguageError::new(format!(
                                "ambiguous subject/object case on {:?} before transitive verb {:?}",
                                words[*only].form, words[root].form
                            )));
                        }
                    }
                    self.attach(&mut nodes, *only, root, UniversalRelation::Nsubj);
                }
            }
            [subj, obj] => {
                if words[root].upos != UPos::Verb {
                    return Err(LanguageError::new(format!(
                        "non-verbal SOV predicate {:?} cannot take both subject and object",
                        words[root].form
                    )));
                }
                // Disambiguate a Nom/Acc-syncretic direct object (`पुस्तकम्`, `canēs`)
                // to `Case=Acc` once an overt subject occupies the subject slot.
                if let Some(obj_lex) = self.catalog.lexicon.get(words[*obj].lexeme_index)
                    && obj_lex.matching_inflections(&words[*obj].form).any(|inf| {
                        inf.features
                            .iter()
                            .any(|f| f.has(&FeatureName::CASE, &FeatureValue::ACC))
                    })
                    && nodes[*obj]
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::CASE, &FeatureValue::NOM))
                {
                    nodes[*obj].features.retain(|f| f.name != FeatureName::CASE);
                    nodes[*obj].features.push(uast_core::Feature::new(
                        FeatureName::CASE,
                        FeatureValue::ACC,
                    ));
                }
                self.attach(&mut nodes, *subj, root, UniversalRelation::Nsubj);
                self.attach(&mut nodes, *obj, root, UniversalRelation::Obj);
            }
            _ => {
                return Err(LanguageError::new(
                    "SOV clause has more core noun phrases than subject and object",
                ));
            }
        }

        // Reject finite SOV verbs whose unmarked surface spelling matches both
        // present and past tense in the lexicon (e.g. unmarked Latin `legit`,
        // where `lĕgit` is present and `lēgit` is perfect) unless another cue
        // disambiguates the tense.
        if words[root].upos == UPos::Verb
            && let Some(root_lex) = self.catalog.lexicon.get(words[root].lexeme_index)
        {
            let has_pres = root_lex.matching_inflections(&words[root].form).any(|inf| {
                inf.features
                    .iter()
                    .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::PRES))
            });
            let has_past = root_lex.matching_inflections(&words[root].form).any(|inf| {
                inf.features
                    .iter()
                    .any(|f| f.has(&FeatureName::TENSE, &FeatureValue::PAST))
            });
            if has_pres && has_past {
                return Err(LanguageError::new(format!(
                    "ambiguous tense on {:?}: surface form matches both present and past",
                    words[root].form
                )));
            }
        }

        for amod in predicate_post_amods {
            self.attach(&mut nodes, amod, root, UniversalRelation::Amod);
        }
        for obl in obliques {
            self.attach(&mut nodes, obl, root, UniversalRelation::Obl);
        }
        for modifier in leading_mods
            .into_iter()
            .chain(pre_pred_mods.into_iter().rev())
            .chain(post_pred_mods.into_iter().rev())
        {
            if words[modifier]
                .features
                .iter()
                .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
            {
                let neg_rules: Vec<_> = self
                    .profile
                    .order
                    .rules
                    .iter()
                    .filter(|rule| {
                        rule.relation == UniversalRelation::Advmod
                            && rule
                                .when
                                .iter()
                                .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
                    })
                    .collect();
                if !neg_rules.is_empty()
                    && !neg_rules.iter().any(|r| {
                        r.when_head_upos.is_empty() || r.when_head_upos.contains(&words[root].upos)
                    })
                {
                    return Err(LanguageError::new(format!(
                        "negator {:?} does not license {:?} predicates in {language}",
                        words[modifier].form, words[root].upos
                    )));
                }
            }
            if words[modifier].features.iter().any(|f| {
                f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Int")
            }) {
                add_mood_int(&mut nodes[root].features);
            }
            self.attach(&mut nodes, modifier, root, UniversalRelation::Advmod);
        }
        if let Some(cop) = trailing_cop {
            let rel = if words[root].upos == UPos::Verb {
                UniversalRelation::Aux
            } else {
                UniversalRelation::Cop
            };
            self.attach(&mut nodes, cop, root, rel);
        }

        nodes[root].relation = "root".parse().expect("a relation");
        self.predicate_agreement(&words, &mut nodes, root, language)?;
        self.case_from_relation(&words, &mut nodes, language)?;
        self.resolve_reflexive_binding(&mut nodes)?;
        self.normalize_modal_negation_semantics(&mut nodes, language);
        self.finish(
            &forms,
            words.len(),
            nodes,
            words.len(),
            root,
            punctuation,
            Vec::new(),
        )
    }

    fn particle_clause(
        &self,
        words: Vec<Word>,
        punctuation: Vec<(String, Span)>,
        language: &LanguageTag,
    ) -> Result<DependencyAnalysis, LanguageError> {
        self.particle_clause_inner(words, punctuation, language, false)
    }

    fn particle_clause_inner(
        &self,
        words: Vec<Word>,
        punctuation: Vec<(String, Span)>,
        language: &LanguageTag,
        allow_bare_na_adj: bool,
    ) -> Result<DependencyAnalysis, LanguageError> {
        let CaseMarking::Particles(markers) = &self.profile.case_marking else {
            return self.sov_clause(words, punctuation, language);
        };

        // Verb-last subordinate adverbial clauses (`Advcl`):
        // 1. Subordinating conjunction after a clause predicate (`子供は本を読むから、家は大きい。`,
        //    `子供は本を読むと、家は静かだ。`, `家が大きいなら、子供は本を読む。`).
        // 2. Converb clause (`VerbForm=Conv`, optionally followed by `に` for `〜ずに`,
        //    e.g. `子供は本を読まずに、家を見る。`) preceding a matrix clause.
        let is_ja = language.as_str().split('-').next() == Some("ja");
        let is_ko = language.as_str().split('-').next() == Some("ko");
        // Scan from index 0 so sentence-initial converb clauses (`走ってから、
        // 子供は本を読む。`, `読まずに、子供は家を見る。`) match before the
        // following `から` can be misread as causal `because`.
        for split_idx in 0..words.len().saturating_sub(1) {
            let prev_is_pred = split_idx > 0
                && matches!(
                    words[split_idx - 1].upos,
                    UPos::Verb | UPos::Aux | UPos::Adj
                );
            let is_sconj_split = prev_is_pred
                && (words[split_idx].upos == UPos::Sconj
                    || (is_ja && words[split_idx].form == "と"));
            if is_sconj_split {
                let mut mark_word = if words[split_idx].upos == UPos::Sconj {
                    words[split_idx].clone()
                } else {
                    self.sconj_candidate(
                        &words[split_idx].form,
                        words[split_idx].span.unwrap_or(Span::EMPTY),
                        language,
                    )
                    .unwrap_or_else(|| words[split_idx].clone())
                };
                // Japanese `から` carries both causal (`uast:because`) and
                // temporal (`uast:after`) senses in the lexicon; after a finite
                // predicate it is unambiguously causal.
                if is_ja && mark_word.lemma == "から" {
                    mark_word.concept = Some("uast:because".parse().expect("uast:because"));
                }
                let sub_words = words[..split_idx].to_vec();
                let main_words = words[split_idx + 1..].to_vec();
                let allow_bare_na = is_ja && mark_word.lemma == "なら";
                let mut sub_analysis =
                    self.particle_clause_inner(sub_words, Vec::new(), language, allow_bare_na)?;
                // Japanese subjectless purpose clause (`本を読むために、子供は戸を開ける。`):
                // normalize non-past `Tense=Pres` to `VerbForm=Inf` so Japanese
                // shares the exact same `Advcl(VerbForm=Inf)` + `Mark(uast:in_order_to)`
                // semantic representation as EN/RU/DE/FR/ES/EO.
                if is_ja
                    && mark_word
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:in_order_to")
                    && let Some(sub_root) = sub_analysis.root()
                {
                    let has_subj = sub_analysis.words.iter().any(|w| {
                        w.head == Some(sub_root)
                            && matches!(
                                w.relation.relation,
                                UniversalRelation::Nsubj | UniversalRelation::Csubj
                            )
                    });
                    if !has_subj && sub_analysis.words[sub_root].upos == UPos::Verb {
                        let root_word = &mut sub_analysis.words[sub_root];
                        if root_word.features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.contains(&uast_core::FeatureValue::PRES)
                        }) {
                            root_word.features.retain(|f| f.name != FeatureName::TENSE);
                            root_word.features.push(uast_core::Feature::new(
                                FeatureName::VERB_FORM,
                                uast_core::FeatureValue::INF,
                            ));
                        }
                    }
                }
                let mut main_analysis =
                    self.particle_clause_inner(main_words, punctuation, language, false)?;
                attach_advcl(&mut main_analysis, sub_analysis, Some(&mark_word))?;
                return Ok(main_analysis);
            }
            let is_conv = words[split_idx].upos == UPos::Verb
                && words[split_idx].features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM
                        && f.values.iter().any(|v| v.as_str() == "Conv")
                });
            if is_conv {
                let is_neg_conv = words[split_idx].features.iter().any(|f| {
                    f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
                });
                let (mark_word, next_start) = if is_ja
                    && is_neg_conv
                    && words.get(split_idx + 1).is_some_and(|w| w.form == "に")
                    && split_idx + 2 < words.len()
                {
                    (Some(words[split_idx + 1].clone()), split_idx + 2)
                } else if is_ja
                    && !is_neg_conv
                    && words.get(split_idx + 1).is_some_and(|w| w.form == "から")
                    && split_idx + 2 < words.len()
                {
                    let mut after_mark = words[split_idx + 1].clone();
                    after_mark.upos = UPos::Sconj;
                    after_mark.concept = Some("uast:after".parse().expect("uast:after"));
                    (Some(after_mark), split_idx + 2)
                } else {
                    (None, split_idx + 1)
                };
                let remainder_has_pred = words[next_start..]
                    .iter()
                    .any(|w| matches!(w.upos, UPos::Verb | UPos::Aux | UPos::Adj));
                if remainder_has_pred {
                    let sub_words = words[..=split_idx].to_vec();
                    let main_words = words[next_start..].to_vec();
                    let sub_analysis = self.particle_clause(sub_words, Vec::new(), language)?;
                    let mut main_analysis =
                        self.particle_clause(main_words, punctuation, language)?;
                    attach_advcl(&mut main_analysis, sub_analysis, mark_word.as_ref())?;
                    return Ok(main_analysis);
                }
            }
        }

        let forms: Vec<String> = words.iter().map(|word| word.form.clone()).collect();
        let mut nodes: Vec<SyntacticWord> = words
            .iter()
            .map(|word| SyntacticWord {
                form: word.form.clone(),
                lemma: Some(word.lemma.clone()),
                upos: word.upos,
                xpos: None,
                features: word.features.clone(),
                head: None,
                relation: "dep".parse().expect("a relation"),
                span: word.span,
                misc: None,
                concept: word.concept.clone(),
                morphemes: word.morphemes.clone(),
            })
            .collect();

        // The predicate is the last verb or copula, or — in Japanese — a
        // trailing i-adjective predicate (`家は大きい`, `家は大きくない`,
        // `家は大きかった`). Trailing sentence-final particles (`よ`, `ね`, `か`,
        // `の`) after the predicate attach as `discourse`, while trailing
        // auxiliaries attach as `aux`.
        let predicate = words
            .iter()
            .enumerate()
            .rposition(|(idx, word)| {
                matches!(word.upos, UPos::Verb | UPos::Aux)
                    && !(is_ja
                        && word.form == "で"
                        && !words.get(idx + 1).is_some_and(|next| next.lemma == "ある"))
            })
            .or_else(|| {
                let mut end = words.len();
                while end > 0 && matches!(words[end - 1].upos, UPos::Part | UPos::Adp) {
                    end -= 1;
                }
                if end > 0
                    && words[end - 1].upos == UPos::Adj
                    && (is_ko
                        || (is_ja
                            && (crate::translate::is_japanese_i_adjective(&words[end - 1].lemma)
                                || allow_bare_na_adj)))
                {
                    Some(end - 1)
                } else {
                    None
                }
            })
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "the clause ends at {:?} without a verb or a copula",
                    words.last().map(|word| word.form.as_str()).unwrap_or("")
                ))
            })?;
        // What the copula says of the subject: the noun nearest before the
        // predicate, stepped back over the copula's own words -- である's で is
        // a verb that is the copula and ある an auxiliary that carries it on,
        // and だ is the copula itself.
        let copular = |at: usize| {
            words[at].upos == UPos::Aux
                || words[at].lemma == "だ"
                || words[at]
                    .morphemes
                    .iter()
                    .any(|morpheme| morpheme.form == "だ")
        };
        let is_nominal = |at: usize| {
            matches!(
                words[at].upos,
                UPos::Noun | UPos::Propn | UPos::Pron | UPos::Num | UPos::Adj
            )
        };
        let mut predicate_start = predicate;
        while predicate_start > 0
            && copular(predicate_start - 1)
            && !(is_ja
                && words[predicate_start - 1].form == "で"
                && words[predicate].lemma != "ある")
        {
            predicate_start -= 1;
        }
        // A nominal taken in is the copula's: 富士山は活火山だ says what the
        // subject is, and 活火山 is the predicate rather than an object. Only a
        // copula takes one -- a bare aux or a だ. A lexical verb does not: in
        // 아이 가 책 읽는다 ("the child reads the book") the noun before the verb
        // is its object, and taking it in would leave the clause with none.
        if predicate_start > 0
            && is_nominal(predicate_start - 1)
            && (predicate_start < predicate || copular(predicate))
        {
            predicate_start -= 1;
        }
        let copula = predicate_start < predicate;
        // A Japanese `na`-adjective predicate (`静かだ`, `静かだった`, `静かじゃない`,
        // `静かではない`, `好きだよ`) makes the adjective the clause root with
        // `だ` attached as `cop`, matching the cross-lingual UD representation
        // of English/German/Spanish copular adjective predicates.
        let is_na_adj_copula = is_ja
            && predicate_start + 1 == predicate
            && words[predicate_start].upos == UPos::Adj
            && !crate::translate::is_japanese_i_adjective(&words[predicate_start].lemma)
            && words[predicate].lemma == "だ";
        let clause_root = if is_na_adj_copula {
            predicate_start
        } else {
            predicate
        };
        // A nominal is what a *copula* says of the subject: である's ある is one,
        // and だ carries on its noun as a compound instead.
        let nominal = (predicate_start < predicate && words[predicate].upos == UPos::Aux)
            .then_some(predicate_start);
        let content_end = predicate_start;

        let mut phrases: Vec<Phrase> = Vec::new();
        let mut at = 0;
        while at < content_end {
            // Standalone adverbs (`なぜ`, `もっと`, `ゆっくり`): a degree adverb
            // (`もっと`, `Degree=Cmp`) immediately before another adverb or a
            // Japanese na-adjective + `に` (`もっと静かに`, `もっとゆっくり`)
            // modifies that adverbial head rather than the predicate directly.
            if words[at].upos == UPos::Adv {
                let is_degree = words[at]
                    .features
                    .iter()
                    .any(|feature| feature.name.as_str() == "Degree");
                if is_degree && at + 1 < content_end && words[at + 1].upos == UPos::Adv {
                    self.attach(&mut nodes, at, at + 1, UniversalRelation::Advmod);
                    self.attach(&mut nodes, at + 1, clause_root, UniversalRelation::Advmod);
                    at += 2;
                    continue;
                }
                if is_degree
                    && is_ja
                    && at + 2 < content_end
                    && words[at + 1].upos == UPos::Adj
                    && !crate::translate::is_japanese_i_adjective(&words[at + 1].lemma)
                    && words[at + 2].form == "に"
                    && words[predicate].upos == UPos::Verb
                    && !is_na_adj_copula
                {
                    self.attach(&mut nodes, at, at + 1, UniversalRelation::Advmod);
                    self.attach(&mut nodes, at + 2, at + 1, UniversalRelation::Case);
                    self.attach(&mut nodes, at + 1, clause_root, UniversalRelation::Advmod);
                    at += 3;
                    continue;
                }
                self.attach(&mut nodes, at, clause_root, UniversalRelation::Advmod);
                at += 1;
                continue;
            }
            // Pre-verbal polarity particles in verb-last particle languages
            // (such as Korean `안` in `아이가 책을 안 읽는다.`) attach as `advmod`.
            if words[at].upos == UPos::Part
                && words[at]
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::POLARITY)
            {
                self.attach(&mut nodes, at, clause_root, UniversalRelation::Advmod);
                at += 1;
                continue;
            }
            // Japanese resultative i-adjective `〜く` (`大きくなる`, `よくなる`,
            // carrying `VerbForm=Inf`) before change-of-state `なる` attaches as
            // `xcomp`.
            if is_ja
                && words[at].upos == UPos::Adj
                && words[at].features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::INF)
                })
                && is_become_verb(&words[predicate])
            {
                self.attach(&mut nodes, at, clause_root, UniversalRelation::Xcomp);
                at += 1;
                continue;
            }
            // Japanese na-adjective + adverbial/resultative `に` (`静かに`) before
            // a verbal predicate: attaches as `xcomp` for change-of-state `なる`
            // (`静かになる` -> `become quiet`) and `advmod` otherwise (`静かに言う`).
            if is_ja
                && words[at].upos == UPos::Adj
                && !crate::translate::is_japanese_i_adjective(&words[at].lemma)
                && at + 1 < content_end
                && words[at + 1].form == "に"
                && words[predicate].upos == UPos::Verb
                && !is_na_adj_copula
            {
                let rel = if is_become_verb(&words[predicate]) {
                    UniversalRelation::Xcomp
                } else {
                    UniversalRelation::Advmod
                };
                self.attach(&mut nodes, at + 1, at, UniversalRelation::Case);
                self.attach(&mut nodes, at, clause_root, rel);
                at += 2;
                continue;
            }
            if !self.starts_noun_phrase(&words, at) {
                let found = format!("{:?} is a {:?}", words[at].form, words[at].upos);
                return Err(LanguageError::new(format!(
                    "a noun phrase was expected before the predicate, and {found}"
                )));
            }
            let noun = self.noun_phrase(&words, &mut nodes, &mut at, language)?;
            let mut phrase = Phrase {
                noun,
                marker: None,
                focus_also: false,
            };
            // A の glues its phrase to the noun that follows it: 日本の活火山 is
            // one phrase, the possessor 日本 said as a `case` of 活火山. Compound
            // Japanese adnominal particles (`での` = `in`, `からの` = `from`,
            // `との` = `with`, `への` = `to`) similarly glue a pre-nominal
            // modifier (`森での静けさ`, `友達からの手紙`, `犬との子供`) as `Nmod`
            // with `Fixed` `の` attached to the primary `Case` postposition.
            loop {
                if at < content_end
                    && let Some(marker) = markers.iter().find(|marker| {
                        marker.particle == words[at].form
                            && marker.own == UniversalRelation::Case
                            && marker.relation == Some(UniversalRelation::Nmod)
                    })
                    && self.starts_noun_phrase(&words, at + 1)
                {
                    let particle = at;
                    at += 1;
                    let head = self.noun_phrase(&words, &mut nodes, &mut at, language)?;
                    if is_ja && words[particle].form == "の" {
                        nodes[particle].upos = UPos::Adp;
                        nodes[particle].lemma = Some("の".to_string());
                        nodes[particle].features.clear();
                        nodes[particle].concept = Some("uast:of".parse().expect("uast:of"));
                    }
                    self.attach(&mut nodes, particle, phrase.noun, marker.own);
                    self.attach(&mut nodes, phrase.noun, head, UniversalRelation::Nmod);
                    phrase = Phrase {
                        noun: head,
                        marker: None,
                        focus_also: false,
                    };
                    continue;
                }
                if is_ja
                    && at + 1 < content_end
                    && matches!(words[at].form.as_str(), "で" | "から" | "と" | "へ")
                    && words[at + 1].form == "の"
                    && self.starts_noun_phrase(&words, at + 2)
                {
                    let particle = at;
                    let no_linker = at + 1;
                    let concept_id = match words[particle].form.as_str() {
                        "で" => "uast:in",
                        "から" => "uast:from",
                        "と" => "uast:with",
                        "へ" => "uast:to",
                        _ => unreachable!(),
                    };
                    at += 2;
                    let head = self.noun_phrase(&words, &mut nodes, &mut at, language)?;
                    nodes[particle].upos = UPos::Adp;
                    nodes[particle].lemma = Some(words[particle].form.clone());
                    nodes[particle].features.clear();
                    nodes[particle].concept = Some(concept_id.parse().expect("valid concept"));
                    nodes[no_linker].upos = UPos::Adp;
                    nodes[no_linker].lemma = Some("の".to_string());
                    nodes[no_linker].features.clear();
                    nodes[no_linker].concept = None;
                    self.attach(&mut nodes, particle, phrase.noun, UniversalRelation::Case);
                    self.attach(&mut nodes, no_linker, phrase.noun, UniversalRelation::Case);
                    self.attach(&mut nodes, phrase.noun, head, UniversalRelation::Nmod);
                    phrase = Phrase {
                        noun: head,
                        marker: None,
                        focus_also: false,
                    };
                    continue;
                }
                break;
            }
            let coordinates = at + 1 < content_end
                && markers.iter().any(|marker| {
                    marker.particle == words[at].form && marker.own == UniversalRelation::Cc
                })
                && self.starts_noun_phrase(&words, at + 1);
            if coordinates {
                // 山梨県と静岡県: the と is written before the second noun and
                // belongs to it, and that noun is the first's `conj`.
                let particle = at;
                at += 1;
                let second = self.noun_phrase(&words, &mut nodes, &mut at, language)?;
                self.attach(&mut nodes, particle, second, UniversalRelation::Cc);
                self.attach(&mut nodes, second, noun, UniversalRelation::Conj);
                phrases.push(Phrase {
                    noun,
                    marker: None,
                    focus_also: false,
                });
                continue;
            }
            // Comitative `と` (`犬と走る`, `君と逢う`) when not coordinating two
            // nouns: marks an oblique accompaniment phrase (`uast:with`).
            if at < content_end && is_ja && words[at].form == "と" {
                nodes[at].upos = UPos::Adp;
                nodes[at].concept = Some("uast:with".parse().expect("uast:with"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "と".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Com".parse().expect("Case=Com"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Japanese comparative standard particle `より` (`太陽は月より暖かい`):
            // marks an oblique standard (`uast:than`) of a comparative adjectival
            // predicate.
            if at < content_end && is_ja && words[at].form == "より" {
                nodes[at].upos = UPos::Adp;
                nodes[at].concept = Some("uast:than".parse().expect("uast:than"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "より".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Abl".parse().expect("Case=Abl"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Japanese ablative postposition `から` (`犬が家から来る`, `子供が森から走る`):
            // following a noun phrase (clausal `から` was already split above),
            // marks an oblique source (`uast:from`).
            if at < content_end && is_ja && words[at].form == "から" {
                nodes[at].upos = UPos::Adp;
                nodes[at].lemma = Some("から".to_string());
                nodes[at].features.clear();
                nodes[at].concept = Some("uast:from".parse().expect("uast:from"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "から".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Abl".parse().expect("Case=Abl"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Japanese action-location postposition `で` (`子供が庭で遊ぶ`, `犬が家で寝る`):
            // following a noun phrase before a verbal predicate (never a `である`
            // nominal predicate), marks an oblique location (`uast:in`).
            if at < content_end
                && is_ja
                && words[at].form == "で"
                && words[predicate].upos == UPos::Verb
                && nominal.is_none()
            {
                nodes[at].upos = UPos::Adp;
                nodes[at].lemma = Some("で".to_string());
                nodes[at].features.clear();
                nodes[at].concept = Some("uast:in".parse().expect("uast:in"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "で".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Loc".parse().expect("Case=Loc"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Japanese directional allative postposition `へ` (`犬が家へ行く`,
            // `鳥が山へ飛ぶ`, `友達が村へ来る`): marks an oblique goal (`uast:to`).
            if at < content_end && is_ja && words[at].form == "へ" {
                nodes[at].upos = UPos::Adp;
                nodes[at].lemma = Some("へ".to_string());
                nodes[at].features.clear();
                nodes[at].concept = Some("uast:to".parse().expect("uast:to"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "へ".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=All".parse().expect("Case=All"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Japanese locative existence postposition `に` (`犬が家にいる`,
            // `本が部屋にある`): marks the location oblique (`uast:in`) of a
            // lexical `いる`/`ある` predicate (never a `である` copula).
            if at < content_end
                && is_ja
                && words[at].form == "に"
                && nominal.is_none()
                && matches!(words[predicate].lemma.as_str(), "ある" | "いる")
            {
                nodes[at].upos = UPos::Adp;
                nodes[at].lemma = Some("に".to_string());
                nodes[at].features.clear();
                nodes[at].concept = Some("uast:in".parse().expect("uast:in"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "に".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Loc".parse().expect("Case=Loc"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Nominal change-of-state complement (`子供は犬になる`): `に` before
            // `なる` marks the resultative `xcomp` nominal rather than `iobj`.
            if at < content_end
                && is_ja
                && words[at].form == "に"
                && is_become_verb(&words[predicate])
            {
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "に".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Xcomp),
                        feature: "Case=Dat".parse().expect("Case=Dat"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            // Passive agent (`本が子供に読まれた`, `手紙は友達に書かれる`): `に`
            // before a Japanese passive verb (`Voice=Pass`) marks the oblique
            // agent (`uast:by_agent`) rather than `iobj`.
            if at < content_end
                && is_ja
                && words[at].form == "に"
                && words[predicate].upos == UPos::Verb
                && words[predicate]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::VOICE, &FeatureValue::PASS))
            {
                nodes[at].upos = UPos::Adp;
                nodes[at].concept = Some("uast:by_agent".parse().expect("uast:by_agent"));
                phrase.marker = Some((
                    at,
                    crate::CaseMarker {
                        particle: "に".to_string(),
                        upos: UPos::Adp,
                        relation: Some(UniversalRelation::Obl),
                        feature: "Case=Dat".parse().expect("Case=Dat"),
                        own: UniversalRelation::Case,
                    },
                ));
                at += 1;
                phrases.push(phrase);
                continue;
            }
            if at < content_end && is_ja && words[at].form == "も" && words[at].upos == UPos::Adv {
                // Additive focus `も` (`私も`, `本も`) attaches to the focused
                // nominal as `advmod` (`uast:also`) while leaving its syntactic
                // role to positional assignment, except that `assign_phrases`
                // refuses ambiguous `も`-only arguments where `も` could have
                // replaced either `が` or `を`.
                self.attach(&mut nodes, at, phrase.noun, UniversalRelation::Advmod);
                phrase.focus_also = true;
                at += 1;
                phrases.push(phrase);
                continue;
            }
            if at < content_end
                && let Some(marker) = markers
                    .iter()
                    .find(|marker| marker.particle == words[at].form)
            {
                phrase.marker = Some((at, marker.clone()));
                at += 1;
            }
            phrases.push(phrase);
        }

        self.assign_phrases(&mut nodes, &phrases, clause_root, &words, language)?;
        // Japanese negative determiner circumfix `どの <Noun> も ... ない`
        // (`どの子供も本を読まない。`, `子供がどの本も読まない。`,
        // `どの家も大きくない。`): under a negated non-interrogative clause,
        // reclassify `どの` + `も` on an argument into `uast:no_det` +
        // `uast:no_det_mo`, and reject bare `uast:no_det` outside this frame
        // so interrogative `どの <Noun> が ... か？` always stays `uast:which_det`.
        if is_ja {
            let clause_is_int = nodes[clause_root]
                .features
                .iter()
                .any(|f| f.has(&FeatureName::MOOD, &FeatureValue::INT));
            let clause_is_neg = nodes[clause_root]
                .features
                .iter()
                .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
                || nodes.iter().any(|dep| {
                    dep.head == Some(clause_root)
                        && dep.relation.relation == UniversalRelation::Cop
                        && dep
                            .features
                            .iter()
                            .any(|f| f.has(&FeatureName::POLARITY, &FeatureValue::NEG))
                });
            let no_det_concept: uast_core::ConceptId = "uast:no_det".parse().expect("uast:no_det");
            let no_det_mo_concept: uast_core::ConceptId =
                "uast:no_det_mo".parse().expect("uast:no_det_mo");
            let mut matched_no_dets = std::collections::HashSet::new();
            if clause_is_neg && !clause_is_int {
                for np_idx in 0..nodes.len() {
                    if nodes[np_idx].head != Some(clause_root) {
                        continue;
                    }
                    let dono_det = (0..nodes.len()).find(|&j| {
                        nodes[j].head == Some(np_idx)
                            && nodes[j].relation.relation == UniversalRelation::Det
                            && words[j].form == "どの"
                    });
                    let mo_adv = (0..nodes.len()).find(|&j| {
                        nodes[j].head == Some(np_idx)
                            && nodes[j].relation.relation == UniversalRelation::Advmod
                            && words[j].form == "も"
                    });
                    if let (Some(det_idx), Some(mo_idx)) = (dono_det, mo_adv) {
                        nodes[det_idx].concept = Some(no_det_concept.clone());
                        nodes[det_idx]
                            .features
                            .retain(|f| f.name != FeatureName::PRON_TYPE);
                        nodes[det_idx]
                            .features
                            .push("PronType=Neg".parse().expect("PronType=Neg"));
                        nodes[mo_idx].relation.relation = UniversalRelation::Discourse;
                        nodes[mo_idx].concept = Some(no_det_mo_concept.clone());
                        matched_no_dets.insert(det_idx);
                    }
                }
            }
            let which_det_concept: uast_core::ConceptId =
                "uast:which_det".parse().expect("uast:which_det");
            for (idx, node) in nodes.iter_mut().enumerate() {
                if node.relation.relation == UniversalRelation::Det
                    && node.concept.as_ref() == Some(&no_det_concept)
                    && !matched_no_dets.contains(&idx)
                {
                    return Err(LanguageError::new(
                        "Japanese negative determiner どの requires circumfixal も and a negated non-interrogative predicate",
                    ));
                }
                if node.relation.relation == UniversalRelation::Det
                    && words[idx].form == "どの"
                    && !matched_no_dets.contains(&idx)
                {
                    node.concept = Some(which_det_concept.clone());
                }
            }
        }
        // Japanese comparative standard `より` (`uast:than`) marks `Degree=Cmp`
        // on an adjectival predicate (`太陽は月より暖かい`) and carries no target
        // morphological `Case=Abl` on the standard noun.
        if is_ja {
            let than_obls: Vec<usize> = (0..nodes.len())
                .filter(|&obl_idx| {
                    nodes[obl_idx].head == Some(clause_root)
                        && nodes[obl_idx].relation.relation == UniversalRelation::Obl
                        && nodes.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:than")
                        })
                })
                .collect();
            if !than_obls.is_empty() {
                if nodes[clause_root].upos != UPos::Adj {
                    return Err(LanguageError::new(
                        "comparative standard より requires an adjectival predicate",
                    ));
                }
                for obl_idx in than_obls {
                    nodes[obl_idx]
                        .features
                        .retain(|f| f.name != FeatureName::CASE);
                }
                if !nodes[clause_root]
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::CMP))
                {
                    nodes[clause_root]
                        .features
                        .push(Feature::new(FeatureName::DEGREE, FeatureValue::CMP));
                }
            }
            let stripped_case_obls: Vec<usize> = (0..nodes.len())
                .filter(|&obl_idx| {
                    nodes[obl_idx].head == Some(clause_root)
                        && nodes[obl_idx].relation.relation == UniversalRelation::Obl
                        && nodes.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep.concept.as_ref().is_some_and(|c| {
                                    matches!(c.as_str(), "uast:by_agent" | "uast:from" | "uast:in")
                                })
                        })
                })
                .collect();
            for obl_idx in stripped_case_obls {
                nodes[obl_idx]
                    .features
                    .retain(|f| f.name != FeatureName::CASE);
            }
            if nominal.is_none()
                && matches!(words[predicate].lemma.as_str(), "ある" | "いる")
                && let Some(loc_obl_idx) = nodes.iter().enumerate().find_map(|(obl_idx, obl)| {
                    (obl.head == Some(clause_root)
                        && obl.relation.relation == UniversalRelation::Obl
                        && nodes.iter().any(|dep| {
                            dep.head == Some(obl_idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:in")
                        }))
                    .then_some(obl_idx)
                })
            {
                let subj_idx = nodes.iter().enumerate().find_map(|(s_idx, s)| {
                    (s.head == Some(clause_root) && s.relation.relation == UniversalRelation::Nsubj)
                        .then_some(s_idx)
                });
                nodes[clause_root].upos = UPos::Verb;
                if subj_idx.is_some_and(|s| loc_obl_idx < s) {
                    // Location-initial `庭に犬がいる。` -> presentational existential (`uast:exist`).
                    nodes[clause_root].concept = Some("uast:exist".parse().expect("uast:exist"));
                } else {
                    // Subject-initial `犬が庭にいる。` -> locative existence (`uast:loc_exist`).
                    nodes[clause_root].concept =
                        Some("uast:loc_exist".parse().expect("uast:loc_exist"));
                }
            }
        }
        // Trailing words after the predicate: sentence-final particles (`よ`,
        // `ね`, `か`, `の`) attach as `discourse`, while auxiliaries attach as `aux`.
        for node in &mut nodes[predicate + 1..] {
            node.head = Some(clause_root);
            let rel = if matches!(node.upos, UPos::Part | UPos::Adp) {
                "discourse"
            } else {
                "aux"
            };
            node.relation = rel.parse().expect("a relation");
        }
        nodes[clause_root].head = None;
        nodes[clause_root].relation = "root".parse().expect("a relation");
        if is_na_adj_copula {
            self.attach(&mut nodes, predicate, clause_root, UniversalRelation::Cop);
        } else {
            // What the copula says of the subject hangs from it as `cop`, and the
            // root is the predicate -- ある in である, だ in だ. What the predicate
            // carries on besides its nominal -- である's で -- is its `compound`.
            match nominal {
                // である: the nominal is `cop` and the copula before the auxiliary
                // is the predicate's `compound`.
                Some(nominal) => {
                    self.attach(&mut nodes, nominal, predicate, UniversalRelation::Cop);
                    for carried in nominal + 1..predicate {
                        self.attach(&mut nodes, carried, predicate, UniversalRelation::Compound);
                    }
                }
                // だ: its nominal is the predicate's `compound`.
                None => {
                    for carried in predicate_start..predicate {
                        self.attach(&mut nodes, carried, predicate, UniversalRelation::Compound);
                    }
                }
            }
            // The copula before an auxiliary writes its carrying-on form: である's
            // で is だ as a gerund.
            if copula
                && let Some(carried) = (predicate_start..predicate).find(|&at| {
                    nodes[at]
                        .morphemes
                        .iter()
                        .any(|morpheme| morpheme.form == "だ")
                })
                && !nodes[carried]
                    .features
                    .iter()
                    .any(|feature| feature.name == FeatureName::VERB_FORM)
            {
                nodes[carried]
                    .features
                    .push(Feature::new(FeatureName::VERB_FORM, FeatureValue::GER));
            }
        }

        if matches!(
            language.as_str().split('-').next(),
            Some("ka" | "ne" | "eu" | "kl" | "bo")
        ) {
            self.case_from_relation(&words, &mut nodes, language)?;
        }
        let words_len = words.len();
        let root = clause_root;
        self.finish(
            &forms,
            words_len,
            nodes,
            words_len,
            root,
            punctuation,
            Vec::new(),
        )
    }

    /// Marks each phrase's head with the particle that follows it, and hangs
    /// the phrase, and the particle, on the predicate.
    ///
    /// A marked phrase takes the role its particle names: が the subject, を the
    /// object, に the dative. A phrase whose particle names no relation, or is
    /// unmarked, takes the role its place gives it among such phrases -- the
    /// subject first, then a place, then an object -- and a role already taken
    /// falls back the same way. The topic は is not a role: it attaches as
    /// `discourse`, so 富士山は is the topic and, by place, the subject.
    fn assign_phrases(
        &self,
        nodes: &mut [SyntacticWord],
        phrases: &[Phrase],
        predicate: usize,
        words: &[Word],
        language: &LanguageTag,
    ) -> Result<(), LanguageError> {
        let named: Vec<Option<UniversalRelation>> = phrases
            .iter()
            .map(|phrase| {
                phrase
                    .marker
                    .as_ref()
                    .and_then(|(_, marker)| phrase_role(marker))
                    .or_else(|| {
                        // In case-inflecting SOV languages without postpositional
                        // case particles (e.g. Turkic `Юйню кёреди.`), a noun
                        // explicitly inflected for `Case=Acc` (and not `Case=Nom`)
                        // marks `Obj` directly even when the subject is dropped.
                        if words[predicate].upos == UPos::Verb
                            && words[predicate].lemma != "だ"
                            && self
                                .nominal_case(
                                    words,
                                    nodes,
                                    phrase.noun,
                                    UniversalRelation::Nsubj,
                                    language,
                                )
                                .ok()
                                .flatten()
                                == Some(false)
                            && self
                                .nominal_case(
                                    words,
                                    nodes,
                                    phrase.noun,
                                    UniversalRelation::Obj,
                                    language,
                                )
                                .ok()
                                .flatten()
                                != Some(false)
                        {
                            Some(UniversalRelation::Obj)
                        } else {
                            None
                        }
                    })
            })
            .collect();
        let unnamed_count = named.iter().filter(|role| role.is_none()).count();
        let predicate_valency = self.valency_of(&words[predicate], language);
        let is_non_copula_verb =
            words[predicate].upos == UPos::Verb && words[predicate].lemma != "だ";
        // A phrase a particle names keeps that name, and it claims it before
        // any phrase is placed by position: in 富士山は…静岡県が… the が gives
        // 静岡県 the subject, and the topic falls back to a role still free.
        let mut by_place: Vec<UniversalRelation> = vec![UniversalRelation::Nsubj; phrases.len()];
        let mut unplaced = 0;
        for (index, role) in by_place.iter_mut().enumerate() {
            *role = match named[index] {
                Some(role) => role,
                None => {
                    let role = match unplaced {
                        0 => UniversalRelation::Nsubj,
                        1 => UniversalRelation::Obl,
                        _ => UniversalRelation::Obj,
                    };
                    unplaced += 1;
                    role
                }
            };
        }
        // A named role is spoken for before any phrase is placed, so an
        // unmarked phrase that would take it by position falls back along a
        // fixed list. The walk goes subject, dative, place, object -- and to
        // the object first where the subject is already spoken for, since a
        // clause that marks its subject and leaves its object bare (아이 가 책
        // 읽는다) has the object next, not a place. An object is the one role
        // a clause may hold twice (「…を…を」 is a clause a reader must still
        // read), and the walk reaches it in at most three steps.
        let mut taken: Vec<UniversalRelation> = named.iter().flatten().copied().collect();
        for (index, phrase) in phrases.iter().enumerate() {
            let mut role = by_place[index];
            let mut steps = 0;
            // Additive `も` replaces case particles `が` and `を`, so a single
            // `も`-marked argument before a transitive or unknown-valency verb
            // (`本も読む。`) is genuinely ambiguous between subject and object,
            // and a second `も`-marked argument after a subject with unknown
            // verb valency is ambiguous between object and oblique.
            if phrase.focus_also && named[index].is_none() && is_non_copula_verb {
                if !taken.contains(&UniversalRelation::Nsubj)
                    && !taken.contains(&UniversalRelation::Obj)
                    && unnamed_count == 1
                    && predicate_valency != Some(false)
                {
                    return Err(LanguageError::new(format!(
                        "{:?} with `も` before {:?} is ambiguous between subject and object",
                        words[phrase.noun].form, words[predicate].form
                    )));
                }
                if taken.contains(&UniversalRelation::Nsubj)
                    && !taken.contains(&UniversalRelation::Obj)
                    && predicate_valency.is_none()
                {
                    return Err(LanguageError::new(format!(
                        "{:?} with `も` after a subject before {:?} has ambiguous grammatical role because verb valency is unknown",
                        words[phrase.noun].form, words[predicate].form
                    )));
                }
            }
            // The subject a phrase takes by position is already spoken for:
            // where the verb is one that takes an object, and no object is
            // spoken for yet, the next bare noun is what the verb acts on and
            // not a dative. A verb that takes none (ある, "to be somewhere")
            // leaves the phrase to the place its position gives it.
            if named[index].is_none()
                && matches!(role, UniversalRelation::Nsubj | UniversalRelation::Obl)
                && taken.contains(&UniversalRelation::Nsubj)
                && !taken.contains(&UniversalRelation::Obj)
                && predicate_valency == Some(true)
            {
                role = UniversalRelation::Obj;
            }
            while named[index].is_none()
                && role != UniversalRelation::Obj
                && taken.contains(&role)
                && steps < 3
            {
                role = match role {
                    UniversalRelation::Nsubj => UniversalRelation::Iobj,
                    UniversalRelation::Iobj => UniversalRelation::Obl,
                    _ => UniversalRelation::Obj,
                };
                steps += 1;
            }
            taken.push(role);
            self.attach(nodes, phrase.noun, predicate, role);
            if let Some((particle, marker)) = &phrase.marker {
                self.attach(nodes, *particle, phrase.noun, marker.own);
            }
        }
        Ok(())
    }

    /// Everything after the clause: punctuation, and nothing else.
    #[allow(clippy::too_many_arguments)]
    fn finish(
        &self,
        forms: &[String],
        words_len: usize,
        mut nodes: Vec<SyntacticWord>,
        at: usize,
        root: usize,
        punctuation: Vec<(String, Span)>,
        multiword_tokens: Vec<MultiwordToken>,
    ) -> Result<DependencyAnalysis, LanguageError> {
        if at < words_len {
            return Err(LanguageError::new(format!(
                "this reader cannot place {:?} after the clause",
                forms[at]
            )));
        }
        let is_interrogative = punctuation
            .iter()
            .any(|(symbol, _)| matches!(symbol.as_str(), "?" | "？" | "؟"))
            || nodes.iter().any(|node| {
                node.head == Some(root)
                    && node.relation.relation != UniversalRelation::Ccomp
                    && node.features.iter().any(|feature| {
                        feature.name == FeatureName::PRON_TYPE
                            && feature.values.iter().any(|value| value.as_str() == "Int")
                    })
            });
        if is_interrogative {
            add_mood_int(&mut nodes[root].features);
        }
        for (symbol, span) in punctuation {
            nodes.push(SyntacticWord {
                form: symbol,
                lemma: None,
                upos: UPos::Punct,
                xpos: None,
                features: Vec::new(),
                head: Some(root),
                relation: "punct".parse().expect("a relation"),
                span: Some(span),
                misc: None,
                concept: None,
                morphemes: Vec::new(),
            });
        }
        Ok(DependencyAnalysis {
            words: nodes,
            multiword_tokens,
        })
    }

    /// Whether the profile's table puts `relation`'s words after their head.
    ///
    /// A reader asks when it meets a word that may either open or close a
    /// phrase: for most relations the answer is the same in every language, and
    /// for a determiner it is not -- Indonesian writes *itu* after the noun and
    /// English writes *the* before it.
    fn follows_its_head(&self, relation: UniversalRelation) -> bool {
        let word = SyntacticWord {
            form: String::new(),
            lemma: None,
            upos: UPos::Det,
            xpos: None,
            features: Vec::new(),
            head: None,
            relation: DependencyRelation {
                relation,
                subtype: None,
            },
            span: None,
            misc: None,
            concept: None,
            morphemes: Vec::new(),
        };
        self.profile.order.key(&word, None).0 == Side::After
    }

    /// A prepositional phrase: an adposition and a noun phrase. Returns the
    /// noun, with the adposition hanging from it as `case`.
    fn adpositional_phrase(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        self.adpositional_phrase_inner(words, nodes, at, language, false)
    }

    fn adpositional_phrase_after_predicate(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
    ) -> Result<usize, LanguageError> {
        self.adpositional_phrase_inner(words, nodes, at, language, true)
    }

    fn adpositional_phrase_inner(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
        language: &LanguageTag,
        after_predicate: bool,
    ) -> Result<usize, LanguageError> {
        let adposition = *at;
        *at += 1;
        let noun = self.noun_phrase_inner(words, nodes, at, language, false, after_predicate)?;
        self.attach(nodes, adposition, noun, UniversalRelation::Case);
        Ok(noun)
    }

    fn attach(
        &self,
        nodes: &mut [SyntacticWord],
        word: usize,
        head: usize,
        relation: UniversalRelation,
    ) {
        nodes[word].head = Some(head);
        nodes[word].relation = relation.to_string().parse().expect("a relation");
    }
}

fn add_mood_int(features: &mut Vec<Feature>) {
    let int_value: FeatureValue = "Int".parse().expect("Int");
    if let Some(mood) = features
        .iter_mut()
        .find(|feature| feature.name == FeatureName::MOOD)
    {
        if !mood.values.contains(&int_value) {
            mood.values.push(int_value);
            mood.values.sort();
        }
    } else {
        features.push(Feature::new(FeatureName::MOOD, int_value));
    }
}

fn merge_features(
    features: &mut Vec<Feature>,
    additional: Vec<Feature>,
) -> Result<(), LanguageError> {
    for feature in additional {
        if let Some(existing) = features
            .iter_mut()
            .find(|existing| existing.name == feature.name)
        {
            let Some(intersection) = existing.intersection(&feature) else {
                return Err(LanguageError::new(format!(
                    "the lexicon and morphology disagree on {}: {existing} and {feature}",
                    feature.name
                )));
            };
            *existing = intersection;
        } else {
            features.push(feature);
        }
    }
    Ok(())
}

/// Whether a word is marked first or second person, which no third-person
/// relative pronoun can be.
fn is_first_or_second_person(word: &Word) -> bool {
    word.features.iter().any(|feature| {
        feature.has(&FeatureName::PERSON, &FeatureValue::FIRST)
            || feature.has(&FeatureName::PERSON, &FeatureValue::SECOND)
    })
}

fn try_word_readings<F>(
    candidates: &[Vec<Word>],
    mut parse: F,
) -> Result<DependencyAnalysis, LanguageError>
where
    F: FnMut(Vec<Word>) -> Result<DependencyAnalysis, LanguageError>,
{
    const MAX_ATTEMPTS: usize = 64;
    if candidates.iter().any(|options| options.is_empty()) {
        return Err(LanguageError::new("a word has no reading in this catalog"));
    }
    let mut indices = vec![0usize; candidates.len()];
    let mut first_error = None;
    let mut first_ok: Option<(DependencyAnalysis, Vec<usize>)> = None;
    for _ in 0..MAX_ATTEMPTS {
        let words: Vec<Word> = candidates
            .iter()
            .zip(&indices)
            .map(|(options, &choice)| options[choice].clone())
            .collect();
        match parse(words) {
            Ok(analysis) => {
                first_ok = Some((analysis, indices.clone()));
                break;
            }
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        let mut advanced = false;
        for pos in (0..candidates.len()).rev() {
            if indices[pos] + 1 < candidates[pos].len() {
                indices[pos] += 1;
                for reset in &mut indices[pos + 1..] {
                    *reset = 0;
                }
                advanced = true;
                break;
            }
        }
        if !advanced {
            break;
        }
    }
    let Some((mut best, best_indices)) = first_ok else {
        return Err(first_error.unwrap_or_else(|| LanguageError::new("no word readings to parse")));
    };
    // When a token has multiple same-POS readings with distinct concepts (e.g.
    // German `sie` = 3sg fem vs 3pl, English `you` = 2sg vs 2pl), check whether
    // an alternative same-POS reading also survives full parsing and agreement.
    // If another reading survives with a different concept, keep uncertainty
    // explicit by clearing the unresolved concept and any disagreeing features.
    for pos in 0..candidates.len() {
        let chosen = &candidates[pos][best_indices[pos]];
        let alt_choices: Vec<usize> = candidates[pos]
            .iter()
            .enumerate()
            .filter_map(|(idx, cand)| {
                (idx != best_indices[pos]
                    && cand.upos == chosen.upos
                    && cand.concept != chosen.concept)
                    .then_some(idx)
            })
            .collect();
        if alt_choices.is_empty() {
            continue;
        }
        for alt_idx in alt_choices {
            let mut probe = best_indices.clone();
            probe[pos] = alt_idx;
            let words: Vec<Word> = candidates
                .iter()
                .zip(&probe)
                .map(|(options, &choice)| options[choice].clone())
                .collect();
            if let Ok(alt) = parse(words) {
                let target_span = chosen.span;
                let best_word_idx = best.words.iter().position(|w| {
                    w.upos == chosen.upos
                        && ((target_span.is_some() && w.span == target_span)
                            || (target_span.is_none() && w.form.eq_ignore_ascii_case(&chosen.form)))
                });
                let alt_word_idx = alt.words.iter().position(|w| {
                    w.upos == chosen.upos
                        && ((target_span.is_some() && w.span == target_span)
                            || (target_span.is_none() && w.form.eq_ignore_ascii_case(&chosen.form)))
                });
                if let (Some(bi), Some(ai)) = (best_word_idx, alt_word_idx)
                    && best.words[bi].concept != alt.words[ai].concept
                {
                    best.words[bi].concept = None;
                    let alt_feats = &alt.words[ai].features;
                    best.words[bi].features.retain(|f| alt_feats.contains(f));
                }
            }
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::Chunker;
    use crate::{Catalog, LanguageProfile, Realizer};
    use uast_core::{Inflection, LanguageTag, Lexeme, Spelling, UPos, Valency};

    fn entry(language: &str, upos: UPos, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
        Lexeme {
            headword: headword.to_string(),
            language: language.parse().expect("a language tag"),
            upos: Some(upos),
            spellings: Vec::<Spelling>::new(),
            inflections: forms
                .iter()
                .map(|(form, features)| Inflection {
                    form: form.to_string(),
                    features: features
                        .iter()
                        .map(|text| text.parse().expect("a UD feature"))
                        .collect(),
                    dialect: None,
                })
                .collect(),
            ..Lexeme::default()
        }
    }

    fn english() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                entry("en", UPos::Det, "the", &[("the", &["Number=Sing"])]),
                entry(
                    "en",
                    UPos::Noun,
                    "house",
                    &[("house", &["Number=Sing"]), ("houses", &["Number=Plur"])],
                ),
                entry("en", UPos::Adj, "white", &[("white", &["Number=Sing"])]),
                entry("en", UPos::Adj, "big", &[("big", &["Number=Sing"])]),
                entry(
                    "en",
                    UPos::Aux,
                    "be",
                    &[("is", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                entry("en", UPos::Noun, "cat", &[("cat", &["Number=Sing"])]),
                entry("en", UPos::Verb, "sit", &[("sat", &["Tense=Past"])]),
                entry("en", UPos::Adp, "on", &[("on", &[])]),
                entry("en", UPos::Noun, "mat", &[("mat", &["Number=Sing"])]),
                entry("en", UPos::Cconj, "and", &[("and", &[])]),
                entry("en", UPos::Noun, "dog", &[("dog", &["Number=Sing"])]),
                entry(
                    "en",
                    UPos::Verb,
                    "run",
                    &[("ran", &["Tense=Past"]), ("run", &["Mood=Imp"])],
                ),
                entry("en", UPos::Verb, "know", &[("know", &["Tense=Pres"])]),
                entry("en", UPos::Verb, "buy", &[("bought", &["Tense=Past"])]),
                entry("en", UPos::Pron, "I", &[("I", &["Case=Nom"])]),
                entry("en", UPos::Sconj, "that", &[("that", &[])]),
                entry(
                    "en",
                    UPos::Pron,
                    "which",
                    &[("which", &[]), ("which", &["PronType=Rel"])],
                ),
            ],
        }
    }

    fn spanish() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                entry(
                    "es",
                    UPos::Det,
                    "el",
                    &[
                        ("el", &["Gender=Masc", "Number=Sing"]),
                        ("la", &["Gender=Fem", "Number=Sing"]),
                    ],
                ),
                entry(
                    "es",
                    UPos::Noun,
                    "casa",
                    &[("casa", &["Gender=Fem", "Number=Sing"])],
                ),
                entry(
                    "es",
                    UPos::Adj,
                    "blanco",
                    &[
                        ("blanco", &["Gender=Masc", "Number=Sing"]),
                        ("blanca", &["Gender=Fem", "Number=Sing"]),
                    ],
                ),
                entry(
                    "es",
                    UPos::Adj,
                    "grande",
                    &[
                        ("grande", &["Gender=Fem", "Number=Sing"]),
                        ("grande", &["Gender=Masc", "Number=Sing"]),
                    ],
                ),
                entry(
                    "es",
                    UPos::Aux,
                    "ser",
                    &[("es", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                entry("es", UPos::Adp, "de", &[("de", &[])]),
                entry(
                    "es",
                    UPos::Noun,
                    "centro",
                    &[("centro", &["Gender=Masc", "Number=Sing"])],
                ),
                entry(
                    "es",
                    UPos::Verb,
                    "venir",
                    &[
                        ("vengo", &["Number=Sing", "Person=1", "Tense=Pres"]),
                        ("viene", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ],
                ),
                entry(
                    "es",
                    UPos::Noun,
                    "hombre",
                    &[("hombre", &["Gender=Masc", "Number=Sing"])],
                ),
                entry(
                    "es",
                    UPos::Verb,
                    "dar",
                    &[("da", &["Number=Sing", "Person=2", "Mood=Imp"])],
                ),
                entry("es", UPos::Pron, "me", &[("me", &["Clitic=Yes"])]),
                entry("es", UPos::Pron, "lo", &[("lo", &["Clitic=Yes"])]),
                entry("es", UPos::Pron, "que", &[("que", &["PronType=Rel"])]),
                entry("es", UPos::Pron, "yo", &[("yo", &[])]),
                {
                    let mut comprar = entry(
                        "es",
                        UPos::Verb,
                        "comprar",
                        &[
                            ("compré", &["Number=Sing", "Person=1", "Tense=Past"]),
                            ("compró", &["Number=Sing", "Person=3", "Tense=Past"]),
                        ],
                    );
                    comprar.valency = Valency::Transitive;
                    comprar
                },
                {
                    let mut cantar = entry(
                        "es",
                        UPos::Verb,
                        "cantar",
                        &[("canta", &["Number=Sing", "Person=3", "Tense=Pres"])],
                    );
                    cantar.valency = Valency::Intransitive;
                    cantar
                },
            ],
        }
    }

    fn tag(text: &str) -> LanguageTag {
        text.parse().expect("a language tag")
    }

    #[test]
    fn a_copular_sentence_is_read_and_written_back() {
        let source = "The house is big.";
        let catalog = english();
        let analysis = Chunker::new(&catalog, &LanguageProfile::english())
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn an_adjective_after_the_noun_is_read_and_written_back() {
        let source = "La casa blanca es grande.";
        let catalog = spanish();
        let analysis = Chunker::new(&catalog, &LanguageProfile::english())
            .analyse(source, &tag("es"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_prepositional_phrase_is_read_and_written_back() {
        let source = "The cat sat on the mat.";
        let catalog = english();
        let analysis = Chunker::new(&catalog, &LanguageProfile::english())
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_fused_token_is_read_as_the_words_it_holds() {
        // "del" is one token and two words: the reader splits it, and the
        // analysis says so.
        let catalog = spanish();
        let analysis = Chunker::new(&catalog, &LanguageProfile::spanish())
            .analyse("El hombre viene del centro.", &tag("es"))
            .expect("it reads");
        assert_eq!(analysis.words.len(), 7, "el hombre viene de el centro .");
        assert_eq!(analysis.multiword_tokens.len(), 1);
        let token = &analysis.multiword_tokens[0];
        assert_eq!(
            (token.form.as_str(), token.first, token.last),
            ("del", 3, 4)
        );
        assert!(token.span.is_some(), "the token has bytes of its own");
        // And the words read inside it have none.
        assert!(analysis.words[3].span.is_none());
        assert!(analysis.words[4].span.is_none());

        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(written.text, "El hombre viene del centro.");
    }

    #[test]
    fn two_noun_phrases_are_coordinated() {
        let source = "The cat and the dog sat.";
        let catalog = english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn two_clauses_are_coordinated() {
        let source = "The cat sat and the dog ran.";
        let catalog = english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_reported_clause_hangs_from_its_verb() {
        let source = "I know that the cat sat.";
        let catalog = english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_language_that_marks_the_subject_drops_it() {
        let source = "Vengo del centro.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn an_imperative_stands_without_a_subject() {
        let source = "Run!";
        let catalog = english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_clitic_token_is_read_as_the_words_it_holds() {
        let source = "Dámelo.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        assert_eq!(analysis.words.len(), 4, "da me lo .");
        assert_eq!(analysis.multiword_tokens.len(), 1);
        assert_eq!(analysis.multiword_tokens[0].form, "Dámelo");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_relative_clause_narrows_its_noun() {
        let source = "The house which I bought is big.";
        let catalog = english();
        let profile = LanguageProfile::english();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    fn german() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                entry(
                    "de",
                    UPos::Det,
                    "der",
                    &[
                        ("der", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                        ("den", &["Gender=Masc", "Number=Sing", "Case=Acc"]),
                    ],
                ),
                entry(
                    "de",
                    UPos::Noun,
                    "Hund",
                    &[("Hund", &["Gender=Masc", "Number=Sing"])],
                ),
                entry(
                    "de",
                    UPos::Verb,
                    "aufstehen",
                    &[("steht", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                entry("de", UPos::Part, "auf", &[("auf", &[])]),
                entry(
                    "de",
                    UPos::Noun,
                    "Mann",
                    &[("Mann", &["Gender=Masc", "Number=Sing"])],
                ),
                entry(
                    "de",
                    UPos::Verb,
                    "sehen",
                    &[("sieht", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                entry("de", UPos::Adv, "heute", &[("Heute", &[])]),
            ],
        }
    }

    #[test]
    fn a_separable_verb_is_read_with_its_particle() {
        let source = "Der Hund steht auf.";
        let catalog = german();
        let profile = LanguageProfile::german();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("de"))
            .expect("it reads");
        let particle = analysis
            .words
            .iter()
            .find(|word| word.form == "auf")
            .expect("the particle");
        assert_eq!(particle.relation.to_string(), "compound");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("de"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_verb_second_clause_opens_with_something_else() {
        let source = "Heute sieht der Hund den Mann.";
        let catalog = german();
        let profile = LanguageProfile::german();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("de"))
            .expect("it reads");
        // The reading the order asks for: the adverb opens the clause, the
        // subject stands after the verb, and the object after that.
        assert_eq!(analysis.words[0].relation.to_string(), "advmod");
        assert_eq!(analysis.words[3].relation.to_string(), "nsubj");
        assert_eq!(analysis.words[5].relation.to_string(), "obj");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("de"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_relative_without_a_subject_is_read_by_the_person_of_the_verb() {
        let source = "La casa que compré es grande.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        let marker = analysis
            .words
            .iter()
            .find(|word| word.form == "que")
            .expect("the marker");
        assert_eq!(marker.relation.to_string(), "obj");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_transitive_verb_with_nothing_to_govern_takes_the_marker() {
        let source = "La casa que compró es grande.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        let marker = analysis
            .words
            .iter()
            .find(|word| word.form == "que")
            .expect("the marker");
        assert_eq!(marker.relation.to_string(), "obj");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn an_intransitive_verb_leaves_the_marker_as_its_subject() {
        let source = "El hombre que canta es grande.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        let marker = analysis
            .words
            .iter()
            .find(|word| word.form == "que")
            .expect("the marker");
        assert_eq!(marker.relation.to_string(), "nsubj");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_relative_object_can_have_its_own_subject() {
        let source = "La casa que yo compré es grande.";
        let catalog = spanish();
        let profile = LanguageProfile::spanish();
        let analysis = Chunker::new(&catalog, &profile)
            .analyse(source, &tag("es"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("es"), &profile)
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_sentence_it_cannot_place_is_refused() {
        let catalog = english();
        let profile = LanguageProfile::english();
        let chunker = Chunker::new(&catalog, &profile);
        // No subject: the clause starts with its verb.
        let error = chunker
            .analyse("Sat on the mat.", &tag("en"))
            .expect_err("no subject");
        assert!(error.to_string().contains("noun phrase"), "{error}");
        // A word the lexicon does not have.
        let error = chunker
            .analyse("The cat is purple.", &tag("en"))
            .expect_err("no such word");
        assert!(error.to_string().contains("purple"), "{error}");
    }
}
