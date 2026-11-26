use uast_core::{
    DependencyAnalysis, Feature, LanguageError, LanguageTag, NodeType, SyntacticWord, TokenKind,
    UPos, UniversalRelation,
};

use crate::{Catalog, DiscourseParser};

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
}

/// One word of the sentence, as the lexicon describes it.
struct Word {
    form: String,
    lemma: String,
    upos: UPos,
    features: Vec<Feature>,
}

impl<'a> Chunker<'a> {
    /// Reads from `catalog`'s lexicon: every word of the sentence must be there.
    pub fn new(catalog: &'a Catalog) -> Self {
        Self { catalog }
    }

    /// `text` read as `language`.
    ///
    /// ```
    /// use uast_natural_language::{Catalog, Chunker};
    ///
    /// // The built-in catalog is a lexicon without parts of speech, so a
    /// // sentence cannot be tagged from it, and the reader says so.
    /// let chunker = Chunker::new(Catalog::builtin());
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

        let mut tokens: Vec<(String, TokenKind)> = tree
            .subtree_ids(sentence)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
            .map(|id| {
                let span = tree.node(id).span;
                (
                    text[span.start as usize..span.end as usize].to_string(),
                    TokenKind::of_text(&text[span.start as usize..span.end as usize]),
                )
            })
            .filter(|(_, kind)| *kind != TokenKind::Whitespace)
            .collect();

        // Punctuation goes after the clause and hangs from its root.
        let mut punctuation = Vec::new();
        while let Some((text, kind)) = tokens.last() {
            if *kind != TokenKind::Symbol {
                break;
            }
            punctuation.push(text.clone());
            tokens.pop();
        }
        punctuation.reverse();

