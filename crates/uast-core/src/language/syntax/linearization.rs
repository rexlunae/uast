use super::{
    DependencyAnalysis, Feature, FeatureName, FeatureValue, SyntacticWord, UPos, UniversalRelation,
};
use crate::LanguageError;
use serde::{Deserialize, Serialize};

type OrderedChildren<'a> = (&'a [Vec<usize>], &'a [(Side, u8, bool)]);

/// Which side of its head a dependent is spoken on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Before,
    After,
}

impl Side {
    /// The other side: before is to after as after is to before.
    pub fn other(self) -> Self {
        match self {
            Side::Before => Side::After,
            Side::After => Side::Before,
        }
    }
}

/// Where one relation's words stand: the side of their head, and their rank
/// among the words on that side, lowest first.
///
/// A rule may also be *conditioned* on a word's features, which is how a
/// language's freer order is expressed without giving up determinism: Spanish
/// puts a neutral subject before the verb and a focused one after it, so its
/// profile lists `nsubj` once with `Prominence=Foc` before the general rule.
/// The narrower rule comes first and the first match wins, so a table reads as
/// exceptions followed by the rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub relation: UniversalRelation,
    /// Features a word must carry for this rule to apply; empty for any word
    /// of the relation.
    #[serde(default)]
    pub when: Vec<Feature>,
    /// Features the word's *head* must carry; empty for any head. Clitic
    /// placement is said this way: the same object stands before a finite verb
    /// and fuses after an imperative.
    #[serde(default)]
    pub when_head: Vec<Feature>,
    /// Parts of speech the word's *head* must belong to; empty for any head.
    /// Degree adverbs (`more quietly`, `very big`) stand before adjectives and
    /// adverbs even in languages where manner adverbs follow verbs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when_head_upos: Vec<UPos>,
    /// A dependent relation and the features that dependent must carry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_dependent: Option<(UniversalRelation, Vec<Feature>)>,
    pub side: Side,
    pub rank: u8,
}

impl Rule {
    /// `relation`'s words stand before their head, `rank`-th among those that do.
    pub fn before(relation: UniversalRelation, rank: u8) -> Self {
        Self {
            relation,
            when: Vec::new(),
            when_head: Vec::new(),
            when_head_upos: Vec::new(),
            when_dependent: None,
            side: Side::Before,
            rank,
        }
    }

    /// `relation`'s words stand after their head, `rank`-th among those that do.
    pub fn after(relation: UniversalRelation, rank: u8) -> Self {
        Self {
            relation,
            when: Vec::new(),
            when_head: Vec::new(),
            when_head_upos: Vec::new(),
            when_dependent: None,
            side: Side::After,
            rank,
        }
    }

    /// The rule applies only to words carrying `features`, written as UD
    /// features (`Number=Plur`, `Prominence=Foc`); a word carrying all of them
    /// matches, one carrying fewer does not.
    ///
    /// ```
    /// use uast_core::{Rule, Side, UniversalRelation};
    ///
    /// let focused = Rule::after(UniversalRelation::Nsubj, 0).only(&["Prominence=Foc"]);
    /// assert_eq!(focused.when.len(), 1);
    /// assert_eq!(focused.side, Side::After);
    /// ```
    pub fn only(mut self, features: &[&str]) -> Self {
        self.when = features
            .iter()
            .map(|feature| feature.parse().expect("a UD feature"))
            .collect();
        self
    }

    /// The rule applies only to words whose head carries `features`: a clitic
    /// that follows an imperative but precedes a finite verb.
    ///
    /// ```
    /// use uast_core::{Rule, UniversalRelation};
    ///
    /// let enclitic = Rule::after(UniversalRelation::Obj, 0).when_head(&["Mood=Imp"]);
    /// assert_eq!(enclitic.when_head.len(), 1);
    /// ```
    pub fn when_head(mut self, features: &[&str]) -> Self {
        self.when_head = features
            .iter()
            .map(|feature| feature.parse().expect("a UD feature"))
            .collect();
        self
    }

    /// The rule applies only when the word's *head* has one of these parts of
    /// speech (for example, degree adverbs standing before `Adj` or `Adv`).
    pub fn when_head_upos(mut self, upos: &[UPos]) -> Self {
        self.when_head_upos = upos.to_vec();
        self
    }

    /// Applies when a direct dependent of the word carries these features.
    pub fn when_dependent(mut self, relation: UniversalRelation, features: &[&str]) -> Self {
        self.when_dependent = Some((
            relation,
            features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
        ));
        self
    }
}

/// A language's order of words: where each relation stands beside its head, and
/// which side anything unlisted takes.
///
/// Order is read off the dependency tree, so a language is a table rather than
/// a grammar: Spanish puts `amod` after its noun and English before it, both
/// put `det` before the noun and `nsubj` before the predicate, and both put
/// `obj` after it. A relation the table does not name takes
/// [`otherwise`](Self::otherwise), so a language that adds one is ordered
/// deterministically instead of being dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linearization {
    pub rules: Vec<Rule>,
    pub otherwise: Side,
    /// Relations emitted after all other dependents of their phrase head.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phrase_final: Vec<UniversalRelation>,
    /// Whether the finite verb stands second in a main clause, after the first
    /// constituent: German says *Heute sieht der Hund den Mann*, not *Heute der
    /// Hund sieht den Mann*.
    #[serde(default)]
    pub verb_second: bool,
}

impl Linearization {
    /// The order `rules` give, and `otherwise` for anything they do not name.
    pub fn new(rules: Vec<Rule>, otherwise: Side) -> Self {
        Self {
            rules,
            otherwise,
            phrase_final: Vec::new(),
            verb_second: false,
        }
    }

    /// The same table, with the finite verb second in a main clause.
    ///
    /// ```
    /// use uast_core::{Linearization, Side};
    ///
    /// let german = Linearization::new(Vec::new(), Side::After).verb_second();
    /// assert!(german.verb_second);
    /// ```
    pub fn verb_second(mut self) -> Self {
        self.verb_second = true;
        self
    }

    /// Marks relations whose subtrees follow the rest of their head's phrase.
    pub fn phrase_final(mut self, relations: &[UniversalRelation]) -> Self {
        self.phrase_final = relations.to_vec();
        self
    }

    /// The side and rank of `word`, without dependent-conditioned rules.
    /// Phrase-final relations are always placed after their head.
    pub fn key(&self, word: &SyntacticWord, head: Option<&SyntacticWord>) -> (Side, u8) {
        let (side, rank) = self.key_with_dependents(word, head, &[]);
        if self.phrase_final.contains(&word.relation.relation) {
            (Side::After, rank)
        } else {
            (side, rank)
        }
    }

    fn key_with_dependents(
        &self,
        word: &SyntacticWord,
        head: Option<&SyntacticWord>,
        dependents: &[&SyntacticWord],
    ) -> (Side, u8) {
        self.rules
            .iter()
            .find(|rule| {
                rule.relation == word.relation.relation
                    && rule
                        .when
                        .iter()
                        .all(|wanted| word.features.iter().any(|own| own.covers(wanted)))
                    && rule.when_head.iter().all(|wanted| {
                        head.is_some_and(|head| head.features.iter().any(|own| own.covers(wanted)))
                    })
                    && (rule.when_head_upos.is_empty()
                        || head.is_some_and(|head| rule.when_head_upos.contains(&head.upos)))
                    && rule
                        .when_dependent
                        .as_ref()
                        .is_none_or(|(relation, features)| {
                            dependents.iter().any(|dependent| {
                                dependent.relation.relation == *relation
                                    && features.iter().all(|wanted| {
                                        dependent.features.iter().any(|own| own.covers(wanted))
                                    })
                            })
                        })
            })
            .map(|rule| (rule.side, rule.rank))
            .unwrap_or((self.otherwise, u8::MAX))
    }

