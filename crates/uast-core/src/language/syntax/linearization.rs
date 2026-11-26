use super::{DependencyAnalysis, Feature, SyntacticWord, UPos, UniversalRelation};
use crate::LanguageError;
use serde::{Deserialize, Serialize};

/// Which side of its head a dependent is spoken on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Before,
    After,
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

    /// The side and rank of `word`, for sorting a head's dependents: the first
    /// rule whose relation matches and whose features the word carries.
    pub fn key(&self, word: &SyntacticWord, head: Option<&SyntacticWord>) -> (Side, u8) {
        self.rules
            .iter()
            .find(|rule| {
                rule.relation == word.relation.relation
                    && rule
                        .when
                        .iter()
                        .all(|wanted| word.features.contains(wanted))
                    && rule
                        .when_head
                        .iter()
                        .all(|wanted| head.is_some_and(|head| head.features.contains(wanted)))
            })
            .map(|rule| (rule.side, rule.rank))
            .unwrap_or((self.otherwise, u8::MAX))
    }

    /// A table learned from annotated sentences: the side each relation stands
    /// on most often, and its rank among the relations that share that side.
    ///
    /// The rank is the relation's average place in the group of siblings it
    /// belongs to -- a relation that always comes first averages near zero --
    /// so a few hundred sentences settle the order a hand-written table can
    /// only guess at. Ties break by name, so the result is deterministic.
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

        let mut sides: HashMap<UniversalRelation, (usize, usize)> = HashMap::new();
        let mut places: HashMap<(UniversalRelation, Side), (f64, usize)> = HashMap::new();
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
                        let relation = analysis.words[kid].relation.relation;
                        let counts = sides.entry(relation).or_default();
                        match side {
                            Side::Before => counts.0 += 1,
                            Side::After => counts.1 += 1,
                        }
                        // Where in its group the word stands, as a share: one of
                        // three is 0.25, the middle of two is 0.5.
                        let share = (place as f64 + 1.0) / (width as f64 + 1.0);
                        let entry = places.entry((relation, side)).or_insert((0.0, 0));
                        entry.0 += share;
                        entry.1 += 1;
                    }
                }
            }
        }

        let mut chosen: Vec<(UniversalRelation, Side, f64)> = Vec::new();
        for (&relation, &(before, after)) in &sides {
            let side = if before > after {
                Side::Before
            } else {
                Side::After
            };
            let (total, count) = places.get(&(relation, side)).copied().unwrap_or((0.5, 1));
            chosen.push((
                relation,
                side,
                if count == 0 {
                    0.5
                } else {
                    total / count as f64
                },
            ));
        }

        // Ranks within a side: lower mean place, then name, for determinism.
        let mut rules = Vec::new();
        for side in [Side::Before, Side::After] {
            let mut on_side: Vec<&(UniversalRelation, Side, f64)> =
                chosen.iter().filter(|(_, at, _)| *at == side).collect();
            on_side.sort_by(|a, b| {
                a.2.partial_cmp(&b.2)
                    .expect("finite means")
                    .then_with(|| a.0.to_string().cmp(&b.0.to_string()))
            });
            for (rank, (relation, _, _)) in on_side.iter().enumerate() {
                let rank = u8::try_from(rank).unwrap_or(250);
                rules.push(match side {
                    Side::Before => Rule::before(*relation, rank),
                    Side::After => Rule::after(*relation, rank),
                });
            }
        }

        // What the table does not name stands where most relations do.
        let before: usize = sides.values().map(|(before, _)| before).sum();
        let after: usize = sides.values().map(|(_, after)| after).sum();
        let otherwise = if before > after {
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
        for kids in &mut children {
            kids.sort_by_key(|&kid| {
                let (side, rank) = self.key(
                    &analysis.words[kid],
                    analysis.words[kid].head.map(|head| &analysis.words[head]),
                );
                (side == Side::After, rank, kid)
            });
        }

        let mut out = Vec::with_capacity(analysis.words.len());
        let mut seen = vec![false; analysis.words.len()];
        self.emit(analysis, &children, roots[0], true, &mut seen, &mut out)?;
        if out.len() != analysis.words.len() {
            return Err(LanguageError::new(
                "the analysis is not one tree: some words are reached by no head",
            ));
        }
        Ok(out)
    }

    /// Writes the subtree at `at` into `out`, before-dependents first.
    fn emit(
        &self,
        analysis: &DependencyAnalysis,
        children: &[Vec<usize>],
        at: usize,
        root: bool,
        seen: &mut [bool],
        out: &mut Vec<usize>,
    ) -> Result<(), LanguageError> {
        if std::mem::replace(&mut seen[at], true) {
            return Err(LanguageError::new(format!(
                "word {} is reached twice: the heads form a cycle",
                at + 1
            )));
        }
        let kids = &children[at];
        let split = kids
            .iter()
            .position(|&kid| {
                self.key(
                    &analysis.words[kid],
                    analysis.words[kid].head.map(|head| &analysis.words[head]),
                )
                .0 == Side::After
            })
            .unwrap_or(kids.len());
        // A verb-second language puts the first constituent, then the finite
        // verb, then everything else the verb asks for before it.
        let second = root && self.verb_second && split > 1 && finite_verb(&analysis.words[at]);
        if second {
            self.emit(analysis, children, kids[0], false, seen, out)?;
            out.push(at);
            for &kid in &kids[1..split] {
                self.emit(analysis, children, kid, false, seen, out)?;
            }
        } else {
            for &kid in &kids[..split] {
                self.emit(analysis, children, kid, false, seen, out)?;
            }
            out.push(at);
        }
        for &kid in &kids[split..] {
            self.emit(analysis, children, kid, false, seen, out)?;
        }
        Ok(())
    }
}

/// Whether a word is a finite verb, which is the one a verb-second language
/// moves: not an infinitive, a participle or a gerund.
fn finite_verb(word: &SyntacticWord) -> bool {
    matches!(word.upos, UPos::Verb | UPos::Aux)
        && !word.features.iter().any(|feature| {
            feature.name.as_str() == "VerbForm"
                && feature
                    .values
                    .iter()
                    .any(|value| matches!(value.as_str(), "Inf" | "Ger" | "Part"))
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
}
