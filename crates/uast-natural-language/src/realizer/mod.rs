use uast_core::{
    DependencyAnalysis, FeatureName, FeatureValue, LanguageError, LanguageTag, MultiwordToken,
    Span, UPos, UniversalRelation,
};

mod edge;

use crate::{Catalog, LanguageProfile, Orthography, Realized, translate::lexicon_entry_for_word};
use edge::Edge;

/// Writes a dependency tree out as text: the analysis-to-text direction of
/// [`DiscourseParser`](crate::DiscourseParser)'s text-to-analysis one.
///
/// Realizing is three steps, and each is separable:
///
/// 1. **Order.** The tree is walked by the language's
///    [`Linearization`](uast_core::Linearization), so where a word stands
///    comes from its relation, not from the order the analysis stored it in.
/// 2. **Morphology.** Each word's form is selected from its lemma's paradigm
///    by the features it carries, plus those of the head it agrees with, so
///    *blanco* is written *blanca* because *casa* is feminine.
/// 3. **Orthography.** The words are spaced and the sentence capitalized, as
///    the profile says: apart and with a capital in a cased script, run
///    together and with no capital in one that has none.
///
/// A word the lexicon does not have is an error naming the word, and so is a
/// feature bundle the language inflects for and nothing can write: a realizer
/// that invented a form would be a translation nobody could check. Two things
/// are written rather than refused, and both are the language's own statement:
/// a paradigm that syncretises a case is written without it, and a feature the
/// language inflects nothing for -- a plural in Japanese -- is written as the
/// headword the lexicon lists.
#[derive(Debug, Clone, Copy)]
pub struct Realizer<'a> {
    catalog: &'a Catalog,
}

impl<'a> Realizer<'a> {
    /// Realizes from `catalog`'s lexicon: each word's lemma must be a headword
    /// there, in the language being written.
    pub fn new(catalog: &'a Catalog) -> Self {
        Self { catalog }
    }

    /// `analysis` written as `language`, with `profile`'s order and agreement.
    ///
    /// ```
    /// use uast_core::{DependencyAnalysis, LanguageTag};
    /// use uast_natural_language::{Catalog, LanguageProfile, Realizer};
    ///
    /// let catalog = Catalog::builtin();
    /// let realizer = Realizer::new(&catalog);
    /// let analysis = DependencyAnalysis::default();
    /// let profile = LanguageProfile::english();
    /// // An empty analysis has no root, so it has no order to write in.
    /// assert!(realizer
    ///     .realize(&analysis, &"en".parse::<LanguageTag>().expect("a tag"), &profile)
    ///     .is_err());
    /// ```
    pub fn realize(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
    ) -> Result<Realized, LanguageError> {
        self.realize_with_surface_evidence(analysis, language, profile, true)
    }

    pub(crate) fn realize_translated(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
    ) -> Result<Realized, LanguageError> {
        self.realize_with_surface_evidence(analysis, language, profile, false)
    }

