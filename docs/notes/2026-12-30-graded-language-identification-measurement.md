# The graded language score, measured (§6)

The first §6 measurement of the graded language score (`FF-1`…`FF-7` of
`sllm`'s `docs/research/graded-language-identification.md`, §10.7 AT-6): the
scorer's half, in `uast`. Span attribution (§6.3) needs window segmentation,
which is `sllm-parse`'s `identify`, and is measured beside these numbers in
`sllm`'s experiment log.

## What was run

| | |
|---|---|
| Command | `cargo test -p uast-natural-language --test graded_measurement -- --ignored --nocapture` |
| Revision | `feat/graded-language-id` after FF-7 (this change) |
| Toolchain | rustc 1.99.0 (b940084d7 2026-09-28), cargo 1.99.0 (5f94df478 2026-08-27), `x86_64-unknown-linux-gnu`, debug profile |
| Corpus | `crates/uast-natural-language/tests/corpus/` — the 17 languages of `00-manifest.tsv`, 176 passages |
| Split | none: nothing is trained, so the corpus is reported whole rather than split |
| Harness | `crates/uast-natural-language/tests/graded_measurement.rs` |

The corpus is the repository's own natural-language corpus (Arabic, German,
English, Spanish, Indonesian, Japanese, Korean, Swahili, Chinese, Greek,
Hebrew, Hindi, Khmer, Burmese, Russian, Thai, Lao), which is a fixture set and
not a held-out corpus: 17 of the catalogue's 749 languages, and no test split.
It is the largest labelled set in the workspace, so it is what §6 is measured
on for v1, and the numbers say so.

## Numbers

**§6.1 naming accuracy** on the 176 single-language passages:

| signal | correct | share |
|---|---|---|
| graded decision (`fits.decided_language()`) | 90/176 | 0.5114 |
| graded leader (`fits.leader()`, decided or not) | 127/176 | 0.7216 |
| legacy ranking (`hypotheses.best()`), the signal the binary `is_decided` baseline was read from | 103/176 | 0.5852 |
| decisions made | 93/176 | 0.5284 |

Three decisions were wrong (93 decided, 90 right). The graded leader is right
four points more often than the ranking, and the decisions are conservative: a
decision is only made where a closed-class word or a script claim clears the
floor and the margin.

**§6.2 graded accuracy** over the fit vector (normalized to a distribution over
the languages each vector reports, because a fit is "parts per million of the
best possible fit" and §3.4 says it is not a calibrated probability):

| metric | value |
|---|---|
| log loss (per passage, true language, floor `1e-6`) | 3.8202 |
| Brier (multiclass, reported languages, omitted true language `+1`) | 0.6313 |

**§6.4 abstention quality** — 95 abstentions over the corpus plus a 12-passage
undecidable set (single letters, digit runs, punctuation, white space, ASCII
nonsense):

| | count |
|---|---|
| abstentions | 95 |
| genuinely undecidable | 12 |
| merely hard (real single-language text) | 83 |
| share genuine | 0.1263 |
| undecidable passages refused | 12/12 |

Only one abstention in eight is a passage nothing could decide: the other 83
are real text the score declines. The 12/12 refusal is the good half — no
undecidable passage was given a decision.

## Per language

`lines` are corpus passages, `decided_right` the graded decisions that named the
label, `led_right` the passages whose best fit was the label — the three numbers
the harness prints per language and nothing it does not.

| tag | lines | decided_right | led_right |
|---|---|---|---|
| ar | 16 | 0 | 16 |
| de | 10 | 8 | 8 |
| en | 19 | 15 | 18 |
| es | 15 | 7 | 14 |
| id | 12 | 0 | 0 |
| ja | 16 | 15 | 16 |
| ko | 13 | 13 | 13 |
| sw | 11 | 0 | 0 |
| zh | 14 | 5 | 8 |
| el | 6 | 6 | 6 |
| he | 7 | 0 | 7 |
| hi | 7 | 0 | 0 |
| km | 6 | 6 | 6 |
| my | 6 | 0 | 0 |
| ru | 6 | 3 | 3 |
| th | 7 | 7 | 7 |
| lo | 5 | 5 | 5 |

Four of the seventeen languages are never named by a decision (Indonesian,
Swahili, Hindi, Burmese) and two more are led but never decided (Arabic,
Hebrew). The causes are in the data, not in FF-4:

- Indonesian and Swahili and Hindi have no script claim and no letter profile in
  the catalogue, so `phi_script` and `phi_ortho` are zero for them and a content
  word alone gives `phi_lex = 83_333` (`id` scored 37_037 in the parser's own
  tests).
- Arabic is led on every passage (`phi_ortho = 1_000_000`, Arabic script claimed
  by many languages) but has no closed-class list in the shipped data, so
  `phi_lex = 0` and the fit stays under the `460_000` floor. Hebrew is the same.
- Burmese is written without spaces and its script is claimed by several
  languages.

§7 step 4's `phi_gram` and a wider closed-class list are what move these; v1
reports them as abstentions, which is what §6.4 asks to be able to see.

## What was not measured

- **§6.3 span attribution** — measured in `sllm-parse` over mixed passages built
  from the §10.7 fixtures (`crates/sllm-parse/tests/graded_language.rs`,
  `section6_span_attribution_measurement`, run with `--ignored --nocapture`),
  recorded in `sllm`'s `docs/experiment-log.md`.
- **A catalogue-wide held-out corpus** — 17 of 749 languages, no split. A
  catalogue-wide corpus is a corpus-build task, not a scorer change.