    /// A table learned from annotated sentences: the side each relation stands
    /// on most often, its rank among the relations that share that side, and --
    /// where enough of its cases go the other way -- the feature that says so.
    ///
    /// The rank is the relation's average place in the group of siblings it
    /// belongs to -- a relation that always comes first averages near zero --
    /// so a few hundred sentences settle the order a hand-written table can
    /// only guess at. A minority side that a word or head feature marks
    /// three times in four becomes a narrowed rule, which is how a fitted table
    /// finds Spanish enclisis without being told. Ties break by name, so the
    /// result is deterministic.
    ///
    /// ```
    /// use uast_core::{DependencyAnalysis, Linearization, Side, UniversalRelation};
    ///
    /// let analyses = [
    ///     DependencyAnalysis::from_conllu(
    ///         "1\tThe\tthe\tDET\t_\t_\t2\tdet\t_\t_\n\
    ///          2\thouse\thouse\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
    ///          3\tis\tbe\tAUX\t_\t_\t4\tcop\t_\t_\n\
    ///          4\tbig\tbig\tADJ\t_\t_\t0\troot\t_\t_\n",
    ///     ).expect("a well-formed analysis"),
    /// ];
    /// let learned = Linearization::learned(&analyses);
    /// assert_eq!(learned.key(&analyses[0].words[0], None).0, Side::Before);
    /// assert_eq!(learned.key(&analyses[0].words[2], None).0, Side::Before);
    /// ```
    pub fn learned(analyses: &[DependencyAnalysis]) -> Self {
        use std::collections::HashMap;

        // One record for every dependent: where it stood, and what it and its
        // head were, which is all a table can be fitted from.
        struct Seen {
            side: Side,
            place: f64,
            word: Vec<Feature>,
            head: Vec<Feature>,
        }
        let mut seen: HashMap<UniversalRelation, Vec<Seen>> = HashMap::new();
        for analysis in analyses {
            let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
            for (at, word) in analysis.words.iter().enumerate() {
                if let Some(head) = word.head
                    && head < analysis.words.len()
                    && head != at
                {
                    groups.entry(head).or_default().push(at);
                }
            }
            for (head, mut kids) in groups {
                kids.sort_unstable();
                for side in [Side::Before, Side::After] {
                    let group: Vec<usize> = kids
                        .iter()
                        .copied()
                        .filter(|&kid| (kid < head) == (side == Side::Before))
                        .collect();
                    let width = group.len();
                    for (place, &kid) in group.iter().enumerate() {
                        seen.entry(analysis.words[kid].relation.relation)
                            .or_default()
                            .push(Seen {
                                side,
                                place: (place as f64 + 1.0) / (width as f64 + 1.0),
                                word: analysis.words[kid].features.clone(),
                                head: analysis.words[head].features.clone(),
                            });
                    }
                }
            }
        }

        let mut rules = Vec::new();
        let mut counted_before = 0usize;
        let mut counted_after = 0usize;

        // The side and the rank of each relation, fitted once; the exceptions
        // are fitted beside them and written first, because the first rule that
        // matches is the one that applies.
        struct Fit {
            majority: Side,
            minority: Option<(Side, Vec<Feature>, Vec<Feature>)>,
            place: f64,
        }
        let mut fits: Vec<(UniversalRelation, Fit)> = Vec::new();
        for (&relation, records) in &seen {
            let before = records.iter().filter(|r| r.side == Side::Before).count();
            let after = records.len() - before;
            counted_before += before;
            counted_after += after;
            // A tie goes to `after`: most dependents in the languages this
            // was fitted on follow their head, and a coin toss should not
            // invent a head-final language.
            let majority = if before > after {
                Side::Before
            } else {
                Side::After
            };
            let minority = majority.other();
            let on_minority: Vec<&Seen> = records.iter().filter(|r| r.side == minority).collect();
            let place: f64 = records
                .iter()
                .filter(|r| r.side == majority)
                .map(|r| r.place)
                .sum::<f64>()
                / records.iter().filter(|r| r.side == majority).count().max(1) as f64;

            // An exception worth writing: a feature that the words of the
            // minority side carry and the others mostly do not. Clitics and
            // relative pronouns are found this way, and so is a verb-second
            // verb's head.
            let mut best: Option<(f64, Vec<Feature>, Vec<Feature>)> = None;
            if !on_minority.is_empty() && on_minority.len() * 7 >= records.len() {
                let mut candidates: HashMap<(bool, String), (usize, usize, Feature)> =
                    HashMap::new();
                for record in records {
                    let mut count = |on_head: bool, features: &[Feature], is_minority: bool| {
                        for feature in features {
                            // Keyed by the whole feature: `Mood=Imp` and
                            // `Mood=Ind` are different evidence, not one name.
                            let entry = candidates
                                .entry((on_head, feature.to_string()))
                                .or_insert((0, 0, feature.clone()));
                            entry.1 += 1;
                            if is_minority {
                                entry.0 += 1;
                            }
                        }
                    };
                    let is_minority = record.side == minority;
                    count(false, &record.word, is_minority);
                    count(true, &record.head, is_minority);
                }
                for ((on_head, name), (minority_count, total, feature)) in candidates {
                    if total < 12 || minority_count * 4 < total * 3 {
                        continue;
                    }
                    let score = minority_count as f64 / total as f64 * total as f64;
                    if best
                        .as_ref()
                        .is_none_or(|(score_now, ..)| score > *score_now)
                    {
                        let _ = name;
                        best = Some(if on_head {
                            (score, Vec::new(), vec![feature])
                        } else {
                            (score, vec![feature], Vec::new())
                        });
                    }
                }
            }
            fits.push((
                relation,
                Fit {
                    majority,
                    minority: best.map(|(_, word, head)| (minority, word, head)),
                    place,
                },
            ));
        }

        // Ranks are places within a side, ties by name so the fit is stable.
        let mut rank: HashMap<(UniversalRelation, Side), u8> = HashMap::new();
        for side in [Side::Before, Side::After] {
            let mut on_side: Vec<&(UniversalRelation, Fit)> = fits
                .iter()
                .filter(|(_, fit)| fit.majority == side)
                .collect();
            on_side.sort_by(|a, b| {
                a.1.place
                    .partial_cmp(&b.1.place)
                    .expect("finite places")
                    .then_with(|| a.0.to_string().cmp(&b.0.to_string()))
            });
            for (at, (relation, _)) in on_side.iter().enumerate() {
                let place = u8::try_from(at).unwrap_or(250);
                rank.insert((*relation, side), place);
            }
        }

        fits.sort_by_key(|(relation, _)| relation.to_string());
        for (relation, fit) in fits {
            if let Some((side, when, when_head)) = fit.minority {
                rules.push(Rule {
                    relation,
                    when,
                    when_head,
                    when_head_upos: Vec::new(),
                    when_dependent: None,
                    side,
                    rank: rank.get(&(relation, fit.majority)).copied().unwrap_or(0),
                });
            }
            rules.push(Rule {
                relation,
                when: Vec::new(),
                when_head: Vec::new(),
                when_head_upos: Vec::new(),
                when_dependent: None,
                side: fit.majority,
                rank: rank.get(&(relation, fit.majority)).copied().unwrap_or(0),
            });
        }

        // What the table does not name stands where most dependents do.
        let otherwise = if counted_before > counted_after {
            Side::Before
        } else {
            Side::After
        };
        Self::new(rules, otherwise)
    }