    fn realize_with_surface_evidence(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
        trust_surface_evidence: bool,
    ) -> Result<Realized, LanguageError> {
        // Case belongs to the relation, and a determiner agrees in it, so it
        // is assigned before anything is ordered or inflected.
        let mut analysis = analysis.clone();
        assign_case(&mut analysis, language, profile, &self.catalog.lexicon);
        // Mark object pronouns as `Clitic=Yes` before linearization when the
        // target language's lexeme realizes that case as a pre-verbal clitic
        // (e.g. French `L'enfant le voit.`, `L'enfant ne le voit pas.`).
        // In French affirmative imperatives (`Vois-le!`, `Vois-moi!`), object
        // pronouns follow the verb as hyphenated enclitics rather than
        // pre-verbal clitics.
        let clitic_feat: uast_core::Feature = "Clitic=Yes".parse().expect("Clitic=Yes");
        let is_fr = language.as_str().split('-').next() == Some("fr");
        let fr_affirm_imp_heads: std::collections::HashSet<usize> = if is_fr {
            (0..analysis.words.len())
                .filter(|&i| {
                    let w = &analysis.words[i];
                    w.upos == UPos::Verb
                        && w.features.iter().any(|f| {
                            f.name == FeatureName::MOOD
                                && f.values.iter().any(|v| v.as_str() == "Imp")
                        })
                        && !analysis.words.iter().any(|dep| {
                            dep.head == Some(i)
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::POLARITY
                                        && f.values.iter().any(|v| v.as_str() == "Neg")
                                })
                        })
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let lang_base_pre = language.as_str().split('-').next().unwrap_or("");
        let es_like_heads: std::collections::HashSet<usize> = if lang_base_pre == "es" {
            (0..analysis.words.len())
                .filter(|&i| {
                    let v = &analysis.words[i];
                    v.upos == UPos::Verb
                        && (v
                            .concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:like")
                            || v.lemma.as_deref() == Some("gustar"))
                })
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        let coordinated_nodes: std::collections::HashSet<usize> = analysis
            .words
            .iter()
            .filter_map(|dep| {
                (dep.relation.relation == UniversalRelation::Conj).then_some(dep.head)
            })
            .flatten()
            .collect();
        let case_marked_nodes: std::collections::HashSet<usize> = analysis
            .words
            .iter()
            .filter_map(|dep| {
                (dep.relation.relation == UniversalRelation::Case).then_some(dep.head)
            })
            .flatten()
            .collect();
        for (idx, word) in analysis.words.iter_mut().enumerate() {
            let is_es_like_subj = lang_base_pre == "es"
                && word.relation.relation == UniversalRelation::Nsubj
                && !coordinated_nodes.contains(&idx)
                && word.head.is_some_and(|h| es_like_heads.contains(&h));
            let is_plain_obj_or_iobj = matches!(
                word.relation.relation,
                UniversalRelation::Obj | UniversalRelation::Iobj
            ) && !coordinated_nodes.contains(&idx)
                && !case_marked_nodes.contains(&idx);
            if word.upos == UPos::Pron && (is_plain_obj_or_iobj || is_es_like_subj) {
                if is_fr && word.head.is_some_and(|h| fr_affirm_imp_heads.contains(&h)) {
                    word.features.retain(|f| f.name != FeatureName::CLITIC);
                    continue;
                }
                if !word.features.contains(&clitic_feat)
                    && let Some(lemma) = &word.lemma
                    && let Some(lexeme) = lexicon_entry_for_word(
                        &self.catalog.lexicon,
                        language,
                        lemma,
                        Some(word.upos),
                        word.concept.as_ref(),
                    )
                    && let Some(case_feat) =
                        word.features.iter().find(|f| f.name == FeatureName::CASE)
                    && lexeme.inflections.iter().any(|inf| {
                        inf.features.iter().any(|f| f.covers(case_feat))
                            && inf.features.contains(&clitic_feat)
                    })
                {
                    word.features.push(clitic_feat.clone());
                }
            }
        }
        let analysis = &analysis;

        // English and Spanish prepositional recipients (`gives the book to the
        // child`, `quiere dar el libro al niño`) carry a `Case` child (`to`/`a`)
        // on `Iobj` and linearize after `Obj` (like `Obl`), whereas bare or
        // enclitic recipients (`gives the child the book`, `dámelo`, `darme el
        // libro`) follow the bare/clitic `Iobj` ordering rules.
        let mut order = if matches!(lang_base_pre, "en" | "es")
            && analysis.words.iter().enumerate().any(|(i, w)| {
                w.relation.relation == UniversalRelation::Iobj && case_marked_nodes.contains(&i)
            }) {
            let mut order_analysis = analysis.clone();
            for (i, w) in order_analysis.words.iter_mut().enumerate() {
                if w.relation.relation == UniversalRelation::Iobj && case_marked_nodes.contains(&i)
                {
                    w.relation.relation = UniversalRelation::Obl;
                }
            }
            profile.order.order(&order_analysis)?
        } else {
            profile.order.order(analysis)?
        };

        // In English, a trailing `if`-marked conditional `Advcl` immediately
        // after an objectless verb that can take an embedded polar `if`
        // question (e.g. German `Der Hund sieht, falls das Haus groß ist.` ->
        // `see` + `if`) would become ambiguous with `see whether ...` if left
        // trailing. Front the conditional clause with a comma (`If the house is
        // big, the dog sees.`) so the realization stays unambiguous and
        // round-trips cleanly.
        let mut fronted_en_if_comma_at: Option<usize> = None;
        if language.as_str().split('-').next() == Some("en")
            && let Some(root_idx) = analysis.root()
            && analysis.words[root_idx].upos == UPos::Verb
        {
            let root_lemma = analysis.words[root_idx]
                .lemma
                .as_deref()
                .unwrap_or(&analysis.words[root_idx].form)
                .to_lowercase();
            let has_obj_or_ccomp = analysis.words.iter().any(|w| {
                w.head == Some(root_idx)
                    && matches!(
                        w.relation.relation,
                        UniversalRelation::Obj | UniversalRelation::Ccomp
                    )
            });
            let never_polar_ccomp = matches!(
                root_lemma.as_str(),
                "read" | "eat" | "write" | "buy" | "sleep" | "run" | "sit" | "walk" | "swim"
            );
            if !has_obj_or_ccomp
                && !never_polar_ccomp
                && let Some(advcl_idx) = analysis.words.iter().enumerate().find_map(|(i, w)| {
                    (w.head == Some(root_idx)
                        && w.relation.relation == UniversalRelation::Advcl
                        && analysis.words.iter().any(|dep| {
                            dep.head == Some(i)
                                && dep.relation.relation == UniversalRelation::Mark
                                && (dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:if")
                                    || dep
                                        .lemma
                                        .as_deref()
                                        .unwrap_or(&dep.form)
                                        .eq_ignore_ascii_case("if"))
                        }))
                    .then_some(i)
                })
            {
                let in_advcl = |idx: usize| -> bool {
                    let mut curr = Some(idx);
                    while let Some(node) = curr {
                        if node == advcl_idx {
                            return true;
                        }
                        curr = analysis.words[node].head;
                    }
                    false
                };
                let (advcl_words, rest): (Vec<usize>, Vec<usize>) =
                    order.iter().copied().partition(|&idx| in_advcl(idx));
                if !advcl_words.is_empty() && !rest.is_empty() {
                    fronted_en_if_comma_at = Some(advcl_words.len());
                    order = advcl_words;
                    order.extend(rest);
                }
            }
        }

        // In Russian subordinate conditional clauses (`если бы ребёнок читал книгу`,
        // `если бы дом был большой`), place the conditional particle `бы`
        // immediately after the subordinator `Mark` (Wackernagel second position).
        if language.as_str().split('-').next() == Some("ru") {
            let pairs: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(cnd_idx, w)| {
                    if w.relation.relation != UniversalRelation::Aux
                        || w.concept
                            .as_ref()
                            .is_none_or(|c| c.as_str() != "uast:cnd_part")
                    {
                        return None;
                    }
                    let head = w.head?;
                    if analysis.words[head].relation.relation != UniversalRelation::Advcl {
                        return None;
                    }
                    let mark_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(head) && dep.relation.relation == UniversalRelation::Mark
                    })?;
                    Some((mark_idx, cnd_idx))
                })
                .collect();
            for (mark_idx, cnd_idx) in pairs {
                if let Some(cnd_pos) = order.iter().position(|&idx| idx == cnd_idx) {
                    order.remove(cnd_pos);
                    if let Some(mark_pos) = order.iter().position(|&idx| idx == mark_idx) {
                        order.insert(mark_pos + 1, cnd_idx);
                    } else {
                        order.insert(cnd_pos, cnd_idx);
                    }
                }
            }
            // In Russian indirect polar questions (`Ребёнок спрашивает, видит
            // ли собака дом.`, `Ребёнок спрашивает, большой ли дом.`, `Ребёнок
            // спрашивает, был ли дом большой.`), front the predicate (or copula,
            // preceded by `не` when negated) followed immediately by Wackernagel
            // second-position `ли` (`uast:whether`) at the start of the `Ccomp`
            // subtree.
            let li_clauses: Vec<(usize, usize, usize, Option<usize>)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(li_idx, w)| {
                    if w.relation.relation != UniversalRelation::Mark
                        || w.concept
                            .as_ref()
                            .is_none_or(|c| c.as_str() != "uast:whether")
                    {
                        return None;
                    }
                    let ccomp_idx = w.head?;
                    if analysis.words[ccomp_idx].relation.relation != UniversalRelation::Ccomp {
                        return None;
                    }
                    let focus_idx = analysis
                        .words
                        .iter()
                        .position(|dep| {
                            dep.head == Some(ccomp_idx)
                                && matches!(
                                    dep.relation.relation,
                                    UniversalRelation::Cop | UniversalRelation::Aux
                                )
                        })
                        .unwrap_or(ccomp_idx);
                    let neg_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(ccomp_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|v| v.as_str() == "Neg")
                            })
                    });
                    Some((ccomp_idx, focus_idx, li_idx, neg_idx))
                })
                .collect();
            for (ccomp_idx, focus_idx, li_idx, neg_idx) in li_clauses {
                let in_subtree = |idx: usize| -> bool {
                    let mut curr = idx;
                    let mut steps = 0;
                    while steps < analysis.words.len() {
                        if curr == ccomp_idx {
                            return true;
                        }
                        let Some(h) = analysis.words[curr].head else {
                            return false;
                        };
                        curr = h;
                        steps += 1;
                    }
                    false
                };
                if let Some(sub_start) = order.iter().position(|&idx| in_subtree(idx)) {
                    let mut fronted = Vec::new();
                    if let Some(n) = neg_idx {
                        fronted.push(n);
                    }
                    fronted.push(focus_idx);
                    fronted.push(li_idx);
                    let mut insert_at = sub_start;
                    for &tok in &fronted {
                        if let Some(pos) = order.iter().position(|&idx| idx == tok) {
                            order.remove(pos);
                            if pos < insert_at {
                                insert_at -= 1;
                            }
                        }
                    }
                    for (offset, tok) in fronted.into_iter().enumerate() {
                        order.insert(insert_at + offset, tok);
                    }
                }
            }
        }

        // Front the location `Obl` subtree before existential predicates
        // (`uast:exist`) in Russian (`В саду есть собака.`, `В комнате была
        // книга.`, `В саду нет собаки.`) and Japanese (`庭に犬がいる。`,
        // `部屋に本があった。`, `庭に犬がいない。`).
        if matches!(language.as_str().split('-').next(), Some("ru" | "ja")) {
            let exist_obls: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(obl_idx, w)| {
                    if w.relation.relation != UniversalRelation::Obl {
                        return None;
                    }
                    let v_idx = w.head?;
                    if analysis.words[v_idx]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:exist")
                    {
                        Some((v_idx, obl_idx))
                    } else {
                        None
                    }
                })
                .collect();
            for (v_idx, obl_idx) in exist_obls {
                let in_subtree = |target_root: usize, idx: usize| -> bool {
                    let mut curr = idx;
                    let mut steps = 0;
                    while steps < analysis.words.len() {
                        if curr == target_root {
                            return true;
                        }
                        let Some(h) = analysis.words[curr].head else {
                            return false;
                        };
                        curr = h;
                        steps += 1;
                    }
                    false
                };
                if let Some(clause_start) = order.iter().position(|&idx| in_subtree(v_idx, idx)) {
                    let obl_tokens: Vec<usize> = order
                        .iter()
                        .copied()
                        .filter(|&idx| in_subtree(obl_idx, idx))
                        .collect();
                    let mut insert_at = clause_start;
                    for &tok in &obl_tokens {
                        if let Some(pos) = order.iter().position(|&idx| idx == tok) {
                            order.remove(pos);
                            if pos < insert_at {
                                insert_at -= 1;
                            }
                        }
                    }
                    for (offset, tok) in obl_tokens.into_iter().enumerate() {
                        order.insert(insert_at + offset, tok);
                    }
                }
            }
        }

        // In French and Spanish object `wh`-questions (`Que voit le chien ?`,
        // `¿Qué ve el perro?`, `¿A quién ve el perro?`), invert the finite verb
        // before its subject immediately after the fronted interrogative `Obj`.
        if matches!(language.as_str().split('-').next(), Some("fr" | "es")) {
            let wh_obj_verbs: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(v_idx, w)| {
                    if w.upos != UPos::Verb {
                        return None;
                    }
                    let is_direct_question = w.relation.relation != UniversalRelation::Ccomp
                        || w.features.iter().any(|f| {
                            f.name == FeatureName::MOOD
                                && f.values.iter().any(|v| v.as_str() == "Int")
                        })
                        || analysis.words.iter().any(|dep| {
                            dep.head == Some(v_idx)
                                && dep.relation.relation == UniversalRelation::Punct
                                && matches!(
                                    dep.form.as_str(),
                                    "\"" | "«" | "»" | "„" | "“" | "”" | "「" | "」"
                                )
                        });
                    let has_quest_ce_expl = |wh_idx: usize| -> bool {
                        lang_base_pre == "fr"
                            && analysis.words.iter().any(|expl| {
                                expl.head == Some(wh_idx)
                                    && expl.relation.relation == UniversalRelation::Expl
                                    && expl
                                        .concept
                                        .as_ref()
                                        .is_some_and(|c| c.as_str() == "uast:quest_ce_expl")
                            })
                    };
                    let has_direct_wh_obj = (lang_base_pre != "fr" || is_direct_question)
                        && analysis.words.iter().enumerate().any(|(dep_idx, dep)| {
                            dep.head == Some(v_idx)
                                && dep.relation.relation == UniversalRelation::Obj
                                && (dep.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Int")
                                }) || analysis.words.iter().any(|det| {
                                    det.head == Some(dep_idx)
                                        && det.relation.relation == UniversalRelation::Det
                                        && det.features.iter().any(|f| {
                                            f.name == FeatureName::PRON_TYPE
                                                && f.values.iter().any(|v| v.as_str() == "Int")
                                        })
                                }))
                                && !has_quest_ce_expl(dep_idx)
                        });
                    let has_xcomp_wh_obj = is_direct_question
                        && analysis.words.iter().enumerate().any(|(dep_idx, dep)| {
                            dep.relation.relation == UniversalRelation::Obj
                                && dep.head.is_some_and(|h| {
                                    analysis.words[h].head == Some(v_idx)
                                        && analysis.words[h].relation.relation
                                            == UniversalRelation::Xcomp
                                })
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Int")
                                })
                                && !has_quest_ce_expl(dep_idx)
                        });
                    let has_wh_obj = has_direct_wh_obj || has_xcomp_wh_obj;
                    let has_aux = analysis.words.iter().any(|dep| {
                        dep.head == Some(v_idx) && dep.relation.relation == UniversalRelation::Aux
                    });
                    if !has_wh_obj || has_aux {
                        return None;
                    }
                    let subj_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(v_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                            && !dep.features.iter().any(|f| f.name == FeatureName::CLITIC)
                    })?;
                    Some((v_idx, subj_idx))
                })
                .collect();
            for (v_idx, subj_idx) in wh_obj_verbs {
                let in_subj = |idx: usize| -> bool {
                    let mut curr = idx;
                    let mut steps = 0;
                    while steps < analysis.words.len() {
                        if curr == subj_idx {
                            return true;
                        }
                        let Some(h) = analysis.words[curr].head else {
                            return false;
                        };
                        curr = h;
                        steps += 1;
                    }
                    false
                };
                if let (Some(subj_start), Some(v_pos)) = (
                    order.iter().position(|&idx| in_subj(idx)),
                    order.iter().position(|&idx| idx == v_idx),
                ) && subj_start < v_pos
                {
                    let subj_tokens: Vec<usize> =
                        order.iter().copied().filter(|&idx| in_subj(idx)).collect();
                    order.retain(|&idx| !in_subj(idx));
                    // Place the subject subtree after the finite verb and any
                    // post-verbal negator (`pas`), keeping preverbal `ne`/`no`
                    // attached directly before the verb (`Que ne voit pas le
                    // chien?`, `Qué no ve el perro?`).
                    if let Some(new_v_pos) = order.iter().position(|&idx| idx == v_idx) {
                        let mut insert_at = new_v_pos + 1;
                        while let Some(&tok) = order.get(insert_at) {
                            let w = &analysis.words[tok];
                            let is_post_neg = w.head == Some(v_idx)
                                && w.relation.relation == UniversalRelation::Advmod
                                && w.features.iter().any(|f| {
                                    f.name == FeatureName::POLARITY
                                        && f.values.iter().any(|v| v.as_str() == "Neg")
                                });
                            let is_xcomp_inf = w.head == Some(v_idx)
                                && w.relation.relation == UniversalRelation::Xcomp
                                && w.upos == UPos::Verb;
                            if is_post_neg || is_xcomp_inf {
                                insert_at += 1;
                            } else {
                                break;
                            }
                        }
                        for (offset, tok) in subj_tokens.into_iter().enumerate() {
                            order.insert(insert_at + offset, tok);
                        }
                    }
                }
            }
            // In French and Spanish embedded `where` copular clauses (`L'enfant
            // sait où est la maison.`, `El niño sabe dónde está la casa.`),
            // invert the copula before the subject after `où` / `dónde`.
            let wh_adv_cops: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(head_idx, w)| {
                    if w.upos != UPos::Adv
                        || !w.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Int")
                        })
                    {
                        return None;
                    }
                    let cop_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Cop
                    })?;
                    let subj_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Nsubj
                    })?;
                    Some((cop_idx, subj_idx))
                })
                .collect();
            for (cop_idx, subj_idx) in wh_adv_cops {
                let in_subj = |idx: usize| -> bool {
                    let mut curr = idx;
                    let mut steps = 0;
                    while steps < analysis.words.len() {
                        if curr == subj_idx {
                            return true;
                        }
                        let Some(h) = analysis.words[curr].head else {
                            return false;
                        };
                        curr = h;
                        steps += 1;
                    }
                    false
                };
                if let (Some(subj_start), Some(cop_pos)) = (
                    order.iter().position(|&idx| in_subj(idx)),
                    order.iter().position(|&idx| idx == cop_idx),
                ) && subj_start < cop_pos
                {
                    let subj_tokens: Vec<usize> =
                        order.iter().copied().filter(|&idx| in_subj(idx)).collect();
                    order.retain(|&idx| !in_subj(idx));
                    if let Some(new_cop_pos) = order.iter().position(|&idx| idx == cop_idx) {
                        for (offset, tok) in subj_tokens.into_iter().enumerate() {
                            order.insert(new_cop_pos + 1 + offset, tok);
                        }
                    }
                }
            }
        }

        // In German V2 clauses with an infinitival `Xcomp` (`Der Hund will das
        // Haus nicht sehen.`), place sentence negation `nicht` directly before
        // the final infinitive verb rather than before the object.
        if language.as_str().split('-').next() == Some("de") {
            let neg_xcomp_pairs: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(neg_idx, w)| {
                    if w.relation.relation != UniversalRelation::Advmod
                        || !w.features.iter().any(|f| {
                            f.name == FeatureName::POLARITY
                                && f.values.iter().any(|v| v.as_str() == "Neg")
                        })
                    {
                        return None;
                    }
                    let head = w.head?;
                    if analysis.words[head].upos != UPos::Verb {
                        return None;
                    }
                    let xcomp_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(head)
                            && dep.relation.relation == UniversalRelation::Xcomp
                            && dep.upos == UPos::Verb
                    })?;
                    Some((neg_idx, xcomp_idx))
                })
                .collect();
            for (neg_idx, xcomp_idx) in neg_xcomp_pairs {
                if let Some(neg_pos) = order.iter().position(|&idx| idx == neg_idx) {
                    order.remove(neg_pos);
                    if let Some(xcomp_pos) = order.iter().position(|&idx| idx == xcomp_idx) {
                        order.insert(xcomp_pos, neg_idx);
                    } else {
                        order.insert(neg_pos, neg_idx);
                    }
                }
            }
            // In German extraposed `zu`-infinitives (`Das Kind ist bereit, das
            // Buch zu lesen.`), place `zu` (`uast:inf_to`) directly before the
            // infinitive verb rather than before the clause-initial object
            // (keeping subordinating conjunctions `falls`/`dass`/`weil` clause-initial).
            let de_zu_pairs: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(mark_idx, w)| {
                    if w.relation.relation == UniversalRelation::Mark
                        && w.concept
                            .as_ref()
                            .is_some_and(|c| c.as_str() == "uast:inf_to")
                    {
                        let head = w.head?;
                        // For copular infinitival `Xcomp` (`groß zu sein`),
                        // anchor `zu` directly before infinitival `sein` rather
                        // than before the predicate adjective (`*zu groß sein`).
                        let anchor = analysis
                            .words
                            .iter()
                            .position(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Cop
                            })
                            .unwrap_or(head);
                        Some((mark_idx, anchor))
                    } else {
                        None
                    }
                })
                .collect();
            for (mark_idx, head_idx) in de_zu_pairs {
                if let Some(mark_pos) = order.iter().position(|&idx| idx == mark_idx) {
                    order.remove(mark_pos);
                    if let Some(head_pos) = order.iter().position(|&idx| idx == head_idx) {
                        order.insert(head_pos, mark_idx);
                    } else {
                        order.insert(mark_pos, mark_idx);
                    }
                }
            }
        }

        // In English infinitival copular `Xcomp` (`wants to be in the house`,
        // `wants to be big`), place `to` + `be` together at the start of the
        // `Xcomp` subtree before any locative preposition (`in`).
        if language.as_str().split('-').next() == Some("en") {
            let inf_cop_triples: Vec<(usize, usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(xcomp_idx, w)| {
                    if w.relation.relation != UniversalRelation::Xcomp {
                        return None;
                    }
                    let mark_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(xcomp_idx)
                            && dep.relation.relation == UniversalRelation::Mark
                            && dep
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:inf_to")
                    })?;
                    let cop_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(xcomp_idx)
                            && dep.relation.relation == UniversalRelation::Cop
                    })?;
                    Some((xcomp_idx, mark_idx, cop_idx))
                })
                .collect();
            for (_xcomp_idx, mark_idx, cop_idx) in inf_cop_triples {
                if let Some(cop_pos) = order.iter().position(|&idx| idx == cop_idx) {
                    order.remove(cop_pos);
                    if let Some(mark_pos) = order.iter().position(|&idx| idx == mark_idx) {
                        order.insert(mark_pos + 1, cop_idx);
                    } else {
                        order.insert(cop_pos, cop_idx);
                    }
                }
            }
            // Place `not` directly before `to` on negated English infinitival
            // `Xcomp` (`The dog wants not to see the house.`, `The dog wants
            // not to be big.`).
            let neg_to_pairs: Vec<(usize, usize)> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(xcomp_idx, w)| {
                    if w.relation.relation != UniversalRelation::Xcomp {
                        return None;
                    }
                    let mark_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(xcomp_idx)
                            && dep.relation.relation == UniversalRelation::Mark
                            && dep
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:inf_to")
                    })?;
                    let neg_idx = analysis.words.iter().position(|dep| {
                        dep.head == Some(xcomp_idx)
                            && dep.relation.relation == UniversalRelation::Advmod
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|v| v.as_str() == "Neg")
                            })
                    })?;
                    Some((neg_idx, mark_idx))
                })
                .collect();
            for (neg_idx, mark_idx) in neg_to_pairs {
                if let Some(neg_pos) = order.iter().position(|&idx| idx == neg_idx) {
                    order.remove(neg_pos);
                    if let Some(mark_pos) = order.iter().position(|&idx| idx == mark_idx) {
                        order.insert(mark_pos, neg_idx);
                    } else {
                        order.insert(neg_pos, neg_idx);
                    }
                }
            }
        }

        // Every word's form first: whether two of them fuse is decided on the
        // forms written, not on their lemmas ("de el" is "del", "de la" is not).
        let lang_base = language.as_str().split('-').next().unwrap_or("");
        let proclitic_def = match lang_base {
            "ar" => Some("ال"),
            "he" => Some("ה"),
            _ => None,
        };
        let mut forms: Vec<String> = Vec::with_capacity(order.len());
        for &at in &order {
            let mut form = self.form(analysis, language, profile, at, trust_surface_evidence)?;
            // In Semitic languages with bound definite proclitics (Arabic `ال-`,
            // Hebrew `ה-`), morphological definiteness (`Definite=Def` on a bare
            // noun/adjective without a separate `Det` node, or a Hebrew
            // attributive `Amod` whose head noun is definite) attaches the
            // proclitic directly onto the form unless it already starts with it.
            let word_is_definite = analysis.words[at].features.iter().any(|f| {
                f.name == FeatureName::DEFINITE && f.values.iter().any(|v| v.as_str() == "Def")
            });
            let hebrew_definite_amod = lang_base == "he"
                && analysis.words[at].upos == UPos::Adj
                && analysis.words[at].relation.relation == UniversalRelation::Amod
                && analysis.words[at].head.is_some_and(|head_idx| {
                    analysis.words[head_idx].features.iter().any(|f| {
                        f.name == FeatureName::DEFINITE
                            && f.values.iter().any(|v| v.as_str() == "Def")
                    }) || analysis.words.iter().any(|dep| {
                        dep.head == Some(head_idx)
                            && dep.relation.relation == UniversalRelation::Det
                            && (dep.concept.as_ref()
                                == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                                || dep.features.iter().any(|f| {
                                    f.name == FeatureName::DEFINITE
                                        && f.values.iter().any(|v| v.as_str() == "Def")
                                }))
                    })
                });
            if let Some(prefix) = proclitic_def
                && matches!(
                    analysis.words[at].upos,
                    UPos::Noun | UPos::Adj | UPos::Propn
                )
                && (word_is_definite || hebrew_definite_amod)
                && !analysis.words.iter().any(|dep| {
                    dep.head == Some(at) && dep.relation.relation == UniversalRelation::Det
                })
                && !form.starts_with(prefix)
            {
                form = format!("{prefix}{form}");
            }
            forms.push(form);
        }

        // When the target orthography explicitly absorbs a trailing matrix
        // period immediately after a direct quotation ending in `?` or `!`
        // (English/German/Russian/French `"is house big?"` vs Spanish
        // `«¿Vienes?».`), omit the period from the output text while keeping a
        // zero-width alignment span in `spans` (filtered out by `Realized::words`).
        let absorb_final_period =
            profile.orthography.absorbs_period_after_quoted_terminal && forms.len() >= 3 && {
                let period = &analysis.words[order[forms.len() - 1]];
                let close_quote = &analysis.words[order[forms.len() - 2]];
                let inner_term = &analysis.words[order[forms.len() - 3]];
                forms[forms.len() - 1] == "."
                    && period.upos == UPos::Punct
                    && close_quote.upos == UPos::Punct
                    && matches!(
                        forms[forms.len() - 2].as_str(),
                        "\"" | "”" | "»" | "’" | "'"
                    )
                    && close_quote.features.iter().any(|f| {
                        f.name.as_str() == "PunctSide"
                            && f.values.iter().any(|v| v.as_str() == "Fin")
                    })
                    && inner_term.upos == UPos::Punct
                    && matches!(forms[forms.len() - 3].as_str(), "?" | "!")
                    && close_quote.head.is_some()
                    && close_quote.head == inner_term.head
                    && close_quote.head.is_some_and(|quoted_head| {
                        let clause = &analysis.words[quoted_head];
                        clause.upos != UPos::Punct
                            && clause.relation.relation == UniversalRelation::Ccomp
                            && period.head == clause.head
                    })
            };

        let mut text = String::new();
        let mut spans = vec![Span::EMPTY; forms.len()];
        let mut multiword_tokens: Vec<MultiwordToken> = Vec::new();
        let mut previous = Edge::Start;
        let mut at = 0;
        let emit_len = if absorb_final_period {
            forms.len() - 1
        } else {
            forms.len()
        };
        // Identify marked `advcl` and `acl` relative-clause boundaries when the
        // target orthography sets subordinate clauses off with commas (e.g.
        // German `..., weil ...`, `Der Hund, der das Haus sieht, ist groß.`,
        // Russian `Собака, которая видит дом, большая.`), or when an `acl`
        // carries the semantic `nonrestrictive` subtype (e.g. `The house, which
        // the dog sees, is big.` -> `La maison, que le chien voit, est grande.`).
        let marked_advcl_owner: Vec<Option<usize>> = {
            let separates = profile.orthography.separates_subordinate_clauses_with_comma;
            let marked_advcls: std::collections::HashSet<usize> = analysis
                .words
                .iter()
                .enumerate()
                .filter_map(|(idx, word)| {
                    let is_marked_advcl = separates
                        && matches!(
                            word.relation.relation,
                            UniversalRelation::Advcl | UniversalRelation::Ccomp
                        )
                        && ((word.relation.relation == UniversalRelation::Ccomp
                            && word.features.iter().any(|f| {
                                f.name == FeatureName::PRON_TYPE
                                    && f.values.iter().any(|v| v.as_str() == "Int")
                            }))
                            || analysis.words.iter().any(|dep| {
                                let is_direct = dep.head == Some(idx);
                                let is_xcomp_child = dep.head.is_some_and(|h| {
                                    analysis.words[h].head == Some(idx)
                                        && analysis.words[h].relation.relation
                                            == UniversalRelation::Xcomp
                                });
                                (is_direct && dep.relation.relation == UniversalRelation::Mark)
                                    || (word.relation.relation == UniversalRelation::Ccomp
                                        && (is_direct || is_xcomp_child)
                                        && dep.features.iter().any(|f| {
                                            f.name == FeatureName::PRON_TYPE
                                                && f.values.iter().any(|v| v.as_str() == "Int")
                                        }))
                            }));
                    let is_comma_rel = word.relation.relation == UniversalRelation::Acl
                        && (separates
                            || word
                                .relation
                                .subtype
                                .as_ref()
                                .is_some_and(|s| s.as_str() == "nonrestrictive"))
                        && analysis.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::PRON_TYPE
                                        && f.values.iter().any(|v| v.as_str() == "Rel")
                                })
                        });
                    let is_but_conj = word.relation.relation == UniversalRelation::Conj
                        && analysis.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Cc
                                && dep.concept.as_ref().map(|c| c.as_str()) == Some("uast:but")
                        });
                    let is_de_zu_xcomp = lang_base == "de"
                        && word.relation.relation == UniversalRelation::Xcomp
                        && analysis.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Mark
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:inf_to")
                        });
                    let is_ru_kak_obl = lang_base == "ru"
                        && word.relation.relation == UniversalRelation::Obl
                        && analysis.words.iter().any(|dep| {
                            dep.head == Some(idx)
                                && dep.relation.relation == UniversalRelation::Case
                                && dep
                                    .concept
                                    .as_ref()
                                    .is_some_and(|c| c.as_str() == "uast:as_standard")
                        });
                    (is_marked_advcl
                        || is_comma_rel
                        || is_but_conj
                        || is_de_zu_xcomp
                        || is_ru_kak_obl)
                        .then_some(idx)
                })
                .collect();
            if marked_advcls.is_empty() {
                Vec::new()
            } else {
                let mut owners: Vec<Option<usize>> = (0..analysis.words.len())
                    .map(|idx| {
                        let mut curr = Some(idx);
                        while let Some(node) = curr {
                            if marked_advcls.contains(&node) {
                                return Some(node);
                            }
                            curr = analysis.words[node].head;
                        }
                        None
                    })
                    .collect();
                // An interrogative word extracted out of a marked `Ccomp` into
                // the matrix clause (`Wen weißt du, dass der Hund sieht?`,
                // `Кого ты знаешь, что собака видит?`) sits linearly before
                // the complement's `Mark` (`dass`/`что`), so it belongs to the
                // enclosing clause surface span rather than triggering a comma
                // right after the fronted wh-word.
                for &clause_idx in &marked_advcls {
                    if analysis.words[clause_idx].relation.relation != UniversalRelation::Ccomp {
                        continue;
                    }
                    let mark_pos = order.iter().position(|&tok| {
                        analysis.words[tok].head == Some(clause_idx)
                            && analysis.words[tok].relation.relation == UniversalRelation::Mark
                    });
                    if let Some(mark_pos) = mark_pos {
                        for pos in 0..mark_pos {
                            let tok = order[pos];
                            if owners[tok] == Some(clause_idx)
                                && order[pos + 1..mark_pos]
                                    .iter()
                                    .any(|&between| owners[between] != Some(clause_idx))
                            {
                                owners[tok] = None;
                            }
                        }
                    }
                }
                owners
            }
        };
        while at < emit_len {
            let needs_advcl_comma = at > 0
                && (fronted_en_if_comma_at == Some(at)
                    || (!marked_advcl_owner.is_empty()
                        && marked_advcl_owner[order[at]] != marked_advcl_owner[order[at - 1]]));
            if needs_advcl_comma
                && !matches!(forms[at - 1].as_str(), "," | ";" | ":" | "." | "!" | "?")
                && !matches!(forms[at].as_str(), "," | ";" | ":" | "." | "!" | "?")
            {
                text.push(',');
                previous = Edge::Attached;
            }
            // The longest run the language fuses wins; anything else is one word.
            // In French, `de + le -> du` and `à + le -> au` are blocked when
            // `le` elides onto the following vowel/mute-h word (`de l'enfant`,
            // `de l'homme`, `à l'enfant`, `à l'homme`).
            let mut width = (1..=emit_len - at)
                .rev()
                .find(|&width| {
                    let blocked_fr_contraction = lang_base == "fr"
                        && width == 2
                        && at + 2 < emit_len
                        && matches!(forms[at].to_lowercase().as_str(), "de" | "à")
                        && forms[at + 1].eq_ignore_ascii_case("le")
                        && (starts_with_french_vowel_or_mute_h(&forms[at + 2])
                            || profile
                                .fusions
                                .iter()
                                .any(|fusion| fusion.writes(&forms[at + 1..at + 3])));
                    !blocked_fr_contraction
                        && profile
                            .fusions
                            .iter()
                            .any(|fusion| fusion.writes(&forms[at..at + width]))
                })
                .unwrap_or(1);
            let mut french_split_elision = false;
            let mut token = if width == 1 {
                if lang_base == "fr"
                    && at + 1 < emit_len
                    && fr_affirm_imp_heads.contains(&order[at])
                    && analysis.words[order[at + 1]].upos == UPos::Pron
                    && analysis.words[order[at + 1]].head == Some(order[at])
                    && matches!(
                        analysis.words[order[at + 1]].relation.relation,
                        UniversalRelation::Obj | UniversalRelation::Iobj
                    )
                {
                    width = 2;
                    let enclitic = match forms[at + 1].to_lowercase().as_str() {
                        "me" => "moi".to_string(),
                        "te" => "toi".to_string(),
                        _ => forms[at + 1].clone(),
                    };
                    format!("{}-{enclitic}", forms[at])
                } else if lang_base == "es"
                    && at + 1 < emit_len
                    && analysis.words[order[at]].upos == UPos::Verb
                    && analysis.words[order[at]].features.iter().any(|f| {
                        f.name == FeatureName::VERB_FORM
                            && f.values.iter().any(|v| v.as_str() == "Inf")
                    })
                    && analysis.words[order[at + 1]].upos == UPos::Pron
                    && analysis.words[order[at + 1]].head == Some(order[at])
                    && matches!(
                        analysis.words[order[at + 1]].relation.relation,
                        UniversalRelation::Obj | UniversalRelation::Iobj
                    )
                    && matches!(
                        forms[at + 1].to_lowercase().as_str(),
                        "me" | "te"
                            | "se"
                            | "nos"
                            | "os"
                            | "lo"
                            | "la"
                            | "los"
                            | "las"
                            | "le"
                            | "les"
                    )
                {
                    let has_second_clitic = at + 2 < emit_len
                        && analysis.words[order[at + 2]].upos == UPos::Pron
                        && analysis.words[order[at + 2]].head == Some(order[at])
                        && matches!(
                            analysis.words[order[at + 2]].relation.relation,
                            UniversalRelation::Obj | UniversalRelation::Iobj
                        )
                        && matches!(
                            forms[at + 2].to_lowercase().as_str(),
                            "me" | "te"
                                | "se"
                                | "nos"
                                | "os"
                                | "lo"
                                | "la"
                                | "los"
                                | "las"
                                | "le"
                                | "les"
                        );
                    if has_second_clitic {
                        width = 3;
                        let mut chars: Vec<char> = forms[at].chars().collect();
                        if chars.len() >= 2 && chars[chars.len() - 1] == 'r' {
                            let v = chars.len() - 2;
                            chars[v] = match chars[v] {
                                'a' => 'á',
                                'e' => 'é',
                                'i' => 'í',
                                other => other,
                            };
                        }
                        let accented: String = chars.into_iter().collect();
                        format!("{accented}{}{}", forms[at + 1], forms[at + 2])
                    } else {
                        width = 2;
                        format!("{}{}", forms[at], forms[at + 1])
                    }
                } else if language.as_str().split('-').next() == Some("fr")
                    && at + 1 < emit_len
                    && starts_with_french_vowel_or_mute_h(&forms[at + 1])
                {
                    if forms[at].eq_ignore_ascii_case("ne") {
                        width = 2;
                        format!("n'{}", forms[at + 1])
                    } else if matches!(forms[at].to_lowercase().as_str(), "le" | "la") {
                        width = 2;
                        format!("l'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("je") {
                        width = 2;
                        format!("j'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("me") {
                        width = 2;
                        format!("m'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("te") {
                        width = 2;
                        format!("t'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("que") {
                        width = 2;
                        format!("qu'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("puisque")
                        && matches!(
                            forms[at + 1].to_lowercase().as_str(),
                            "il" | "ils" | "elle" | "elles" | "on" | "un" | "une" | "en"
                        )
                    {
                        width = 2;
                        format!("puisqu'{}", forms[at + 1])
                    } else if let Some(prefix) = forms[at]
                        .strip_suffix(" que")
                        .or_else(|| forms[at].strip_suffix(" Que"))
                    {
                        width = 2;
                        french_split_elision = true;
                        format!("{prefix} qu'{}", forms[at + 1])
                    } else if let Some(prefix) = forms[at]
                        .strip_suffix(" de")
                        .or_else(|| forms[at].strip_suffix(" De"))
                    {
                        width = 2;
                        french_split_elision = true;
                        format!("{prefix} d'{}", forms[at + 1])
                    } else if forms[at].eq_ignore_ascii_case("ce")
                        && analysis.words[order[at]].upos == UPos::Det
                    {
                        "cet".to_string()
                    } else {
                        forms[at].clone()
                    }
                } else if lang_base == "fr"
                    && at + 1 < emit_len
                    && let Some(prefix) = forms[at]
                        .strip_suffix(" de")
                        .or_else(|| forms[at].strip_suffix(" De"))
                    && (forms[at + 1].eq_ignore_ascii_case("les")
                        || (forms[at + 1].eq_ignore_ascii_case("le")
                            && !(at + 2 < emit_len
                                && (starts_with_french_vowel_or_mute_h(&forms[at + 2])
                                    || profile
                                        .fusions
                                        .iter()
                                        .any(|f| f.writes(&forms[at + 1..at + 3]))))))
                {
                    width = 2;
                    if forms[at + 1].eq_ignore_ascii_case("les") {
                        format!("{prefix} des")
                    } else {
                        format!("{prefix} du")
                    }
                } else if lang_base == "es"
                    && at + 1 < emit_len
                    && forms[at + 1].eq_ignore_ascii_case("el")
                    && let Some(prefix) = forms[at]
                        .strip_suffix(" de")
                        .or_else(|| forms[at].strip_suffix(" De"))
                {
                    width = 2;
                    format!("{prefix} del")
                } else if matches!(lang_base, "lt" | "lv")
                    && at + 1 < emit_len
                    && forms[at].eq_ignore_ascii_case("ne")
                    && analysis.words[order[at]].features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
                    && matches!(analysis.words[order[at + 1]].upos, UPos::Verb | UPos::Aux)
                {
                    width = 2;
                    if lang_base == "lt" && forms[at + 1].eq_ignore_ascii_case("yra") {
                        "nėra".to_string()
                    } else if lang_base == "lv" && forms[at + 1].eq_ignore_ascii_case("ir") {
                        "nav".to_string()
                    } else {
                        format!("ne{}", forms[at + 1])
                    }
                } else if let Some(prefix) = proclitic_def
                    && at + 1 < emit_len
                    && forms[at] == prefix
                    && analysis.words[order[at]].upos == UPos::Det
                    && analysis.words[order[at]].head == Some(order[at + 1])
                    && matches!(
                        analysis.words[order[at + 1]].upos,
                        UPos::Noun | UPos::Adj | UPos::Propn
                    )
                    && !forms[at + 1].starts_with(prefix)
                {
                    width = 2;
                    format!("{prefix}{}", forms[at + 1])
                } else if lang_base == "en"
                    && at + 1 < emit_len
                    && forms[at].eq_ignore_ascii_case("a")
                    && analysis.words[order[at]].upos == UPos::Det
                    && analysis.words[order[at]]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:indefinite_article")
                    && forms[at + 1].chars().next().is_some_and(|ch| {
                        matches!(ch.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u')
                    })
                {
                    "an".to_string()
                } else if lang_base == "hu"
                    && at + 1 < emit_len
                    && forms[at].eq_ignore_ascii_case("a")
                    && analysis.words[order[at]].upos == UPos::Det
                    && analysis.words[order[at]].concept.as_ref()
                        == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                    && forms[at + 1].chars().next().is_some_and(|ch| {
                        matches!(
                            ch.to_lowercase().next(),
                            Some(
                                'a' | 'á'
                                    | 'e'
                                    | 'é'
                                    | 'i'
                                    | 'í'
                                    | 'o'
                                    | 'ó'
                                    | 'ö'
                                    | 'ő'
                                    | 'u'
                                    | 'ú'
                                    | 'ü'
                                    | 'ű'
                            )
                        )
                    })
                {
                    "az".to_string()
                } else {
                    forms[at].clone()
                }
            } else {
                profile
                    .fusions
                    .iter()
                    .find(|fusion| fusion.writes(&forms[at..at + width]))
                    .map(|fusion| fusion.token.clone())
                    .expect("the fusion that matched")
            };
            // The sentence's capital goes on the first *token*, once it is
            // known: a fused run is one token, and its first word may not be
            // the one that opens it ("da me lo" is "dámelo"). A script without
            // case has no capital to put there.
            let first_word_at = order
                .iter()
                .position(|&idx| {
                    !(analysis.words[idx].upos == UPos::Punct
                        && matches!(analysis.words[idx].form.as_str(), "¿" | "¡"))
                })
                .unwrap_or(0);
            if at == first_word_at && profile.orthography.cased {
                token = capitalized_for(&token, lang_base);
            }
            let punct_side = if width == 1 {
                analysis.words[order[at]]
                    .features
                    .iter()
                    .find(|feature| feature.name.as_str() == "PunctSide")
                    .and_then(|feature| feature.values.first())
                    .map(|value| value.as_str())
            } else {
                None
            };
            // `write` puts a space between tokens only where the language puts
            // one, so a language that writes its words together writes this
            // token against the last without the words changing at all.
            previous = write(&mut text, &token, punct_side, previous, profile.orthography);
            let end = text.len() as u64;
            // A fused run's words are written as their token, so they share
            // its span rather than each claiming bytes of it.
            let full_start = end - token.len() as u64;
            let span = Span::new(full_start, end).expect("a span written forwards");
            if french_split_elision
                && width == 2
                && let Some(space_pos) = token.rfind(' ')
            {
                // Keep the multi-word French subordinator (`parce qu'un`) as
                // one semantic unit and one full-range `MultiwordToken`
                // (`parce qu'un`) covering both syntactic words, while aligning
                // the following word's (`un`) individual span solely to `qu'un`.
                let fused_offset = space_pos + 1;
                let fused_start = full_start + fused_offset as u64;
                let fused_span =
                    Span::new(fused_start, end).expect("a fused span written forwards");
                spans[at] = span;
                spans[at + 1] = fused_span;
                multiword_tokens.push(MultiwordToken {
                    form: token,
                    first: at,
                    last: at + 1,
                    span: Some(span),
                    misc: None,
                });
            } else {
                for slot in &mut spans[at..at + width] {
                    *slot = span;
                }
                if width > 1 {
                    multiword_tokens.push(MultiwordToken {
                        form: token,
                        first: at,
                        last: at + width - 1,
                        span: Some(span),
                        misc: None,
                    });
                }
            }
            at += width;
        }
        if absorb_final_period {
            let end = text.len() as u64;
            spans[emit_len] = Span::new(end, end).expect("empty span at end");
        }

        Ok(Realized {
            text,
            spans,
            multiword_tokens,
        })
    }

    /// The form of the word at `at`: its lemma's paradigm, selected by the
    /// word's features and the head's that the language agrees with.
    ///
    /// The request is the word's features plus the ones agreement copies. It
    /// is answered by the lexicon's paradigm, then by the language's suffix
    /// rules for exactly those features, then by a rule that writes a part of
    /// them -- a German adjective whose entry records no gender, with a plural
    /// rule naming only `Number=Plur`, writes `Rote Häuser` for a request that
    /// also carries `Gender=Neut`. A form the request cannot be written for is
    /// then asked for without its case, since a paradigm may syncretise one.
    fn form(
        &self,
        analysis: &DependencyAnalysis,
        language: &LanguageTag,
        profile: &LanguageProfile,
        at: usize,
        trust_surface_evidence: bool,
    ) -> Result<String, LanguageError> {
        let word = &analysis.words[at];
        // A word that carries its own form needs no paradigm: punctuation is
        // written as it stands in every language -- a full stop is its own form
        // whether the tree gave it a lemma or not -- and so is anything else
        // with no lemma.
        if word.relation.relation == UniversalRelation::Punct || word.lemma.is_none() {
            return Ok(word.form.clone());
        }
        let Some(lemma) = &word.lemma else {
            return Ok(word.form.clone());
        };

        let lexeme = lexicon_entry_for_word(
            &self.catalog.lexicon,
            language,
            lemma,
            Some(word.upos),
            word.concept.as_ref(),
        )
        .or_else(|| {
            if word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:whither")
            {
                let where_concept: uast_core::ConceptId = "uast:where".parse().expect("uast:where");
                lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    lemma,
                    Some(word.upos),
                    Some(&where_concept),
                )
            } else if language.as_str().split('-').next() == Some("ru")
                && word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:until")
            {
                let while_concept: uast_core::ConceptId = "uast:while".parse().expect("uast:while");
                lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    lemma,
                    Some(word.upos),
                    Some(&while_concept),
                )
            } else if language.as_str().split('-').next() == Some("ru")
                && word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:until_neg_expl")
            {
                let not_concept: uast_core::ConceptId = "uast:not".parse().expect("uast:not");
                lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    lemma,
                    Some(word.upos),
                    Some(&not_concept),
                )
            } else if word.concept.as_ref().is_some_and(|c| {
                matches!(
                    c.as_str(),
                    "uast:exist" | "uast:exist_expl" | "uast:exist_loc_clitic" | "uast:there_expl"
                )
            }) {
                lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    lemma,
                    Some(word.upos),
                    None,
                )
            } else {
                None
            }
        })
        .ok_or_else(|| {
            LanguageError::new(format!(
                "the lexicon has no {lemma:?} in {language}, so it cannot be written"
            ))
        })?;

        // Clause-level interrogative mood (`Mood=Int`) drives linearization and
        // punctuation rather than stem spelling unless the target lexeme
        // explicitly lists an interrogative inflection.
        let lexeme_marks_mood_int = lexeme.inflections.iter().any(|inf| {
            inf.features.iter().any(|f| {
                f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int")
            })
        }) || (language.as_str().split('-').next() == Some("ko")
            && matches!(word.upos, UPos::Verb | UPos::Adj)
            && crate::morphologies::korean_inflect(
                lemma,
                word.upos,
                &["Mood=Int".parse().expect("Mood=Int")],
            )
            .is_some());
        let mut own_features = word.features.clone();
        if !lexeme_marks_mood_int {
            for feature in &mut own_features {
                if feature.name == FeatureName::MOOD {
                    feature.values.retain(|value| value.as_str() != "Int");
                }
            }
            own_features.retain(|feature| !feature.values.is_empty());
        }
        // Analytic aspect markers (`Aspect=Prog` in English `be + V-ing`) are
        // carried structurally on the lexical verb rather than as a verb
        // inflection when the target profile does not inflect `Aspect`.
        let lexeme_marks_aspect = lexeme
            .inflections
            .iter()
            .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::ASPECT));
        if !profile.inflects.contains(&FeatureName::ASPECT) && !lexeme_marks_aspect {
            own_features.retain(|feature| feature.name != FeatureName::ASPECT);
        }
        // In Semitic languages with bound definite proclitics (Arabic `ال-`,
        // Hebrew `ה-`), `Definite=Def` on a bare noun/adjective is realized by
        // attaching the proclitic onto the stem rather than as an internal
        // inflection row when the lexeme itself does not list `Definite`.
        if matches!(
            language.as_str().split('-').next(),
            Some("ar" | "he" | "hu")
        ) && matches!(word.upos, UPos::Noun | UPos::Adj | UPos::Propn)
            && !lexeme
                .inflections
                .iter()
                .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::DEFINITE))
        {
            own_features.retain(|feature| feature.name != FeatureName::DEFINITE);
        }
        // Invariant relative pronouns (e.g. English `which`, French `qui`/`que`,
        // Spanish `que`) do not inflect for `Number`; strip source antecedent
        // number when the target relative pronoun paradigm does not list `Number`.
        if word.upos == UPos::Pron
            && word.features.iter().any(|f| {
                f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Rel")
            })
            && !lexeme
                .inflections
                .iter()
                .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::NUMBER))
        {
            own_features.retain(|feature| feature.name != FeatureName::NUMBER);
        }
        let mut features = own_features.clone();
        if let Some(head) = word.head.filter(|&head| {
            profile.agreement.agrees(&word.relation)
                || (word.relation.relation == UniversalRelation::Nummod
                    && lexeme.inflections.iter().any(|inf| {
                        inf.features
                            .iter()
                            .any(|f| matches!(f.name.as_str(), "Gender" | "Case"))
                    }))
                || (word.relation.relation == UniversalRelation::Advmod
                    && analysis.words[head].upos == UPos::Adj
                    && (word.features.iter().any(|f| {
                        f.name == FeatureName::DEGREE
                            && f.values.iter().any(|v| v.as_str() == "Sup")
                    }) || word
                        .features
                        .iter()
                        .any(|f| f.has(&FeatureName::DEGREE, &uast_core::FeatureValue::EQU)))
                    && lexeme.inflections.iter().any(|inf| {
                        inf.features
                            .iter()
                            .any(|f| matches!(f.name.as_str(), "Gender" | "Number" | "Case"))
                    }))
        }) {
            // When a determiner or agreeing superlative modifier hangs from an
            // adjective (e.g. French `la maison la plus grande`, Russian
            // `самый большой дом` / `Дом самый большой`), inherit agreement
            // features from the noun the adjective modifies or predicates of.
            let effective_head = if analysis.words[head].upos == UPos::Adj {
                if analysis.words[head].relation.relation == UniversalRelation::Amod {
                    analysis.words[head].head.unwrap_or(head)
                } else {
                    analysis
                        .dependents(head)
                        .find(|&dep| {
                            analysis.words[dep].relation.relation == UniversalRelation::Nsubj
                        })
                        .unwrap_or(head)
                }
            } else {
                head
            };
            // The head's features are what the head *is*, which the tree does
            // not always say: a noun the analysis gave no gender still has one
            // in its paradigm, and a determiner agreeing with it needs that,
            // not nothing. The tree's own word comes first, the lexicon's after.
            let mut head_features = analysis.words[effective_head].features.clone();
            // For Russian agreeing equative modifiers (`такой же` / `такая же`
            // / `таким же` / `такой же`), inherit Case from the predicate
            // adjective itself (`Case=Ins` in `была такой же большой`) rather
            // than the subject's nominative case.
            if effective_head != head
                && word
                    .features
                    .iter()
                    .any(|f| f.has(&FeatureName::DEGREE, &uast_core::FeatureValue::EQU))
                && let Some(adj_case) = analysis.words[head]
                    .features
                    .iter()
                    .find(|f| f.name == FeatureName::CASE)
            {
                head_features.retain(|f| f.name != FeatureName::CASE);
                head_features.push(adj_case.clone());
            }
            if effective_head != head
                && !head_features
                    .iter()
                    .any(|own| own.name == FeatureName::CASE)
                && let Some(role_case) = profile
                    .case
                    .iter()
                    .find(|(rel, _)| *rel == analysis.words[effective_head].relation.relation)
                    .map(|(_, feat)| feat.clone())
            {
                head_features.push(role_case);
            }
            if let Some(head_lemma) = &analysis.words[effective_head].lemma
                && let Some(head_lexeme) = lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    head_lemma,
                    Some(analysis.words[effective_head].upos),
                    analysis.words[effective_head].concept.as_ref(),
                )
            {
                for name in &profile.agreement.marked {
                    if head_features.iter().any(|own| &own.name == name) {
                        continue;
                    }
                    if let Some(feature) = head_lexeme
                        .inflections
                        .iter()
                        .flat_map(|inflection| inflection.features.iter())
                        .find(|feature| &feature.name == name)
                    {
                        head_features.push(feature.clone());
                    }
                }
            }
            for feature in profile.agreement.of(&head_features) {
                if word.relation.relation == UniversalRelation::Nummod
                    && feature.name == FeatureName::NUMBER
                {
                    continue;
                }
                if !features.iter().any(|own| own.name == feature.name) {
                    features.push(feature);
                }
            }
            // Russian numerals inflect by the phrase's syntactic role, not the
            // counted noun's surface genitive: nominative subjects and
            // inanimate direct objects keep `Gender` (`два`/`две`) and drop
            // `Animacy`; animate paucal direct objects take `Case=Acc` +
            // `Animacy=Anim` (`двух`/`трёх`/`четырёх`) without `Gender`; true
            // oblique phrases (`в двух домах`, `с двумя собаками`, `без двух
            // собак`) inherit the noun's oblique case and drop `Gender` and
            // `Animacy`.
            if language.as_str().split('-').next() == Some("ru")
                && word.relation.relation == UniversalRelation::Nummod
            {
                let mut role_head = effective_head;
                let mut steps = 0;
                while steps < analysis.words.len()
                    && analysis.words[role_head].relation.relation == UniversalRelation::Conj
                    && let Some(h) = analysis.words[role_head].head
                    && h < analysis.words.len()
                    && matches!(
                        analysis.words[h].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    )
                {
                    role_head = h;
                    steps += 1;
                }
                let head_rel = analysis.words[role_head].relation.relation;
                let head_has_adp = analysis.words.iter().any(|dep| {
                    (dep.head == Some(effective_head) || dep.head == Some(role_head))
                        && dep.relation.relation == UniversalRelation::Case
                        && dep.upos == UPos::Adp
                });
                let head_is_anim = head_features.iter().any(|f| {
                    f.name == FeatureName::ANIMACY && f.values.iter().any(|v| v.as_str() == "Anim")
                }) || analysis.words[effective_head]
                    .lemma
                    .as_ref()
                    .and_then(|hl| {
                        lexicon_entry_for_word(
                            &self.catalog.lexicon,
                            language,
                            hl,
                            Some(analysis.words[effective_head].upos),
                            analysis.words[effective_head].concept.as_ref(),
                        )
                    })
                    .is_some_and(|hl| {
                        hl.inflections.iter().any(|inf| {
                            inf.features.iter().any(|f| {
                                f.name == FeatureName::ANIMACY
                                    && f.values.iter().any(|v| v.as_str() == "Anim")
                            })
                        })
                    });
                let is_paucal_num = word
                    .concept
                    .as_ref()
                    .is_some_and(|c| matches!(c.as_str(), "uast:two" | "uast:three" | "uast:four"));
                let head_has_dat = head_features.iter().any(|f| {
                    f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Dat")
                });
                if !head_has_adp
                    && !head_has_dat
                    && matches!(head_rel, UniversalRelation::Nsubj | UniversalRelation::Root)
                {
                    features
                        .retain(|f| f.name != FeatureName::CASE && f.name != FeatureName::ANIMACY);
                    features.push("Case=Nom".parse().expect("Case=Nom"));
                } else if !head_has_adp && head_rel == UniversalRelation::Obj {
                    let is_explicit_gen_obj = word.features.iter().any(|f| {
                        f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Gen")
                    });
                    let head_governed_by_ru_gen_verb =
                        analysis.words[role_head].head.is_some_and(|v_idx| {
                            let v = &analysis.words[v_idx];
                            let v_neg = v.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|val| val.as_str() == "Neg")
                            }) || analysis.words.iter().any(|dep| {
                                dep.head == Some(v_idx)
                                    && dep.features.iter().any(|f| {
                                        f.name == FeatureName::POLARITY
                                            && f.values.iter().any(|val| val.as_str() == "Neg")
                                    })
                            });
                            v.upos == UPos::Verb
                                && (crate::governs_genitive_object(
                                    "ru",
                                    v.concept.as_ref(),
                                    v.lemma.as_deref(),
                                ) || (v_neg
                                    && v.lemma.as_deref() != Some("иметь")
                                    && !v.features.iter().any(|f| {
                                        f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|val| val.as_str() == "Inf")
                                    })
                                    && v.concept.as_ref().is_some_and(|c| {
                                        matches!(c.as_str(), "uast:have" | "uast:exist")
                                    })))
                        });
                    let head_governed_by_ru_have_aff =
                        analysis.words[role_head].head.is_some_and(|v_idx| {
                            let v = &analysis.words[v_idx];
                            let v_neg = v.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|val| val.as_str() == "Neg")
                            }) || analysis.words.iter().any(|dep| {
                                dep.head == Some(v_idx)
                                    && dep.features.iter().any(|f| {
                                        f.name == FeatureName::POLARITY
                                            && f.values.iter().any(|val| val.as_str() == "Neg")
                                    })
                            });
                            v.upos == UPos::Verb
                                && ((!v_neg
                                    && v.lemma.as_deref() != Some("иметь")
                                    && !v.features.iter().any(|f| {
                                        f.name == FeatureName::VERB_FORM
                                            && f.values.iter().any(|val| val.as_str() == "Inf")
                                    })
                                    && v.concept.as_ref().is_some_and(|c| {
                                        matches!(c.as_str(), "uast:have" | "uast:exist")
                                    }))
                                    || v.concept.as_ref().is_some_and(|c| {
                                        matches!(c.as_str(), "uast:like" | "uast:need")
                                    })
                                    || matches!(v.lemma.as_deref(), Some("нравиться" | "нужен")))
                        });
                    let head_governed_by_ru_dat_verb =
                        analysis.words[role_head].head.is_some_and(|v_idx| {
                            let v = &analysis.words[v_idx];
                            v.upos == UPos::Verb
                                && crate::governs_dative_object(
                                    "ru",
                                    v.concept.as_ref(),
                                    v.lemma.as_deref(),
                                )
                        });
                    let head_governed_by_ru_ins_verb =
                        analysis.words[role_head].head.is_some_and(|v_idx| {
                            let v = &analysis.words[v_idx];
                            v.upos == UPos::Verb
                                && crate::governs_instrumental_object(
                                    "ru",
                                    v.concept.as_ref(),
                                    v.lemma.as_deref(),
                                )
                        });
                    if head_governed_by_ru_ins_verb {
                        features.retain(|f| {
                            f.name != FeatureName::CASE
                                && f.name != FeatureName::GENDER
                                && f.name != FeatureName::ANIMACY
                        });
                        features.push("Case=Ins".parse().expect("Case=Ins"));
                    } else if head_governed_by_ru_dat_verb {
                        features.retain(|f| {
                            f.name != FeatureName::CASE
                                && f.name != FeatureName::GENDER
                                && f.name != FeatureName::ANIMACY
                        });
                        features.push("Case=Dat".parse().expect("Case=Dat"));
                    } else if head_governed_by_ru_have_aff {
                        features.retain(|f| {
                            f.name != FeatureName::CASE && f.name != FeatureName::ANIMACY
                        });
                        features.push("Case=Nom".parse().expect("Case=Nom"));
                    } else if is_explicit_gen_obj || head_governed_by_ru_gen_verb {
                        // Preserve parsed Russian genitive-of-negation numerals
                        // and genitive-governing verb objects (`Собака не видит
                        // двух домов.`, `Собака боится пяти домов.`).
                        // (`Собака не видит двух домов.`, `Собака не видит пяти домов.`).
                        features.retain(|f| {
                            f.name != FeatureName::CASE
                                && f.name != FeatureName::GENDER
                                && f.name != FeatureName::ANIMACY
                        });
                        features.push("Case=Gen".parse().expect("Case=Gen"));
                    } else {
                        features.retain(|f| f.name != FeatureName::CASE);
                        features.push("Case=Acc".parse().expect("Case=Acc"));
                        if is_paucal_num && head_is_anim {
                            features.retain(|f| f.name != FeatureName::GENDER);
                        } else {
                            features.retain(|f| f.name != FeatureName::ANIMACY);
                        }
                    }
                } else {
                    features.retain(|f| {
                        f.name != FeatureName::GENDER && f.name != FeatureName::ANIMACY
                    });
                }
            }
            // Slavic accusative animacy agreement: adjectives/determiners whose
            // paradigm distinguishes `Animacy=Anim` vs `Animacy=Inan` (e.g.
            // Russian `большого ребёнка` vs `большой дом`, `больших детей` vs
            // `большие дома`, `самого большого ребёнка`) inherit `Animacy` from
            // the governing noun.
            if !features.iter().any(|own| own.name == FeatureName::ANIMACY)
                && lexeme
                    .inflections
                    .iter()
                    .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::ANIMACY))
            {
                let head_animacy = head_features
                    .iter()
                    .find(|f| f.name == FeatureName::ANIMACY)
                    .cloned()
                    .or_else(|| {
                        analysis.words[effective_head]
                            .lemma
                            .as_ref()
                            .and_then(|head_lemma| {
                                lexicon_entry_for_word(
                                    &self.catalog.lexicon,
                                    language,
                                    head_lemma,
                                    Some(analysis.words[effective_head].upos),
                                    analysis.words[effective_head].concept.as_ref(),
                                )
                                .and_then(|head_lexeme| {
                                    head_lexeme
                                        .inflections
                                        .iter()
                                        .flat_map(|inf| inf.features.iter())
                                        .find(|f| f.name == FeatureName::ANIMACY)
                                        .cloned()
                                })
                            })
                    });
                if let Some(animacy) = head_animacy {
                    let has_matching_animacy_row = lexeme.inflections.iter().any(|inf| {
                        inf.features.iter().any(|f| f.covers(&animacy))
                            && features.iter().all(|req| {
                                !lexeme
                                    .inflections
                                    .iter()
                                    .any(|i| i.features.iter().any(|f| f.name == req.name))
                                    || inf
                                        .features
                                        .iter()
                                        .find(|listed| listed.name == req.name)
                                        .is_none_or(|listed| listed.covers(req))
                            })
                    });
                    if has_matching_animacy_row {
                        features.push(animacy);
                    }
                }
            }
        }
        // Relative pronouns (`который`/`которая`/`которую`, `der`/`die`/`das`/`den`)
        // agree in Gender and Number (and Russian accusative Animacy) with the
        // antecedent noun modified by their `Acl` clause, while keeping Case
        // from their own grammatical role inside the relative clause.
        if word.upos == UPos::Pron
            && word.features.iter().any(|f| {
                f.name == FeatureName::PRON_TYPE && f.values.iter().any(|v| v.as_str() == "Rel")
            })
            && let Some(rel_clause) = word.head
            && analysis.words[rel_clause].relation.relation == UniversalRelation::Acl
            && let Some(antecedent) = analysis.words[rel_clause].head
        {
            let mut ant_features = analysis.words[antecedent].features.clone();
            if let Some(ant_lemma) = &analysis.words[antecedent].lemma
                && let Some(ant_lexeme) = lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    ant_lemma,
                    Some(analysis.words[antecedent].upos),
                    analysis.words[antecedent].concept.as_ref(),
                )
            {
                for name in [
                    FeatureName::GENDER,
                    FeatureName::NUMBER,
                    FeatureName::ANIMACY,
                ] {
                    if ant_features.iter().any(|own| own.name == name) {
                        continue;
                    }
                    if let Some(feature) = ant_lexeme
                        .inflections
                        .iter()
                        .flat_map(|inf| inf.features.iter())
                        .find(|f| f.name == name)
                    {
                        ant_features.push(feature.clone());
                    }
                }
            }
            for name in [FeatureName::GENDER, FeatureName::NUMBER] {
                if !features.iter().any(|own| own.name == name)
                    && lexeme
                        .inflections
                        .iter()
                        .any(|inf| inf.features.iter().any(|f| f.name == name))
                    && let Some(feat) = ant_features.iter().find(|f| f.name == name)
                {
                    features.push(feat.clone());
                }
            }
            if word.relation.relation == UniversalRelation::Obj
                && !features.iter().any(|own| own.name == FeatureName::ANIMACY)
                && lexeme
                    .inflections
                    .iter()
                    .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::ANIMACY))
                && let Some(anim) = ant_features.iter().find(|f| f.name == FeatureName::ANIMACY)
            {
                let has_anim_row = lexeme.inflections.iter().any(|inf| {
                    inf.features.iter().any(|f| f.covers(anim))
                        && features.iter().all(|req| {
                            !lexeme
                                .inflections
                                .iter()
                                .any(|i| i.features.iter().any(|f| f.name == req.name))
                                || inf
                                    .features
                                    .iter()
                                    .find(|listed| listed.name == req.name)
                                    .is_none_or(|listed| listed.covers(req))
                        })
                });
                if has_anim_row {
                    features.push(anim.clone());
                }
            }
        }
        // Agreement that runs against the tree: a predicate takes the features
        // of its subject, which hangs from it and not the other way round.
        //
        // Only a finite form (or an agreeing passive participle such as French
        // `vue`/`lue` or Spanish `vista`/`leída`) agrees with its subject.
        let is_agreeing_passive_participle = word.upos == UPos::Verb
            && word.features.iter().any(|f| {
                f.name == FeatureName::VOICE && f.values.iter().any(|v| v.as_str() == "Pass")
            })
            && word.features.iter().any(|f| {
                f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::PART)
            })
            && lexeme.inflections.iter().any(|inf| {
                inf.features.iter().any(|f| {
                    f.name == FeatureName::VERB_FORM && f.values.contains(&FeatureValue::PART)
                }) && inf
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::GENDER || f.name == FeatureName::NUMBER)
            });
        let finite = is_agreeing_passive_participle
            || !word.features.iter().any(|feature| {
                feature.name == FeatureName::VERB_FORM
                    && feature.values.iter().any(|value| {
                        [FeatureValue::INF, FeatureValue::GER, FeatureValue::PART].contains(value)
                    })
            });
        let is_invariant_cmp_adj = word.upos == UPos::Adj
            && matches!(language.as_str().split('-').next(), Some("ru" | "de"))
            && word.features.iter().any(|f| {
                f.name == FeatureName::DEGREE && f.values.iter().any(|v| v.as_str() == "Cmp")
            });
        let is_en_exist_be = language.as_str().split('-').next() == Some("en")
            && word.lemma.as_deref() == Some("be")
            && finite
            && word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:exist");
        if is_en_exist_be {
            features.retain(|f| !matches!(f.name.as_str(), "Person" | "Number"));
            features.push("Person=3".parse().expect("Person=3"));
            if let Some(obj_at) = analysis.words.iter().position(|dep| {
                dep.head == Some(at) && dep.relation.relation == UniversalRelation::Obj
            }) {
                let obj_numbers = subject_number_candidates(
                    analysis,
                    obj_at,
                    &self.catalog.lexicon,
                    language,
                    profile,
                    trust_surface_evidence,
                )?;
                if obj_numbers.len() == 1 {
                    features.push(obj_numbers[0].clone());
                } else {
                    features.push("Number=Sing".parse().expect("Number=Sing"));
                }
            } else {
                features.push("Number=Sing".parse().expect("Number=Sing"));
            }
        }
        let is_ru_have_verb = language.as_str().split('-').next() == Some("ru")
            && word.upos == UPos::Verb
            && word.lemma.as_deref() != Some("иметь")
            && finite
            && word
                .concept
                .as_ref()
                .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist"));
        if is_ru_have_verb {
            features.retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
            let is_neg = features.iter().any(|f| {
                f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
            }) || analysis.words.iter().any(|dep| {
                dep.head == Some(at)
                    && dep.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
            });
            let is_past = features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
            });
            let is_fut = features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Fut")
            });
            if is_neg && is_past {
                features.push("Gender=Neut".parse().expect("Gender=Neut"));
                features.push("Number=Sing".parse().expect("Number=Sing"));
            } else if is_neg && is_fut {
                features.push("Number=Sing".parse().expect("Number=Sing"));
                features.push("Person=3".parse().expect("Person=3"));
            } else if !is_neg
                && (is_past || is_fut)
                && let Some(obj_at) = analysis.words.iter().position(|dep| {
                    dep.head == Some(at) && dep.relation.relation == UniversalRelation::Obj
                })
            {
                let obj_num = coordinated_subject_number(analysis, obj_at).or_else(|| {
                    analysis.words[obj_at]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::NUMBER)
                        .cloned()
                });
                let is_plur = obj_num
                    .as_ref()
                    .is_some_and(|n| n.values.iter().any(|v| v.as_str() == "Plur"));
                if let Some(num) = obj_num {
                    features.push(num);
                } else {
                    features.push("Number=Sing".parse().expect("Number=Sing"));
                }
                if is_past && !is_plur {
                    let obj_gender = analysis.words[obj_at]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::GENDER)
                        .cloned()
                        .or_else(|| {
                            analysis.words[obj_at]
                                .lemma
                                .as_deref()
                                .and_then(|lemma| {
                                    lexicon_entry_for_word(
                                        &self.catalog.lexicon,
                                        language,
                                        lemma,
                                        Some(analysis.words[obj_at].upos),
                                        analysis.words[obj_at].concept.as_ref(),
                                    )
                                })
                                .and_then(|lex| {
                                    lex.inflections.iter().find_map(|inf| {
                                        inf.features
                                            .iter()
                                            .find(|f| f.name == FeatureName::GENDER)
                                            .cloned()
                                    })
                                })
                        });
                    if let Some(g) = obj_gender {
                        features.push(g);
                    }
                }
                if is_fut {
                    features.push("Person=3".parse().expect("Person=3"));
                }
            }
        }
        let lang_base_like = language.as_str().split('-').next().unwrap_or("");
        let is_ru_short_need = lang_base_like == "ru"
            && word.upos == UPos::Verb
            && (word
                .concept
                .as_ref()
                .is_some_and(|c| c.as_str() == "uast:need")
                || word.lemma.as_deref() == Some("нужен"));
        let is_dative_experiencer_like_verb = is_ru_short_need
            || (matches!(lang_base_like, "ru" | "es")
                && word.upos == UPos::Verb
                && (word
                    .concept
                    .as_ref()
                    .is_some_and(|c| c.as_str() == "uast:like")
                    || matches!(word.lemma.as_deref(), Some("нравиться" | "gustar"))));
        if is_dative_experiencer_like_verb {
            features.retain(|f| !matches!(f.name.as_str(), "Person" | "Number" | "Gender"));
            let is_past = features.iter().any(|f| {
                f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past")
            });
            if let Some(obj_at) = analysis.words.iter().position(|dep| {
                dep.head == Some(at) && dep.relation.relation == UniversalRelation::Obj
            }) {
                let obj_num = coordinated_subject_number(analysis, obj_at).or_else(|| {
                    analysis.words[obj_at]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::NUMBER)
                        .cloned()
                });
                let is_plur = obj_num
                    .as_ref()
                    .is_some_and(|n| n.values.iter().any(|v| v.as_str() == "Plur"));
                if let Some(num) = obj_num {
                    features.push(num);
                } else {
                    features.push("Number=Sing".parse().expect("Number=Sing"));
                }
                if lang_base_like == "ru" && (is_past || is_ru_short_need) && !is_plur {
                    let obj_gender = analysis.words[obj_at]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::GENDER)
                        .cloned()
                        .or_else(|| {
                            analysis.words[obj_at]
                                .lemma
                                .as_deref()
                                .and_then(|lemma| {
                                    lexicon_entry_for_word(
                                        &self.catalog.lexicon,
                                        language,
                                        lemma,
                                        Some(analysis.words[obj_at].upos),
                                        analysis.words[obj_at].concept.as_ref(),
                                    )
                                })
                                .and_then(|lex| {
                                    lex.inflections.iter().find_map(|inf| {
                                        inf.features
                                            .iter()
                                            .find(|f| f.name == FeatureName::GENDER)
                                            .cloned()
                                    })
                                })
                        });
                    if let Some(g) = obj_gender {
                        features.push(g);
                    }
                }
                if !is_ru_short_need && (lang_base_like == "es" || !is_past) {
                    let obj_person = analysis.words[obj_at]
                        .features
                        .iter()
                        .find(|f| f.name == FeatureName::PERSON)
                        .cloned()
                        .or_else(|| {
                            analysis.words[obj_at]
                                .lemma
                                .as_deref()
                                .and_then(|lemma| {
                                    lexicon_entry_for_word(
                                        &self.catalog.lexicon,
                                        language,
                                        lemma,
                                        Some(analysis.words[obj_at].upos),
                                        analysis.words[obj_at].concept.as_ref(),
                                    )
                                })
                                .and_then(|lex| {
                                    lex.inflections.iter().find_map(|inf| {
                                        inf.features
                                            .iter()
                                            .find(|f| f.name == FeatureName::PERSON)
                                            .cloned()
                                    })
                                })
                        });
                    features
                        .push(obj_person.unwrap_or_else(|| "Person=3".parse().expect("Person=3")));
                }
            }
        }
        // Russian 3rd-person pronouns (`он`/`она`/`они`) governed by a
        // preposition take epenthetic `н-` (`у него`, `у неё`, `у них`, `с ним`).
        if language.as_str().split('-').next() == Some("ru")
            && word.upos == UPos::Pron
            && matches!(word.lemma.as_deref(), Some("он" | "она" | "они"))
            && analysis.words.iter().any(|dep| {
                dep.head == Some(at)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
            })
            && !features.iter().any(|f| f.name.as_str() == "PrepCase")
        {
            features.push("PrepCase=Pre".parse().expect("PrepCase=Pre"));
        }
        if finite && !is_invariant_cmp_adj && !is_ru_have_verb && !is_dative_experiencer_like_verb {
            let mut agreement = profile.agreement.of_dependents(at, analysis);
            for (relation, upos) in &profile.agreement.from_dependent {
                if *upos != word.upos {
                    continue;
                }
                for (raw_dep_at, raw_dep) in
                    analysis.words.iter().enumerate().filter(|(_, dependent)| {
                        dependent.head == Some(at) && dependent.relation.relation == *relation
                    })
                {
                    let (dependent_at, dependent) = if *relation == UniversalRelation::Nsubj
                        && raw_dep.upos == UPos::Pron
                        && raw_dep.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Rel")
                        })
                        && word.relation.relation == UniversalRelation::Acl
                        && let Some(ant_idx) = word.head
                    {
                        (ant_idx, &analysis.words[ant_idx])
                    } else {
                        (raw_dep_at, raw_dep)
                    };
                    let coord_subj_num = if *relation == UniversalRelation::Nsubj {
                        coordinated_subject_number(analysis, dependent_at)
                    } else {
                        None
                    };
                    if let Some(ref coord_num) = coord_subj_num {
                        // Replace single-conjunct `Number` (and singular `Gender`
                        // when plural) that `of_dependents` copied from the head
                        // conjunct alone (`Дом и книга большие.`).
                        agreement.retain(|own| own.name != FeatureName::NUMBER);
                        if coord_num.values.contains(&FeatureValue::PLUR) {
                            agreement.retain(|own| own.name != FeatureName::GENDER);
                        }
                    }
                    for name in &profile.agreement.marked {
                        if features.iter().any(|own| &own.name == name)
                            || agreement.iter().any(|own| &own.name == name)
                        {
                            continue;
                        }
                        if name.as_str() == "Number"
                            && let Some(ref coord_num) = coord_subj_num
                        {
                            agreement.push(coord_num.clone());
                            continue;
                        }
                        if name.as_str() == "Gender"
                            && coord_subj_num
                                .as_ref()
                                .is_some_and(|n| n.values.contains(&FeatureValue::PLUR))
                        {
                            // A plural coordinated subject (`Дом и книга большие.`)
                            // does not inherit the first conjunct's singular gender.
                            // In Romance (`fr`/`es`), plural predicate adjectives
                            // resolve to feminine only if all conjuncts are feminine,
                            // otherwise masculine.
                            if word.upos == UPos::Adj
                                && matches!(language.as_str().split('-').next(), Some("fr" | "es"))
                                && let Some(g) = coordinated_subject_gender(
                                    analysis,
                                    dependent_at,
                                    &self.catalog.lexicon,
                                    language,
                                )
                            {
                                agreement.push(g);
                            }
                            continue;
                        }
                        if let Some(feature) = dependent
                            .features
                            .iter()
                            .find(|feature| &feature.name == name)
                        {
                            agreement.push(feature.clone());
                            continue;
                        }
                        let mut candidates = if name.as_str() == "Number" {
                            subject_number_candidates(
                                analysis,
                                dependent_at,
                                &self.catalog.lexicon,
                                language,
                                profile,
                                trust_surface_evidence,
                            )?
                        } else {
                            Vec::new()
                        };
                        if name.as_str() != "Number"
                            && let Some(lemma) = dependent.lemma.as_ref()
                            && let Some(subject) = lexicon_entry_for_word(
                                &self.catalog.lexicon,
                                language,
                                lemma,
                                Some(dependent.upos),
                                dependent.concept.as_ref(),
                            )
                        {
                            let surface_readings: Vec<_> = if trust_surface_evidence {
                                subject.matching_inflections(&dependent.form).collect()
                            } else {
                                Vec::new()
                            };
                            let has_surface_readings = !surface_readings.is_empty();
                            let inflections: Vec<_> = if has_surface_readings {
                                surface_readings
                            } else {
                                subject.inflections.iter().collect()
                            };
                            let number_is_productive = !has_surface_readings
                                && dependent
                                    .features
                                    .iter()
                                    .filter(|feature| feature.name.as_str() == "Number")
                                    .any(|feature| {
                                        !subject.inflections.iter().any(|inflection| {
                                            inflection
                                                .features
                                                .iter()
                                                .any(|listed| listed.covers(feature))
                                        }) && uast_core::inflect_as(
                                            lemma,
                                            std::slice::from_ref(feature),
                                            Some(dependent.upos),
                                            &profile.suffixes,
                                        )
                                        .is_some()
                                    });
                            for feature in inflections
                                .into_iter()
                                .filter(|inflection| {
                                    dependent.features.iter().all(|known| {
                                        (number_is_productive && known.name.as_str() == "Number")
                                            || inflection
                                                .features
                                                .iter()
                                                .find(|listed| listed.name == known.name)
                                                .is_none_or(|listed| listed.covers(known))
                                    })
                                })
                                .flat_map(|inflection| inflection.features.iter())
                                .filter(|feature| &feature.name == name)
                            {
                                if !candidates.contains(feature) {
                                    candidates.push(feature.clone());
                                }
                            }
                        }
                        if candidates.len() > 1 {
                            for det_feat in analysis
                                .words
                                .iter()
                                .filter(|child| {
                                    child.head == Some(dependent_at)
                                        && child.relation.relation == UniversalRelation::Det
                                })
                                .filter_map(|child| {
                                    child.features.iter().find(|feature| &feature.name == name)
                                })
                            {
                                let narrowed: Vec<_> = candidates
                                    .iter()
                                    .filter_map(|candidate| candidate.intersection(det_feat))
                                    .collect();
                                if !narrowed.is_empty() {
                                    candidates = narrowed;
                                }
                            }
                        }
                        if let Some(copula) = analysis.words.iter().find(|candidate| {
                            candidate.head == Some(at)
                                && candidate.relation.relation == UniversalRelation::Cop
                        }) {
                            let explicit_copula_feature = copula
                                .features
                                .iter()
                                .find(|feature| &feature.name == name)
                                .cloned();
                            let surface_copula_feature =
                                if trust_surface_evidence && candidates.len() != 1 {
                                    copula.lemma.as_ref().and_then(|copula_lemma| {
                                        self.catalog
                                            .lexicon
                                            .iter()
                                            .find(|entry| {
                                                entry.language == *language
                                                    && &entry.headword == copula_lemma
                                            })
                                            .and_then(|copula_lexeme| {
                                                surface_features(copula_lexeme, &copula.form)
                                                    .into_iter()
                                                    .find(|feature| &feature.name == name)
                                            })
                                    })
                                } else {
                                    None
                                };
                            let copula_feature =
                                explicit_copula_feature.clone().or(surface_copula_feature);
                            if let Some(copula_feature) = copula_feature {
                                if candidates.is_empty() {
                                    candidates.push(copula_feature);
                                } else {
                                    let narrowed: Vec<_> = candidates
                                        .iter()
                                        .filter_map(|candidate| {
                                            candidate.intersection(&copula_feature)
                                        })
                                        .collect();
                                    if narrowed.is_empty() {
                                        if explicit_copula_feature.is_some() {
                                            return Err(LanguageError::new(format!(
                                                "the copula's {:?} conflicts with its subject's readings",
                                                name.as_str()
                                            )));
                                        }
                                    } else {
                                        candidates = narrowed;
                                    }
                                }
                            }
                        }
                        if candidates.len() != 1 {
                            let mut effective_known: Vec<uast_core::Feature> = features.clone();
                            for agreed in &agreement {
                                if !effective_known.iter().any(|k| k.name == agreed.name) {
                                    effective_known.push(agreed.clone());
                                }
                            }
                            for dep_feat in &dependent.features {
                                if profile.agreement.marked.contains(&dep_feat.name)
                                    && dep_feat.name != *name
                                    && !effective_known.iter().any(|k| k.name == dep_feat.name)
                                {
                                    effective_known.push(dep_feat.clone());
                                }
                            }
                            if let Some(dep_lemma) = dependent.lemma.as_deref()
                                && let Some(dep_lex) = crate::translate::lexicon_entry_for_word(
                                    &self.catalog.lexicon,
                                    language,
                                    dep_lemma,
                                    Some(dependent.upos),
                                    dependent.concept.as_ref(),
                                )
                            {
                                for other_name in &profile.agreement.marked {
                                    if other_name == name
                                        || effective_known.iter().any(|k| k.name == *other_name)
                                    {
                                        continue;
                                    }
                                    let mut lex_vals: Vec<uast_core::Feature> = Vec::new();
                                    for f in dep_lex
                                        .inflections
                                        .iter()
                                        .flat_map(|i| i.features.iter())
                                        .filter(|f| f.name == *other_name)
                                    {
                                        if !lex_vals.contains(f) {
                                            lex_vals.push(f.clone());
                                        }
                                    }
                                    if let [only] = lex_vals.as_slice() {
                                        effective_known.push(only.clone());
                                    }
                                }
                            }
                            let mut compatible_forms: Vec<_> = lexeme
                                .inflections
                                .iter()
                                .filter(|inflection| {
                                    effective_known.iter().all(|known| {
                                        inflection
                                            .features
                                            .iter()
                                            .find(|listed| listed.name == known.name)
                                            .is_none_or(|listed| listed.covers(known))
                                    }) && !inflection.features.iter().any(|listed| {
                                        (matches!(
                                            listed.name.as_str(),
                                            "Degree" | "Aspect" | "Voice" | "Variant"
                                        ) || (listed.name == FeatureName::VERB_FORM
                                            && !listed.values.contains(&FeatureValue::FIN))
                                            || (listed.name == FeatureName::MOOD
                                                && !listed
                                                    .values
                                                    .iter()
                                                    .any(|v| v.as_str() == "Ind")))
                                            && !effective_known
                                                .iter()
                                                .any(|known| known.name == listed.name)
                                    })
                                })
                                .map(|inflection| inflection.form.clone())
                                .collect();
                            // A lone listed form can still change productively
                            // once the subject's lexicon supplies agreement.
                            for candidate in &candidates {
                                let mut requested = effective_known.clone();
                                requested.push(candidate.clone());
                                if let Some(form) =
                                    select_form(lexeme, lemma, &requested, Some(word.upos), profile)
                                {
                                    compatible_forms.push(form);
                                }
                            }
                            if compatible_forms.first().is_some_and(|first| {
                                compatible_forms.iter().all(|form| form == first)
                            }) {
                                continue;
                            }
                        }
                        match candidates.as_slice() {
                            [feature] => agreement.push(feature.clone()),
                            [] if word.upos == UPos::Adj => {
                                let subject = dependent.lemma.as_deref().unwrap_or(&dependent.form);
                                return Err(LanguageError::new(format!(
                                    "the target lexicon gives no {:?} for subject {subject:?}, needed by word {at}",
                                    name.as_str(),
                                )));
                            }
                            [] => {}
                            _ => {
                                return Err(LanguageError::new(format!(
                                    "the target lexicon gives ambiguous {:?} for subject {lemma:?}, needed by word {at}",
                                    name.as_str()
                                )));
                            }
                        }
                    }
                }
            }
            let is_verbal = matches!(word.upos, UPos::Verb | UPos::Aux);
            let person_is_exact = features
                .iter()
                .any(|own| own.name == FeatureName::PERSON && own.values.len() == 1);
            if is_verbal
                && !person_is_exact
                && !agreement.iter().any(|own| own.name == FeatureName::PERSON)
                && lexeme
                    .inflections
                    .iter()
                    .any(|infl| infl.features.iter().any(|f| f.name == FeatureName::PERSON))
                && let Some(subj) = analysis.words.iter().find(|dep| {
                    dep.head == Some(at) && dep.relation.relation == UniversalRelation::Nsubj
                })
            {
                let subj_person = if matches!(subj.upos, UPos::Noun | UPos::Propn)
                    || (subj.upos == UPos::Pron
                        && subj.features.iter().any(|f| {
                            f.name == FeatureName::PRON_TYPE
                                && f.values.iter().any(|v| v.as_str() == "Rel")
                        })) {
                    Some(uast_core::Feature::new(
                        FeatureName::PERSON,
                        FeatureValue::THIRD,
                    ))
                } else {
                    subj.features
                        .iter()
                        .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                        .cloned()
                };
                if let Some(subj_person) = subj_person {
                    features.retain(|own| own.name != FeatureName::PERSON);
                    agreement.push(subj_person);
                }
            }
            let mut deferred_gender: Vec<uast_core::Feature> = Vec::new();
            for feature in agreement {
                if features.iter().any(|own| own.name == feature.name) {
                    continue;
                }
                if is_verbal && !lexeme.inflections.is_empty() {
                    if feature.name == FeatureName::CASE {
                        continue;
                    }
                    if feature.name == FeatureName::GENDER {
                        deferred_gender.push(feature);
                        continue;
                    }
                    let compatible = lexeme.inflections.iter().any(|infl| {
                        infl.features.iter().any(|f| f.covers(&feature))
                            && features.iter().all(|known| {
                                !lexeme
                                    .inflections
                                    .iter()
                                    .any(|i| i.features.iter().any(|f| f.name == known.name))
                                    || infl.features.iter().any(|listed| listed.covers(known))
                            })
                    });
                    let marks_category_in_tense = lexeme.inflections.iter().any(|infl| {
                        infl.features.iter().any(|f| f.name == feature.name)
                            && features.iter().all(|known| {
                                !lexeme
                                    .inflections
                                    .iter()
                                    .any(|i| i.features.iter().any(|f| f.name == known.name))
                                    || infl.features.iter().any(|listed| listed.covers(known))
                            })
                    });
                    if !compatible && !marks_category_in_tense {
                        continue;
                    }
                }
                features.push(feature);
            }
            for gender in deferred_gender {
                if features.iter().any(|own| own.name == gender.name) {
                    continue;
                }
                let compatible = lexeme.inflections.iter().any(|infl| {
                    infl.features.iter().any(|f| f.covers(&gender))
                        && features
                            .iter()
                            .all(|known| infl.features.iter().any(|listed| listed.covers(known)))
                });
                if compatible {
                    features.push(gender);
                }
            }
            // Hungarian objective/subjective conjugation: transitive verbs select
            // `Definite=Def` (`látja`, `olvassa`) when their direct object is
            // definite (`a házat`, proper noun, possessive) and `Definite=Ind`
            // (`lát`, `olvas`) for indefinite objects (`egy házat`) or no object.
            if language.as_str().split('-').next() == Some("hu")
                && word.upos == UPos::Verb
                && !features.iter().any(|own| own.name == FeatureName::DEFINITE)
                && lexeme
                    .inflections
                    .iter()
                    .any(|inf| inf.features.iter().any(|f| f.name == FeatureName::DEFINITE))
            {
                let obj_is_definite = analysis.words.iter().enumerate().any(|(obj_idx, dep)| {
                    dep.head == Some(at)
                        && dep.relation.relation == UniversalRelation::Obj
                        && (dep.upos == UPos::Propn
                            || dep.features.iter().any(|f| {
                                f.name == FeatureName::DEFINITE
                                    && f.values.iter().any(|v| v.as_str() == "Def")
                            })
                            || analysis.words.iter().any(|det| {
                                det.head == Some(obj_idx)
                                    && det.relation.relation == UniversalRelation::Det
                                    && (det.concept.as_ref()
                                        == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                                        || det.features.iter().any(|f| {
                                            (f.name == FeatureName::DEFINITE
                                                && f.values.iter().any(|v| v.as_str() == "Def"))
                                                || f.name == FeatureName::POSS
                                        }))
                            }))
                });
                let def_feat: uast_core::Feature = if obj_is_definite {
                    "Definite=Def".parse().expect("Definite=Def")
                } else {
                    "Definite=Ind".parse().expect("Definite=Ind")
                };
                features.push(def_feat);
            }
            // Inherent lexical features of an agreeing dependent (such as a
            // target noun's grammatical gender, which a source language like
            // English does not carry) also govern predicate agreement: *The
            // house is white* into French/Spanish needs `maison`/`casa`'s
            // feminine gender on `grande`/`blanca`. Only features invariant
            // across the dependent's paradigm are copied, so unmarked number or
            // case is never guessed.
            for dependent in analysis.dependents(at) {
                let dep = &analysis.words[dependent];
                if !profile
                    .agreement
                    .from_dependent
                    .iter()
                    .any(|(relation, upos)| {
                        *relation == dep.relation.relation && *upos == word.upos
                    })
                {
                    continue;
                }
                let Some(dep_lemma) = &dep.lemma else {
                    continue;
                };
                let Some(dep_lexeme) = lexicon_entry_for_word(
                    &self.catalog.lexicon,
                    language,
                    dep_lemma,
                    Some(dep.upos),
                    dep.concept.as_ref(),
                ) else {
                    continue;
                };
                for name in &profile.agreement.marked {
                    if features.iter().any(|own| &own.name == name)
                        || dep.features.iter().any(|own| &own.name == name)
                    {
                        continue;
                    }
                    let mut values = dep_lexeme.inflections.iter().filter_map(|inflection| {
                        inflection
                            .features
                            .iter()
                            .find(|feature| &feature.name == name)
                    });
                    if let Some(first) = values.next()
                        && !dep_lexeme.inflections.is_empty()
                        && dep_lexeme.inflections.iter().all(|inflection| {
                            inflection.features.iter().any(|feature| feature == first)
                        })
                    {
                        let verb_accepts = !is_verbal
                            || lexeme.inflections.is_empty()
                            || (first.name != FeatureName::CASE
                                && lexeme.inflections.iter().any(|infl| {
                                    infl.features.iter().any(|f| f.covers(first))
                                        && features.iter().all(|known| {
                                            !lexeme.inflections.iter().any(|i| {
                                                i.features.iter().any(|f| f.name == known.name)
                                            }) || infl
                                                .features
                                                .iter()
                                                .any(|listed| listed.covers(known))
                                        })
                                }));
                        if verb_accepts {
                            features.push(first.clone());
                        }
                    }
                }
            }
            // A copula's or modal/tense auxiliary's subject is not its
            // dependent. In a UD clause, both the subject and the `cop`/`aux`
            // hang from the predicate (`dogs -> white (nsubj)` and
            // `are -> white (cop)`, or `Человек -> читать (nsubj)` and
            // `может -> читать (aux)`), so agreement reaches the subject
            // through `word.head`.
            if word.upos == UPos::Aux
                && matches!(
                    word.relation.relation,
                    UniversalRelation::Cop | UniversalRelation::Aux
                )
                && let Some(predicate) = word.head
            {
                let subject = analysis.dependents(predicate).find(|&dependent| {
                    analysis.words[dependent].relation.relation == UniversalRelation::Nsubj
                });
                if let Some(subject) = subject {
                    if profile
                        .agreement
                        .marked
                        .iter()
                        .any(|name| name.as_str() == "Number")
                    {
                        let mut subject_numbers = subject_number_candidates(
                            analysis,
                            subject,
                            &self.catalog.lexicon,
                            language,
                            profile,
                            trust_surface_evidence,
                        )?;
                        let number_index = features
                            .iter()
                            .position(|feature| feature.name.as_str() == "Number");
                        if let Some(index) = number_index {
                            let requested = features[index].clone();
                            if subject_numbers.is_empty() {
                                subject_numbers = single_value_features(&requested);
                            } else {
                                subject_numbers = subject_numbers
                                    .iter()
                                    .filter_map(|candidate| candidate.intersection(&requested))
                                    .collect();
                                if subject_numbers.is_empty() {
                                    return Err(LanguageError::new(
                                        "the copula's Number conflicts with its subject's readings",
                                    ));
                                }
                            }
                        } else if trust_surface_evidence
                            && subject_numbers.len() != 1
                            && let Some(surface_number) = surface_features(lexeme, &word.form)
                                .into_iter()
                                .find(|feature| feature.name.as_str() == "Number")
                        {
                            if subject_numbers.is_empty() {
                                subject_numbers.push(surface_number);
                            } else {
                                let narrowed: Vec<_> = subject_numbers
                                    .iter()
                                    .filter_map(|candidate| candidate.intersection(&surface_number))
                                    .collect();
                                if !narrowed.is_empty() {
                                    subject_numbers = narrowed;
                                }
                            }
                        }

                        if subject_numbers.len() == 1
                            && lexeme.inflections.iter().any(|inflection| {
                                inflection.features.iter().any(|feature| {
                                    feature.name == subject_numbers[0].name
                                        && feature.covers(&subject_numbers[0])
                                })
                            })
                        {
                            if let Some(index) = number_index {
                                features[index] = subject_numbers.remove(0);
                            } else {
                                features.push(subject_numbers.remove(0));
                            }
                        }
                    }

                    // Gender agreement on gendered copulas/auxiliaries (such as
                    // Russian past `был`/`была`/`было`, `мог`/`могла`/`могло`):
                    // apply only when the lexeme has an inflection matching ALL
                    // current features plus the subject's gender (so plural
                    // `были`/`могли` and present `может` are never blocked).
                    if profile.agreement.marked.contains(&FeatureName::GENDER)
                        && !features.iter().any(|f| f.name == FeatureName::GENDER)
                        && let Some(subj_gender) = subject_gender_feature(
                            analysis,
                            subject,
                            &self.catalog.lexicon,
                            language,
                        )
                    {
                        let compatible = lexeme.inflections.iter().any(|infl| {
                            infl.features.iter().any(|f| f.covers(&subj_gender))
                                && features.iter().all(|known| {
                                    infl.features.iter().any(|listed| listed.covers(known))
                                })
                        });
                        if compatible {
                            features.push(subj_gender);
                        }
                    }

                    // Person agreement on person-inflecting copulas/auxiliaries
                    // (such as `может`/`могут`/`могу`, `kann`/`können`,
                    // `puede`/`pueden`, `peut`/`peuvent`), guarded so
                    // person-less past forms (`был`/`мог`) stay unaffected.
                    let aux_person_is_exact = features
                        .iter()
                        .any(|f| f.name == FeatureName::PERSON && f.values.len() == 1);
                    if profile.inflects.contains(&FeatureName::PERSON) && !aux_person_is_exact {
                        let subj_word = &analysis.words[subject];
                        let subj_person = subj_word
                            .features
                            .iter()
                            .find(|f| f.name == FeatureName::PERSON && f.values.len() == 1)
                            .cloned()
                            .or_else(|| {
                                matches!(subj_word.upos, UPos::Noun | UPos::Propn).then(|| {
                                    uast_core::Feature::new(
                                        FeatureName::PERSON,
                                        FeatureValue::THIRD,
                                    )
                                })
                            });
                        if let Some(subj_person) = subj_person {
                            let mut narrowed = features.clone();
                            narrowed.retain(|f| f.name != FeatureName::PERSON);
                            let compatible = lexeme.inflections.iter().any(|infl| {
                                infl.features.iter().any(|f| f.covers(&subj_person))
                                    && narrowed.iter().all(|known| {
                                        infl.features.iter().any(|listed| listed.covers(known))
                                    })
                            });
                            if compatible {
                                features.retain(|f| f.name != FeatureName::PERSON);
                                features.push(subj_person);
                            }
                        }
                    }
                }
            }

            // Dependent negative polarity agreement:
            // - Uralic (`fi`, `et`, `se`) connegative verb/copula under `ei`/`ii`
            // - Celtic (`ga` lenited verb `fheiceann` under `ní`, `gd` `eil`/`fhaic`
            //   under `chan`, `br` negative copula `n'eo`/`n'oa` under `ket`)
            //   whenever the lexeme lists a matching `Polarity=Neg` form alongside
            //   its separate negator.
            if matches!(
                language.as_str().split('-').next(),
                Some(
                    "fi" | "et"
                        | "krl"
                        | "vep"
                        | "liv"
                        | "izh"
                        | "vot"
                        | "olo"
                        | "lud"
                        | "yrk"
                        | "evn"
                        | "nio"
                        | "eve"
                        | "se"
                        | "smn"
                        | "sma"
                        | "smj"
                        | "sms"
                        | "ga"
                        | "gd"
                        | "gv"
                        | "br"
                )
            ) && is_verbal
                && !features.iter().any(|own| own.name == FeatureName::POLARITY)
            {
                let clause_head = if word.relation.relation == UniversalRelation::Cop {
                    word.head.unwrap_or(at)
                } else {
                    at
                };
                let clause_has_neg = analysis.words.iter().any(|dep| {
                    dep.head == Some(clause_head)
                        && dep.relation.relation == UniversalRelation::Advmod
                        && dep.features.iter().any(|f| {
                            f.name == FeatureName::POLARITY
                                && f.values.iter().any(|v| v.as_str() == "Neg")
                        })
                });
                let neg_feat =
                    uast_core::Feature::new(FeatureName::POLARITY, uast_core::FeatureValue::NEG);
                let is_finnic = matches!(
                    language.as_str().split('-').next(),
                    Some("fi" | "et" | "krl" | "vep" | "liv" | "izh" | "vot" | "olo")
                );
                let is_uralic_connegative = is_finnic
                    || matches!(
                        language.as_str().split('-').next(),
                        Some("se" | "smn" | "sma" | "smj" | "sms")
                    );
                let lexeme_has_neg_for_tense = is_uralic_connegative
                    || lexeme.inflections.iter().any(|inf| {
                        inf.features.contains(&neg_feat)
                            && features
                                .iter()
                                .find(|f| f.name == FeatureName::TENSE)
                                .is_none_or(|t| inf.features.iter().any(|f| f.covers(t)))
                    });
                if clause_has_neg && lexeme_has_neg_for_tense {
                    if is_uralic_connegative {
                        let is_finnish_past = language.as_str().split('-').next() == Some("fi")
                            && features.iter().any(|f| {
                                f.name == FeatureName::TENSE
                                    && f.values.iter().any(|v| v.as_str() == "Past")
                            });
                        features.retain(|f| {
                            f.name != FeatureName::PERSON
                                && (is_finnish_past || f.name != FeatureName::NUMBER)
                        });
                        own_features.retain(|f| {
                            f.name != FeatureName::PERSON
                                && (is_finnish_past || f.name != FeatureName::NUMBER)
                        });
                    }
                    features.push(neg_feat.clone());
                    own_features.push(neg_feat);
                }
            }

            // Predicate `Xcomp` adjectives (e.g. Russian `Дом стал большим.`,
            // `Книга стала большой.`, French `La maison devient grande.`,
            // Spanish `La casa se hace grande.`) agree in Gender and Number
            // with their governing verb's subject.
            if word.upos == UPos::Adj
                && word.relation.relation == UniversalRelation::Xcomp
                && let Some(verb) = word.head
                && let Some(subject) = analysis.dependents(verb).find(|&dependent| {
                    analysis.words[dependent].relation.relation == UniversalRelation::Nsubj
                })
            {
                if profile.agreement.marked.contains(&FeatureName::NUMBER)
                    && !features.iter().any(|f| f.name == FeatureName::NUMBER)
                {
                    let subject_numbers = subject_number_candidates(
                        analysis,
                        subject,
                        &self.catalog.lexicon,
                        language,
                        profile,
                        trust_surface_evidence,
                    )?;
                    if subject_numbers.len() == 1 {
                        features.push(subject_numbers[0].clone());
                    }
                }
                if profile.agreement.marked.contains(&FeatureName::GENDER)
                    && !features.iter().any(|f| f.name == FeatureName::GENDER)
                    && let Some(subj_gender) =
                        subject_gender_feature(analysis, subject, &self.catalog.lexicon, language)
                {
                    features.push(subj_gender);
                }
            }
        }
        if finite
            && word.upos == UPos::Aux
            && word.relation.relation == UniversalRelation::Cop
            && profile
                .agreement
                .marked
                .iter()
                .any(|name| name.as_str() == "Number")
            && !features
                .iter()
                .any(|feature| feature.name.as_str() == "Number" && feature.values.len() == 1)
            && copula_number_changes_form(lexeme, lemma, &features, word.upos, profile)
        {
            return Err(LanguageError::new(format!(
                "the target language cannot determine the number of copula {lemma:?}"
            )));
        }

        // Invariant predicative short-form adjectives (e.g. Dutch predicative
        // `groot` in `Het huis is groot.` / `De hond is groot.`) carry
        // `Variant=Short` without gender/number inflection. Agreeing short
        // adjectives (e.g. Russian `велик`/`велика`) still mark `Gender` and
        // `Number` on their `Variant=Short` inflections and keep agreement.
        let uses_short_predicative_adj = word.upos == UPos::Adj
            && word.relation.relation != UniversalRelation::Amod
            && lexeme.inflections.iter().any(|infl| {
                let is_short = infl.features.iter().any(|f| {
                    f.name.as_str() == "Variant" && f.values.iter().any(|v| v.as_str() == "Short")
                });
                let is_invariant = !infl
                    .features
                    .iter()
                    .any(|f| f.name == FeatureName::GENDER || f.name == FeatureName::NUMBER);
                is_short && is_invariant
            });
        if uses_short_predicative_adj {
            features.retain(|f| {
                f.name != FeatureName::GENDER
                    && f.name != FeatureName::NUMBER
                    && f.name != FeatureName::CASE
                    && f.name != FeatureName::DEFINITE
            });
            let short_feat: uast_core::Feature = "Variant=Short".parse().expect("Variant=Short");
            if !features.contains(&short_feat) {
                features.push(short_feat);
            }
        } else if language.as_str().split('-').next() == Some("de")
            && word.upos == UPos::Adj
            && word.relation.relation != UniversalRelation::Amod
            && !features
                .iter()
                .any(|f| f.has(&FeatureName::DEGREE, &FeatureValue::SUP))
        {
            // German predicative adjectives (`Alle Häuser sind groß.`, `Die
            // Hunde sind schnell.`) are invariant and must not take plural
            // attributive `-e` inflection from a plural subject or source
            // predicative adjective (`grandes`, `большие`).
            features.retain(|f| {
                f.name != FeatureName::GENDER
                    && f.name != FeatureName::NUMBER
                    && f.name != FeatureName::CASE
                    && f.name != FeatureName::DEFINITE
            });
        }

        // A feature the language assigns by agreement, which neither the word
        // nor its head nor a dependent supplies, is the lexicon's fact about the
        // word: Spanish's *casa* is feminine whether or not the analysis said
        // so, and a determiner that agrees with it needs the gender its entry
        // records. It is asked last, so every value the tree gave -- from the
        // head, or from a dependent a predicate agrees with -- is kept.
        if finite && !uses_short_predicative_adj {
            for name in &profile.agreement.marked {
                if features.iter().any(|own| &own.name == name) {
                    continue;
                }
                let compatible_infls: Vec<_> = lexeme
                    .inflections
                    .iter()
                    .filter(|inflection| {
                        features.iter().all(|known| {
                            let lexeme_marks = lexeme
                                .inflections
                                .iter()
                                .any(|i| i.features.iter().any(|f| f.name == known.name));
                            !lexeme_marks
                                || inflection
                                    .features
                                    .iter()
                                    .any(|listed| listed.covers(known))
                        }) && !inflection.features.iter().any(|listed| {
                            matches!(listed.name.as_str(), "Degree" | "Aspect" | "Voice")
                                && !features.iter().any(|known| known.name == listed.name)
                        })
                    })
                    .collect();
                if *name == FeatureName::GENDER {
                    // Only treat `Gender` as inherent when all compatible
                    // inflections agree on a single gender value (e.g. a noun's
                    // lexical gender `casa` = Fem). Never guess masculine for a
                    // gendered past verb/modal/copula/adjective (`мог`/`могла`,
                    // `видел`/`видела`, `был`/`была`) whose subject (`я`) does
                    // not identify a gender.
                    let mut genders: Vec<&uast_core::Feature> = Vec::new();
                    for infl in &compatible_infls {
                        if let Some(g) = infl.features.iter().find(|f| &f.name == name)
                            && !genders.contains(&g)
                        {
                            genders.push(g);
                        }
                    }
                    if genders.len() == 1 {
                        features.push(genders[0].clone());
                    } else if genders.len() > 1
                        && matches!(word.upos, UPos::Verb | UPos::Aux | UPos::Adj)
                    {
                        let distinct_forms: std::collections::BTreeSet<&str> = compatible_infls
                            .iter()
                            .filter(|infl| infl.features.iter().any(|f| &f.name == name))
                            .map(|infl| infl.form.as_str())
                            .collect();
                        if distinct_forms.len() > 1 {
                            return Err(LanguageError::new(format!(
                                "the target language cannot determine the Gender of {lemma:?} without subject gender evidence"
                            )));
                        }
                    }
                } else if let Some(feature) = compatible_infls
                    .iter()
                    .flat_map(|inflection| inflection.features.iter())
                    .find(|feature| &feature.name == name)
                {
                    features.push(feature.clone());
                }
            }
        }

        // Turkish differential object marking: an unmarked indefinite `Obj`
        // (`Definite=Ind`) is spelled with the bare nominative form (`kitap`),
        // whereas a definite object (`Definite=Def`) takes overt accusative
        // (`kitabı`).
        if language.as_str().split('-').next() == Some("tr")
            && word.upos == UPos::Noun
            && word.relation.relation == UniversalRelation::Obj
            && features.iter().any(|f| {
                f.name == FeatureName::DEFINITE && f.values.iter().any(|v| v.as_str() == "Ind")
            })
        {
            features.retain(|f| f.name != FeatureName::DEFINITE && f.name != FeatureName::CASE);
            features.push("Case=Nom".parse().expect("Case=Nom"));
        }

        // Case is the relation's, not the word's: English writes *I* as a
        // subject and *me* as an object, and a language that marks case on a
        // word's paradigm gets one only if the word has the paradigm for it.
        // Polish additionally shifts direct objects (`Obj`) of negated verbs
        // into the genitive (`Pies nie widzi domu.`).
        if !features
            .iter()
            .any(|feature| feature.name == FeatureName::CASE)
            && !features.iter().any(|feature| {
                feature.name.as_str() == "Variant"
                    && feature.values.iter().any(|v| v.as_str() == "Short")
            })
            && lexeme.inflections.iter().any(|inflection| {
                inflection
                    .features
                    .iter()
                    .any(|feature| feature.name == FeatureName::CASE)
            })
        {
            let lang_base = language.as_str().split('-').next();
            let head_is_negated = word.head.is_some_and(|head| {
                analysis.words[head].features.iter().any(|f| {
                    f.name == FeatureName::POLARITY && f.values.iter().any(|v| v.as_str() == "Neg")
                }) || analysis.dependents(head).any(|dep| {
                    analysis.words[dep].features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    })
                })
            });
            let is_gen_negated_obj = matches!(lang_base, Some("pl" | "lt"))
                && word.relation.relation == UniversalRelation::Obj
                && head_is_negated;
            let is_par_negated_obj = lang_base == Some("fi")
                && word.relation.relation == UniversalRelation::Obj
                && head_is_negated;
            let is_georgian_past_verb = lang_base == Some("ka")
                && word.head.is_some_and(|head| {
                    analysis.words[head].upos == UPos::Verb
                        && analysis.words[head].features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        })
                });
            let is_ergative_verb = (matches!(lang_base, Some("eu" | "bo"))
                && word
                    .head
                    .is_some_and(|head| analysis.words[head].upos == UPos::Verb))
                || (lang_base == Some("kl")
                    && word.head.is_some_and(|head| {
                        analysis.words[head].upos == UPos::Verb
                            && analysis.words.iter().any(|dep| {
                                dep.head == Some(head)
                                    && dep.relation.relation == UniversalRelation::Obj
                            })
                    }));
            if is_gen_negated_obj {
                features.push("Case=Gen".parse().expect("Case=Gen"));
            } else if is_par_negated_obj {
                features.push("Case=Par".parse().expect("Case=Par"));
            } else if (is_ergative_verb || is_georgian_past_verb)
                && word.relation.relation == UniversalRelation::Nsubj
            {
                features.push("Case=Erg".parse().expect("Case=Erg"));
            } else if is_georgian_past_verb && word.relation.relation == UniversalRelation::Obj {
                features.push("Case=Nom".parse().expect("Case=Nom"));
            } else if let Some((_, case)) = profile
                .case
                .iter()
                .find(|(relation, _)| *relation == word.relation.relation)
            {
                features.push(case.clone());
            }
        }

        if !profile.inflects.contains(&FeatureName::ASPECT) && !lexeme_marks_aspect {
            features.retain(|f| f.name != FeatureName::ASPECT);
        }

        // Russian numeral-governed genitive on counted nouns in Nominative or
        // Accusative position:
        // - Paucal `2`/`3`/`4` (`два`/`две`/`три`/`четыре`) govern `Case=Gen,
        //   Number=Sing` (`два дома`, `две книги`); animate accusative objects
        //   require genitive numerals (`двух детей`) and refuse rather than
        //   emitting ungrammatical `*два ребёнка`.
        // - `5`+ (`пять`) govern `Case=Gen, Number=Plur` (`пять домов`, `пять книг`).
        if language.as_str().split('-').next() == Some("ru")
            && word.upos == UPos::Noun
            && let Some(num_dep) = analysis.dependents(at).find(|&dep| {
                analysis.words[dep].relation.relation == UniversalRelation::Nummod
                    && analysis.words[dep].concept.as_ref().is_some_and(|c| {
                        matches!(
                            c.as_str(),
                            "uast:two" | "uast:three" | "uast:four" | "uast:five"
                        )
                    })
            })
        {
            let num_concept = analysis.words[num_dep]
                .concept
                .as_ref()
                .map(|c| c.as_str())
                .unwrap_or("");
            let is_paucal = matches!(num_concept, "uast:two" | "uast:three" | "uast:four");
            let current_case = features
                .iter()
                .find(|f| f.name == FeatureName::CASE)
                .map(|f| f.to_string());
            let is_nom = current_case.as_deref() == Some("Case=Nom");
            let is_acc = current_case.as_deref() == Some("Case=Acc");
            let mut role_node = at;
            let mut steps = 0;
            while steps < analysis.words.len()
                && analysis.words[role_node].relation.relation == UniversalRelation::Conj
                && let Some(h) = analysis.words[role_node].head
                && h < analysis.words.len()
                && matches!(
                    analysis.words[h].upos,
                    UPos::Noun | UPos::Propn | UPos::Pron
                )
            {
                role_node = h;
                steps += 1;
            }
            let is_gen_roundtrip = current_case.as_deref() == Some("Case=Gen")
                && matches!(
                    analysis.words[role_node].relation.relation,
                    UniversalRelation::Nsubj | UniversalRelation::Obj
                );
            let is_animate = lexeme.inflections.iter().any(|inf| {
                inf.features.iter().any(|f| {
                    f.name == FeatureName::ANIMACY && f.values.iter().any(|v| v.as_str() == "Anim")
                })
            });
            let governed_by_ru_gen_verb = analysis.words[role_node].relation.relation
                == UniversalRelation::Obj
                && analysis.words[role_node].head.is_some_and(|v_idx| {
                    let v = &analysis.words[v_idx];
                    let v_neg = v.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|val| val.as_str() == "Neg")
                    }) || analysis.words.iter().any(|dep| {
                        dep.head == Some(v_idx)
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|val| val.as_str() == "Neg")
                            })
                    });
                    v.upos == UPos::Verb
                        && (crate::governs_genitive_object(
                            "ru",
                            v.concept.as_ref(),
                            v.lemma.as_deref(),
                        ) || (v_neg
                            && v.lemma.as_deref() != Some("иметь")
                            && !v.features.iter().any(|f| {
                                f.name == FeatureName::VERB_FORM
                                    && f.values.iter().any(|val| val.as_str() == "Inf")
                            })
                            && v.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist"))))
                });
            let governed_by_ru_have_aff = analysis.words[role_node].relation.relation
                == UniversalRelation::Obj
                && analysis.words[role_node].head.is_some_and(|h| {
                    let v = &analysis.words[h];
                    let v_neg = v.features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|val| val.as_str() == "Neg")
                    }) || analysis.words.iter().any(|dep| {
                        dep.head == Some(h)
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|val| val.as_str() == "Neg")
                            })
                    });
                    v.upos == UPos::Verb
                        && ((!v_neg
                            && v.lemma.as_deref() != Some("иметь")
                            && !v.features.iter().any(|f| {
                                f.name == FeatureName::VERB_FORM
                                    && f.values.iter().any(|val| val.as_str() == "Inf")
                            })
                            && v.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist")))
                            || v.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                            || matches!(v.lemma.as_deref(), Some("нравиться" | "нужен")))
                });
            let num_is_gen_obj = analysis.words[role_node].relation.relation
                == UniversalRelation::Obj
                && (governed_by_ru_gen_verb
                    || analysis.words[num_dep].features.iter().any(|f| {
                        f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Gen")
                    }));
            let is_animate_paucal_obj = is_paucal
                && is_animate
                && !governed_by_ru_have_aff
                && (is_acc
                    || (is_gen_roundtrip && word.relation.relation == UniversalRelation::Obj));
            if is_nom || is_acc || is_gen_roundtrip {
                features.retain(|f| {
                    f.name != FeatureName::CASE
                        && f.name != FeatureName::NUMBER
                        && f.name != FeatureName::ANIMACY
                });
                features.push("Case=Gen".parse().expect("Case=Gen"));
                features.push(
                    if is_paucal && !is_animate_paucal_obj && !num_is_gen_obj {
                        "Number=Sing"
                    } else {
                        "Number=Plur"
                    }
                    .parse()
                    .expect("Number"),
                );
            }
        }
        // Attributive adjectives and superlative modifiers (`самый`) modifying
        // a Russian numeral-counted noun in Nominative/Accusative position
        // (`два больших дома`, `два самых больших дома`, `пять больших домов`)
        // take genitive plural rather than the noun's surface singular or
        // clause-level accusative.
        let ru_counted_noun_head = if language.as_str().split('-').next() == Some("ru") {
            if word.upos == UPos::Adj && word.relation.relation == UniversalRelation::Amod {
                word.head
            } else if word.relation.relation == UniversalRelation::Advmod
                && word.features.iter().any(|f| {
                    f.name == FeatureName::DEGREE && f.values.iter().any(|v| v.as_str() == "Sup")
                })
                && let Some(adj_idx) = word.head
                && analysis.words[adj_idx].upos == UPos::Adj
                && analysis.words[adj_idx].relation.relation == UniversalRelation::Amod
            {
                analysis.words[adj_idx].head
            } else {
                None
            }
        } else {
            None
        };
        if let Some(head_idx) = ru_counted_noun_head
            && matches!(
                analysis.words[head_idx].relation.relation,
                UniversalRelation::Nsubj | UniversalRelation::Obj
            )
            && !analysis.words[head_idx].features.iter().any(|f| {
                f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Dat")
            })
            && analysis.dependents(head_idx).any(|dep| {
                analysis.words[dep].relation.relation == UniversalRelation::Nummod
                    && analysis.words[dep].concept.as_ref().is_some_and(|c| {
                        matches!(
                            c.as_str(),
                            "uast:two" | "uast:three" | "uast:four" | "uast:five"
                        )
                    })
            })
        {
            features.retain(|f| {
                f.name != FeatureName::CASE
                    && f.name != FeatureName::NUMBER
                    && f.name != FeatureName::GENDER
                    && f.name != FeatureName::ANIMACY
            });
            features.push("Case=Gen".parse().expect("Case=Gen"));
            features.push("Number=Plur".parse().expect("Number=Plur"));
        }

        // Attributive adjective definiteness (e.g. Dutch `de grote hond` /
        // `het grote huis` vs. indefinite neuter `groot huis`): when an
        // attributive `Amod` adjective's paradigm distinguishes `Definite=Def`
        // vs. `Definite=Ind`, supply definiteness from the modified noun phrase.
        if word.upos == UPos::Adj
            && word.relation.relation == UniversalRelation::Amod
            && !features.iter().any(|f| f.name == FeatureName::DEFINITE)
            && lexeme.inflections.iter().any(|infl| {
                infl.features
                    .iter()
                    .any(|f| f.name == FeatureName::DEFINITE)
            })
        {
            let head_is_definite = word.head.is_some_and(|head_idx| {
                let head = &analysis.words[head_idx];
                head.features.iter().any(|f| {
                    f.name == FeatureName::DEFINITE && f.values.iter().any(|v| v.as_str() == "Def")
                }) || analysis.dependents(head_idx).any(|dep| {
                    let d = &analysis.words[dep];
                    d.relation.relation == UniversalRelation::Det
                        && (d.concept.as_ref() == Some(&uast_core::ConceptId::DEFINITE_ARTICLE)
                            || d.features.iter().any(|f| {
                                f.name == FeatureName::DEFINITE
                                    && f.values.iter().any(|v| v.as_str() == "Def")
                            }))
                })
            });
            let def_feat: uast_core::Feature = if head_is_definite {
                "Definite=Def".parse().expect("Definite=Def")
            } else {
                "Definite=Ind".parse().expect("Definite=Ind")
            };
            features.push(def_feat);
        }

        // Prefer a recorded, compatible unmarked agreement form over a
        // productive suffix. Explicit word features still require full proof.
        //
        // What this may *not* do is answer with a form that states something the
        // tree never said. Agreement adds a feature the word's own paradigm may
        // have no form for -- an English verb whose subject is plural, where the
        // lexicon lists one form -- and a form that also names a category the
        // tree left open is not that word written differently, it is a
        // different statement: `sit` became `sat` here, because `sat` carries a
        // tense nobody asked for and `sit` carries none.
        if features != own_features
            && lexeme.form(&features).is_none()
            && own_features
                .iter()
                .all(|own| features.iter().any(|wanted| wanted.covers(own)))
            && let Some(inflection) = lexeme
                .inflections
                .iter()
                .filter(|inflection| {
                    own_features.iter().all(|wanted| {
                        inflection
                            .features
                            .iter()
                            .any(|listed| listed.covers(wanted))
                    }) && features.iter().all(|wanted| {
                        inflection
                            .features
                            .iter()
                            .find(|listed| listed.name == wanted.name)
                            .map_or_else(
                                || profile.agreement.marked.contains(&wanted.name),
                                |listed| listed.covers(wanted),
                            )
                    })
                })
                // A form may add a category only where the tree already said
                // which value it wants, or where the value is the unmarked one
                // the language writes when nothing is asked.
                .filter(|inflection| {
                    inflection.features.iter().all(|listed| {
                        own_features.iter().any(|own| own.name == listed.name)
                            || profile.agreement.marked.contains(&listed.name)
                    })
                })
                .min_by_key(|inflection| inflection.features.len())
        {
            return Ok(inflection.form.clone());
        }
        // A suffix rule may write only what the word itself asked for, plus an
        // agreement feature this paradigm actually lists a form for. Agreement
        // adds features the tree gave a *different* word -- a subject's number
        // on its verb, a subject's gender on its copula -- and the rules are
        // language-wide: English's noun plural rule answers `Number=Plur`
        // alone, so letting it see copied agreement wrote `be` as *bes* for
        // *were*. A feature some listed inflection carries is one this word can
        // say and a rule may combine with the rest; one no inflection carries is
        // not this word's to invent.
        // A paradigm with forms of its own may only have them written with the
        // features it actually lists: `be` lists `are` with a number *and* a
        // present tense, so a past request matches no form, and English's noun
        // plural rule must not answer it with *bes*. A paradigm with no forms at
        // all has nothing to check against -- German's `rot` is written by rule
        // and the rule supplies only the number -- so there the rule is asked
        // for the part it writes.
        // The question is asked of the whole request, not one feature at a time.
        // Asking per feature lets `Number` pass on the strength of `are` while
        // the `Tense=Past` beside it has no form at all, and the two together
        // then reach the noun plural rule as `bes`.
        let spellable: Vec<uast_core::Feature> = if lexeme.inflections.is_empty() {
            // No forms to check against: the rules are all this word has.
            features.clone()
        } else if lexeme.inflections.iter().any(|inflection| {
            features
                .iter()
                .all(|wanted| inflection.features.iter().any(|own| own.covers(wanted)))
        }) {
            // A form carries the whole request, so the lexicon answers it and no
            // rule is consulted; this is the ordinary path.
            features.clone()
        } else {
            // No form carries the whole request, so a rule may write what the
            // word itself asked for, plus an agreement feature a rule for this
            // word's *class* can write.
            //
            // Agreement adds features the tree gave a different word: a
            // subject's number on its verb or its copula. Such a feature is the
            // word's when its own class's rules write it -- Spanish's *verde*
            // lists the singular, and the plural beside a plural noun is the
            // adjective plural rule's to write, so `Las casas verdes` stays a
            // plural. It is not the word's otherwise: English's `be` is `Aux`,
            // the plural rule is a noun's, so a copied number writes no form at
            // all and the missing one is reported rather than invented as *bes*.
            // The rules are scoped to the word's class in `select_form` besides.
            features
                .iter()
                .filter(|feature| {
                    own_features.iter().any(|own| own == *feature)
                        // A category a rule for *this word's class* writes is
                        // one the word can say, whatever value its own paradigm
                        // happens to list: Spanish's *verde* lists the singular,
                        // and the plural beside a plural noun is the adjective
                        // plural rule's to write. A category no such rule writes
                        // belongs to another word: English's `be` asked for a
                        // plural has no rule (its class is `Aux`, and the plural
                        // rule is a noun's), so nothing invents *bes*.
                        || uast_core::inflect_as(
                            lemma,
                            std::slice::from_ref(feature),
                            Some(word.upos),
                            &profile.suffixes,
                        )
                        .is_some()
                })
                .cloned()
                .collect()
        };
        if let Some(form) = self.write(lexeme, lemma, &spellable, word.upos, profile)
            && !form_contradicts_features(lexeme, &form, &features)
        {
            return Ok(form);
        }
        // A feature no inflection of this entry expresses, and that is not one
        // the language's grammar of forms covers, is one this word cannot
        // spell: Spanish's `el` records a gender and a number, and a
        // `PronType` the analysis carries in from another language is not a
        // grammatical category it has. The grammar of forms is the profile's:
        // what its agreement marks, what its case assigns, and what it
        // inflects for. An English gerund the lexicon lacks is still required
        // -- `VerbForm` is among those -- so a missing form is reported rather
        // than papered over with the citation form.
        let grammatical = |name: &uast_core::FeatureName| {
            profile.agreement.marked.contains(name)
                || profile
                    .case
                    .iter()
                    .any(|(_, feature)| &feature.name == name)
                || profile.inflects.contains(name)
        };
        // A feature the language inflects for is never dropped as
        // unexpressible: `VerbForm` is one English requires, and a participle
        // the lexicon does not list is a missing form, not a licence to write
        // the past tense instead (*has ran* for *has run*). What may be
        // dropped is a feature the profile says nothing about -- a case this
        // word's paradigm syncretises, or a category another language carried
        // in.
        let scriptable: Vec<uast_core::Feature> = features
            .iter()
            .filter(|wanted| {
                !grammatical(&wanted.name)
                    || profile.inflects.contains(&wanted.name)
                    || lexeme.inflections.iter().any(|inflection| {
                        inflection
                            .features
                            .iter()
                            .any(|own| own.name == wanted.name)
                    })
            })
            .cloned()
            .collect();
        // `run`'s paradigm records a tense and a mood and no `VerbForm`, so an
        // unexpressed *grammatical* feature is a missing form; an entry with no
        // forms at all whose one feature is not grammatical has nothing to
        // express and is written as its headword, which is what the lexicon
        // lists. Asking with no features at all is not a form of the word.
        let unexpressed = scriptable.len() != features.len()
            && (!scriptable.is_empty() || lexeme.inflections.is_empty());
        if unexpressed
            && let Some(form) = self.write(lexeme, lemma, &scriptable, word.upos, profile)
        {
            return Ok(form);
        }
        // A paradigm may syncretise a case: German *Mann* is the same word in
        // the nominative and the accusative, and the case is a request the
        // lexicon may decline rather than a demand. It may decline only where
        // it *does* share the spelling -- one form listed for two cases. Where
        // no form of the word carries the case at all (a dative of a noun the
        // lexicon lists only in the nominative and accusative) the form is
        // missing, and writing the word without its case would say something
        // Russian's «Собака видит дом» does not say.
        //
        // A word whose paradigm marks no case at all is a different thing: an
        // English noun has no case to write, and a case the sentence assigned
        // it by agreement is not the lexicon's to supply.
        let caseless: Vec<uast_core::Feature> = features
            .iter()
            .filter(|feature| feature.name != FeatureName::CASE)
            .cloned()
            .collect();
        let marks_case = lexeme.inflections.iter().any(|inflection| {
            inflection
                .features
                .iter()
                .any(|feature| feature.name == FeatureName::CASE)
        });
        let syncretises = marks_case
            && features
                .iter()
                .find(|feature| feature.name == FeatureName::CASE)
                .is_some_and(|case| {
                    lexeme.inflections.iter().any(|inflection| {
                        inflection.features.iter().any(|listed| listed.covers(case))
                    })
                });
        // German plural nouns obligatorily inflect for dative plural (`-n`:
        // `Hunden`, `Büchern`, `Häusern`), so dropping `Case=Dat` on a German
        // plural noun to fall back to a generic nominative plural rule (`+e`)
        // would write an ungrammatical form (`*mit den Hunde` / `*mit den Buche`).
        let requires_german_dative_plural = word.upos == UPos::Noun
            && language.as_str().split('-').next() == Some("de")
            && features.iter().any(|f| {
                f.name == FeatureName::NUMBER && f.values.iter().any(|v| v.as_str() == "Plur")
            })
            && features.iter().any(|f| {
                f.name == FeatureName::CASE && f.values.iter().any(|v| v.as_str() == "Dat")
            });
        if caseless.len() != features.len()
            && (!marks_case || syncretises)
            && !requires_german_dative_plural
            && let Some(form) = self.write(lexeme, lemma, &caseless, word.upos, profile)
        {
            return Ok(form);
        }
        // A paradigm that cannot express a feature the sentence agreed on is
        // written without it: English *the* carries no number, and a sentence
        // still needs its article. The word's own features are the fallback,
        // never a different word's -- and never the very bundle that failed,
        // which would write the citation form for a form the language has.
        let requires_connegative_polarity = own_features
            .iter()
            .any(|f| f.name == FeatureName::POLARITY && !word.features.contains(f));
        if features.len() != word.features.len()
            && features != word.features
            && !requires_connegative_polarity
            && let Some(form) = self.write(lexeme, lemma, &word.features, word.upos, profile)
            && !form_contradicts_features(lexeme, &form, &features)
        {
            return Ok(form);
        }
        // A form the lexicon does not list is two different things. Where the
        // language inflects a word for the feature -- English verbs carry
        // `VerbForm`, and a gerund the lexicon lacks is a gap in the lexicon --
        // the realizer says so rather than writing a different form of the
        // word. Where it inflects for no such feature at all -- a Japanese noun,
        // which has no plural to spell -- the feature is not this language's to
        // write and the headword is what it lists.
        if features
            .iter()
            .all(|wanted| !profile.inflects.contains(&wanted.name))
        {
            return Ok(lexeme.headword.clone());
        }
        Err(LanguageError::new(format!(
            "no form of {lemma:?} in {language} for {}: the lexicon does not list one and no rule writes it",
            features
                .iter()
                .map(|feature| feature.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }

    /// The lexicon's form for `features`, or the language's own rule for it.
    ///
    /// `upos` is the word's part of speech, which decides which of the
    /// profile's suffix rules may write it: English's noun plural writes a
    /// noun's plural and not a verb's or a copula's, so `be` asked for a past
    /// plural is reported missing rather than written *bes*.
    fn write(
        &self,
        lexeme: &uast_core::Lexeme,
        lemma: &str,
        features: &[uast_core::Feature],
        upos: UPos,
        profile: &LanguageProfile,
    ) -> Option<String> {
        select_form(lexeme, lemma, features, Some(upos), profile)
    }
}

/// Whether every paradigm reading of `form` in `lexeme` explicitly contradicts
/// at least one requested feature in `requested` (for example, returning a
/// `NounClass=Bantu1` verb form when `NounClass=Bantu9` was requested).
fn form_contradicts_features(
    lexeme: &uast_core::Lexeme,
    form: &str,
    requested: &[uast_core::Feature],
) -> bool {
    lexeme.inflections.iter().any(|inf| inf.form == form)
        && lexeme.matching_inflections(form).all(|inf| {
            requested.iter().any(|req| {
                inf.features
                    .iter()
                    .find(|listed| listed.name == req.name)
                    .is_some_and(|listed| !listed.covers(req))
            })
        })
}

fn surface_features(lexeme: &uast_core::Lexeme, form: &str) -> Vec<uast_core::Feature> {
    let readings: Vec<_> = lexeme.matching_inflections(form).collect();
    let Some(first) = readings.first() else {
        return Vec::new();
    };
    first
        .features
        .iter()
        .filter(|feature| {
            feature.values.len() == 1 && {
                readings.iter().all(|reading| {
                    reading
                        .features
                        .iter()
                        .any(|candidate| candidate == *feature)
                })
            }
        })
        .cloned()
        .collect()
}

fn single_value_features(feature: &uast_core::Feature) -> Vec<uast_core::Feature> {
    feature
        .values
        .iter()
        .map(|value| uast_core::Feature {
            name: feature.name.clone(),
            values: vec![value.clone()],
        })
        .collect()
}

fn coordinated_subject_number(
    analysis: &DependencyAnalysis,
    subject_at: usize,
) -> Option<uast_core::Feature> {
    let mut conjuncts = Vec::new();
    let mut stack = vec![subject_at];
    while let Some(curr) = stack.pop() {
        for (idx, word) in analysis.words.iter().enumerate() {
            if word.head == Some(curr)
                && word.relation.relation == UniversalRelation::Conj
                && !conjuncts.contains(&idx)
            {
                conjuncts.push(idx);
                stack.push(idx);
            }
        }
    }
    if conjuncts.is_empty() {
        return None;
    }
    let mut saw_additive = false;
    let mut saw_disjunctive = false;
    for &c_idx in &conjuncts {
        for dep in analysis
            .words
            .iter()
            .filter(|w| w.head == Some(c_idx) && w.relation.relation == UniversalRelation::Cc)
        {
            let lemma = dep.lemma.as_deref().unwrap_or(&dep.form).to_lowercase();
            let cstr = dep.concept.as_ref().map(|c| c.as_str());
            if cstr == Some("uast:and")
                || matches!(
                    lemma.as_str(),
                    "and" | "und" | "y" | "e" | "et" | "и" | "kaj" | "と" | "和" | "与"
                )
            {
                saw_additive = true;
            } else if cstr == Some("uast:or")
                || matches!(lemma.as_str(), "or" | "oder" | "o" | "ou" | "или" | "aŭ")
            {
                saw_disjunctive = true;
            } else {
                return None;
            }
        }
    }
    if saw_additive {
        return Some(uast_core::Feature::new(
            FeatureName::NUMBER,
            FeatureValue::PLUR,
        ));
    }
    if saw_disjunctive {
        let mut common: Option<uast_core::Feature> = None;
        for idx in std::iter::once(subject_at).chain(conjuncts) {
            let num = analysis.words[idx]
                .features
                .iter()
                .find(|f| f.name == FeatureName::NUMBER && f.values.len() == 1)
                .cloned()?;
            match &common {
                None => common = Some(num),
                Some(c) if c != &num => return None,
                _ => {}
            }
        }
        return common;
    }
    None
}

fn coordinated_subject_gender(
    analysis: &DependencyAnalysis,
    subject_at: usize,
    lexicon: &[uast_core::Lexeme],
    language: &LanguageTag,
) -> Option<uast_core::Feature> {
    let mut conjuncts = vec![subject_at];
    let mut stack = vec![subject_at];
    while let Some(curr) = stack.pop() {
        for (idx, word) in analysis.words.iter().enumerate() {
            if word.head == Some(curr)
                && word.relation.relation == UniversalRelation::Conj
                && !conjuncts.contains(&idx)
            {
                conjuncts.push(idx);
                stack.push(idx);
            }
        }
    }
    let mut all_fem = true;
    for idx in conjuncts {
        let gender = subject_gender_feature(analysis, idx, lexicon, language)?;
        if !gender.values.iter().all(|v| v.as_str() == "Fem") {
            all_fem = false;
        }
    }
    Some(
        if all_fem { "Gender=Fem" } else { "Gender=Masc" }
            .parse()
            .expect("gender feature"),
    )
}

fn subject_number_candidates(
    analysis: &DependencyAnalysis,
    subject_at: usize,
    lexicon: &[uast_core::Lexeme],
    language: &LanguageTag,
    profile: &LanguageProfile,
    trust_surface_evidence: bool,
) -> Result<Vec<uast_core::Feature>, LanguageError> {
    if let Some(coord_num) = coordinated_subject_number(analysis, subject_at) {
        return Ok(vec![coord_num]);
    }
    let subject = &analysis.words[subject_at];
    if let Some(number) = subject
        .features
        .iter()
        .find(|feature| feature.name.as_str() == "Number")
    {
        return Ok(single_value_features(number));
    }

    let mut dependent_number: Option<uast_core::Feature> = None;
    for dependent in analysis.words.iter().filter(|dependent| {
        dependent.head == Some(subject_at) && profile.agreement.agrees(&dependent.relation)
    }) {
        let Some(number) = dependent
            .features
            .iter()
            .find(|feature| feature.name.as_str() == "Number")
        else {
            continue;
        };
        dependent_number = Some(match dependent_number {
            Some(known) => known.intersection(number).ok_or_else(|| {
                LanguageError::new("the subject's agreeing dependents disagree on Number")
            })?,
            None => number.clone(),
        });
    }

    let mut lexical_numbers = Vec::new();
    if trust_surface_evidence
        && let Some(lemma) = subject.lemma.as_ref()
        && let Some(subject_lexeme) = lexicon
            .iter()
            .find(|entry| entry.language == *language && &entry.headword == lemma)
    {
        let surface_readings: Vec<_> = subject_lexeme.matching_inflections(&subject.form).collect();
        let inflections: Vec<_> = if surface_readings.is_empty() {
            subject_lexeme.inflections.iter().collect()
        } else {
            surface_readings
        };
        for inflection in inflections.into_iter().filter(|inflection| {
            subject
                .features
                .iter()
                .filter(|known| known.name.as_str() != "Number")
                .all(|known| {
                    inflection
                        .features
                        .iter()
                        .find(|listed| listed.name == known.name)
                        .is_none_or(|listed| listed.covers(known))
                })
        }) {
            for number in inflection
                .features
                .iter()
                .filter(|feature| feature.name.as_str() == "Number")
                .flat_map(single_value_features)
            {
                if !lexical_numbers.contains(&number) {
                    lexical_numbers.push(number);
                }
            }
        }
    }

    if let Some(dependent_number) = dependent_number {
        let narrowed: Vec<_> = lexical_numbers
            .iter()
            .filter_map(|number| number.intersection(&dependent_number))
            .collect();
        if !narrowed.is_empty() {
            return Ok(narrowed);
        }
        return Ok(single_value_features(&dependent_number));
    }
    Ok(lexical_numbers)
}

fn copula_number_changes_form(
    lexeme: &uast_core::Lexeme,
    lemma: &str,
    features: &[uast_core::Feature],
    upos: UPos,
    profile: &LanguageProfile,
) -> bool {
    let mut numbers = Vec::new();
    for number in lexeme.inflections.iter().flat_map(|inflection| {
        inflection
            .features
            .iter()
            .filter(|feature| feature.name.as_str() == "Number")
            .flat_map(single_value_features)
    }) {
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    let other_features: Vec<_> = features
        .iter()
        .filter(|feature| feature.name.as_str() != "Number")
        .cloned()
        .collect();
    let forms: Vec<_> = numbers
        .into_iter()
        .filter(|number| {
            lexeme.inflections.iter().any(|inflection| {
                inflection
                    .features
                    .iter()
                    .any(|listed| listed.covers(number))
                    && other_features.iter().all(|known| {
                        inflection
                            .features
                            .iter()
                            .find(|listed| listed.name == known.name)
                            .is_none_or(|listed| listed.covers(known))
                    })
            })
        })
        .map(|number| {
            let mut requested = other_features.clone();
            requested.push(number);
            select_form(lexeme, lemma, &requested, Some(upos), profile)
        })
        .collect();
    forms.len() > 1 && forms.iter().any(|form| form != &forms[0])
}

/// The form `lexeme` (or, failing that, `lemma`'s suffix rules) writes for
/// `features`, and the features that form actually carries the word's
/// meaning for. `None` where neither the lexicon nor a rule writes one.
///
/// This is the one place a form is chosen, so a translator asking whether a
/// word can be written with a feature reads the same answer the realizer
/// writes. A rule is asked for the features it can write, since a productive
/// rule states only the features that matter to it: German's plural rule is
/// `Number=Plur` alone, and a subject also carries `Case=Nom`.
///
/// `upos` is the word's part of speech, and a rule writes the word only when it
/// inflects that class. A profile's rules are not language-wide guesses:
/// English's plural in `s` is a noun's. `None` for a word whose class is not
/// known, which leaves every rule free to write it, since nothing says the word
/// is of a class the rule excludes.
pub(crate) fn select_form(
    lexeme: &uast_core::Lexeme,
    lemma: &str,
    features: &[uast_core::Feature],
    upos: Option<UPos>,
    profile: &LanguageProfile,
) -> Option<String> {
    // The lexicon's answer, but only when it *states* every feature asked for.
    // `Lexeme::form` also answers a request from a form that leaves a feature
    // unsaid -- a Latin case asked for alone -- and that reading loses the
    // plural: Spanish's *verde* is listed as feminine singular, so asked for a
    // feminine plural it came back *verde* beside a plural noun. The rule below
    // writes *verdes*, so a form that leaves a feature open gives way to a rule
    // that states one. The looser reading is the last resort, after the rules.
    // A form *states* a feature when it covers the value asked for, which is not
    // the same as listing that exact value: German writes one nominative and
    // accusative plural `Häuser`, recorded as `Case=Acc,Nom`, and a request for
    // the nominative is answered by it. Asking for the exact spelling skipped
    // that recorded form and let a rule replace it with the regular *Hause*.
    let states_all = features.iter().all(|wanted| {
        lexeme
            .inflections
            .iter()
            .any(|inflection| inflection.features.iter().any(|own| own.covers(wanted)))
    });
    if states_all && let Some(form) = lexeme.form(features) {
        return Some(form.to_string());
    }
    if let Some((form, _rule)) = uast_core::inflect_as(lemma, features, upos, &profile.suffixes) {
        return Some(form);
    }
    // No rule names exactly this bundle, but one may name a part of it: a
    // plural-only rule asked for `Number=Plur|Case=Nom`, where the case is
    // not what the rule writes but is still true of the word. A rule matches
    // only when every feature it writes is carried with the same *values* --
    // a rule for `Number=Plur` does not answer a request for `Number=Sing` --
    // and its endings match the lemma, as `applies` requires. The word's class
    // is asked of the rule first, for the same reason: a part answered by the
    // wrong class's rule is still the wrong word.
    let requests_oblique_noun_case = upos.or(lexeme.upos) == Some(UPos::Noun)
        && lexeme.language.as_str().split('-').next() == Some("de")
        && features.iter().any(|f| {
            f.name == FeatureName::CASE
                && f.values.iter().any(|v| matches!(v.as_str(), "Dat" | "Gen"))
        });
    for rule in &profile.suffixes {
        if !rule.inflects(upos) {
            continue;
        }
        // A case-unmarked German plural suffix rule (e.g. `+e` -> `Hunde`)
        // cannot prove an oblique plural case such as dative plural (`Hunden`).
        if requests_oblique_noun_case
            && !rule
                .features
                .iter()
                .any(|req| req.name == FeatureName::CASE)
        {
            continue;
        }
        // Never let a regular suffix rule override an explicit (possibly
        // irregular) inflection already listed by the lexeme for `rule.features`
        // (e.g. `mouse` -> `mice` for `Number=Plur` when `Case=Nom` is also requested).
        let overridden_by_lexeme = !rule.features.is_empty()
            && lexeme.inflections.iter().any(|infl| {
                rule.features
                    .iter()
                    .all(|req| infl.features.iter().any(|own| own.covers(req)))
            });
        if overridden_by_lexeme {
            continue;
        }
        let features_match = !rule.features.is_empty()
            && rule
                .features
                .iter()
                .all(|required| features.iter().any(|has| has == required));
        let endings_match = rule.endings.is_empty()
            || rule
                .endings
                .iter()
                .any(|ending| lemma.ends_with(ending.as_str()));
        if features_match && endings_match {
            return Some(rule.form(lemma));
        }
    }
    if lexeme.language.as_str().split('-').next() == Some("ja")
        && let Some(class) = upos.or(lexeme.upos)
        && let Some(form) = crate::morphologies::japanese_inflect(lemma, class, features)
    {
        return Some(form);
    }
    if lexeme.language.as_str().split('-').next() == Some("ko")
        && let Some(class) = upos.or(lexeme.upos)
        && let Some(form) = crate::morphologies::korean_inflect(lemma, class, features)
    {
        return Some(form);
    }
    if lexeme.language.as_str().split('-').next() == Some("en")
        && upos.or(lexeme.upos) == Some(UPos::Verb)
        && features.iter().any(|feature| {
            feature.name == FeatureName::VERB_FORM && feature.values.contains(&FeatureValue::INF)
        })
    {
        return Some(lemma.to_string());
    }
    // No rule writes it either, so a form that leaves a feature open still
    // serves the word: Spanish's *me* is a clitic with no case of its own,
    // asked for the dative its relation gives it. Only a word whose paradigm
    // says nothing about the feature is written this way, and never in place of
    // a rule -- that is the plural's case above.
    if let Some(form) = lexeme.form(features) {
        return Some(form.to_string());
    }
    None
}

/// Gives each word the case its relation or governing adposition asks for,
/// unless it already has one.
/// Cases permitted by an adposition during source analysis. Unlike
/// [`adposition_governed_case`] (which returns the default stative realization
/// case), two-way prepositions (German `in`/`auf`, Russian `в`/`на`) admit
/// both directional accusative and stative dative/locative in source text.
pub(crate) fn adposition_allowed_cases(
    lang_base: &str,
    adp_lemma: &str,
) -> Option<uast_core::Feature> {
    match lang_base {
        "de" if matches!(adp_lemma, "in" | "auf" | "über") => {
            Some("Case=Acc,Dat".parse().expect("Case=Acc,Dat"))
        }
        "ru" if matches!(adp_lemma, "в" | "во" | "на") => {
            Some("Case=Acc,Loc".parse().expect("Case=Acc,Loc"))
        }
        "eo" if adp_lemma == "en" => Some("Case=Acc,Nom".parse().expect("Case=Acc,Nom")),
        _ => adposition_governed_case(lang_base, adp_lemma),
    }
}

pub(crate) fn adposition_governed_case_for_concept(
    lang_base: &str,
    adp_lemma: &str,
    adp_concept: Option<&str>,
) -> Option<uast_core::Feature> {
    if adp_concept == Some("uast:into") {
        match lang_base {
            "ru" if matches!(adp_lemma, "в" | "во") => {
                return Some("Case=Acc".parse().expect("Case=Acc"));
            }
            "de" if adp_lemma == "in" => {
                return Some("Case=Acc".parse().expect("Case=Acc"));
            }
            "eo" if adp_lemma == "en" => {
                return Some("Case=Acc".parse().expect("Case=Acc"));
            }
            _ => {}
        }
    }
    if adp_concept == Some("uast:about") && lang_base == "de" && adp_lemma == "über" {
        return Some("Case=Acc".parse().expect("Case=Acc"));
    }
    adposition_governed_case(lang_base, adp_lemma)
}

pub(crate) fn adposition_governed_case(
    lang_base: &str,
    adp_lemma: &str,
) -> Option<uast_core::Feature> {
    match lang_base {
        "en" => Some("Case=Acc".parse().expect("Case=Acc")),
        "de" if matches!(
            adp_lemma,
            "mit"
                | "aus"
                | "bei"
                | "nach"
                | "seit"
                | "von"
                | "zu"
                | "in"
                | "auf"
                | "über"
                | "unter"
                | "hinter"
                | "zwischen"
                | "vor"
                | "außer"
                | "neben"
        ) =>
        {
            Some("Case=Dat".parse().expect("Case=Dat"))
        }
        "de" if matches!(adp_lemma, "ohne" | "für" | "durch" | "gegen" | "um") => {
            Some("Case=Acc".parse().expect("Case=Acc"))
        }
        "de" if matches!(
            adp_lemma,
            "während" | "trotz" | "wegen" | "statt" | "außerhalb"
        ) =>
        {
            Some("Case=Gen".parse().expect("Case=Gen"))
        }
        "de" if matches!(adp_lemma, "als" | "wie") => Some(uast_core::Feature::new(
            FeatureName::CASE,
            uast_core::FeatureValue::NOM,
        )),
        "ru" if matches!(adp_lemma, "с" | "со" | "под" | "за" | "между" | "над") => {
            Some("Case=Ins".parse().expect("Case=Ins"))
        }
        "ru" if matches!(
            adp_lemma,
            "без"
                | "после"
                | "из"
                | "от"
                | "у"
                | "до"
                | "для"
                | "против"
                | "вокруг"
                | "во время"
                | "вместо"
                | "кроме"
                | "около"
                | "вне"
        ) =>
        {
            Some("Case=Gen".parse().expect("Case=Gen"))
        }
        "ru" if matches!(adp_lemma, "к" | "ко" | "вопреки") => {
            Some("Case=Dat".parse().expect("Case=Dat"))
        }
        "ru" if adp_lemma == "через" => Some("Case=Acc".parse().expect("Case=Acc")),
        "ru" if matches!(adp_lemma, "в" | "во" | "на" | "о" | "об") => {
            Some("Case=Loc".parse().expect("Case=Loc"))
        }
        "ru" if adp_lemma == "как" => Some(uast_core::Feature::new(
            FeatureName::CASE,
            uast_core::FeatureValue::NOM,
        )),
        "uk" if matches!(adp_lemma, "з" | "із" | "зі") => {
            Some("Case=Ins".parse().expect("Case=Ins"))
        }
        "uk" if matches!(adp_lemma, "без" | "після" | "від" | "до") => {
            Some("Case=Gen".parse().expect("Case=Gen"))
        }
        "pl" if matches!(adp_lemma, "z" | "ze") => Some("Case=Ins".parse().expect("Case=Ins")),
        "pl" if matches!(adp_lemma, "bez" | "od" | "do") => {
            Some("Case=Gen".parse().expect("Case=Gen"))
        }
        "eo" if matches!(
            adp_lemma,
            "en" | "el"
                | "pri"
                | "kun"
                | "al"
                | "ol"
                | "kiel"
                | "sub"
                | "malantaŭ"
                | "inter"
                | "de"
                | "sur"
                | "por"
                | "sen"
                | "kontraŭ"
                | "tra"
                | "ĉirkaŭ"
                | "super"
                | "dum"
                | "malgraŭ"
        ) =>
        {
            Some(uast_core::Feature::new(
                FeatureName::CASE,
                uast_core::FeatureValue::NOM,
            ))
        }
        _ => None,
    }
}

fn assign_case(
    analysis: &mut DependencyAnalysis,
    language: &LanguageTag,
    profile: &LanguageProfile,
    lexicon: &[uast_core::Lexeme],
) {
    let lang_base = language.as_str().split('-').next().unwrap_or("");
    let adp_cases: Vec<Option<uast_core::Feature>> = (0..analysis.words.len())
        .map(|idx| {
            let word = &analysis.words[idx];
            if lang_base == "ru"
                && word.relation.relation == UniversalRelation::Xcomp
                && matches!(word.upos, UPos::Adj | UPos::Noun)
                && word.head.is_some_and(|h| {
                    analysis.words[h]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:become")
                })
            {
                return Some("Case=Ins".parse().expect("Case=Ins"));
            }
            if matches!(lang_base, "pl" | "lt" | "fi")
                && word.relation.relation == UniversalRelation::Obj
                && word.head.is_some_and(|h| {
                    analysis.words[h].features.iter().any(|f| {
                        f.name == FeatureName::POLARITY
                            && f.values.iter().any(|v| v.as_str() == "Neg")
                    }) || analysis.words.iter().any(|dep| {
                        dep.head == Some(h)
                            && dep.features.iter().any(|f| {
                                f.name == FeatureName::POLARITY
                                    && f.values.iter().any(|v| v.as_str() == "Neg")
                            })
                    })
                })
            {
                return Some(
                    if lang_base == "fi" {
                        "Case=Par"
                    } else {
                        "Case=Gen"
                    }
                    .parse()
                    .expect("negated object case"),
                );
            }
            if (matches!(lang_base, "eu" | "bo")
                && word.relation.relation == UniversalRelation::Nsubj
                && word
                    .head
                    .is_some_and(|h| analysis.words[h].upos == UPos::Verb))
                || (lang_base == "kl"
                    && word.relation.relation == UniversalRelation::Nsubj
                    && word.head.is_some_and(|h| {
                        analysis.words[h].upos == UPos::Verb
                            && (analysis.words.iter().any(|dep| {
                                dep.head == Some(h)
                                    && dep.relation.relation == UniversalRelation::Obj
                            }) || analysis.words[h]
                                .lemma
                                .as_deref()
                                .and_then(|lemma| {
                                    lexicon_entry_for_word(
                                        lexicon,
                                        language,
                                        lemma,
                                        Some(analysis.words[h].upos),
                                        analysis.words[h].concept.as_ref(),
                                    )
                                })
                                .is_some_and(|lex| lex.valency == uast_core::Valency::Transitive))
                    }))
            {
                return Some("Case=Erg".parse().expect("Case=Erg"));
            }
            if matches!(lang_base, "ka" | "ne")
                && word.head.is_some_and(|h| {
                    analysis.words[h].upos == UPos::Verb
                        && analysis.words[h].features.iter().any(|f| {
                            f.name == FeatureName::TENSE
                                && f.values.iter().any(|v| v.as_str() == "Past")
                        })
                })
            {
                if word.relation.relation == UniversalRelation::Nsubj {
                    return Some("Case=Erg".parse().expect("Case=Erg"));
                }
                if word.relation.relation == UniversalRelation::Obj {
                    return Some("Case=Nom".parse().expect("Case=Nom"));
                }
            }
            if lang_base == "ru" {
                let mut role_node = idx;
                let mut steps = 0;
                while steps < analysis.words.len()
                    && analysis.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = analysis.words[role_node].head
                    && h < analysis.words.len()
                    && matches!(
                        analysis.words[h].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    )
                {
                    role_node = h;
                    steps += 1;
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        let v = &analysis.words[h];
                        let v_neg = v.features.iter().any(|f| {
                            f.name == FeatureName::POLARITY
                                && f.values.iter().any(|val| val.as_str() == "Neg")
                        }) || analysis.words.iter().any(|dep| {
                            dep.head == Some(h)
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::POLARITY
                                        && f.values.iter().any(|val| val.as_str() == "Neg")
                                })
                        });
                        crate::governs_genitive_object("ru", v.concept.as_ref(), v.lemma.as_deref())
                            || (v_neg
                                && v.lemma.as_deref() != Some("иметь")
                                && !v.features.iter().any(|f| {
                                    f.name == FeatureName::VERB_FORM
                                        && f.values.iter().any(|val| val.as_str() == "Inf")
                                })
                                && v.concept.as_ref().is_some_and(|c| {
                                    matches!(c.as_str(), "uast:have" | "uast:exist")
                                }))
                    })
                {
                    return Some("Case=Gen".parse().expect("Case=Gen"));
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        let v = &analysis.words[h];
                        let v_neg = v.features.iter().any(|f| {
                            f.name == FeatureName::POLARITY
                                && f.values.iter().any(|val| val.as_str() == "Neg")
                        }) || analysis.words.iter().any(|dep| {
                            dep.head == Some(h)
                                && dep.features.iter().any(|f| {
                                    f.name == FeatureName::POLARITY
                                        && f.values.iter().any(|val| val.as_str() == "Neg")
                                })
                        });
                        (!v_neg
                            && v.lemma.as_deref() != Some("иметь")
                            && !v.features.iter().any(|f| {
                                f.name == FeatureName::VERB_FORM
                                    && f.values.iter().any(|val| val.as_str() == "Inf")
                            })
                            && v.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:have" | "uast:exist")))
                            || v.concept
                                .as_ref()
                                .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                            || matches!(v.lemma.as_deref(), Some("нравиться" | "нужен"))
                    })
                {
                    return Some("Case=Nom".parse().expect("Case=Nom"));
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Nsubj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        matches!(
                            analysis.words[h].lemma.as_deref(),
                            Some("нравиться" | "нужен")
                        ) || analysis.words[h]
                            .concept
                            .as_ref()
                            .is_some_and(|c| matches!(c.as_str(), "uast:like" | "uast:need"))
                    })
                {
                    return Some("Case=Dat".parse().expect("Case=Dat"));
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        crate::governs_dative_object(
                            "ru",
                            analysis.words[h].concept.as_ref(),
                            analysis.words[h].lemma.as_deref(),
                        )
                    })
                {
                    return Some("Case=Dat".parse().expect("Case=Dat"));
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        crate::governs_instrumental_object(
                            "ru",
                            analysis.words[h].concept.as_ref(),
                            analysis.words[h].lemma.as_deref(),
                        )
                    })
                {
                    return Some("Case=Ins".parse().expect("Case=Ins"));
                }
            }
            if lang_base == "eo"
                && analysis.words[idx].relation.relation == UniversalRelation::Obj
                && analysis.words[idx].head.is_some_and(|h| {
                    analysis.words[h]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:exist")
                })
            {
                return Some("Case=Nom".parse().expect("Case=Nom"));
            }
            if lang_base == "es" {
                let mut role_node = idx;
                let mut steps = 0;
                while steps < analysis.words.len()
                    && analysis.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = analysis.words[role_node].head
                    && h < analysis.words.len()
                    && matches!(
                        analysis.words[h].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    )
                {
                    role_node = h;
                    steps += 1;
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        analysis.words[h].lemma.as_deref() == Some("gustar")
                            || analysis.words[h]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                    })
                {
                    return Some("Case=Nom".parse().expect("Case=Nom"));
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Nsubj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        analysis.words[h].lemma.as_deref() == Some("gustar")
                            || analysis.words[h]
                                .concept
                                .as_ref()
                                .is_some_and(|c| c.as_str() == "uast:like")
                    })
                {
                    return Some("Case=Dat".parse().expect("Case=Dat"));
                }
            }
            if lang_base == "de" {
                let mut role_node = idx;
                let mut steps = 0;
                while steps < analysis.words.len()
                    && analysis.words[role_node].relation.relation == UniversalRelation::Conj
                    && let Some(h) = analysis.words[role_node].head
                    && h < analysis.words.len()
                    && matches!(
                        analysis.words[h].upos,
                        UPos::Noun | UPos::Propn | UPos::Pron
                    )
                {
                    role_node = h;
                    steps += 1;
                }
                if analysis.words[role_node].relation.relation == UniversalRelation::Obj
                    && analysis.words[role_node].head.is_some_and(|h| {
                        crate::governs_dative_object(
                            "de",
                            analysis.words[h].concept.as_ref(),
                            analysis.words[h].lemma.as_deref(),
                        )
                    })
                {
                    return Some("Case=Dat".parse().expect("Case=Dat"));
                }
            }
            if matches!(lang_base, "ce" | "inh" | "av" | "lez")
                && word.relation.relation == UniversalRelation::Nsubj
                && word
                    .head
                    .is_some_and(|h| analysis.words[h].upos == UPos::Verb)
            {
                let is_see = word.head.is_some_and(|h| {
                    matches!(
                        analysis.words[h].lemma.as_deref(),
                        Some("га" | "бихьизе" | "акун")
                    ) || analysis.words[h]
                        .concept
                        .as_ref()
                        .is_some_and(|c| c.as_str() == "uast:see")
                });
                return Some(
                    if is_see { "Case=Dat" } else { "Case=Erg" }
                        .parse()
                        .expect("Nakh-Dagestanian subject case"),
                );
            }
            if lang_base == "ru"
                && word.relation.relation == UniversalRelation::Nsubj
                && word.head.is_some_and(|h| {
                    analysis.words.iter().any(|dep| {
                        dep.head == Some(h)
                            && dep.relation.relation == UniversalRelation::Aux
                            && dep.lemma.as_deref().is_some_and(|l| {
                                matches!(l, "можно" | "нельзя" | "нужно" | "следует")
                            })
                    })
                })
            {
                return Some("Case=Dat".parse().expect("Case=Dat"));
            }
            if lang_base == "ru"
                && word.relation.relation == UniversalRelation::Obl
                && !analysis.words.iter().any(|dep| {
                    dep.head == Some(idx) && dep.relation.relation == UniversalRelation::Case
                })
                && word.head.is_some_and(|h| {
                    analysis.words[h].upos == UPos::Adj
                        && analysis.words[h].features.iter().any(|f| {
                            f.name == FeatureName::DEGREE
                                && f.values.iter().any(|v| v.as_str() == "Cmp")
                        })
                })
            {
                return Some("Case=Gen".parse().expect("Case=Gen"));
            }
            if !analysis.words.iter().any(|dep| {
                dep.head == Some(idx)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
            }) {
                return None;
            }
            let adp = analysis.words.iter().find(|dep| {
                dep.head == Some(idx)
                    && dep.relation.relation == UniversalRelation::Case
                    && dep.upos == UPos::Adp
            })?;
            let adp_lemma = adp.lemma.as_deref().unwrap_or(&adp.form).to_lowercase();
            adposition_governed_case_for_concept(
                lang_base,
                &adp_lemma,
                adp.concept.as_ref().map(|c| c.as_str()),
            )
        })
        .collect();
    // Walk up any `Conj` chain on coordinated nominals so the second conjunct
    // (`Собака видит дом и книгу.`) inherits its coordination head's case role.
    let conj_heads: Vec<usize> = (0..analysis.words.len())
        .map(|idx| {
            let mut curr = idx;
            let mut steps = 0;
            while steps < analysis.words.len()
                && analysis.words[curr].relation.relation == UniversalRelation::Conj
                && matches!(
                    analysis.words[curr].upos,
                    UPos::Noun | UPos::Propn | UPos::Pron
                )
                && let Some(h) = analysis.words[curr].head
                && h < analysis.words.len()
                && matches!(
                    analysis.words[h].upos,
                    UPos::Noun | UPos::Propn | UPos::Pron
                )
            {
                curr = h;
                steps += 1;
            }
            curr
        })
        .collect();
    let effective_relations: Vec<UniversalRelation> = conj_heads
        .iter()
        .map(|&h| analysis.words[h].relation.relation)
        .collect();
    for (idx, word) in analysis.words.iter_mut().enumerate() {
        // A word that carries a case of its own keeps it: an analysis written
        // out by hand says more than a relation does.
        if word
            .features
            .iter()
            .any(|feature| feature.name == FeatureName::CASE)
        {
            continue;
        }
        if let Some(adp_case) = adp_cases[idx]
            .as_ref()
            .or_else(|| adp_cases[conj_heads[idx]].as_ref())
        {
            word.features.push(adp_case.clone());
            continue;
        }
        if conj_heads[idx] != idx
            && let Some(head_adp_case) = &adp_cases[conj_heads[idx]]
        {
            word.features.push(head_adp_case.clone());
            continue;
        }
        // Even a word whose paradigm has no case takes one, because the words
        // that agree with it need it to; writing it is the lexicon's problem,
        // and a paradigm is allowed to decline (see `form`).
        if let Some((_, case)) = profile
            .case
            .iter()
            .find(|(relation, _)| *relation == effective_relations[idx])
        {
            word.features.push(case.clone());
        }
    }
}

