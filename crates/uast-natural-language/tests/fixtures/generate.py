"""Emit CoNLL-U blocks for a clause/phrase-reading fixture corpus.

Each entry: (id, tokens, comment) where tokens are
(form, lemma, upos, feats, head_index, deprel). 1-based ids; head 0 = root.
"""

S = []

def add(sid, comment, toks):
    S.append((sid, comment, toks))

# 1. Simple intransitive.
add("simple-intransitive", "One clause, one phrase: subject and intransitive verb.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 3, "nsubj"),
    ("barked", "bark", "VERB", "Tense=Past", 0, "root"),
])

# 2. Transitive with an object NP.
add("transitive-object", "A direct object introduces a second noun phrase.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 3, "nsubj"),
    ("chased", "chase", "VERB", "Tense=Past", 0, "root"),
    ("the", "the", "DET", "_", 5, "det"),
    ("cat", "cat", "NOUN", "Number=Sing", 3, "obj"),
])

# 3. Adjective inside the subject NP: AdjP inside an NP.
add("adjective-in-subject", "An adjective makes a sub-phrase inside the subject NP.", [
    ("The", "the", "DET", "_", 3, "det"),
    ("tall", "tall", "ADJ", "Degree=Pos", 3, "amod"),
    ("man", "man", "NOUN", "Number=Sing", 4, "nsubj"),
    ("laughed", "laugh", "VERB", "Tense=Past", 0, "root"),
])

# 4. Prepositional phrase: PP with its own governed noun.
add("prepositional-phrase", "A PP is a phrase of its own, attached as an oblique.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 4, "nsubj"),
    ("slept", "sleep", "VERB", "Tense=Past", 0, "root"),
    ("in", "in", "ADP", "_", 6, "case"),
    ("the", "the", "DET", "_", 6, "det"),
    ("garden", "garden", "NOUN", "Number=Sing", 3, "obl"),
])

# 5. Adverb: AdvP as a modifier.
add("adverb-modifier", "An adverb is an AdvP, a one-word phrase.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 4, "nsubj"),
    ("barked", "bark", "VERB", "Tense=Past", 0, "root"),
    ("loudly", "loudly", "ADV", "_", 3, "advmod"),
])

# 6. Relative clause inside the subject: a clause inside a phrase.
add("relative-clause", "A relative clause sits inside the subject NP, so a clause is nested in a phrase.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 5, "nsubj"),
    ("that", "that", "PRON", "PronType=Rel", 5, "nsubj"),
    ("barked", "bark", "VERB", "Tense=Past", 2, "acl:relcl"),
    ("ran", "run", "VERB", "Tense=Past", 0, "root"),
])

# 7. Coordination of two clauses.
add("coordinate-clauses", "A conjunction joins a second clause, which is a clause, not a phrase.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 3, "nsubj"),
    ("ran", "run", "VERB", "Tense=Past", 0, "root"),
    ("and", "and", "CCONJ", "_", 6, "cc"),
    ("then", "then", "ADV", "_", 6, "advmod"),
    ("slept", "sleep", "VERB", "Tense=Past", 3, "conj"),
])

# 8. Adverbial clause: a subordinate clause with a marker.
add("adverbial-clause", "A marked subordinate clause is an advcl, a clause child of the main clause.", [
    ("She", "she", "PRON", "PronType=Prs", 2, "nsubj"),
    ("left", "leave", "VERB", "Tense=Past", 0, "root"),
    ("when", "when", "SCONJ", "_", 6, "mark"),
    ("the", "the", "DET", "_", 5, "det"),
    ("bell", "bell", "NOUN", "Number=Sing", 6, "nsubj"),
    ("rang", "ring", "VERB", "Tense=Past", 2, "advcl"),
])

# 9. Copular: a predicate nominal, no verb.
add("copular-nominal", "A copula makes the predicate a nominal; the noun is the root.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 4, "nsubj"),
    ("is", "be", "AUX", "Tense=Pres", 4, "cop"),
    ("tired", "tired", "ADJ", "Degree=Pos", 0, "root"),
])

# 10. Two coordinated noun phrases in object position.
add("coordinate-noun-phrases", "Coordination inside a phrase: two NPs joined under one obj.", [
    ("The", "the", "DET", "_", 2, "det"),
    ("dog", "dog", "NOUN", "Number=Sing", 3, "nsubj"),
    ("saw", "see", "VERB", "Tense=Past", 0, "root"),
    ("the", "the", "DET", "_", 5, "det"),
    ("cat", "cat", "NOUN", "Number=Sing", 3, "obj"),
    ("and", "and", "CCONJ", "_", 8, "cc"),
    ("the", "the", "DET", "_", 8, "det"),
    ("bird", "bird", "NOUN", "Number=Sing", 5, "conj"),
])

# 11. Deep nesting: PP inside the object NP.
add("pp-inside-object", "A PP attaches inside the object NP, giving a phrase inside a phrase.", [
    ("She", "she", "PRON", "PronType=Prs", 2, "nsubj"),
    ("read", "read", "VERB", "Tense=Past", 0, "root"),
    ("the", "the", "DET", "_", 4, "det"),
    ("letter", "letter", "NOUN", "Number=Sing", 2, "obj"),
    ("from", "from", "ADP", "_", 6, "case"),
    ("her", "she", "PRON", "PronType=Prs", 4, "nmod"),
])

# 12. Two clauses with an adverb in each: separates clause and phrase spans.
add("two-clauses-one-adverb", "Two clauses, each with its own adverb: the phrase spans must not cross the clause boundary.", [
    ("He", "he", "PRON", "PronType=Prs", 3, "nsubj"),
    ("quickly", "quickly", "ADV", "_", 3, "advmod"),
    ("ran", "run", "VERB", "Tense=Past", 0, "root"),
    ("and", "and", "CCONJ", "_", 6, "cc"),
    ("she", "she", "PRON", "PronType=Prs", 6, "nsubj"),
    ("slowly", "slowly", "ADV", "_", 7, "advmod"),
    ("walked", "walk", "VERB", "Tense=Past", 3, "conj"),
])

def block(sid, comment, toks):
    lines = [f"# sent_id = {sid}", f"# text = {' '.join(t[0] for t in toks)}", f"# note = {comment}"]
    for i, (form, lemma, upos, feats, head, deprel) in enumerate(toks, start=1):
        lines.append(f"{i}\t{form}\t{lemma}\t{upos}\t_\t{feats}\t{head}\t{deprel}\t_\t_")
    return "\n".join(lines)

print("\n\n".join(block(i, c, t) for i, c, t in S))
print()