        let words = self.words(&tokens, language)?;
        self.read(words, punctuation)
    }

    /// The lexicon's reading of each token, or the first one it does not have.
    fn words(
        &self,
        tokens: &[(String, TokenKind)],
        language: &LanguageTag,
    ) -> Result<Vec<Word>, LanguageError> {
        let mut words = Vec::new();
        for (form, kind) in tokens {
            if *kind != TokenKind::Word {
                return Err(LanguageError::new(format!(
                    "{form:?} is not a word, so it cannot be read as one"
                )));
            }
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
            words.push(Word {
                form: form.clone(),
                lemma: matched.headword,
                upos,
                features: matched.features,
            });
        }
        Ok(words)
    }

    /// The clause: a subject, then a copula or a verb, then at most one
    /// complement.
    fn read(
        &self,
        words: Vec<Word>,
        punctuation: Vec<String>,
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
                span: None,
                misc: None,
                morphemes: Vec::new(),
            })
            .collect();

        let mut at = 0;
        let subject = self.noun_phrase(&words, &mut nodes, &mut at)?;

        let Some(verb) = words.get(at) else {
            return Err(LanguageError::new(format!(
                "the sentence ends after {:?}, with no predicate",
                forms[subject]
            )));
        };
        match verb.upos {
            // A copula: the predicate is what is said of the subject, and in
            // the dependency layer it is the root with the copula below it.
            UPos::Aux => {
                let cop = at;
                at += 1;
                let predicate = match words.get(at).map(|word| word.upos) {
                    Some(UPos::Adj) => {
                        let adjective = at;
                        at += 1;
                        adjective
                    }
                    Some(UPos::Noun | UPos::Propn | UPos::Det | UPos::Num) => {
                        self.noun_phrase(&words, &mut nodes, &mut at)?
                    }
                    _ => {
                        return Err(LanguageError::new(format!(
                            "{copula:?} is followed by nothing that can be said of {:?}",
                            forms[subject],
                            copula = forms[cop]
                        )));
                    }
                };
                self.attach(&mut nodes, subject, predicate, UniversalRelation::Nsubj);
                self.attach(&mut nodes, cop, predicate, UniversalRelation::Cop);
                nodes[predicate].head = None;
                nodes[predicate].relation = "root".parse().expect("a relation");
                self.finish(&forms, words.len(), nodes, at, predicate, punctuation)
            }
            UPos::Verb => {
                let verb = at;
                at += 1;
                self.attach(&mut nodes, subject, verb, UniversalRelation::Nsubj);
                nodes[verb].head = None;
                nodes[verb].relation = "root".parse().expect("a relation");
                // One complement, if there is one: a noun phrase is the
                // object, an adposition starts a prepositional phrase.
                match words.get(at).map(|word| word.upos) {
                    Some(UPos::Adp) => {
                        let phrase = self.adpositional_phrase(&words, &mut nodes, &mut at)?;
                        self.attach(&mut nodes, phrase, verb, UniversalRelation::Obl);
                    }
                    Some(UPos::Det | UPos::Noun | UPos::Propn | UPos::Adj | UPos::Num) => {
                        let object = self.noun_phrase(&words, &mut nodes, &mut at)?;
                        self.attach(&mut nodes, object, verb, UniversalRelation::Obj);
                    }
                    Some(_) => {
                        return Err(LanguageError::new(format!(
                            "{:?} is followed by {:?}, which this reader cannot place",
                            forms[verb], forms[at]
                        )));
                    }
                    None => {}
                }
                self.finish(&forms, words.len(), nodes, at, verb, punctuation)
            }
            _ => Err(LanguageError::new(format!(
                "{:?} is a {:?}, where a verb or a copula belongs",
                forms[at], verb.upos
            ))),
        }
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
        punctuation: Vec<String>,
    ) -> Result<DependencyAnalysis, LanguageError> {
        if at < words_len {
            return Err(LanguageError::new(format!(
                "this reader cannot place {:?} after the clause",
                forms[at]
            )));
        }
        for symbol in punctuation {
            nodes.push(SyntacticWord {
                form: symbol,
                lemma: None,
                upos: UPos::Punct,
                xpos: None,
                features: Vec::new(),
                head: Some(root),
                relation: "punct".parse().expect("a relation"),
                span: None,
                misc: None,
                morphemes: Vec::new(),
            });
        }
        Ok(DependencyAnalysis {
            words: nodes,
            multiword_tokens: Vec::new(),
        })
    }

    /// A noun phrase: determiners, numbers and adjectives before a noun, and
    /// adjectives after it. Returns the index of the noun.
    fn noun_phrase(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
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
            .is_some_and(|word| matches!(word.upos, UPos::Noun | UPos::Propn))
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
        Ok(noun)
    }

    /// A prepositional phrase: an adposition and a noun phrase. Returns the
    /// noun, with the adposition hanging from it as `case`.
    fn adpositional_phrase(
        &self,
        words: &[Word],
        nodes: &mut [SyntacticWord],
        at: &mut usize,
    ) -> Result<usize, LanguageError> {
        let adposition = *at;
        *at += 1;
        let noun = self.noun_phrase(words, nodes, at)?;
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

#[cfg(test)]
mod tests {
    use super::Chunker;
    use crate::{Catalog, LanguageProfile, Realizer};
    use uast_core::{Inflection, LanguageTag, Lexeme, Spelling, UPos};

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
        let analysis = Chunker::new(&catalog)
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
        let analysis = Chunker::new(&catalog)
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
        let analysis = Chunker::new(&catalog)
            .analyse(source, &tag("en"))
            .expect("it reads");
        let written = Realizer::new(&catalog)
            .realize(&analysis, &tag("en"), &LanguageProfile::english())
            .expect("it writes");
        assert_eq!(written.text, source);
    }

    #[test]
    fn a_sentence_it_cannot_place_is_refused() {
        let catalog = english();
        let chunker = Chunker::new(&catalog);
        // No subject: the clause starts with its verb.
        let error = chunker
            .analyse("Sat on the mat.", &tag("en"))
            .expect_err("no subject");
        assert!(error.to_string().contains("noun phrase"), "{error}");
        // A word the lexicon does not have.
        let error = chunker
            .analyse("The dog is big.", &tag("en"))
            .expect_err("no such word");
        assert!(error.to_string().contains("dog"), "{error}");
    }
}