/// Whether `word` begins with a French orthographic vowel or mute `h` (*h muet*)
/// that triggers elision (`l'`, `n'`, `j'`, `m'`, `t'`, `qu'`) and `ce` -> `cet`.
/// Words with *h aspiré* (such as `haut`, `hibou`, `haricot`, `héros`) return `false`.
fn starts_with_french_vowel_or_mute_h(word: &str) -> bool {
    let Some(first) = word.chars().next() else {
        return false;
    };
    let lower_first = first.to_lowercase().next();
    if lower_first.is_some_and(|ch| {
        matches!(
            ch,
            'a' | 'e'
                | 'i'
                | 'o'
                | 'u'
                | 'y'
                | 'à'
                | 'â'
                | 'é'
                | 'è'
                | 'ê'
                | 'ë'
                | 'î'
                | 'ï'
                | 'ô'
                | 'ù'
                | 'û'
                | 'ü'
                | 'œ'
        )
    }) {
        return true;
    }
    if lower_first == Some('h') {
        let lower = word.to_lowercase();
        const MUTE_H_STEMS: &[&str] = &[
            "homm", "histoir", "heur", "hôt", "hôpit", "habit", "hiver", "herb", "horlog",
            "humain", "huil", "humeur", "horizon", "honneur", "harmoni", "héroïn", "hésit",
            "honor",
        ];
        return MUTE_H_STEMS.iter().any(|stem| lower.starts_with(stem));
    }
    false
}

