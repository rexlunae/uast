use uast_core::{
    DependencyAnalysis, Feature, LanguageError, LanguageTag, MultiwordToken, NodeType, Span,
    SyntacticWord, TokenKind, UPos, UniversalRelation,
};

use crate::{Catalog, DiscourseParser, LanguageProfile};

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

/// One word of the sentence, as the lexicon describes it.
struct Word {
    form: String,
    lemma: String,
    upos: UPos,
    features: Vec<Feature>,
    /// The bytes it covers, when it is a whole token.
    span: Option<Span>,
}

impl<'a> Chunker<'a> {
    /// Reads from `catalog`'s lexicon, with `profile`'s fusions: a token a
    /// language writes as one word's worth of letters is read as the words it
    /// holds (*del* is *de* and *el*).
    pub fn new(catalog: &'a Catalog, profile: &'a LanguageProfile) -> Self {
        Self { catalog, profile }
    }

    /// `text` read as `language`.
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
        let sentence = tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| tree.node(id).node_type == NodeType::SENTENCE)
            .ok_or_else(|| LanguageError::new("the text holds no sentence to read"))?;

        let mut tokens: Vec<(String, TokenKind, Span)> = tree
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
            .filter(|(_, kind, _)| *kind != TokenKind::Whitespace)
            .collect();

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

        let (words, multiword_tokens) = self.words(&tokens, language)?;
        self.read(words, multiword_tokens, punctuation, language)
    }

    /// The lexicon's reading of each token, or the first one it does not have.
    ///
    /// A token the language fuses is read as the words it holds -- *del* is
    /// *de* and *el* -- and recorded as a multiword token, so the analysis says
    /// two words where the text wrote one.
    fn words(
        &self,
        tokens: &[(String, TokenKind, Span)],
        language: &LanguageTag,
    ) -> Result<(Vec<Word>, Vec<MultiwordToken>), LanguageError> {
        let mut words = Vec::new();
        let mut multiword = Vec::new();
        for (form, kind, span) in tokens {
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
                let first = words.len();
                for part in &fusion.forms {
                    words.push(self.word(part, language, None)?);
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
            words.push(self.word(form, language, Some(*span))?);
        }
        Ok((words, multiword))
    }

    /// One word, as the lexicon describes it.
    fn word(
        &self,
        form: &str,
        language: &LanguageTag,
        span: Option<Span>,
    ) -> Result<Word, LanguageError> {
        let (lexeme, matched) = self
            .catalog
            .lexicon
            .iter()
            .filter(|entry| entry.language == *language)
            .find_map(|entry| entry.match_word(form).map(|matched| (entry, matched)))
            .ok_or_else(|| {
                LanguageError::new(format!(
                    "the lexicon has no {form:?} in {language}, so it cannot be read"
                ))
            })?;
        let upos = lexeme.upos.ok_or_else(|| {
            LanguageError::new(format!(
                "the lexicon does not say what part of speech {form:?} is"
            ))
        })?;
        Ok(Word {
            form: form.to_string(),
            lemma: matched.headword,
            upos,
            features: matched.features,
            span,
        })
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
        let mut opening = None;
        let subject = if with_subject && self.starts_noun_phrase(words, *at) {
            Some(self.noun_phrase(words, nodes, at, language)?)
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
            let allowed = words.get(*at).is_some_and(|word| {
                matches!(word.upos, UPos::Verb | UPos::Aux)
                    && self.profile.null_subject.allows(&word.features)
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
            None
        } else {
            None
        };
        let root = match words.get(*at).map(|word| word.upos) {
            Some(UPos::Aux) => self.copular(words, nodes, at, subject, language)?,
            Some(UPos::Verb) => self.verbal(words, nodes, at, subject, language)?,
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
        };

        if let Some((constituent, relation)) = opening {
            self.attach(nodes, constituent, root, relation);
        }

        // Coordination: a conjunction joins another clause to this one, and
        // the later clause hangs from the first as `conj`.
        while words.get(*at).is_some_and(|word| word.upos == UPos::Cconj) {
            let conjunction = *at;
            *at += 1;
            let other = self.clause(words, nodes, at, true, language)?;
            self.attach(nodes, conjunction, other, UniversalRelation::Cc);
            self.attach(nodes, other, root, UniversalRelation::Conj);
        }
        Ok(root)
    }

    /// What the lexicon says the word governs, when it says anything. A word
    /// the lexicon does not have is unknown, not intransitive.
    fn valency_of(&self, word: &Word, language: &LanguageTag) -> Option<bool> {
        self.catalog
            .lexicon
            .iter()
            .find(|entry| entry.language == *language && entry.headword == word.lemma)
            .and_then(|entry| entry.valency.takes_an_object())
    }

    /// Whether the word at `at` can open a noun phrase.
    fn starts_noun_phrase(&self, words: &[Word], at: usize) -> bool {
        words.get(at).is_some_and(|word| {
            matches!(
                word.upos,
                UPos::Det | UPos::Num | UPos::Adj | UPos::Noun | UPos::Propn | UPos::Pron
            )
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
        let predicate = match words.get(*at).map(|word| word.upos) {
            Some(UPos::Adj) => {
                let adjective = *at;
                *at += 1;
                adjective
            }
            Some(UPos::Noun | UPos::Propn | UPos::Pron | UPos::Det | UPos::Num) => {
                self.noun_phrase(words, nodes, at, language)?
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
        self.attach(nodes, copula, predicate, UniversalRelation::Cop);
        Ok(predicate)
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
        let mut object = None;
        loop {
            match words.get(*at).map(|word| word.upos) {
                Some(UPos::Adp) => {
                    let phrase = self.adpositional_phrase(words, nodes, at, language)?;
                    self.attach(nodes, phrase, verb, UniversalRelation::Obl);
                }
                Some(UPos::Sconj) => {
                    let marker = *at;
                    *at += 1;
                    let reported = self.clause(words, nodes, at, true, language)?;
                    self.attach(nodes, marker, reported, UniversalRelation::Mark);
                    self.attach(nodes, reported, verb, UniversalRelation::Ccomp);
                }
                Some(UPos::Pron)
                    if words[*at]
                        .features
                        .iter()
                        .any(|feature| feature.name.as_str() == "Clitic") =>
                {
                    let run: Vec<usize> = (*at..words.len())
                        .take_while(|&index| {
                            words[index]
                                .features
                                .iter()
                                .any(|feature| feature.name.as_str() == "Clitic")
                        })
                        .collect();
                    for (position, &clitic) in run.iter().enumerate() {
                        // Spanish writes the dative first: "me lo da".
                        let relation = if run.len() > 1 && position == 0 {
                            UniversalRelation::Iobj
                        } else {
                            UniversalRelation::Obj
                        };
                        self.attach(nodes, clitic, verb, relation);
                    }
                    *at += run.len();
                }
                // A separable particle belongs to the verb that left it here:
                // "Der Hund steht auf."
                Some(UPos::Part) => {
                    self.attach(nodes, *at, verb, UniversalRelation::Compound);
                    *at += 1;
                }
                Some(UPos::Det | UPos::Noun | UPos::Propn | UPos::Pron | UPos::Adj | UPos::Num)
                    if object.is_none() =>
                {
                    let start = *at;
                    let nominal = self.noun_phrase(words, nodes, at, language)?;
                    // A noun phrase the verb did not expect may be its subject,
                    // standing after it because the clause opened with
                    // something else: "Heute sieht der Hund den Mann." The case
                    // says which it is; with no case to read, the object comes
                    // first, as it does in English and Spanish.
                    if subject.is_none() && leads_with_nominative(words, start) {
                        self.attach(nodes, nominal, verb, UniversalRelation::Nsubj);
                    } else {
                        self.attach(nodes, nominal, verb, UniversalRelation::Obj);
                        object = Some(nominal);
                    }
                }
                _ => break,
            }
        }
        Ok(verb)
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
        let mut before = Vec::new();
        while let Some(word) = words.get(*at) {
            match word.upos {
                UPos::Det | UPos::Num | UPos::Adj => {
                    before.push(*at);
                    *at += 1;
                }
                _ => break,
            }
        }
        if !words
            .get(*at)
            .is_some_and(|word| matches!(word.upos, UPos::Noun | UPos::Propn | UPos::Pron))
        {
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
        while let Some(word) = words.get(*at) {
            if word.upos != UPos::Adj {
                break;
            }
            self.attach(nodes, *at, noun, UniversalRelation::Amod);
            *at += 1;
        }

        loop {
            // A relative clause narrows the noun: the marker is the subject of
            // the clause when none follows it, and its object when one does.
            if words
                .get(*at)
                .is_some_and(|word| self.profile.relatives.contains(&word.lemma))
            {
                let marker = *at;
                *at += 1;
                if !nodes[marker]
                    .features
                    .iter()
                    .any(|feature| feature.name.as_str() == "PronType")
                {
                    nodes[marker]
                        .features
                        .push("PronType=Rel".parse().expect("a UD feature"));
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
                let valency = self.valency_of(&words[relative], language);
                let person_rules_it_out =
                    valency.is_none() && is_first_or_second_person(&words[relative]);
                let relation = if with_subject
                    || governs_an_object
                    || valency == Some(true)
                    || person_rules_it_out
                {
                    UniversalRelation::Obj
                } else {
                    UniversalRelation::Nsubj
                };
                self.attach(nodes, marker, relative, relation);
                self.attach(nodes, relative, noun, UniversalRelation::Acl);
                continue;
            }
            // Coordination: "the cat and the dog".
            if words.get(*at).is_some_and(|word| word.upos == UPos::Cconj) {
                let conjunction = *at;
                *at += 1;
                let other = self.noun_phrase(words, nodes, at, language)?;
                self.attach(nodes, conjunction, other, UniversalRelation::Cc);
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
                morphemes: Vec::new(),
            })
            .collect();

        let mut at = 0;
        let root = self.clause(&words, &mut nodes, &mut at, true, language)?;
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
                morphemes: Vec::new(),
            });
        }
        Ok(DependencyAnalysis {
            words: nodes,
            multiword_tokens,
        })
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
        let adposition = *at;
        *at += 1;
        let noun = self.noun_phrase(words, nodes, at, language)?;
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

/// Whether the noun phrase at `at` opens with a nominative determiner, which
/// says it is a subject and not an object.
fn leads_with_nominative(words: &[Word], at: usize) -> bool {
    words[at..]
        .iter()
        .take_while(|word| matches!(word.upos, UPos::Det | UPos::Num | UPos::Adj))
        .any(|word| {
            word.features
                .iter()
                .any(|feature| feature.to_string() == "Case=Nom")
        })
}

/// Whether a word is marked first or second person, which no third-person
/// relative pronoun can be.
fn is_first_or_second_person(word: &Word) -> bool {
    word.features.iter().any(|feature| {
        feature.name.as_str() == "Person"
            && feature
                .values
                .iter()
                .any(|value| matches!(value.as_str(), "1" | "2"))
    })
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
