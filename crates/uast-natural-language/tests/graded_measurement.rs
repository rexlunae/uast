//! The §6 measurement of the graded language score (AT-6): the scorer's half.
//!
//! §6 asks for four numbers on labelled passages: naming accuracy on
//! single-language passages, log loss and Brier over the fit vector, span
//! attribution precision and recall on mixed-language passages with known
//! boundaries, and the quality of what it declines to decide.
//!
//! This run measures the three the scorer owns, over the natural-language
//! corpus beside this test (`tests/corpus/`, seventeen languages, one file per
//! language in `00-manifest.tsv`), read through `nl_corpus`. Span attribution
//! needs window segmentation, which is `sllm-parse`'s `identify` and not this
//! crate's; it is measured there, over mixed passages built from the §10.7
//! fixtures, and recorded beside these numbers in `sllm`'s experiment log.
//!
//! The run is a measurement, not a gate: it prints the numbers and asserts
//! only that the corpus is there. Record the numbers with the command that
//! produced them:
//!
//! ```text
//! cargo test -p uast-natural-language --test graded_measurement -- --ignored --nocapture
//! ```

mod nl_corpus;

use nl_corpus as corpus;

use uast_core::LanguageTag;
use uast_natural_language::NaturalLanguageParser;

/// The smallest probability the log loss charges for a language the fits do
/// not report: `1e-6`, one part per million, the scale's own step.
const FLOOR_PROBABILITY: f64 = 1e-6;

/// Every corpus line of every manifest language, as `(tag, text)`.
fn labelled_passages() -> Vec<(LanguageTag, &'static str)> {
    let mut passages = Vec::new();
    for entry in corpus::manifest() {
        let tag = corpus::tag(entry.tag);
        for text in corpus::texts(entry.file) {
            passages.push((tag.clone(), text));
        }
    }
    passages
}

/// Passages nothing could decide: single letters, digit runs, punctuation,
/// white space and ASCII nonsense. These are §6.4's "genuinely undecidable".
fn undecidable_passages() -> Vec<&'static str> {
    vec![
        "a",
        "ß",
        "ı",
        "x",
        "12345",
        "007",
        "!!! ...",
        "  ",
        "\n\n",
        "Zqxv wlrp bnt.",
        "qzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzxqzx",
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    ]
}

/// The average of `values`, or zero when there are none.
fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

#[test]
#[ignore = "measurement: run with --ignored --nocapture and record the numbers"]
fn section6_measurement_of_the_graded_score() {
    let passages = labelled_passages();
    assert!(!passages.is_empty(), "the corpus names no labelled passage");

    // §6.1 naming accuracy on single-language passages. `decided` is the claim
    // the scorer makes; `leader` is the best fit whether or not it is a claim;
    // `ranked` is the legacy hypothesis ranking, the signal the binary
    // `is_decided` baseline was read from (AT-5, recorded as fixture data).
    let mut decided_correct = 0usize;
    let mut decided = 0usize;
    let mut leader_correct = 0usize;
    let mut ranked_correct = 0usize;
    let mut log_losses = Vec::new();
    let mut briers = Vec::new();
    // Per-language tallies, in manifest order: lines, decided right, led right.
    let mut per_language: Vec<(&str, usize, usize, usize)> = corpus::manifest()
        .iter()
        .map(|entry| (entry.tag, 0usize, 0usize, 0usize))
        .collect();
    for (tag, text) in &passages {
        let graded = NaturalLanguageParser::grade(*text);
        if graded.is_decided() {
            decided += 1;
        }
        let decided_right = graded.decided_language() == Some(tag);
        if decided_right {
            decided_correct += 1;
        }
        let led_right = graded.leader().map(|fit| &fit.language) == Some(tag);
        if led_right {
            leader_correct += 1;
        }
        if let Some(tally) = per_language
            .iter_mut()
            .find(|(code, _, _, _)| *code == tag.as_str())
        {
            tally.1 += 1;
            tally.2 += usize::from(decided_right);
            tally.3 += usize::from(led_right);
        }
        if NaturalLanguageParser::parse(*text)
            .best()
            .map(|hypothesis| hypothesis.tag())
            == Some(tag)
        {
            ranked_correct += 1;
        }
        // §6.2 graded accuracy: log loss and the multiclass Brier score over the
        // fit vector, normalized to a distribution over the languages it
        // reports. A fit is "parts per million of the best possible fit" and
        // §6 itself asks for these two scores over the vector rather than only
        // top-1, so the vector is read as the distribution it would have to be
        // for either score to mean anything (§3.4: it is not a calibrated
        // probability). A language the fits omit has probability zero.
        let reported: u64 = graded.fits.iter().map(|fit| u64::from(fit.fit_ppm)).sum();
        let probability = if reported == 0 {
            0.0
        } else {
            f64::from(graded.fit_ppm(tag)) / reported as f64
        };
        log_losses.push(-probability.max(FLOOR_PROBABILITY).ln());
        let mut brier = 0.0;
        for fit in &graded.fits {
            let p = f64::from(fit.fit_ppm) / reported.max(1) as f64;
            let y = if &fit.language == tag { 1.0 } else { 0.0 };
            brier += (p - y) * (p - y);
        }
        if graded.fit_ppm(tag) == 0 {
            // The true language is reported with probability zero, so its
            // Brier term is (0 - 1)^2.
            brier += 1.0;
        }
        briers.push(brier);
    }
    let total = passages.len() as f64;
    println!(
        "SECTION6 corpus passages={} languages={}",
        passages.len(),
        corpus::manifest().len()
    );
    println!(
        "SECTION6 naming decided_correct={:.4} leader_correct={:.4} ranked_correct={:.4} decided_share={:.4} ({}/{})",
        decided_correct as f64 / total,
        leader_correct as f64 / total,
        ranked_correct as f64 / total,
        decided as f64 / total,
        decided_correct,
        passages.len(),
    );
    println!(
        "SECTION6 graded log_loss={:.4} brier={:.4}",
        mean(&log_losses),
        mean(&briers)
    );
    for (tag, lines, decided_right, led_right) in &per_language {
        println!(
            "SECTION6 language tag={tag} lines={lines} decided_right={decided_right} led_right={led_right}"
        );
    }

    // §6.4 abstention quality: of the passages the scorer declines to decide,
    // what share are genuinely undecidable rather than merely hard. A passage
    // of real text is "merely hard"; the undecidable set is single letters,
    // digits, punctuation, white space and ASCII nonsense.
    let undecidable = undecidable_passages();
    let mut refused_undecidable = 0usize;
    for text in &undecidable {
        if !NaturalLanguageParser::grade(*text).is_decided() {
            refused_undecidable += 1;
        }
    }
    let mut refused_hard = 0usize;
    for (_, text) in &passages {
        if !NaturalLanguageParser::grade(*text).is_decided() {
            refused_hard += 1;
        }
    }
    let abstained = refused_undecidable + refused_hard;
    println!(
        "SECTION6 abstention abstentions={} genuinely_undecidable={} merely_hard={} share_genuine={:.4} undecidable_refused={}/{}",
        abstained,
        refused_undecidable,
        refused_hard,
        refused_undecidable as f64 / abstained.max(1) as f64,
        refused_undecidable,
        undecidable.len(),
    );
}