/// Resolves an unambiguous grammatical `Gender` feature for `subject`, either
/// from its tree features or from its target lexicon paradigm.
fn subject_gender_feature(
    analysis: &DependencyAnalysis,
    subject: usize,
    lexicon: &[uast_core::Lexeme],
    language: &LanguageTag,
) -> Option<uast_core::Feature> {
    let word = &analysis.words[subject];
    if let Some(gender) = word
        .features
        .iter()
        .find(|f| f.name == FeatureName::GENDER && f.values.len() == 1)
    {
        return Some(gender.clone());
    }
    let lemma = word.lemma.as_deref().unwrap_or(&word.form);
    let entry = lexicon_entry_for_word(
        lexicon,
        language,
        lemma,
        Some(word.upos),
        word.concept.as_ref(),
    )?;
    let mut genders: Vec<uast_core::Feature> = Vec::new();
    for infl in &entry.inflections {
        let compatible = word.features.iter().all(|known| {
            infl.features
                .iter()
                .find(|listed| listed.name == known.name)
                .is_none_or(|listed| listed.covers(known))
        });
        if !compatible {
            continue;
        }
        if let Some(g) = infl
            .features
            .iter()
            .find(|f| f.name == FeatureName::GENDER && f.values.len() == 1)
            && !genders.contains(g)
        {
            genders.push(g.clone());
        }
    }
    if genders.len() == 1 {
        Some(genders.remove(0))
    } else {
        None
    }
}