    /// The words of `analysis` in the order the language speaks them: for each
    /// word, the dependents that stand before it (lowest rank first), the word,
    /// then the dependents that stand after it.
    ///
    /// The order comes from the tree, not from the order the words are stored
    /// in, which is what lets a sentence be built from a transfer stage that
    /// writes its words in any order at all.
    ///
    /// Fails when the analysis is not a tree -- no root, more than one, a head
    /// that is not another word, or words no head reaches -- rather than
    /// choosing an order for it.
    pub fn order(&self, analysis: &DependencyAnalysis) -> Result<Vec<usize>, LanguageError> {
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); analysis.words.len()];
        let mut roots = Vec::new();
        for (at, word) in analysis.words.iter().enumerate() {
            match word.head {
                None => roots.push(at),
                Some(head) if head < analysis.words.len() && head != at => {
                    children[head].push(at);
                }
                Some(head) => {
                    return Err(LanguageError::new(format!(
                        "word {} names head {head}, which is not another word in the sentence",
                        at + 1
                    )));
                }
            }
        }
        if roots.len() != 1 {
            return Err(LanguageError::new(format!(
                "a sentence has one root, and this analysis has {}",
                roots.len()
            )));
        }

        // Before its head, lowest rank first; then after it. Ties keep the
        // order the words were given in, so the result is deterministic.
        let keys: Vec<_> = analysis
            .words
            .iter()
            .enumerate()
            .map(|(at, word)| {
                let dependents: Vec<_> = children[at]
                    .iter()
                    .map(|&child| &analysis.words[child])
                    .collect();
                let (side, rank) = self.key_with_dependents(
                    word,
                    word.head.map(|head| &analysis.words[head]),
                    &dependents,
                );
                let is_opening_punct = word.relation.relation == UniversalRelation::Punct
                    && word.features.iter().any(|feature| {
                        feature.name.as_str() == "PunctSide"
                            && feature.values.iter().any(|value| value.as_str() == "Ini")
                    });
                let phrase_final =
                    self.phrase_final.contains(&word.relation.relation) && !is_opening_punct;
                (
                    if phrase_final { Side::After } else { side },
                    rank,
                    phrase_final,
                )
            })
            .collect();
        for (head_idx, kids) in children.iter_mut().enumerate() {
            // On a nominal predicate head (a noun/proper noun governing a
            // clause-level `Nsubj`/`Csubj` or `Cop`), clause-level `Before`
            // dependents (`Nsubj`, `Aux`, `Cop`, `Advmod`) must wrap outside
            // NP-internal pre-modifiers (`Case`, `Det`, `Clf`, `Nummod`,
            // `Amod`, `Compound`) so `The child will be a big man.` does not
            // emit `*A big the child will be man.`.
            let is_nominal_predicate =
                matches!(analysis.words[head_idx].upos, UPos::Noun | UPos::Propn)
                    && kids.iter().any(|&kid| {
                        matches!(
                            analysis.words[kid].relation.relation,
                            UniversalRelation::Nsubj
                                | UniversalRelation::Csubj
                                | UniversalRelation::Cop
                        )
                    });
            kids.sort_by_key(|&kid| {
                let (side, rank, phrase_final) = keys[kid];
                let inner_np_before = is_nominal_predicate
                    && side == Side::Before
                    && matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Case
                            | UniversalRelation::Det
                            | UniversalRelation::Clf
                            | UniversalRelation::Nummod
                            | UniversalRelation::Amod
                            | UniversalRelation::Compound
                    );
                (
                    side == Side::After,
                    phrase_final,
                    inner_np_before,
                    rank,
                    kid,
                )
            });
        }

        let mut out = Vec::with_capacity(analysis.words.len());
        let mut seen = vec![false; analysis.words.len()];
        self.emit(
            analysis,
            (&children, &keys),
            roots[0],
            true,
            None,
            &mut seen,
            &mut out,
        )?;
        if out.len() != analysis.words.len() {
            return Err(LanguageError::new(
                "the analysis is not one tree: some words are reached by no head",
            ));
        }
        Ok(out)
    }

    /// Writes the subtree at `at` into `out`, before-dependents first.
    fn fronts_wh(&self, relation: UniversalRelation) -> bool {
        self.rules.iter().any(|rule| {
            rule.side == Side::Before
                && rule.relation == relation
                && rule
                    .when
                    .iter()
                    .any(|f| f.has(&FeatureName::PRON_TYPE, &FeatureValue::INT))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(
        &self,
        analysis: &DependencyAnalysis,
        ordering: OrderedChildren<'_>,
        at: usize,
        root: bool,
        skip: Option<usize>,
        seen: &mut [bool],
        out: &mut Vec<usize>,
    ) -> Result<(), LanguageError> {
        if skip == Some(at) {
            return Ok(());
        }
        if std::mem::replace(&mut seen[at], true) {
            return Err(LanguageError::new(format!(
                "word {} is reached twice: the heads form a cycle",
                at + 1
            )));
        }
        let (children, keys) = ordering;
        let kids = &children[at];
        let split = kids
            .iter()
            .position(|&kid| keys[kid].0 == Side::After)
            .unwrap_or(kids.len());
        let word = &analysis.words[at];
        let opening_punct_count = kids[..split]
            .iter()
            .take_while(|&&kid| is_opening_punct(&analysis.words[kid]))
            .count();
        let has_mark = kids
            .iter()
            .any(|&kid| analysis.words[kid].relation.relation == UniversalRelation::Mark);
        let is_coordinated_main = word.relation.relation == UniversalRelation::Conj
            && !has_mark
            && matches!(word.upos, UPos::Verb | UPos::Adj | UPos::Noun | UPos::Propn)
            && kids.iter().any(|&kid| {
                matches!(
                    analysis.words[kid].relation.relation,
                    UniversalRelation::Nsubj | UniversalRelation::Cop | UniversalRelation::Aux
                )
            });
        let cc_count = if is_coordinated_main {
            kids[opening_punct_count..split]
                .iter()
                .take_while(|&&kid| analysis.words[kid].relation.relation == UniversalRelation::Cc)
                .count()
        } else {
            0
        };
        let pre_constituents = &kids[opening_punct_count + cc_count..split];
        let is_direct_quote = word.relation.relation == UniversalRelation::Ccomp
            && !has_mark
            && kids
                .iter()
                .any(|&kid| is_opening_quote(&analysis.words[kid]))
            && kids
                .iter()
                .any(|&kid| is_closing_quote(&analysis.words[kid]));
        let is_v2_clause = (root || is_direct_quote || is_coordinated_main)
            && self.verb_second
            && finite_verb(word);
        let finite_aux_kid = (self.verb_second && !finite_verb(word) && word.upos == UPos::Verb)
            .then(|| {
                pre_constituents.iter().copied().find(|&kid| {
                    analysis.words[kid].relation.relation == UniversalRelation::Aux
                        && finite_verb(&analysis.words[kid])
                })
            })
            .flatten();
        let is_v2_aux_clause =
            (root || is_direct_quote || is_coordinated_main) && finite_aux_kid.is_some();
        let is_interrogative = word
            .features
            .iter()
            .any(|feature| feature.has(&FeatureName::MOOD, &FeatureValue::INT));
        let has_question_mark = kids.iter().any(|&kid| {
            analysis.words[kid].upos == UPos::Punct
                && matches!(analysis.words[kid].form.as_str(), "?" | "？" | "؟")
        });
        let is_question_clause = is_interrogative || has_question_mark;
        let pre_has_wh_opener = pre_constituents.first().is_some_and(|&kid| {
            subtree_has_feature(analysis, children, kid, &FeatureName::PRON_TYPE, "Int")
        });
        // Long-distance `wh`-extraction out of an infinitival `Xcomp` (`Who does
        // the dog want to help?`, `The child knows who the dog wants to help.`,
        // `Das Kind weiß, wem der Hund helfen will.`, `Ребёнок знает, кому
        // собака хочет помогать.`) or out of a marked finite `Ccomp` inside an
        // interrogative matrix clause (`Who do you know that the dog sees?`,
        // `Wen weißt du, dass der Hund sieht?`): when a `wh`-fronting language
        // places an interrogative dependent before its embedded verb, lift it
        // to the front of the enclosing clause while leaving genuine indirect
        // questions (`Do you know who the dog sees?`, `The child knows who the
        // dog sees.`) inside their complement.
        let extracted_wh = (!has_mark && !pre_has_wh_opener)
            .then(|| {
                kids.iter().find_map(|&kid| {
                    let kid_rel = analysis.words[kid].relation.relation;
                    if kid_rel == UniversalRelation::Xcomp {
                        return children[kid].iter().copied().find(|&xkid| {
                            keys[xkid].0 == Side::Before
                                && subtree_has_local_wh(analysis, children, xkid)
                        });
                    }
                    if kid_rel == UniversalRelation::Ccomp
                        && is_question_clause
                        && children[kid].iter().any(|&ckid| {
                            analysis.words[ckid].relation.relation == UniversalRelation::Mark
                        })
                    {
                        let has_post_mark = children[kid].iter().any(|&ckid| {
                            analysis.words[ckid].relation.relation == UniversalRelation::Mark
                                && keys[ckid].0 == Side::After
                        });
                        let mut search_roots = vec![kid];
                        if let Some(inner_xcomp) = children[kid].iter().copied().find(|&ckid| {
                            analysis.words[ckid].relation.relation == UniversalRelation::Xcomp
                        }) {
                            search_roots.push(inner_xcomp);
                        }
                        for search_root in search_roots {
                            if let Some(wh) = children[search_root].iter().copied().find(|&xkid| {
                                let enclosed_by_quote = ccomp_quote_encloses_wh(
                                    analysis,
                                    children,
                                    kid,
                                    xkid,
                                    has_post_mark,
                                );
                                !enclosed_by_quote
                                    && keys[xkid].0 == Side::Before
                                    && self.fronts_wh(analysis.words[xkid].relation.relation)
                                    && subtree_has_local_wh(analysis, children, xkid)
                            }) {
                                return Some(wh);
                            }
                        }
                    }
                    None
                })
            })
            .flatten();
        let has_wh_opener = pre_has_wh_opener || extracted_wh.is_some();
        let verb_first = is_v2_clause && is_interrogative && !has_wh_opener;
        let second = is_v2_clause && !verb_first && pre_constituents.len() > 1;
        // In a verb-second language (German), an embedded subordinate clause
        // introduced by a subordinating `mark` (`weil`, `wenn`, `dass`, `ob`)
        // places the finite verb, copula, or auxiliary after its non-clausal
        // arguments (`weil der Hund den Mann sieht`, `weil das Haus groß ist`,
        // `weil der Hund den Mann sehen kann`) and before any trailing
        // punctuation or nested clauses.
        let is_v2_subordinate = !is_v2_clause
            && !is_v2_aux_clause
            && self.verb_second
            && (has_mark
                || word.relation.relation == UniversalRelation::Acl
                || (has_wh_opener && word.relation.relation == UniversalRelation::Ccomp));
        let verb_final_subordinate = is_v2_subordinate && finite_verb(word);
        let aux_final_subordinate = is_v2_subordinate && finite_aux_kid.is_some();
        let cop_final_subordinate = is_v2_subordinate
            && !finite_verb(word)
            && !aux_final_subordinate
            && pre_constituents.iter().any(|&kid| {
                analysis.words[kid].relation.relation == UniversalRelation::Cop
                    && finite_verb(&analysis.words[kid])
            });
        let is_wh_adv_pred = word.upos == UPos::Adv
            && word.features.iter().any(|feature| {
                feature.name == FeatureName::PRON_TYPE
                    && feature.values.iter().any(|value| value.as_str() == "Int")
            });
        for &kid in &kids[..opening_punct_count + cc_count] {
            self.emit(analysis, ordering, kid, false, skip, seen, out)?;
        }
        if let Some(wh_kid) = extracted_wh {
            self.emit(analysis, ordering, wh_kid, false, None, seen, out)?;
        }
        let child_skip = extracted_wh.or(skip);
        if is_wh_adv_pred {
            // Interrogative adverbial predicates (`Where is the house?`, `Wo ist
            // das Haus?`, `Где дом?`, `Dónde está la casa?`, `Kie estas la
            // domo?`, `The child knows where the house is.`, `Das Kind weiß, wo
            // das Haus ist.`): emit the interrogative adverb first, followed by
            // `Cop + Nsubj` in matrix questions and profile order (`Nsubj + Cop`)
            // in embedded clauses.
            let has_question_mark = kids.iter().any(|&kid| {
                analysis.words[kid].upos == UPos::Punct
                    && matches!(analysis.words[kid].form.as_str(), "?" | "？" | "؟")
            });
            out.push(at);
            if is_interrogative || has_question_mark {
                for &kid in pre_constituents {
                    if matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Cop | UniversalRelation::Advmod
                    ) {
                        self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                    }
                }
                for &kid in pre_constituents {
                    if !matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Cop | UniversalRelation::Advmod
                    ) {
                        self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                    }
                }
            } else {
                for &kid in pre_constituents {
                    self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                }
            }
            for &kid in &kids[split..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if is_v2_aux_clause && let Some(aux_kid) = finite_aux_kid {
            let mut other_pre = Vec::new();
            let mut neg_pre = Vec::new();
            for &kid in pre_constituents {
                if kid == aux_kid {
                    continue;
                }
                let is_neg = analysis.words[kid].relation.relation == UniversalRelation::Advmod
                    && analysis.words[kid]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY);
                if is_neg {
                    neg_pre.push(kid);
                } else {
                    other_pre.push(kid);
                }
            }
            let after_kids = &kids[split..];
            let post_verb_start = after_kids
                .iter()
                .position(|&kid| {
                    matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Punct
                            | UniversalRelation::Ccomp
                            | UniversalRelation::Advcl
                            | UniversalRelation::Conj
                    )
                })
                .unwrap_or(after_kids.len());
            if extracted_wh.is_some() || (is_interrogative && !has_wh_opener) {
                self.emit(analysis, ordering, aux_kid, false, child_skip, seen, out)?;
                for kid in other_pre {
                    self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                }
            } else if !other_pre.is_empty() {
                self.emit(
                    analysis,
                    ordering,
                    other_pre[0],
                    false,
                    child_skip,
                    seen,
                    out,
                )?;
                self.emit(analysis, ordering, aux_kid, false, child_skip, seen, out)?;
                for &kid in &other_pre[1..] {
                    self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                }
            } else {
                self.emit(analysis, ordering, aux_kid, false, child_skip, seen, out)?;
            }
            for &kid in &after_kids[..post_verb_start] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            for kid in neg_pre {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            out.push(at);
            for &kid in &after_kids[post_verb_start..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if verb_first || (is_v2_clause && extracted_wh.is_some()) {
            out.push(at);
            for &kid in pre_constituents {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            for &kid in &kids[split..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if second {
            self.emit(
                analysis,
                ordering,
                pre_constituents[0],
                false,
                child_skip,
                seen,
                out,
            )?;
            out.push(at);
            for &kid in &pre_constituents[1..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            for &kid in &kids[split..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if verb_final_subordinate {
            for &kid in pre_constituents {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            let after_kids = &kids[split..];
            let post_verb_start = after_kids
                .iter()
                .position(|&kid| {
                    matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Punct
                            | UniversalRelation::Ccomp
                            | UniversalRelation::Advcl
                            | UniversalRelation::Conj
                    )
                })
                .unwrap_or(after_kids.len());
            // When a German verb-final control verb (`will`) governs an
            // infinitival `Xcomp` (`fragen`) that itself takes an extraposed
            // `Ccomp`/`Advcl` (`Das Kind weiß, dass der Mann fragen will, wen
            // der Hund sieht.`), emit the infinitive before `will` and emit its
            // clausal complement after `will`.
            let mut deferred_xcomp_clauses: Vec<usize> = Vec::new();
            for &kid in &after_kids[..post_verb_start] {
                if analysis.words[kid].relation.relation == UniversalRelation::Xcomp {
                    let xcomp_clause = children[kid].iter().copied().find(|&xkid| {
                        matches!(
                            analysis.words[xkid].relation.relation,
                            UniversalRelation::Ccomp | UniversalRelation::Advcl
                        )
                    });
                    if let Some(clause_kid) = xcomp_clause {
                        deferred_xcomp_clauses.push(clause_kid);
                        // Emit `kid` while skipping `clause_kid` (and keeping
                        // any `child_skip` from `wh`-extraction).
                        let effective_skip = Some(clause_kid);
                        if child_skip.is_none() {
                            self.emit(analysis, ordering, kid, false, effective_skip, seen, out)?;
                        } else {
                            // Emit `kid`'s non-skipped children and `kid` directly.
                            if !std::mem::replace(&mut seen[kid], true) {
                                for &xkid in &children[kid] {
                                    if Some(xkid) == child_skip || xkid == clause_kid {
                                        continue;
                                    }
                                    if keys[xkid].0 == Side::Before {
                                        self.emit(
                                            analysis, ordering, xkid, false, None, seen, out,
                                        )?;
                                    }
                                }
                                out.push(kid);
                                for &xkid in &children[kid] {
                                    if Some(xkid) == child_skip || xkid == clause_kid {
                                        continue;
                                    }
                                    if keys[xkid].0 == Side::After {
                                        self.emit(
                                            analysis, ordering, xkid, false, None, seen, out,
                                        )?;
                                    }
                                }
                            }
                        }
                        continue;
                    }
                }
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            out.push(at);
            for clause_kid in deferred_xcomp_clauses {
                self.emit(analysis, ordering, clause_kid, false, None, seen, out)?;
            }
            for &kid in &after_kids[post_verb_start..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if aux_final_subordinate && let Some(aux_kid) = finite_aux_kid {
            let mut other_pre = Vec::new();
            let mut neg_pre = Vec::new();
            for &kid in pre_constituents {
                if kid == aux_kid {
                    continue;
                }
                let is_neg = analysis.words[kid].relation.relation == UniversalRelation::Advmod
                    && analysis.words[kid]
                        .features
                        .iter()
                        .any(|f| f.name == FeatureName::POLARITY);
                if is_neg {
                    neg_pre.push(kid);
                } else {
                    other_pre.push(kid);
                }
            }
            for kid in other_pre {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            let after_kids = &kids[split..];
            let post_verb_start = after_kids
                .iter()
                .position(|&kid| {
                    matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Punct
                            | UniversalRelation::Ccomp
                            | UniversalRelation::Advcl
                            | UniversalRelation::Conj
                    )
                })
                .unwrap_or(after_kids.len());
            for &kid in &after_kids[..post_verb_start] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            for kid in neg_pre {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            out.push(at);
            self.emit(analysis, ordering, aux_kid, false, child_skip, seen, out)?;
            for &kid in &after_kids[post_verb_start..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else if cop_final_subordinate {
            let mut deferred_cops = Vec::new();
            for &kid in pre_constituents {
                if analysis.words[kid].relation.relation == UniversalRelation::Cop
                    && finite_verb(&analysis.words[kid])
                {
                    deferred_cops.push(kid);
                } else {
                    self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
                }
            }
            out.push(at);
            let after_kids = &kids[split..];
            let post_verb_start = after_kids
                .iter()
                .position(|&kid| {
                    matches!(
                        analysis.words[kid].relation.relation,
                        UniversalRelation::Punct
                            | UniversalRelation::Ccomp
                            | UniversalRelation::Advcl
                            | UniversalRelation::Conj
                    )
                })
                .unwrap_or(after_kids.len());
            for &kid in &after_kids[..post_verb_start] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            for cop in deferred_cops {
                self.emit(analysis, ordering, cop, false, child_skip, seen, out)?;
            }
            for &kid in &after_kids[post_verb_start..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        } else {
            for &kid in pre_constituents {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
            out.push(at);
            for &kid in &kids[split..] {
                self.emit(analysis, ordering, kid, false, child_skip, seen, out)?;
            }
        }
        Ok(())
    }
}

/// Whether a dependent is an opening punctuation mark (`PunctSide=Ini`), which
/// frames a clause without occupying a V2 pre-verbal constituent slot.
fn is_opening_punct(word: &SyntacticWord) -> bool {
    word.relation.relation == UniversalRelation::Punct
        && word.features.iter().any(|feature| {
            feature.name.as_str() == "PunctSide"
                && feature.values.iter().any(|value| value.as_str() == "Ini")
        })
}

/// Whether a dependent is a punctuation token carrying a quotation character.
fn is_quote_punct(word: &SyntacticWord) -> bool {
    word.relation.relation == UniversalRelation::Punct
        && matches!(
            word.form.as_str(),
            "\"" | "“"
                | "”"
                | "„"
                | "«"
                | "»"
                | "「"
                | "」"
                | "『"
                | "』"
                | "'"
                | "‘"
                | "’"
                | "‚"
                | "‹"
                | "›"
        )
}

/// Whether a dependent is an opening quotation mark (`PunctSide=Ini` with a
/// quotation character, distinct from parentheses or brackets).
fn is_opening_quote(word: &SyntacticWord) -> bool {
    is_opening_punct(word)
        && matches!(
            word.form.as_str(),
            "\"" | "“" | "„" | "«" | "»" | "「" | "『" | "'" | "‘" | "‚" | "‹" | "›"
        )
}

/// Whether a dependent is a closing quotation mark (`PunctSide=Fin` with a
/// quotation character).
fn is_closing_quote(word: &SyntacticWord) -> bool {
    word.relation.relation == UniversalRelation::Punct
        && word.features.iter().any(|feature| {
            feature.name.as_str() == "PunctSide"
                && feature.values.iter().any(|value| value.as_str() == "Fin")
        })
        && matches!(
            word.form.as_str(),
            "\"" | "”" | "“" | "»" | "«" | "」" | "』" | "'" | "’" | "‘" | "›" | "‹"
        )
}

/// Whether a quotation attached to a `ccomp` head `kid` encloses the candidate
/// interrogative `xkid` (making the complement a direct-speech island).
///
/// Uses source byte spans when present so results are independent of word
/// storage order. Falls back to vector indices only when paired quotes bracket
/// `kid` in linear token order (as in CoNLL-U trees without spans). Whenever
/// quote evidence is present — including a trailing quotative marker with a
/// partially annotated delimiter, or unordered storage without spans — returns
/// `true` rather than guessing and extracting from inside a quote.
fn ccomp_quote_encloses_wh(
    analysis: &DependencyAnalysis,
    children: &[Vec<usize>],
    kid: usize,
    xkid: usize,
    has_post_mark: bool,
) -> bool {
    let quote_kids: Vec<usize> = children[kid]
        .iter()
        .copied()
        .filter(|&ckid| is_quote_punct(&analysis.words[ckid]))
        .collect();
    if quote_kids.is_empty() {
        return false;
    }
    if has_post_mark {
        return true;
    }
    let open_q = quote_kids
        .iter()
        .copied()
        .find(|&ckid| is_opening_quote(&analysis.words[ckid]));
    let close_q = quote_kids
        .iter()
        .copied()
        .rfind(|&ckid| Some(ckid) != open_q && is_closing_quote(&analysis.words[ckid]));
    let (Some(open_q), Some(close_q)) = (open_q, close_q) else {
        return true;
    };
    if let (Some(open_span), Some(close_span), Some(x_span)) = (
        analysis.words[open_q].span,
        analysis.words[close_q].span,
        analysis.words[xkid].span,
    ) && open_span.start < open_span.end
        && close_span.start < close_span.end
        && x_span.start < x_span.end
        && open_span.end <= close_span.start
    {
        return x_span.start >= open_span.start && x_span.end <= close_span.end;
    }
    if open_q < kid && kid < close_q {
        return open_q < xkid && xkid < close_q;
    }
    true
}

/// Whether `at` or any descendant in its subtree carries `name=value`.
fn subtree_has_feature(
    analysis: &DependencyAnalysis,
    children: &[Vec<usize>],
    at: usize,
    name: &FeatureName,
    value: &str,
) -> bool {
    if analysis.words[at]
        .features
        .iter()
        .any(|feature| &feature.name == name && feature.values.iter().any(|v| v.as_str() == value))
    {
        return true;
    }
    children[at]
        .iter()
        .any(|&kid| subtree_has_feature(analysis, children, kid, name, value))
}

/// Whether `at` or a non-clausal modifier inside its local phrase carries
/// `PronType=Int` (`who`, `which book`, `wie schnell`), stopping at embedded
/// clause boundaries (`acl`, `advcl`, `ccomp`, `csubj`, `xcomp`, `conj`,
/// `parataxis`) so an indirect question inside a relative clause never marks
/// the enclosing noun phrase as an extracted interrogative.
fn subtree_has_local_wh(analysis: &DependencyAnalysis, children: &[Vec<usize>], at: usize) -> bool {
    if analysis.words[at]
        .features
        .iter()
        .any(|feature| feature.has(&FeatureName::PRON_TYPE, &FeatureValue::INT))
    {
        return true;
    }
    children[at].iter().any(|&kid| {
        !matches!(
            analysis.words[kid].relation.relation,
            UniversalRelation::Acl
                | UniversalRelation::Advcl
                | UniversalRelation::Ccomp
                | UniversalRelation::Csubj
                | UniversalRelation::Xcomp
                | UniversalRelation::Conj
                | UniversalRelation::Parataxis
        ) && subtree_has_local_wh(analysis, children, kid)
    })
}

/// Whether a word is a finite verb, which is the one a verb-second language
/// moves: not an infinitive, a participle or a gerund.
fn finite_verb(word: &SyntacticWord) -> bool {
    matches!(word.upos, UPos::Verb | UPos::Aux)
        && !word.features.iter().any(|feature| {
            feature.name == FeatureName::VERB_FORM
                && feature.values.iter().any(|value| {
                    [FeatureValue::INF, FeatureValue::GER, FeatureValue::PART].contains(value)
                })
        })
}

#[cfg(test)]
mod tests {
    use super::{Linearization, Rule, Side};
    use crate::{DependencyAnalysis, UniversalRelation};

    /// "La casa blanca es grande.", in the order it is spoken.
    fn spanish() -> DependencyAnalysis {
        DependencyAnalysis::from_conllu(
            "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
             2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t5\tnsubj\t_\t_\n\
             3\tblanca\tblanco\tADJ\t_\tGender=Fem|Number=Sing\t2\tamod\t_\t_\n\
             4\tes\tser\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
             5\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis")
    }

    /// A Spanish table: determiners before the noun, adjectives after it.
    fn es() -> Linearization {
        Linearization::new(
            vec![
                Rule::before(UniversalRelation::Det, 0),
                Rule::after(UniversalRelation::Amod, 1),
                Rule::before(UniversalRelation::Nsubj, 2),
                Rule::before(UniversalRelation::Cop, 3),
                Rule::after(UniversalRelation::Punct, 9),
            ],
            Side::After,
        )
    }

    /// The English table: the same, but adjectives come before the noun.
    fn en() -> Linearization {
        Linearization::new(
            vec![
                Rule::before(UniversalRelation::Det, 0),
                Rule::before(UniversalRelation::Amod, 1),
                Rule::before(UniversalRelation::Nsubj, 2),
                Rule::before(UniversalRelation::Cop, 3),
                Rule::after(UniversalRelation::Punct, 9),
            ],
            Side::After,
        )
    }

    #[test]
    fn phrase_final_key_reports_effective_side() {
        let analysis = DependencyAnalysis::from_conllu(
            "1\tmarker\tmarker\tPART\t_\t_\t2\tcase\t_\t_\n\
             2\tword\tword\tNOUN\t_\t_\t0\troot\t_\t_\n",
        )
        .unwrap();
        let order =
            Linearization::new(vec![Rule::before(UniversalRelation::Case, 3)], Side::Before)
                .phrase_final(&[UniversalRelation::Case]);
        assert_eq!(
            order.key(&analysis.words[0], Some(&analysis.words[1])),
            (Side::After, 3)
        );
        assert_eq!(order.order(&analysis).unwrap(), vec![1, 0]);
    }

    #[test]
    fn a_table_learned_from_data_finds_the_exception_too() {
        // Forty "Lo ve." and fifteen "da lo", the shape Spanish has for its
        // clitics: the object stands before a finite verb and after an
        // imperative. The fitted table should find the imperative by itself.
        let mut analyses = Vec::new();
        for _ in 0..40 {
            analyses.push(
                DependencyAnalysis::from_conllu(
                    "1\tlo\tlo\tPRON\t_\tClitic=Yes\t2\tobj\t_\t_\n\
                     2\tve\tver\tVERB\t_\tMood=Ind\t0\troot\t_\t_\n",
                )
                .expect("a well-formed analysis"),
            );
        }
        for _ in 0..15 {
            analyses.push(
                DependencyAnalysis::from_conllu(
                    "1\tda\tdar\tVERB\t_\tMood=Imp\t0\troot\t_\t_\n\
                     2\tlo\tlo\tPRON\t_\tClitic=Yes\t1\tobj\t_\t_\n",
                )
                .expect("a well-formed analysis"),
            );
        }
        let learned = Linearization::learned(&analyses);
        let statement = &analyses[0];
        let imperative = &analyses[40];
        assert_eq!(
            learned
                .key(&statement.words[0], Some(&statement.words[1]))
                .0,
            Side::Before,
        );
        assert_eq!(
            learned
                .key(&imperative.words[1], Some(&imperative.words[0]))
                .0,
            Side::After,
            "the imperative is the exception and the table should have found it",
        );
    }

    #[test]
    fn a_sentence_already_in_order_keeps_it() {
        let analysis = spanish();
        assert_eq!(es().order(&analysis).expect("a tree"), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn the_order_comes_from_the_tree_not_from_the_words() {
        // The same tree, stored with the adjective before its noun: Spanish
        // still speaks it after, because the table says where `amod` stands.
        let mut analysis = spanish();
        analysis.words.swap(1, 2);
        // ... and the heads follow the swap: `blanca` (now at 1) is `amod` of
        // `casa` (now at 2), `casa` is `nsubj` of the root.
        analysis.words[0].head = Some(2);
        analysis.words[1].head = Some(2);
        analysis.words[2].head = Some(4);
        analysis.words[2].relation = "nsubj".parse().expect("a relation");
        assert_eq!(es().order(&analysis).expect("a tree"), [0, 2, 1, 3, 4]);
        // English, given the same scrambled tree, puts the adjective first.
        assert_eq!(en().order(&analysis).expect("a tree"), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn punctuation_stands_last() {
        let analysis = DependencyAnalysis::from_conllu(
            "1\tHola\thola\tINTJ\t_\t_\t0\troot\t_\t_\n\
             2\t.\t.\tPUNCT\t_\t_\t1\tpunct\t_\t_\n",
        )
        .expect("a well-formed analysis");
        assert_eq!(es().order(&analysis).expect("a tree"), [0, 1]);
    }

    #[test]
    fn an_analysis_that_is_not_a_tree_is_refused() {
        let mut analysis = spanish();
        analysis.words[4].head = Some(0);
        analysis.words[0].head = Some(4);
        assert!(es().order(&analysis).is_err(), "a cycle");

        let mut analysis = spanish();
        analysis.words[0].head = None;
        assert!(es().order(&analysis).is_err(), "two roots");

        let mut analysis = spanish();
        analysis.words[0].head = Some(9);
        assert!(es().order(&analysis).is_err(), "a head that is not a word");
    }

    #[test]
    fn verb_second_fronts_finite_verb_in_polar_and_direct_quoted_questions_only() {
        let german = Linearization::new(
            vec![
                Rule::before(UniversalRelation::Punct, 0).only(&["PunctSide=Ini"]),
                Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
                Rule::before(UniversalRelation::Det, 1),
                Rule::before(UniversalRelation::Nsubj, 4),
                Rule::before(UniversalRelation::Mark, 0),
                Rule::after(UniversalRelation::Obj, 1),
                Rule::after(UniversalRelation::Ccomp, 1)
                    .when_dependent(UniversalRelation::Punct, &["PunctSide=Ini"]),
                Rule::after(UniversalRelation::Ccomp, 4),
                Rule::after(UniversalRelation::Punct, 10),
                Rule::after(UniversalRelation::Punct, 11).only(&["PunctSide=Fin"]),
            ],
            Side::After,
        )
        .verb_second();

        // 1. Matrix polar question with finite lexical verb: V1 (`Sieht der Hund den Mann ?`).
        let polar = DependencyAnalysis::from_conllu(
            "1\tder\tder\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tHund\tHund\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
             3\tsieht\tsehen\tVERB\t_\tMood=Int|Tense=Pres\t0\troot\t_\t_\n\
             4\tden\tder\tDET\t_\t_\t5\tdet\t_\t_\n\
             5\tMann\tMann\tNOUN\t_\t_\t3\tobj\t_\t_\n\
             6\t?\t?\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
        )
        .expect("polar analysis");
        let polar_forms: Vec<&str> = german
            .order(&polar)
            .expect("orders polar question")
            .into_iter()
            .map(|i| polar.words[i].form.as_str())
            .collect();
        assert_eq!(polar_forms, ["sieht", "der", "Hund", "den", "Mann", "?"]);

        // 2. Matrix wh-question keeps V2 (`Warum sieht der Hund den Mann ?`).
        let wh = DependencyAnalysis::from_conllu(
            "1\tWarum\twarum\tADV\t_\tPronType=Int\t4\tadvmod\t_\t_\n\
             2\tder\tder\tDET\t_\t_\t3\tdet\t_\t_\n\
             3\tHund\tHund\tNOUN\t_\t_\t4\tnsubj\t_\t_\n\
             4\tsieht\tsehen\tVERB\t_\tMood=Int|Tense=Pres\t0\troot\t_\t_\n\
             5\tden\tder\tDET\t_\t_\t6\tdet\t_\t_\n\
             6\tMann\tMann\tNOUN\t_\t_\t4\tobj\t_\t_\n\
             7\t?\t?\tPUNCT\t_\t_\t4\tpunct\t_\t_\n",
        )
        .expect("wh analysis");
        let wh_forms: Vec<&str> = german
            .order(&wh)
            .expect("orders wh question")
            .into_iter()
            .map(|i| wh.words[i].form.as_str())
            .collect();
        assert_eq!(
            wh_forms,
            ["Warum", "sieht", "der", "Hund", "den", "Mann", "?"]
        );

        // 3. Direct quoted polar question (`Er sagt " sieht der Hund den Mann ? " .`):
        // V1 applies inside quotes, and `?` stays inside the closing quote.
        let direct_quote = DependencyAnalysis::from_conllu(
            "1\tEr\ter\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
             2\tsagt\tsagen\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\t\"\t\"\tPUNCT\t_\tPunctSide=Ini\t6\tpunct\t_\t_\n\
             4\tder\tder\tDET\t_\t_\t5\tdet\t_\t_\n\
             5\tHund\tHund\tNOUN\t_\t_\t6\tnsubj\t_\t_\n\
             6\tsieht\tsehen\tVERB\t_\tMood=Int|Tense=Pres\t2\tccomp\t_\t_\n\
             7\tden\tder\tDET\t_\t_\t8\tdet\t_\t_\n\
             8\tMann\tMann\tNOUN\t_\t_\t6\tobj\t_\t_\n\
             9\t?\t?\tPUNCT\t_\t_\t6\tpunct\t_\t_\n\
             10\t\"\t\"\tPUNCT\t_\tPunctSide=Fin\t6\tpunct\t_\t_\n\
             11\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
        )
        .expect("direct quote analysis");
        let quote_forms: Vec<&str> = german
            .order(&direct_quote)
            .expect("orders direct quoted question")
            .into_iter()
            .map(|i| direct_quote.words[i].form.as_str())
            .collect();
        assert_eq!(
            quote_forms,
            [
                "Er", "sagt", "\"", "sieht", "der", "Hund", "den", "Mann", "?", "\"", "."
            ]
        );

        // 4. Embedded indirect question without direct quotes does NOT front the verb.
        let indirect = DependencyAnalysis::from_conllu(
            "1\tEr\ter\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
             2\tfragt\tfragen\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\tob\tob\tSCONJ\t_\t_\t6\tmark\t_\t_\n\
             4\tder\tder\tDET\t_\t_\t5\tdet\t_\t_\n\
             5\tHund\tHund\tNOUN\t_\t_\t6\tnsubj\t_\t_\n\
             6\tsieht\tsehen\tVERB\t_\tMood=Int|Tense=Pres\t2\tccomp\t_\t_\n\
             7\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
        )
        .expect("indirect analysis");
        let indirect_forms: Vec<&str> = german
            .order(&indirect)
            .expect("orders indirect question")
            .into_iter()
            .map(|i| indirect.words[i].form.as_str())
            .collect();
        assert_eq!(
            indirect_forms,
            ["Er", "fragt", "ob", "der", "Hund", "sieht", "."]
        );

        // 5. Parenthesized subordinate complement (`Er sagt ( dass der Hund liest ) .`)
        // carries `PunctSide=Ini`/`Fin` on `(`/`)`, NOT quotes, so it stays in
        // subordinate order instead of applying V2 after `dass`.
        let parenthesized = DependencyAnalysis::from_conllu(
            "1\tEr\ter\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
             2\tsagt\tsagen\tVERB\t_\tTense=Pres\t0\troot\t_\t_\n\
             3\t(\t(\tPUNCT\t_\tPunctSide=Ini\t7\tpunct\t_\t_\n\
             4\tdass\tdass\tSCONJ\t_\t_\t7\tmark\t_\t_\n\
             5\tder\tder\tDET\t_\t_\t6\tdet\t_\t_\n\
             6\tHund\tHund\tNOUN\t_\t_\t7\tnsubj\t_\t_\n\
             7\tliest\tlesen\tVERB\t_\tTense=Pres\t2\tccomp\t_\t_\n\
             8\t)\t)\tPUNCT\t_\tPunctSide=Fin\t7\tpunct\t_\t_\n\
             9\t.\t.\tPUNCT\t_\t_\t2\tpunct\t_\t_\n",
        )
        .expect("parenthesized analysis");
        let paren_forms: Vec<&str> = german
            .order(&parenthesized)
            .expect("orders parenthesized complement")
            .into_iter()
            .map(|i| parenthesized.words[i].form.as_str())
            .collect();
        assert_eq!(
            paren_forms,
            ["Er", "sagt", "(", "dass", "der", "Hund", "liest", ")", "."]
        );
    }

    #[test]
    fn nested_wh_inside_ccomp_subject_relative_clause_is_not_extracted_to_matrix() {
        let english = Linearization::new(
            vec![
                Rule::before(UniversalRelation::Nsubj, 1).only(&["PronType=Int"]),
                Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
                Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
                Rule::before(UniversalRelation::Nsubj, 4),
                Rule::before(UniversalRelation::Det, 1),
                Rule::before(UniversalRelation::Mark, 0),
                Rule::after(UniversalRelation::Obj, 1),
                Rule::after(UniversalRelation::Acl, 4),
                Rule::after(UniversalRelation::Ccomp, 4),
                Rule::after(UniversalRelation::Punct, 10),
            ],
            Side::After,
        );
        // "Does she know that the man who knows what the dog sees reads the book?"
        // `what` belongs to `sees` inside the relative clause modifying `man`;
        // `man` is an ordinary subject of `reads` and must NOT be fronted before `Does`.
        let nested = DependencyAnalysis::from_conllu(
            "1\tDoes\tdo\tAUX\t_\tTense=Pres\t3\taux\t_\t_\n\
             2\tshe\tshe\tPRON\t_\tCase=Nom\t3\tnsubj\t_\t_\n\
             3\tknow\tknow\tVERB\t_\tMood=Int\t0\troot\t_\t_\n\
             4\tthat\tthat\tSCONJ\t_\t_\t13\tmark\t_\t_\n\
             5\tthe\tthe\tDET\t_\t_\t6\tdet\t_\t_\n\
             6\tman\tman\tNOUN\t_\t_\t13\tnsubj\t_\t_\n\
             7\twho\twho\tPRON\t_\tPronType=Rel\t8\tnsubj\t_\t_\n\
             8\tknows\tknow\tVERB\t_\tTense=Pres\t6\tacl:relcl\t_\t_\n\
             9\twhat\twhat\tPRON\t_\tPronType=Int\t12\tobj\t_\t_\n\
             10\tthe\tthe\tDET\t_\t_\t11\tdet\t_\t_\n\
             11\tdog\tdog\tNOUN\t_\t_\t12\tnsubj\t_\t_\n\
             12\tsees\tsee\tVERB\t_\tTense=Pres\t8\tccomp\t_\t_\n\
             13\treads\tread\tVERB\t_\tTense=Pres\t3\tccomp\t_\t_\n\
             14\tthe\tthe\tDET\t_\t_\t15\tdet\t_\t_\n\
             15\tbook\tbook\tNOUN\t_\t_\t13\tobj\t_\t_\n\
             16\t?\t?\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
        )
        .expect("nested wh analysis");
        let forms: Vec<&str> = english
            .order(&nested)
            .expect("orders nested indirect question")
            .into_iter()
            .map(|i| nested.words[i].form.as_str())
            .collect();
        assert_eq!(
            forms,
            [
                "Does", "she", "know", "that", "the", "man", "who", "knows", "what", "the", "dog",
                "sees", "reads", "the", "book", "?"
            ]
        );

        // Interrogative adverbial phrase inside an infinitival `xcomp`
        // ("Wie schnell versucht das Kind zu laufen?"): `wie` modifies
        // `schnell` as non-clausal `advmod`, so the whole phrase fronts.
        let german = Linearization::new(
            vec![
                Rule::before(UniversalRelation::Nsubj, 2),
                Rule::before(UniversalRelation::Det, 1),
                Rule::before(UniversalRelation::Mark, 0),
                Rule::before(UniversalRelation::Advmod, 1),
                Rule::after(UniversalRelation::Xcomp, 4),
                Rule::after(UniversalRelation::Punct, 10),
            ],
            Side::After,
        )
        .verb_second();
        let wie_schnell = DependencyAnalysis::from_conllu(
            "1\tWie\twie\tADV\t_\tPronType=Int\t2\tadvmod\t_\t_\n\
             2\tschnell\tschnell\tADV\t_\t_\t7\tadvmod\t_\t_\n\
             3\tversucht\tversuchen\tVERB\t_\tMood=Int|Tense=Pres\t0\troot\t_\t_\n\
             4\tdas\tdas\tDET\t_\t_\t5\tdet\t_\t_\n\
             5\tKind\tKind\tNOUN\t_\t_\t3\tnsubj\t_\t_\n\
             6\tzu\tzu\tPART\t_\t_\t7\tmark\t_\t_\n\
             7\tlaufen\tlaufen\tVERB\t_\tVerbForm=Inf\t3\txcomp\t_\t_\n\
             8\t?\t?\tPUNCT\t_\t_\t3\tpunct\t_\t_\n",
        )
        .expect("wie schnell analysis");
        let de_forms: Vec<&str> = german
            .order(&wie_schnell)
            .expect("orders wie schnell")
            .into_iter()
            .map(|i| wie_schnell.words[i].form.as_str())
            .collect();
        assert_eq!(
            de_forms,
            [
                "Wie", "schnell", "versucht", "das", "Kind", "zu", "laufen", "?"
            ]
        );

        // Direct quotation with a quotative `mark` (`と`) is an extraction island:
        // an interrogative adverbial inside `「...」` must stay inside the quote.
        let japanese = Linearization::new(
            vec![
                Rule::before(UniversalRelation::Punct, 0).only(&["PunctSide=Ini"]),
                Rule::after(UniversalRelation::Punct, 3).only(&["PunctSide=Fin"]),
                Rule::after(UniversalRelation::Punct, 2),
                Rule::after(UniversalRelation::Mark, 4),
                Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
                Rule::before(UniversalRelation::Nsubj, 3),
                Rule::before(UniversalRelation::Advmod, 9),
                Rule::before(UniversalRelation::Ccomp, 9),
                Rule::after(UniversalRelation::Case, 0),
                Rule::after(UniversalRelation::Discourse, 0),
            ],
            Side::Before,
        );
        let ja_quote = DependencyAnalysis::from_conllu(
            "1\t子供\t子供\tNOUN\t_\t_\t10\tnsubj\t_\t_\n\
             2\tは\tは\tADP\t_\t_\t1\tcase\t_\t_\n\
             3\t「\t「\tPUNCT\t_\tPunctSide=Ini\t6\tpunct\t_\t_\n\
             4\tどれほど\tどれほど\tADV\t_\tPronType=Int\t5\tadvmod\t_\t_\n\
             5\t速く\t速く\tADV\t_\t_\t6\tadvmod\t_\t_\n\
             6\t走る\t走る\tVERB\t_\tTense=Pres\t10\tccomp\t_\t_\n\
             7\t？\t？\tPUNCT\t_\t_\t6\tpunct\t_\t_\n\
             8\t」\t」\tPUNCT\t_\tPunctSide=Fin\t6\tpunct\t_\t_\n\
             9\tと\tと\tSCONJ\t_\t_\t6\tmark\t_\t_\n\
             10\t言った\t言う\tVERB\t_\tMood=Int|Tense=Past\t0\troot\t_\t_\n\
             11\tの\tの\tPART\t_\t_\t10\tdiscourse\t_\t_\n\
             12\t？\t？\tPUNCT\t_\t_\t10\tpunct\t_\t_\n",
        )
        .expect("ja quote analysis");
        let ja_forms: Vec<&str> = japanese
            .order(&ja_quote)
            .expect("orders Japanese direct quote")
            .into_iter()
            .map(|i| ja_quote.words[i].form.as_str())
            .collect();
        assert_eq!(
            ja_forms,
            [
                "子供",
                "は",
                "「",
                "どれほど",
                "速く",
                "走る",
                "？",
                "」",
                "と",
                "言った",
                "の",
                "？"
            ]
        );

        // Partially annotated Japanese quotes (missing `PunctSide=Fin` on `」`
        // OR missing `PunctSide=Ini` on `「`) with a trailing quotative `と`
        // still keep `どれほど速く` inside the direct quote.
        for omit_idx in [2usize, 7usize] {
            let mut partial = ja_quote.clone();
            partial.words[omit_idx].features.clear();
            let partial_forms: Vec<&str> = japanese
                .order(&partial)
                .expect("orders partially annotated Japanese quote")
                .into_iter()
                .map(|i| partial.words[i].form.as_str())
                .collect();
            let q_pos = partial_forms
                .iter()
                .position(|&f| f == "どれほど")
                .expect("interrogative present");
            let subj_pos = partial_forms
                .iter()
                .position(|&f| f == "子供")
                .expect("matrix subject present");
            let run_pos = partial_forms
                .iter()
                .position(|&f| f == "走る")
                .expect("embedded verb present");
            assert!(
                subj_pos < q_pos && q_pos < run_pos,
                "partially annotated quote (cleared word {omit_idx}) must not extract `どれほど` ahead of matrix subject: {partial_forms:?}"
            );
        }

        // Direct quote stored with both delimiters AFTER the complement's words
        // (matching `chunker`'s quote-attachment storage order) must still keep
        // the quoted interrogative inside the quote, independent of storage order.
        let spanish = Linearization::new(
            vec![
                Rule::before(UniversalRelation::Punct, 0).only(&["PunctSide=Ini"]),
                Rule::before(UniversalRelation::Mark, 1),
                Rule::before(UniversalRelation::Obj, 2).only(&["PronType=Int"]),
                Rule::before(UniversalRelation::Nsubj, 3),
                Rule::after(UniversalRelation::Nsubj, 1),
                Rule::after(UniversalRelation::Ccomp, 5),
                Rule::after(UniversalRelation::Punct, 8).only(&["PunctSide=Fin"]),
                Rule::after(UniversalRelation::Punct, 9),
            ],
            Side::Before,
        );
        // Surface text: `¿Dijo que «qué ve el perro»?`
        // Storage order intentionally appends `«` and `»` at the end while
        // preserving source byte spans.
        let mut es_quote = DependencyAnalysis::from_conllu(
            "1\t¿\t¿\tPUNCT\t_\tPunctSide=Ini\t2\tpunct\t_\t_\n\
             2\tDijo\tdecir\tVERB\t_\tMood=Int|Tense=Past\t0\troot\t_\t_\n\
             3\tque\tque\tSCONJ\t_\t_\t5\tmark\t_\t_\n\
             4\tqué\tqué\tPRON\t_\tPronType=Int\t5\tobj\t_\t_\n\
             5\tve\tver\tVERB\t_\tTense=Pres\t2\tccomp\t_\t_\n\
             6\tel\tel\tDET\t_\t_\t7\tdet\t_\t_\n\
             7\tperro\tperro\tNOUN\t_\t_\t5\tnsubj\t_\t_\n\
             8\t?\t?\tPUNCT\t_\tPunctSide=Fin\t2\tpunct\t_\t_\n\
             9\t«\t«\tPUNCT\t_\tPunctSide=Ini\t5\tpunct\t_\t_\n\
             10\t»\t»\tPUNCT\t_\tPunctSide=Fin\t5\tpunct\t_\t_\n",
        )
        .expect("es quote analysis");
        let es_spans: [(u64, u64); 10] = [
            (0, 2),   // ¿
            (2, 6),   // Dijo
            (7, 10),  // que
            (13, 17), // qué (inside «...»)
            (18, 20), // ve
            (21, 23), // el
            (24, 29), // perro
            (31, 32), // ?
            (11, 13), // «
            (29, 31), // »
        ];
        for (word, (start, end)) in es_quote.words.iter_mut().zip(es_spans) {
            word.span = crate::Span::new(start, end);
        }
        for with_spans in [true, false] {
            let mut variant = es_quote.clone();
            if !with_spans {
                for word in &mut variant.words {
                    word.span = None;
                }
            }
            let es_forms: Vec<&str> = spanish
                .order(&variant)
                .expect("orders reordered Spanish quote")
                .into_iter()
                .map(|i| variant.words[i].form.as_str())
                .collect();
            let dijo_pos = es_forms.iter().position(|&f| f == "Dijo").unwrap();
            let que_wh_pos = es_forms.iter().position(|&f| f == "qué").unwrap();
            assert!(
                dijo_pos < que_wh_pos,
                "quoted `qué` must stay inside complement regardless of storage order (with_spans={with_spans}): {es_forms:?}"
            );
        }

        // Scare quotes attached only to an embedded verb (`What did she say that
        // he 'borrowed'?`) do NOT enclose the extracted matrix wh-word `What`,
        // both in CoNLL-U token order and when spans are present with quotes
        // stored at the end.
        let scare_quoted = DependencyAnalysis::from_conllu(
            "1\tWhat\twhat\tPRON\t_\tPronType=Int\t8\tobj\t_\t_\n\
             2\tdid\tdo\tAUX\t_\tTense=Past\t4\taux\t_\t_\n\
             3\tshe\tshe\tPRON\t_\tCase=Nom\t4\tnsubj\t_\t_\n\
             4\tsay\tsay\tVERB\t_\tMood=Int\t0\troot\t_\t_\n\
             5\tthat\tthat\tSCONJ\t_\t_\t8\tmark\t_\t_\n\
             6\the\the\tPRON\t_\tCase=Nom\t8\tnsubj\t_\t_\n\
             7\t'\t'\tPUNCT\t_\tPunctSide=Ini\t8\tpunct\t_\t_\n\
             8\tborrowed\tborrow\tVERB\t_\tTense=Past\t4\tccomp\t_\t_\n\
             9\t'\t'\tPUNCT\t_\tPunctSide=Fin\t8\tpunct\t_\t_\n\
             10\t?\t?\tPUNCT\t_\t_\t4\tpunct\t_\t_\n",
        )
        .expect("scare-quoted analysis");
        let en_scare_forms: Vec<&str> = english
            .order(&scare_quoted)
            .expect("orders scare-quoted complement")
            .into_iter()
            .map(|i| scare_quoted.words[i].form.as_str())
            .collect();
        assert_eq!(
            en_scare_forms.first().copied(),
            Some("What"),
            "extracted matrix `What` must still front ahead of `did she say`: {en_scare_forms:?}"
        );
        // Same scare-quoted sentence with spans and quotes stored after words.
        let mut scare_reordered = DependencyAnalysis::from_conllu(
            "1\tWhat\twhat\tPRON\t_\tPronType=Int\t7\tobj\t_\t_\n\
             2\tdid\tdo\tAUX\t_\tTense=Past\t4\taux\t_\t_\n\
             3\tshe\tshe\tPRON\t_\tCase=Nom\t4\tnsubj\t_\t_\n\
             4\tsay\tsay\tVERB\t_\tMood=Int\t0\troot\t_\t_\n\
             5\tthat\tthat\tSCONJ\t_\t_\t7\tmark\t_\t_\n\
             6\the\the\tPRON\t_\tCase=Nom\t7\tnsubj\t_\t_\n\
             7\tborrowed\tborrow\tVERB\t_\tTense=Past\t4\tccomp\t_\t_\n\
             8\t?\t?\tPUNCT\t_\t_\t4\tpunct\t_\t_\n\
             9\t'\t'\tPUNCT\t_\tPunctSide=Ini\t7\tpunct\t_\t_\n\
             10\t'\t'\tPUNCT\t_\tPunctSide=Fin\t7\tpunct\t_\t_\n",
        )
        .expect("reordered scare-quoted analysis");
        let scare_spans: [(u64, u64); 10] = [
            (0, 4),   // What
            (5, 8),   // did
            (9, 12),  // she
            (13, 16), // say
            (17, 21), // that
            (22, 24), // he
            (26, 34), // borrowed
            (35, 36), // ?
            (25, 26), // '
            (34, 35), // '
        ];
        for (word, (start, end)) in scare_reordered.words.iter_mut().zip(scare_spans) {
            word.span = crate::Span::new(start, end);
        }
        let en_scare_reordered: Vec<&str> = english
            .order(&scare_reordered)
            .expect("orders reordered scare-quoted complement")
            .into_iter()
            .map(|i| scare_reordered.words[i].form.as_str())
            .collect();
        assert_eq!(
            en_scare_reordered.first().copied(),
            Some("What"),
            "span-scoped scare quote must still front `What`: {en_scare_reordered:?}"
        );
    }
}