fn write(
    text: &mut String,
    piece: &str,
    punct_side: Option<&str>,
    previous: Edge,
    orthography: Orthography,
) -> Edge {
    let space = |text: &mut String| {
        if orthography.separates() {
            text.push(' ');
        }
    };
    let connects = matches!(piece, "-" | "/");
    let attaches = punct_side == Some("Fin")
        || matches!(
            piece,
            ")" | "]"
                | ","
                | "."
                | ";"
                | ":"
                | "!"
                | "?"
                | "»"
                | "%"
                | "。"
                | "、"
                | "！"
                | "？"
                | "؟"
                | "؛"
                | "،"
                | "।"
                | "॥"
                | "۔"
                | "։"
                | "።"
                | "။"
                | "។"
                | "།"
                | "）"
                | "」"
                | "』"
                | "”"
        );
    let opens = punct_side == Some("Ini")
        || (!attaches
            && matches!(
                piece,
                "(" | "[" | "¿" | "¡" | "«" | "\"" | "'" | "（" | "「" | "『" | "“"
            ));
    if connects {
        text.push_str(piece);
        return Edge::Connector;
    }
    if attaches {
        text.push_str(piece);
        return Edge::Attached;
    }
    if opens {
        if !matches!(previous, Edge::Start | Edge::Opener) {
            space(text);
        }
        text.push_str(piece);
        return Edge::Opener;
    }
    if !matches!(previous, Edge::Start | Edge::Opener | Edge::Connector) {
        space(text);
    }
    text.push_str(piece);
    Edge::Word
}

/// The sentence's first letter, capitalized for `lang_base`; nothing else about
/// it changes. Turkish and Azerbaijani capitalize dotted `i` to dotted `İ`.
fn capitalized_for(word: &str, lang_base: &str) -> String {
    let mut characters = word.chars();
    match characters.next() {
        Some('i') if matches!(lang_base, "tr" | "az") => format!("İ{}", characters.as_str()),
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Realizer, select_form};
    use crate::{Catalog, LanguageProfile};
    use uast_core::{DependencyAnalysis, Feature, Inflection, LanguageTag, Lexeme, SyntacticWord};

    fn lexeme(language: &str, headword: &str, forms: &[(&str, &[&str])]) -> Lexeme {
        Lexeme {
            headword: headword.to_string(),
            language: language.parse().expect("a language tag"),
            upos: None,
            spellings: Vec::new(),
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

    fn features(list: &[&str]) -> Vec<Feature> {
        list.iter()
            .map(|text| text.parse().expect("a UD feature"))
            .collect()
    }

    #[test]
    fn an_empty_paradigm_does_not_supply_number_or_tense() {
        let profile = LanguageProfile::english();
        let noun = Lexeme {
            upos: Some(uast_core::UPos::Noun),
            ..lexeme("en", "flower", &[])
        };
        assert!(
            select_form(
                &noun,
                "flower",
                &features(&["Number=Sing"]),
                noun.upos,
                &profile
            )
            .is_none()
        );
        assert!(
            select_form(
                &noun,
                "flower",
                &features(&["Number=Sing", "Tense=Past"]),
                noun.upos,
                &profile
            )
            .is_none()
        );
        let verb = Lexeme {
            upos: Some(uast_core::UPos::Verb),
            ..noun.clone()
        };
        assert!(
            select_form(
                &verb,
                "flower",
                &features(&["Number=Sing"]),
                verb.upos,
                &profile
            )
            .is_none()
        );
        let spanish = Lexeme {
            language: "es".parse().expect("a language tag"),
            ..noun
        };
        assert!(
            select_form(
                &spanish,
                "flower",
                &features(&["Number=Sing"]),
                spanish.upos,
                &LanguageProfile::spanish(),
            )
            .is_none()
        );
        let exceptional = Lexeme {
            upos: Some(uast_core::UPos::Noun),
            ..lexeme("en", "flower", &[("flowers", &["Number=Plur"])])
        };
        assert!(
            select_form(
                &exceptional,
                "flower",
                &features(&["Number=Sing"]),
                exceptional.upos,
                &profile
            )
            .is_none()
        );
    }

    /// A Spanish lexicon with exactly the words the tests write.
    fn es_catalog() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexeme(
                    "es",
                    "el",
                    &[
                        ("el", &["Gender=Masc", "Number=Sing"]),
                        ("la", &["Gender=Fem", "Number=Sing"]),
                        ("los", &["Gender=Masc", "Number=Plur"]),
                        ("las", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "casa",
                    &[
                        ("casa", &["Gender=Fem", "Number=Sing"]),
                        ("casas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "blanco",
                    &[
                        ("blanco", &["Gender=Masc", "Number=Sing"]),
                        ("blanca", &["Gender=Fem", "Number=Sing"]),
                        ("blancos", &["Gender=Masc", "Number=Plur"]),
                        ("blancas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "grande",
                    &[
                        ("grande", &["Gender=Masc", "Number=Sing"]),
                        ("grande", &["Gender=Fem", "Number=Sing"]),
                        ("grandes", &["Gender=Masc", "Number=Plur"]),
                        ("grandes", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "ser",
                    &[
                        ("es", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("son", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
                lexeme("es", "de", &[("de", &[])]),
                lexeme(
                    "es",
                    "centro",
                    &[("centro", &["Gender=Masc", "Number=Sing"])],
                ),
                lexeme(
                    "es",
                    "venir",
                    &[("vengo", &["Number=Sing", "Person=1", "Tense=Pres"])],
                ),
                lexeme(
                    "es",
                    "niña",
                    &[
                        ("niña", &["Gender=Fem", "Number=Sing"]),
                        ("niñas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                lexeme(
                    "es",
                    "estar",
                    &[("está", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                lexeme(
                    "es",
                    "cansado",
                    &[
                        ("cansado", &["Gender=Masc", "Number=Sing"]),
                        ("cansada", &["Gender=Fem", "Number=Sing"]),
                        ("cansados", &["Gender=Masc", "Number=Plur"]),
                        ("cansadas", &["Gender=Fem", "Number=Plur"]),
                    ],
                ),
                // Singular only: the plural comes from a suffix rule.
                lexeme("es", "flor", &[("flor", &["Gender=Fem", "Number=Sing"])]),
                lexeme(
                    "es",
                    "verde",
                    &[
                        ("verde", &["Gender=Fem", "Number=Sing"]),
                        ("verde", &["Gender=Masc", "Number=Sing"]),
                    ],
                ),
                lexeme(
                    "es",
                    "dar",
                    &[
                        ("da", &["Number=Sing", "Person=3", "Mood=Ind", "Tense=Pres"]),
                        ("da", &["Number=Sing", "Person=2", "Mood=Imp"]),
                    ],
                ),
                lexeme("es", "me", &[("me", &["Clitic=Yes"])]),
                lexeme("es", "lo", &[("lo", &["Clitic=Yes"])]),
            ],
        }
    }

    /// An English lexicon with exactly the words the tests write.
    fn en_catalog() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexeme(
                    "en",
                    "the",
                    &[("the", &["Number=Sing"]), ("the", &["Number=Plur"])],
                ),
                lexeme(
                    "en",
                    "house",
                    &[("house", &["Number=Sing"]), ("houses", &["Number=Plur"])],
                ),
                lexeme("en", "white", &[("white", &["Number=Sing"])]),
                lexeme("en", "big", &[("big", &["Number=Sing"])]),
                lexeme(
                    "en",
                    "be",
                    &[
                        ("is", &["Number=Sing", "Person=3", "Tense=Pres"]),
                        ("are", &["Number=Plur", "Person=3", "Tense=Pres"]),
                    ],
                ),
                lexeme("en", "I", &[("I", &["Case=Nom"]), ("me", &["Case=Acc"])]),
                lexeme("en", "he", &[("he", &["Case=Nom"]), ("him", &["Case=Acc"])]),
                lexeme(
                    "en",
                    "see",
                    &[
                        ("saw", &["Tense=Past"]),
                        ("sees", &["Number=Sing", "Person=3", "Tense=Pres"]),
                    ],
                ),
            ],
        }
    }

    /// German, with three genders: *der Hund*, *den Mann*.
    fn de_catalog() -> Catalog {
        Catalog {
            languages: Vec::new(),
            lexicon: vec![
                lexeme(
                    "de",
                    "der",
                    &[
                        ("der", &["Gender=Masc", "Number=Sing", "Case=Nom"]),
                        ("den", &["Gender=Masc", "Number=Sing", "Case=Acc"]),
                        ("dem", &["Gender=Masc", "Number=Sing", "Case=Dat"]),
                        ("die", &["Gender=Fem", "Number=Sing", "Case=Nom"]),
                        ("das", &["Gender=Neut", "Number=Sing", "Case=Nom"]),
                    ],
                ),
                lexeme("de", "Hund", &[("Hund", &["Gender=Masc", "Number=Sing"])]),
                lexeme("de", "Mann", &[("Mann", &["Gender=Masc", "Number=Sing"])]),
                lexeme(
                    "de",
                    "sehen",
                    &[("sieht", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                lexeme("de", "heute", &[("heute", &[])]),
                lexeme(
                    "de",
                    "aufstehen",
                    &[("steht", &["Number=Sing", "Person=3", "Tense=Pres"])],
                ),
                lexeme("de", "auf", &[("auf", &[])]),
            ],
        }
    }

    fn language(tag: &str) -> LanguageTag {
        tag.parse().expect("a language tag")
    }

    /// "La casa blanca es grande.", as a treebank would give it.
    fn spanish() -> DependencyAnalysis {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
             2\tcasa\tcasa\tNOUN\t_\tGender=Fem|Number=Sing\t5\tnsubj\t_\t_\n\
             3\tblanca\tblanco\tADJ\t_\tGender=Fem|Number=Sing\t2\tamod\t_\t_\n\
             4\tes\tser\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
             5\tgrande\tgrande\tADJ\t_\tGender=Fem|Number=Sing\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(4));
        analysis
    }

    /// "The white house is big.", the same sentence before transfer.
    fn english() -> DependencyAnalysis {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tThe\tthe\tDET\t_\t_\t3\tdet\t_\t_\n\
             2\twhite\twhite\tADJ\t_\t_\t3\tamod\t_\t_\n\
             3\thouse\thouse\tNOUN\t_\tNumber=Sing\t5\tnsubj\t_\t_\n\
             4\tis\tbe\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t5\tcop\t_\t_\n\
             5\tbig\tbig\tADJ\t_\t_\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(4));
        analysis
    }

    /// A full stop, which carries its own form and no lemma.
    fn full_stop(head: usize) -> SyntacticWord {
        SyntacticWord {
            form: ".".to_string(),
            lemma: None,
            upos: uast_core::UPos::Punct,
            xpos: None,
            features: Vec::new(),
            head: Some(head),
            relation: "punct".parse().expect("a relation"),
            span: None,
            misc: None,
            concept: None,
            morphemes: Vec::new(),
        }
    }

    #[test]
    fn a_tree_is_written_back_as_the_sentence_it_came_from() {
        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "La casa blanca es grande.");
        assert_eq!(
            realized.words().collect::<Vec<_>>(),
            ["La", "casa", "blanca", "es", "grande", "."]
        );
    }

    #[test]
    fn the_same_tree_is_english_when_the_profile_is() {
        let catalog = en_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&english(), &language("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(realized.text, "The white house is big.");
    }

    #[test]
    fn a_transferred_tree_is_written_in_the_target_language() {
        // What a translator does to a tree: keep its shape, swap the lemmas,
        // and give the target's own features to the words that carry them.
        // Gender is not in the English analysis, so the bilingual entry for
        // *casa* is what says it is feminine.
        let mut analysis = english();
        analysis.words[0].lemma = Some("el".to_string());
        analysis.words[1].lemma = Some("blanco".to_string());
        analysis.words[2].lemma = Some("casa".to_string());
        analysis.words[2].features = features(&["Gender=Fem", "Number=Sing"]);
        analysis.words[3].lemma = Some("ser".to_string());
        analysis.words[4].lemma = Some("grande".to_string());
        analysis.words[4].features = features(&["Gender=Fem", "Number=Sing"]);

        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "La casa blanca es grande.");
    }

    #[test]
    fn a_word_the_lexicon_does_not_have_is_refused() {
        let mut analysis = spanish();
        analysis.words[2].lemma = Some("gato".to_string());
        let error = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect_err("no such word");
        assert!(error.to_string().contains("gato"), "{error}");
    }

    #[test]
    fn a_feature_the_paradigm_does_not_carry_is_refused() {
        // *casa* has no masculine form, so the tree cannot be written: the
        // realizer says which word it could not inflect rather than choosing.
        let mut analysis = spanish();
        analysis.words[1].features = features(&["Gender=Masc", "Number=Sing"]);
        let error = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect_err("no such form");
        assert!(error.to_string().contains("casa"), "{error}");
    }

    #[test]
    fn the_span_of_each_word_indexes_the_text_it_wrote() {
        let catalog = es_catalog();
        let realized = Realizer::new(&catalog)
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        for (span, word) in realized.spans.iter().zip(realized.words()) {
            assert_eq!(&realized.text[span.start as usize..span.end as usize], word);
        }
    }

    #[test]
    fn a_predicate_agrees_with_its_subject() {
        // `cansada` carries no features of its own: the adjective agrees with
        // the subject that hangs from it, which is why agreement needs a
        // direction the tree does not have.
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tLa\tel\tDET\t_\tGender=Fem|Number=Sing\t2\tdet\t_\t_\n\
             2\tniña\tniña\tNOUN\t_\tGender=Fem|Number=Sing\t4\tnsubj\t_\t_\n\
             3\testá\testar\tAUX\t_\tNumber=Sing|Person=3|Tense=Pres\t4\tcop\t_\t_\n\
             4\tcansada\tcansado\tADJ\t_\t_\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(3));
        let realized = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "La niña está cansada.");
    }

    #[test]
    fn words_a_language_fuses_are_written_as_one_token() {
        // "de el" is spoken as "del": two words, one token, and the token is
        // recorded so the words keep their identity.
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tVengo\tvenir\tVERB\t_\tNumber=Sing|Person=1|Tense=Pres\t0\troot\t_\t_\n\
             2\tde\tde\tADP\t_\t_\t4\tcase\t_\t_\n\
             3\tel\tel\tDET\t_\tGender=Masc|Number=Sing\t4\tdet\t_\t_\n\
             4\tcentro\tcentro\tNOUN\t_\tGender=Masc|Number=Sing\t1\tobl\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(0));
        let realized = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "Vengo del centro.");
        assert_eq!(realized.multiword_tokens.len(), 1);
        let token = &realized.multiword_tokens[0];
        assert_eq!(token.form, "del");
        assert_eq!((token.first, token.last), (1, 2), "de and el");
    }

    #[test]
    fn a_plural_no_paradigm_lists_is_written_by_the_languages_rule() {
        // *flor* and *verde* are in the lexicon in the singular only: the
        // plurals are the language's, `es` after a consonant and `s` after a
        // vowel, and the agreement that asks for them is the noun's gender.
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tLas\tel\tDET\t_\tGender=Fem|Number=Plur\t2\tdet\t_\t_\n\
             2\tflores\tflor\tNOUN\t_\tGender=Fem|Number=Plur\t4\tnsubj\t_\t_\n\
             3\tson\tser\tAUX\t_\tNumber=Plur|Person=3|Tense=Pres\t4\tcop\t_\t_\n\
             4\tverdes\tverde\tADJ\t_\tGender=Fem|Number=Plur\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(3));
        let realized = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "Las flores son verdes.");
    }

    #[test]
    fn a_verb_and_its_clitics_are_written_as_one_token() {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tDa\tdar\tVERB\t_\tNumber=Sing|Person=2|Mood=Imp\t0\troot\t_\t_\n\
             2\tme\tme\tPRON\t_\t_\t1\tiobj\t_\t_\n\
             3\tlo\tlo\tPRON\t_\t_\t1\tobj\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(0));
        let realized = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "Dámelo.");
        let token = &realized.multiword_tokens[0];
        // The token is recorded as written, capital and all.
        assert_eq!(
            (token.form.as_str(), token.first, token.last),
            ("Dámelo", 0, 2)
        );
    }

    #[test]
    fn a_clitic_before_a_finite_verb_is_a_word_of_its_own() {
        // The same two pronouns that fuse after an imperative stand apart, and
        // before the verb, when it is finite.
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tMe\tme\tPRON\t_\tClitic=Yes\t3\tiobj\t_\t_\n\
             2\tlo\tlo\tPRON\t_\tClitic=Yes\t3\tobj\t_\t_\n\
             3\tda\tdar\tVERB\t_\tNumber=Sing|Person=3|Mood=Ind|Tense=Pres\t0\troot\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(2));
        let realized = Realizer::new(&es_catalog())
            .realize(&analysis, &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.text, "Me lo da.");
        assert!(realized.multiword_tokens.is_empty(), "no fusion");
    }

    #[test]
    fn case_is_the_relations_and_only_pronouns_show_it() {
        // The treebank leaves the pronouns unmarked; the relations decide.
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tI\tI\tPRON\t_\t_\t2\tnsubj\t_\t_\n\
             2\tsaw\tsee\tVERB\t_\tTense=Past\t0\troot\t_\t_\n\
             3\thim\the\tPRON\t_\t_\t2\tobj\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(1));
        let realized = Realizer::new(&en_catalog())
            .realize(&analysis, &language("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(realized.text, "I saw him.");
    }

    #[test]
    fn a_language_with_three_genders_and_case_is_a_profile_too() {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tDer\tder\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tHund\tHund\tNOUN\t_\tGender=Masc|Number=Sing\t3\tnsubj\t_\t_\n\
             3\tsieht\tsehen\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
             4\tden\tder\tDET\t_\t_\t5\tdet\t_\t_\n\
             5\tMann\tMann\tNOUN\t_\tGender=Masc|Number=Sing\t3\tobj\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(2));
        let realized = Realizer::new(&de_catalog())
            .realize(&analysis, &language("de"), &LanguageProfile::german())
            .expect("it writes");
        assert_eq!(realized.text, "Der Hund sieht den Mann.");
    }

    #[test]
    fn a_verb_second_language_moves_the_verb_behind_the_first_constituent() {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tHeute\theute\tADV\t_\t_\t4\tadvmod\t_\t_\n\
             2\tDer\tder\tDET\t_\t_\t3\tdet\t_\t_\n\
             3\tHund\tHund\tNOUN\t_\tGender=Masc|Number=Sing\t4\tnsubj\t_\t_\n\
             4\tsieht\tsehen\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
             5\tden\tder\tDET\t_\t_\t6\tdet\t_\t_\n\
             6\tMann\tMann\tNOUN\t_\tGender=Masc|Number=Sing\t4\tobj\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(3));
        let realized = Realizer::new(&de_catalog())
            .realize(&analysis, &language("de"), &LanguageProfile::german())
            .expect("it writes");
        assert_eq!(realized.text, "Heute sieht der Hund den Mann.");
    }

    #[test]
    fn a_separable_particle_stands_at_the_end() {
        let mut analysis = DependencyAnalysis::from_conllu(
            "1\tDer\tder\tDET\t_\t_\t2\tdet\t_\t_\n\
             2\tHund\tHund\tNOUN\t_\tGender=Masc|Number=Sing\t3\tnsubj\t_\t_\n\
             3\tsteht\taufstehen\tVERB\t_\tNumber=Sing|Person=3|Tense=Pres\t0\troot\t_\t_\n\
             4\tauf\tauf\tPART\t_\t_\t3\tcompound\t_\t_\n",
        )
        .expect("a well-formed analysis");
        analysis.words.push(full_stop(2));
        let realized = Realizer::new(&de_catalog())
            .realize(&analysis, &language("de"), &LanguageProfile::german())
            .expect("it writes");
        assert_eq!(realized.text, "Der Hund steht auf.");
    }

    #[test]
    fn a_word_without_a_lemma_is_written_as_it_stands() {
        // Punctuation carries its own form: the analysis gives it no lemma, and
        // the realizer writes it where its `punct` relation says -- last.
        let realized = Realizer::new(&es_catalog())
            .realize(&spanish(), &language("es"), &LanguageProfile::spanish())
            .expect("it writes");
        assert_eq!(realized.words().last(), Some("."));
        assert_eq!(realized.text, "La casa blanca es grande.");
    }
}
