//! Deterministic Japanese verb and i-adjective conjugation and de-inflection.
//!
//! Covers Godan (all 9 consonant rows plus `行く` and `ある`), Ichidan (including
//! single-kanji stems), irregular `する` / `来る`, and i-adjectives (including
//! `いい`/`よい`). Used in both directions:
//! - **Analysis** (`JapaneseMorphology`): reverse de-inflection recovers
//!   `(lemma, UPos, features)` for any conjugated verb or adjective whose
//!   dictionary headword exists in the loaded catalog.
//! - **Realization** (`Realizer::select_form`): forward conjugation generates
//!   the target Japanese surface form for `Tense`, `Polarity`, `Polite`, `Mood`,
//!   `Aspect`, `Voice`, and `VerbForm`.

use uast_core::{Feature, FeatureName, UPos};

/// One deterministic de-inflection candidate for a Japanese surface form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deinflected {
    pub(crate) lemma: String,
    pub(crate) upos: UPos,
    pub(crate) features: Vec<Feature>,
    /// Byte offset inside the surface form where the inflectional suffix begins.
    /// Zero when the entire surface is irregular/suppletive (`した`, `きた`).
    pub(crate) stem_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GodanRow {
    U,
    Ku,
    Gu,
    Su,
    Tsu,
    Nu,
    Bu,
    Mu,
    Ru,
}

impl GodanRow {
    const ALL: [Self; 9] = [
        Self::U,
        Self::Ku,
        Self::Gu,
        Self::Su,
        Self::Tsu,
        Self::Nu,
        Self::Bu,
        Self::Mu,
        Self::Ru,
    ];

    fn from_u(ch: char) -> Option<Self> {
        match ch {
            'う' => Some(Self::U),
            'く' => Some(Self::Ku),
            'ぐ' => Some(Self::Gu),
            'す' => Some(Self::Su),
            'つ' => Some(Self::Tsu),
            'ぬ' => Some(Self::Nu),
            'ぶ' => Some(Self::Bu),
            'む' => Some(Self::Mu),
            'る' => Some(Self::Ru),
            _ => None,
        }
    }

    fn u(self) -> char {
        match self {
            Self::U => 'う',
            Self::Ku => 'く',
            Self::Gu => 'ぐ',
            Self::Su => 'す',
            Self::Tsu => 'つ',
            Self::Nu => 'ぬ',
            Self::Bu => 'ぶ',
            Self::Mu => 'む',
            Self::Ru => 'る',
        }
    }

    fn a(self) -> char {
        match self {
            Self::U => 'わ',
            Self::Ku => 'か',
            Self::Gu => 'が',
            Self::Su => 'さ',
            Self::Tsu => 'た',
            Self::Nu => 'な',
            Self::Bu => 'ば',
            Self::Mu => 'ま',
            Self::Ru => 'ら',
        }
    }

    fn i(self) -> char {
        match self {
            Self::U => 'い',
            Self::Ku => 'き',
            Self::Gu => 'ぎ',
            Self::Su => 'し',
            Self::Tsu => 'ち',
            Self::Nu => 'に',
            Self::Bu => 'び',
            Self::Mu => 'み',
            Self::Ru => 'り',
        }
    }

    fn e(self) -> char {
        match self {
            Self::U => 'え',
            Self::Ku => 'け',
            Self::Gu => 'げ',
            Self::Su => 'せ',
            Self::Tsu => 'て',
            Self::Nu => 'ね',
            Self::Bu => 'べ',
            Self::Mu => 'め',
            Self::Ru => 'れ',
        }
    }

    fn te_suffix(self) -> (&'static str, bool) {
        // Returns (euphonic stem char, voiced `だ`/`で`/`じゃう`).
        match self {
            Self::U | Self::Tsu | Self::Ru => ("っ", false),
            Self::Ku => ("い", false),
            Self::Gu => ("い", true),
            Self::Su => ("し", false),
            Self::Nu | Self::Bu | Self::Mu => ("ん", true),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerbClass {
    Suru,
    Kuru,
    Iku,
    Ichidan,
    Godan(GodanRow),
}

const SINGLE_KANJI_ICHIDAN: &[&str] = &[
    "見る", "着る", "煮る", "似る", "居る", "射る", "鋳る", "寝る", "出る", "得る", "経る", "診る",
    "観る", "看る",
];

const GODAN_IRU_ERU_EXCEPTIONS: &[&str] = &[
    "帰る",
    "走る",
    "入る",
    "切る",
    "知る",
    "要る",
    "減る",
    "滑る",
    "喋る",
    "蹴る",
    "限る",
    "握る",
    "焦る",
    "混じる",
    "散る",
    "照る",
    "茂る",
    "練る",
    "参る",
    "蘇る",
    "裏切る",
    "遮る",
    "かえる",
    "はしる",
    "はいる",
    "きる",
    "しる",
    "へる",
    "すべる",
    "しゃべる",
    "ける",
    "かぎる",
    "にぎる",
    "あせる",
    "ちる",
    "てる",
    "しげる",
    "ねる",
    "まいる",
];

fn is_i_or_e_kana(ch: char) -> bool {
    matches!(
        ch,
        'い' | 'き'
            | 'ぎ'
            | 'し'
            | 'じ'
            | 'ち'
            | 'ぢ'
            | 'に'
            | 'ひ'
            | 'び'
            | 'ぴ'
            | 'み'
            | 'り'
            | 'え'
            | 'け'
            | 'げ'
            | 'せ'
            | 'ぜ'
            | 'て'
            | 'で'
            | 'ね'
            | 'へ'
            | 'べ'
            | 'ぺ'
            | 'め'
            | 'れ'
    )
}

fn is_cjk_or_katakana(ch: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&ch) || ('\u{30A0}'..='\u{30FF}').contains(&ch)
}

fn classify_verb(lemma: &str) -> Option<(VerbClass, &str)> {
    if lemma == "する" {
        return Some((VerbClass::Suru, ""));
    }
    if let Some(prefix) = lemma.strip_suffix("する")
        && prefix.chars().last().is_some_and(is_cjk_or_katakana)
    {
        return Some((VerbClass::Suru, prefix));
    }
    if lemma == "来る" || lemma == "くる" {
        return Some((VerbClass::Kuru, ""));
    }
    if lemma == "行く" || lemma == "いく" {
        let stem = lemma.strip_suffix('く')?;
        return Some((VerbClass::Iku, stem));
    }
    let last = lemma.chars().last()?;
    let stem = &lemma[..lemma.len() - last.len_utf8()];
    if stem.is_empty() {
        return None;
    }
    if last == 'る' {
        if SINGLE_KANJI_ICHIDAN.contains(&lemma) {
            return Some((VerbClass::Ichidan, stem));
        }
        if !GODAN_IRU_ERU_EXCEPTIONS.contains(&lemma)
            && stem.chars().last().is_some_and(is_i_or_e_kana)
        {
            return Some((VerbClass::Ichidan, stem));
        }
        return Some((VerbClass::Godan(GodanRow::Ru), stem));
    }
    let row = GodanRow::from_u(last)?;
    Some((VerbClass::Godan(row), stem))
}

fn feature_has(features: &[Feature], name: &str, value: &str) -> bool {
    features
        .iter()
        .any(|f| f.name.as_str() == name && f.values.iter().any(|v| v.as_str() == value))
}

fn feat(spec: &str) -> Feature {
    spec.parse().expect("valid UD feature literal")
}

/// Forward deterministic Japanese inflection for verbs and i-adjectives.
///
/// Returns `None` when `lemma` is not a conjugable Japanese verb or i-adjective,
/// or when `features` requests an unsupported morphological combination.
pub(crate) fn inflect(lemma: &str, upos: UPos, features: &[Feature]) -> Option<String> {
    match upos {
        UPos::Adj => inflect_i_adjective(lemma, features),
        UPos::Verb => inflect_verb(lemma, features),
        _ => None,
    }
}

fn validate_japanese_features(features: &[Feature], allow_verb_only: bool) -> bool {
    for f in features {
        let ok = match f.name.as_str() {
            "Tense" => f
                .values
                .iter()
                .all(|v| matches!(v.as_str(), "Pres" | "Past")),
            "Polarity" => f.values.iter().all(|v| matches!(v.as_str(), "Pos" | "Neg")),
            "Polite" => f
                .values
                .iter()
                .all(|v| matches!(v.as_str(), "Infm" | "Form")),
            "Mood" => f.values.iter().all(|v| {
                if allow_verb_only {
                    matches!(v.as_str(), "Ind" | "Int" | "Pot" | "Cnd" | "Des" | "Imp")
                } else {
                    matches!(v.as_str(), "Ind" | "Int" | "Cnd")
                }
            }),
            "VerbForm" => f.values.iter().all(|v| {
                if allow_verb_only {
                    matches!(v.as_str(), "Fin" | "Conv")
                } else {
                    matches!(v.as_str(), "Fin" | "Conv" | "Inf")
                }
            }),
            "Aspect" => {
                allow_verb_only
                    && f.values
                        .iter()
                        .all(|v| matches!(v.as_str(), "Perf" | "Prog"))
            }
            "Voice" => {
                allow_verb_only
                    && f.values
                        .iter()
                        .all(|v| matches!(v.as_str(), "Act" | "Pass" | "Cau"))
            }
            // Non-Japanese inflectional categories (such as Person/Number) are
            // ignored here and filtered by `LanguageProfile::japanese().inflects`.
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

fn inflect_i_adjective(lemma: &str, features: &[Feature]) -> Option<String> {
    if !crate::translate::is_japanese_i_adjective(lemma) {
        return None;
    }
    if !validate_japanese_features(features, false) {
        return None;
    }
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let conv = feature_has(features, "VerbForm", "Conv");
    let inf = feature_has(features, "VerbForm", "Inf");
    let polite = feature_has(features, "Polite", "Form");
    let cnd = feature_has(features, "Mood", "Cnd");

    if !neg && !past && !conv && !inf && !polite && !cnd {
        return Some(lemma.to_string());
    }
    let stem = if lemma == "いい" {
        "よ"
    } else {
        lemma.strip_suffix('い')?
    };
    if inf {
        return if !neg && !past && !conv && !polite && !cnd {
            Some(format!("{stem}く"))
        } else {
            None
        };
    }
    if cnd {
        return match (neg, past, conv, polite) {
            (false, false, false, false) => Some(format!("{stem}ければ")),
            (true, false, false, false) => Some(format!("{stem}くなければ")),
            _ => None,
        };
    }
    let form = match (neg, past, conv, polite) {
        (false, false, false, true) => format!("{lemma}です"),
        (false, false, true, false) => format!("{stem}くて"),
        (false, true, false, false) => format!("{stem}かった"),
        (false, true, false, true) => format!("{stem}かったです"),
        (true, false, false, false) => format!("{stem}くない"),
        (true, false, false, true) => format!("{stem}くないです"),
        (true, false, true, false) => format!("{stem}くなくて"),
        (true, true, false, false) => format!("{stem}くなかった"),
        (true, true, false, true) => format!("{stem}くなかったです"),
        _ => return None,
    };
    Some(form)
}

fn verb_a_stem(lemma: &str, class: VerbClass, stem: &str) -> String {
    match class {
        VerbClass::Suru => format!("{stem}し"),
        VerbClass::Kuru => {
            if lemma.starts_with('来') {
                "来".to_string()
            } else {
                "こ".to_string()
            }
        }
        VerbClass::Iku => format!("{stem}か"),
        VerbClass::Ichidan => stem.to_string(),
        VerbClass::Godan(row) => format!("{stem}{}", row.a()),
    }
}

fn inflect_verb(lemma: &str, features: &[Feature]) -> Option<String> {
    let (class, stem) = classify_verb(lemma)?;
    if !validate_japanese_features(features, true) {
        return None;
    }
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let polite = feature_has(features, "Polite", "Form");
    let pot = feature_has(features, "Mood", "Pot");
    let cnd = feature_has(features, "Mood", "Cnd");
    let des = feature_has(features, "Mood", "Des");
    let imp = feature_has(features, "Mood", "Imp");
    let conv = feature_has(features, "VerbForm", "Conv");
    let perf = feature_has(features, "Aspect", "Perf");
    let prog = feature_has(features, "Aspect", "Prog");
    let pass = feature_has(features, "Voice", "Pass");
    let cau = feature_has(features, "Voice", "Cau");

    // Plain non-past citation form.
    if !neg
        && !past
        && !polite
        && !pot
        && !cnd
        && !des
        && !imp
        && !conv
        && !perf
        && !prog
        && !pass
        && !cau
    {
        return Some(lemma.to_string());
    }

    // Plain imperative (`読め`/`見ろ`/`行け`/`しろ`/`来い`) and negative
    // prohibitive (`読むな`/`見るな`/`行くな`/`するな`/`来るな`).
    if imp {
        if past || polite || pot || cnd || des || conv || perf || prog || pass || cau {
            return None;
        }
        if neg {
            return Some(format!("{lemma}な"));
        }
        let form = match class {
            VerbClass::Suru => format!("{stem}しろ"),
            VerbClass::Kuru => {
                if lemma.starts_with('来') {
                    "来い".to_string()
                } else {
                    "こい".to_string()
                }
            }
            VerbClass::Iku => format!("{stem}け"),
            VerbClass::Ichidan => format!("{stem}ろ"),
            VerbClass::Godan(row) => format!("{stem}{}", row.e()),
        };
        return Some(form);
    }

    // Special case: `ある` plain negative (`ない`/`なかった`/`なくて`/`なければ`).
    if lemma == "ある" && neg && !polite && !pot && !des && !perf && !prog && !pass && !cau {
        return match (cnd, conv, past) {
            (true, false, false) => Some("なければ".to_string()),
            (false, true, false) => Some("なくて".to_string()),
            (false, false, false) => Some("ない".to_string()),
            (false, false, true) => Some("なかった".to_string()),
            _ => None,
        };
    }

    // Desiderative mood (`〜たい`) attaches to the continuative (masu) stem and
    // conjugates as an i-adjective (`読みたい`/`読みたかった`/`読みたくない`/`読みたくなかった`).
    if des {
        if pot || perf || prog || pass || cau {
            return None;
        }
        let i_stem = match class {
            VerbClass::Suru => format!("{stem}し"),
            VerbClass::Kuru => {
                if lemma.starts_with('来') {
                    "来".to_string()
                } else {
                    "き".to_string()
                }
            }
            VerbClass::Iku => format!("{stem}き"),
            VerbClass::Ichidan => stem.to_string(),
            VerbClass::Godan(row) => format!("{stem}{}", row.i()),
        };
        if cnd {
            return match (neg, past, conv, polite) {
                (false, false, false, false) => Some(format!("{i_stem}たければ")),
                (true, false, false, false) => Some(format!("{i_stem}たくなければ")),
                _ => None,
            };
        }
        return match (neg, past, conv, polite) {
            (false, false, false, false) => Some(format!("{i_stem}たい")),
            (false, false, false, true) => Some(format!("{i_stem}たいです")),
            (false, false, true, false) => Some(format!("{i_stem}たくて")),
            (false, true, false, false) => Some(format!("{i_stem}たかった")),
            (false, true, false, true) => Some(format!("{i_stem}たかったです")),
            (true, false, false, false) => Some(format!("{i_stem}たくない")),
            (true, false, false, true) => Some(format!("{i_stem}たくないです")),
            (true, false, true, false) => Some(format!("{i_stem}たくなくて")),
            (true, true, false, false) => Some(format!("{i_stem}たくなかった")),
            (true, true, false, true) => Some(format!("{i_stem}たくなかったです")),
            _ => None,
        };
    }

    // Potential mood conjugates like an Ichidan verb (`読める` -> `読めない`/`読めた`).
    // Never fall through to another branch if an unsupported combination is requested.
    if pot {
        if cnd || perf || prog || pass || cau {
            return None;
        }
        let pot_stem = match class {
            VerbClass::Suru => format!("{stem}でき"),
            VerbClass::Kuru => {
                if lemma.starts_with('来') {
                    "来られ".to_string()
                } else {
                    "こられ".to_string()
                }
            }
            VerbClass::Iku => format!("{stem}け"),
            VerbClass::Ichidan => format!("{stem}られ"),
            VerbClass::Godan(row) => format!("{stem}{}", row.e()),
        };
        return inflect_ichidan_stem(&pot_stem, neg, past, polite, conv);
    }

    // Passive / Causative conjugate like Ichidan verbs.
    if pass || cau {
        if (pass && cau) || cnd || perf || prog {
            return None;
        }
        let derived_stem = if pass {
            match class {
                VerbClass::Suru => format!("{stem}され"),
                VerbClass::Kuru => {
                    if lemma.starts_with('来') {
                        "来られ".to_string()
                    } else {
                        "こられ".to_string()
                    }
                }
                VerbClass::Iku => format!("{stem}かれ"),
                VerbClass::Ichidan => format!("{stem}られ"),
                VerbClass::Godan(row) => format!("{stem}{}れ", row.a()),
            }
        } else {
            match class {
                VerbClass::Suru => format!("{stem}させ"),
                VerbClass::Kuru => {
                    if lemma.starts_with('来') {
                        "来させ".to_string()
                    } else {
                        "こさせ".to_string()
                    }
                }
                VerbClass::Iku => format!("{stem}かせ"),
                VerbClass::Ichidan => format!("{stem}させ"),
                VerbClass::Godan(row) => format!("{stem}{}せ", row.a()),
            }
        };
        return inflect_ichidan_stem(&derived_stem, neg, past, polite, conv);
    }

    // Conditional (`〜ば` affirmative, `〜なければ` negative).
    if cnd {
        if past || polite || conv || perf || prog {
            return None;
        }
        if neg {
            let a_stem = verb_a_stem(lemma, class, stem);
            return Some(format!("{a_stem}なければ"));
        }
        let form = match class {
            VerbClass::Suru => format!("{stem}すれば"),
            VerbClass::Kuru => {
                if lemma.starts_with('来') {
                    "来れば".to_string()
                } else {
                    "くれば".to_string()
                }
            }
            VerbClass::Iku => format!("{stem}けば"),
            VerbClass::Ichidan => format!("{stem}れば"),
            VerbClass::Godan(row) => format!("{stem}{}ば", row.e()),
        };
        return Some(form);
    }

    // Colloquial perfective `〜ちゃう` / `〜じゃう` (`〜てしまう`).
    if perf {
        if prog || neg || polite || conv {
            return None;
        }
        let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
        let tail = match (voiced, past) {
            (false, false) => "ちゃう",
            (false, true) => "ちゃった",
            (true, false) => "じゃう",
            (true, true) => "じゃった",
        };
        return Some(format!("{te_stem}{tail}"));
    }

    // Progressive / resultative aspect (`〜ている` / `〜でいる`, conjugating as Ichidan).
    if prog {
        let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
        let prog_stem = format!("{te_stem}{}い", if voiced { "で" } else { "て" });
        return inflect_ichidan_stem(&prog_stem, neg, past, polite, conv);
    }

    // Converb (`〜て` affirmative, `〜ず` literary negative).
    if conv {
        if past || polite {
            return None;
        }
        if neg {
            let form = match class {
                VerbClass::Suru => format!("{stem}せず"),
                VerbClass::Kuru => {
                    if lemma.starts_with('来') {
                        "来ず".to_string()
                    } else {
                        "こず".to_string()
                    }
                }
                VerbClass::Iku => format!("{stem}かず"),
                VerbClass::Ichidan => format!("{stem}ず"),
                VerbClass::Godan(row) => format!("{stem}{}ず", row.a()),
            };
            return Some(form);
        }
        let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
        return Some(format!("{te_stem}{}", if voiced { "で" } else { "て" }));
    }

    // Polite (`〜ます` / `〜ません` / `〜ました` / `〜ませんでした`).
    if polite {
        let i_stem = match class {
            VerbClass::Suru => format!("{stem}し"),
            VerbClass::Kuru => {
                if lemma.starts_with('来') {
                    "来".to_string()
                } else {
                    "き".to_string()
                }
            }
            VerbClass::Iku => format!("{stem}き"),
            VerbClass::Ichidan => stem.to_string(),
            VerbClass::Godan(row) => format!("{stem}{}", row.i()),
        };
        let tail = match (neg, past) {
            (false, false) => "ます",
            (true, false) => "ません",
            (false, true) => "ました",
            (true, true) => "ませんでした",
        };
        return Some(format!("{i_stem}{tail}"));
    }

    // Plain past (affirmative).
    if past && !neg {
        let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
        return Some(format!("{te_stem}{}", if voiced { "だ" } else { "た" }));
    }

    // Plain negative (`〜ない` / `〜なかった`).
    if neg {
        let a_stem = verb_a_stem(lemma, class, stem);
        let tail = if past { "なかった" } else { "ない" };
        return Some(format!("{a_stem}{tail}"));
    }

    None
}

fn inflect_ichidan_stem(
    stem: &str,
    neg: bool,
    past: bool,
    polite: bool,
    conv: bool,
) -> Option<String> {
    if conv {
        if past || polite {
            return None;
        }
        return Some(if neg {
            format!("{stem}ず")
        } else {
            format!("{stem}て")
        });
    }
    let tail = match (polite, neg, past) {
        (false, false, false) => "る",
        (false, true, false) => "ない",
        (false, false, true) => "た",
        (false, true, true) => "なかった",
        (true, false, false) => "ます",
        (true, true, false) => "ません",
        (true, false, true) => "ました",
        (true, true, true) => "ませんでした",
    };
    Some(format!("{stem}{tail}"))
}

fn verb_te_stem(lemma: &str, class: VerbClass, stem: &str) -> (String, bool) {
    match class {
        VerbClass::Suru => (format!("{stem}し"), false),
        VerbClass::Kuru => (
            if lemma.starts_with('来') {
                "来".to_string()
            } else {
                "き".to_string()
            },
            false,
        ),
        VerbClass::Iku => (format!("{stem}っ"), false),
        VerbClass::Ichidan => (stem.to_string(), false),
        VerbClass::Godan(row) => {
            let (euphonic, voiced) = row.te_suffix();
            (format!("{stem}{euphonic}"), voiced)
        }
    }
}

/// Deterministic reverse de-inflection for a Japanese surface form.
///
/// Every candidate returned has been verified so that its lemma and grammatical
/// features are structurally valid for Japanese morphology; the caller still
/// filters against the loaded catalog's known lemmas.
pub(crate) fn deinflect(surface: &str) -> Vec<Deinflected> {
    let mut out = Vec::new();
    deinflect_irregular(surface, &mut out);
    deinflect_i_adjective(surface, &mut out);
    deinflect_verb(surface, &mut out);
    // Keep only unique (lemma, upos, features) candidates.
    let mut deduped: Vec<Deinflected> = Vec::with_capacity(out.len());
    for candidate in out {
        if !deduped.iter().any(|seen| {
            seen.lemma == candidate.lemma
                && seen.upos == candidate.upos
                && seen.features == candidate.features
        }) {
            deduped.push(candidate);
        }
    }
    deduped
}

fn push_verified(
    out: &mut Vec<Deinflected>,
    surface: &str,
    lemma: String,
    upos: UPos,
    features: Vec<Feature>,
    stem_bytes: usize,
) {
    // Allow informal ra-nuki Ichidan potential (`食べれる`/`食べれない`) and
    // literary negative existential (`あらず` for `ある`) in addition to
    // standard `inflect` output.
    let is_literary_arazu = surface == "あらず"
        && lemma == "ある"
        && upos == UPos::Verb
        && feature_has(&features, "Polarity", "Neg")
        && feature_has(&features, "VerbForm", "Conv");
    let verified = inflect(&lemma, upos, &features).as_deref() == Some(surface)
        || is_ranuki_potential(surface, &lemma, upos, &features)
        || is_colloquial_progressive(surface, &lemma, upos, &features)
        || is_literary_arazu;
    if verified {
        out.push(Deinflected {
            lemma,
            upos,
            features,
            stem_bytes,
        });
    }
}

fn is_ranuki_potential(surface: &str, lemma: &str, upos: UPos, features: &[Feature]) -> bool {
    if upos != UPos::Verb || !feature_has(features, "Mood", "Pot") {
        return false;
    }
    let Some((VerbClass::Ichidan, stem)) = classify_verb(lemma) else {
        return false;
    };
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let polite = feature_has(features, "Polite", "Form");
    let conv = feature_has(features, "VerbForm", "Conv");
    let ranuki_stem = format!("{stem}れ");
    inflect_ichidan_stem(&ranuki_stem, neg, past, polite, conv).as_deref() == Some(surface)
}

/// Verifies colloquial contracted progressive (`〜てる` / `〜でる` for `〜ている` / `〜でいる`).
fn is_colloquial_progressive(surface: &str, lemma: &str, upos: UPos, features: &[Feature]) -> bool {
    if upos != UPos::Verb
        || !feature_has(features, "Aspect", "Prog")
        || feature_has(features, "Mood", "Pot")
        || feature_has(features, "Mood", "Cnd")
        || feature_has(features, "Voice", "Pass")
        || feature_has(features, "Voice", "Cau")
        || feature_has(features, "Aspect", "Perf")
    {
        return false;
    }
    let Some((class, stem)) = classify_verb(lemma) else {
        return false;
    };
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let polite = feature_has(features, "Polite", "Form");
    let conv = feature_has(features, "VerbForm", "Conv");
    let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
    let short_stem = format!("{te_stem}{}", if voiced { "で" } else { "て" });
    inflect_ichidan_stem(&short_stem, neg, past, polite, conv).as_deref() == Some(surface)
}

fn deinflect_irregular(surface: &str, out: &mut Vec<Deinflected>) {
    // `する` and CJK/Katakana compound `〜する`.
    const SURU_FORMS: &[(&str, &[&str])] = &[
        ("しない", &["Polarity=Neg", "Tense=Pres"]),
        ("しなかった", &["Polarity=Neg", "Tense=Past"]),
        ("せず", &["Polarity=Neg", "VerbForm=Conv"]),
        ("した", &["Tense=Past"]),
        ("して", &["VerbForm=Conv"]),
        ("します", &["Polite=Form", "Tense=Pres"]),
        ("しません", &["Polite=Form", "Polarity=Neg", "Tense=Pres"]),
        ("しました", &["Polite=Form", "Tense=Past"]),
        (
            "しませんでした",
            &["Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("できる", &["Mood=Pot", "Tense=Pres"]),
        ("できない", &["Mood=Pot", "Polarity=Neg", "Tense=Pres"]),
        ("できた", &["Mood=Pot", "Tense=Past"]),
        ("できなかった", &["Mood=Pot", "Polarity=Neg", "Tense=Past"]),
        ("すれば", &["Mood=Cnd"]),
        ("しちゃう", &["Aspect=Perf", "Tense=Pres"]),
        ("しちゃった", &["Aspect=Perf", "Tense=Past"]),
        ("している", &["Aspect=Prog", "Tense=Pres"]),
        ("してる", &["Aspect=Prog", "Tense=Pres"]),
        ("していた", &["Aspect=Prog", "Tense=Past"]),
        ("してた", &["Aspect=Prog", "Tense=Past"]),
        ("していない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        ("してない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        (
            "していなかった",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Past"],
        ),
        (
            "してなかった",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Past"],
        ),
        ("しています", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        ("してます", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        (
            "していました",
            &["Aspect=Prog", "Polite=Form", "Tense=Past"],
        ),
        ("してました", &["Aspect=Prog", "Polite=Form", "Tense=Past"]),
        (
            "していません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "してません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("される", &["Voice=Pass", "Tense=Pres"]),
        ("された", &["Voice=Pass", "Tense=Past"]),
        ("させる", &["Voice=Cau", "Tense=Pres"]),
        ("させた", &["Voice=Cau", "Tense=Past"]),
        ("しろ", &["Mood=Imp"]),
        ("するな", &["Mood=Imp", "Polarity=Neg"]),
    ];
    for &(ending, specs) in SURU_FORMS {
        if let Some(prefix) = surface.strip_suffix(ending)
            && (prefix.is_empty() || prefix.chars().last().is_some_and(is_cjk_or_katakana))
        {
            let lemma = format!("{prefix}する");
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            push_verified(out, surface, lemma, UPos::Verb, features, prefix.len());
        }
    }

    // `来る` / `くる`.
    const KURU_FORMS: &[(&str, &str, &[&str])] = &[
        ("来ない", "来る", &["Polarity=Neg", "Tense=Pres"]),
        ("来なかった", "来る", &["Polarity=Neg", "Tense=Past"]),
        ("来ず", "来る", &["Polarity=Neg", "VerbForm=Conv"]),
        ("来た", "来る", &["Tense=Past"]),
        ("来て", "来る", &["VerbForm=Conv"]),
        ("来ます", "来る", &["Polite=Form", "Tense=Pres"]),
        (
            "来ません",
            "来る",
            &["Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("来ました", "来る", &["Polite=Form", "Tense=Past"]),
        (
            "来ませんでした",
            "来る",
            &["Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("来られる", "来る", &["Mood=Pot", "Tense=Pres"]),
        (
            "来られない",
            "来る",
            &["Mood=Pot", "Polarity=Neg", "Tense=Pres"],
        ),
        ("来れば", "来る", &["Mood=Cnd"]),
        ("来ちゃう", "来る", &["Aspect=Perf", "Tense=Pres"]),
        ("来ちゃった", "来る", &["Aspect=Perf", "Tense=Past"]),
        ("来ている", "来る", &["Aspect=Prog", "Tense=Pres"]),
        ("来てる", "来る", &["Aspect=Prog", "Tense=Pres"]),
        ("来ていた", "来る", &["Aspect=Prog", "Tense=Past"]),
        ("来てた", "来る", &["Aspect=Prog", "Tense=Past"]),
        (
            "来ていない",
            "来る",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "来てない",
            "来る",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        ("こない", "くる", &["Polarity=Neg", "Tense=Pres"]),
        ("こなかった", "くる", &["Polarity=Neg", "Tense=Past"]),
        ("こず", "くる", &["Polarity=Neg", "VerbForm=Conv"]),
        ("きた", "くる", &["Tense=Past"]),
        ("きて", "くる", &["VerbForm=Conv"]),
        ("きます", "くる", &["Polite=Form", "Tense=Pres"]),
        (
            "きません",
            "くる",
            &["Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("きました", "くる", &["Polite=Form", "Tense=Past"]),
        (
            "きませんでした",
            "くる",
            &["Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("こられる", "くる", &["Mood=Pot", "Tense=Pres"]),
        (
            "こられない",
            "くる",
            &["Mood=Pot", "Polarity=Neg", "Tense=Pres"],
        ),
        ("くれば", "くる", &["Mood=Cnd"]),
        ("きちゃう", "くる", &["Aspect=Perf", "Tense=Pres"]),
        ("きちゃった", "くる", &["Aspect=Perf", "Tense=Past"]),
        ("きている", "くる", &["Aspect=Prog", "Tense=Pres"]),
        ("きてる", "くる", &["Aspect=Prog", "Tense=Pres"]),
        ("きていた", "くる", &["Aspect=Prog", "Tense=Past"]),
        ("きてた", "くる", &["Aspect=Prog", "Tense=Past"]),
        (
            "きていない",
            "くる",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "きてない",
            "くる",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        ("来い", "来る", &["Mood=Imp"]),
        ("来るな", "来る", &["Mood=Imp", "Polarity=Neg"]),
        ("こい", "くる", &["Mood=Imp"]),
        ("くるな", "くる", &["Mood=Imp", "Polarity=Neg"]),
    ];
    for &(form, lemma, specs) in KURU_FORMS {
        if surface == form {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            let stem_bytes = if lemma.starts_with('来') {
                '来'.len_utf8()
            } else {
                0
            };
            push_verified(
                out,
                surface,
                lemma.to_string(),
                UPos::Verb,
                features,
                stem_bytes,
            );
        }
    }

    // `行く` / `いく` euphonic te/ta forms.
    const IKU_FORMS: &[(&str, &str, &[&str])] = &[
        ("行った", "行く", &["Tense=Past"]),
        ("行って", "行く", &["VerbForm=Conv"]),
        ("行っちゃう", "行く", &["Aspect=Perf", "Tense=Pres"]),
        ("行っちゃった", "行く", &["Aspect=Perf", "Tense=Past"]),
        ("行っている", "行く", &["Aspect=Prog", "Tense=Pres"]),
        ("行ってる", "行く", &["Aspect=Prog", "Tense=Pres"]),
        ("行っていた", "行く", &["Aspect=Prog", "Tense=Past"]),
        ("行ってた", "行く", &["Aspect=Prog", "Tense=Past"]),
        (
            "行っていない",
            "行く",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "行ってない",
            "行く",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        ("いった", "いく", &["Tense=Past"]),
        ("いって", "いく", &["VerbForm=Conv"]),
        ("いっちゃう", "いく", &["Aspect=Perf", "Tense=Pres"]),
        ("いっちゃった", "いく", &["Aspect=Perf", "Tense=Past"]),
        ("いっている", "いく", &["Aspect=Prog", "Tense=Pres"]),
        ("いってる", "いく", &["Aspect=Prog", "Tense=Pres"]),
        ("いっていた", "いく", &["Aspect=Prog", "Tense=Past"]),
        ("いってた", "いく", &["Aspect=Prog", "Tense=Past"]),
        (
            "いっていない",
            "いく",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "いってない",
            "いく",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"],
        ),
    ];
    for &(form, lemma, specs) in IKU_FORMS {
        if surface == form {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            let stem_bytes = lemma.len() - 'く'.len_utf8();
            push_verified(
                out,
                surface,
                lemma.to_string(),
                UPos::Verb,
                features,
                stem_bytes,
            );
        }
    }

    // `ある` suppletive plain negative forms (`ない`, `なかった`, `なくて`, `なければ`).
    const ARU_NEG_FORMS: &[(&str, &[&str])] = &[
        ("ない", &["Polarity=Neg", "Tense=Pres"]),
        ("なかった", &["Polarity=Neg", "Tense=Past"]),
        ("なくて", &["Polarity=Neg", "VerbForm=Conv"]),
        ("なければ", &["Mood=Cnd", "Polarity=Neg"]),
    ];
    for &(form, specs) in ARU_NEG_FORMS {
        if surface == form {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            push_verified(out, surface, "ある".to_string(), UPos::Verb, features, 0);
        }
    }

    // `いい` / `よい` irregular i-adjective.
    const II_FORMS: &[(&str, &[&str])] = &[
        ("よくない", &["Polarity=Neg", "Tense=Pres"]),
        ("よかった", &["Tense=Past"]),
        ("よくなかった", &["Polarity=Neg", "Tense=Past"]),
        ("よくて", &["VerbForm=Conv"]),
        ("よくなくて", &["Polarity=Neg", "VerbForm=Conv"]),
        ("よければ", &["Mood=Cnd"]),
        ("よくなければ", &["Mood=Cnd", "Polarity=Neg"]),
        ("よく", &["VerbForm=Inf"]),
    ];
    for &(form, specs) in II_FORMS {
        if surface == form {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            let stem_bytes = 'よ'.len_utf8();
            for lemma in ["いい", "よい"] {
                push_verified(
                    out,
                    surface,
                    lemma.to_string(),
                    UPos::Adj,
                    features.clone(),
                    stem_bytes,
                );
            }
        }
    }
}

fn deinflect_i_adjective(surface: &str, out: &mut Vec<Deinflected>) {
    const ADJ_ENDINGS: &[(&str, &[&str])] = &[
        (
            "くなかったです",
            &["Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("くなければ", &["Mood=Cnd", "Polarity=Neg"]),
        ("くなかった", &["Polarity=Neg", "Tense=Past"]),
        ("くないです", &["Polite=Form", "Polarity=Neg", "Tense=Pres"]),
        ("くなくて", &["Polarity=Neg", "VerbForm=Conv"]),
        ("くない", &["Polarity=Neg", "Tense=Pres"]),
        ("かったです", &["Polite=Form", "Tense=Past"]),
        ("ければ", &["Mood=Cnd"]),
        ("かった", &["Tense=Past"]),
        ("くて", &["VerbForm=Conv"]),
        ("く", &["VerbForm=Inf"]),
        ("いです", &["Polite=Form", "Tense=Pres"]),
    ];
    for &(ending, specs) in ADJ_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let lemma = format!("{stem}い");
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            push_verified(out, surface, lemma, UPos::Adj, features, stem.len());
        }
    }
}

fn deinflect_verb(surface: &str, out: &mut Vec<Deinflected>) {
    // 1. Polite endings (`〜ます`, `〜ません`, `〜ました`, `〜ませんでした`).
    const POLITE_ENDINGS: &[(&str, &[&str])] = &[
        (
            "ませんでした",
            &["Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("ました", &["Polite=Form", "Tense=Past"]),
        ("ません", &["Polite=Form", "Polarity=Neg", "Tense=Pres"]),
        ("ます", &["Polite=Form", "Tense=Pres"]),
    ];
    for &(ending, specs) in POLITE_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            // Ichidan: stem + る
            push_verified(
                out,
                surface,
                format!("{stem}る"),
                UPos::Verb,
                features.clone(),
                stem.len(),
            );
            // Godan: replace trailing i-row kana with u-row kana
            if let Some(last) = stem.chars().last() {
                let base = &stem[..stem.len() - last.len_utf8()];
                if !base.is_empty() {
                    for row in GodanRow::ALL {
                        if row.i() == last {
                            push_verified(
                                out,
                                surface,
                                format!("{base}{}", row.u()),
                                UPos::Verb,
                                features.clone(),
                                base.len(),
                            );
                        }
                    }
                }
            }
            // Potential and passive/causative polite (`読めます`/`読まれます`/`読ませます`/`されません`)
            deinflect_potential_stem(surface, stem, &features, out);
            deinflect_voice_stem(surface, stem, &features, out);
        }
    }

    // 1b. Desiderative mood (`〜たい`/`〜たかった`/`〜たくない`/`〜たくなかった` + polite `〜です`).
    const DESID_ENDINGS: &[(&str, &[&str])] = &[
        (
            "たくなかったです",
            &["Mood=Des", "Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        ("たくなかった", &["Mood=Des", "Polarity=Neg", "Tense=Past"]),
        (
            "たくないです",
            &["Mood=Des", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("たくない", &["Mood=Des", "Polarity=Neg", "Tense=Pres"]),
        ("たかったです", &["Mood=Des", "Polite=Form", "Tense=Past"]),
        ("たかった", &["Mood=Des", "Tense=Past"]),
        ("たいです", &["Mood=Des", "Polite=Form", "Tense=Pres"]),
        ("たい", &["Mood=Des", "Tense=Pres"]),
        ("たくなくて", &["Mood=Des", "Polarity=Neg", "VerbForm=Conv"]),
        ("たくて", &["Mood=Des", "VerbForm=Conv"]),
        ("たくなければ", &["Mood=Des", "Mood=Cnd", "Polarity=Neg"]),
        ("たければ", &["Mood=Des", "Mood=Cnd"]),
    ];
    for &(ending, specs) in DESID_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            if stem == "来" {
                push_verified(
                    out,
                    surface,
                    "来る".to_string(),
                    UPos::Verb,
                    features.clone(),
                    stem.len(),
                );
            } else if stem == "き" {
                push_verified(
                    out,
                    surface,
                    "くる".to_string(),
                    UPos::Verb,
                    features.clone(),
                    stem.len(),
                );
            } else if let Some(base) = stem.strip_suffix('し') {
                push_verified(
                    out,
                    surface,
                    format!("{base}する"),
                    UPos::Verb,
                    features.clone(),
                    base.len(),
                );
            }
            // Ichidan: stem + る
            push_verified(
                out,
                surface,
                format!("{stem}る"),
                UPos::Verb,
                features.clone(),
                stem.len(),
            );
            // Godan (including `行く` -> `行き`): replace trailing i-row kana with u-row kana
            if let Some(last) = stem.chars().last() {
                let base = &stem[..stem.len() - last.len_utf8()];
                if !base.is_empty() {
                    for row in GodanRow::ALL {
                        if row.i() == last {
                            push_verified(
                                out,
                                surface,
                                format!("{base}{}", row.u()),
                                UPos::Verb,
                                features.clone(),
                                base.len(),
                            );
                        }
                    }
                }
            }
        }
    }

    // 2. Plain negative / literary negative (`〜なかった`, `〜ない`, `〜ず`).
    const NEG_ENDINGS: &[(&str, &[&str])] = &[
        ("なかった", &["Polarity=Neg", "Tense=Past"]),
        ("ない", &["Polarity=Neg", "Tense=Pres"]),
        ("ず", &["Polarity=Neg", "VerbForm=Conv"]),
    ];
    for &(ending, specs) in NEG_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            // Ichidan: stem + る
            push_verified(
                out,
                surface,
                format!("{stem}る"),
                UPos::Verb,
                features.clone(),
                stem.len(),
            );
            // Godan: replace trailing a-row kana with u-row kana
            if let Some(last) = stem.chars().last() {
                let base = &stem[..stem.len() - last.len_utf8()];
                if !base.is_empty() {
                    for row in GodanRow::ALL {
                        if row.a() == last {
                            push_verified(
                                out,
                                surface,
                                format!("{base}{}", row.u()),
                                UPos::Verb,
                                features.clone(),
                                base.len(),
                            );
                        }
                    }
                }
            }
            // Potential and passive/causative negative (`言えない`, `読まれない`, `読ませない`)
            deinflect_potential_stem(surface, stem, &features, out);
            deinflect_voice_stem(surface, stem, &features, out);
        }
    }

    // 3. Plain past / te-form / colloquial `〜ちゃう` / `〜じゃう` / progressive `〜ている` / `〜てる`.
    const UNVOICED_TE_ENDINGS: &[(&str, &[&str])] = &[
        (
            "ていませんでした",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        (
            "てませんでした",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        (
            "ていません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "てません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("ていました", &["Aspect=Prog", "Polite=Form", "Tense=Past"]),
        ("てました", &["Aspect=Prog", "Polite=Form", "Tense=Past"]),
        ("ています", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        ("てます", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        (
            "ていなかった",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Past"],
        ),
        ("てなかった", &["Aspect=Prog", "Polarity=Neg", "Tense=Past"]),
        ("ていない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        ("てない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        ("ていた", &["Aspect=Prog", "Tense=Past"]),
        ("てた", &["Aspect=Prog", "Tense=Past"]),
        ("ている", &["Aspect=Prog", "Tense=Pres"]),
        ("てる", &["Aspect=Prog", "Tense=Pres"]),
        ("ちゃった", &["Aspect=Perf", "Tense=Past"]),
        ("ちゃう", &["Aspect=Perf", "Tense=Pres"]),
        ("た", &["Tense=Past"]),
        ("て", &["VerbForm=Conv"]),
    ];
    for &(ending, specs) in UNVOICED_TE_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            // Ichidan: stem + る
            push_verified(
                out,
                surface,
                format!("{stem}る"),
                UPos::Verb,
                features.clone(),
                stem.len(),
            );
            // Potential and passive/causative past/te (`読めた`, `読まれた`, `読ませて`, `食べられた`)
            if ending == "た" || ending == "て" {
                deinflect_potential_stem(surface, stem, &features, out);
                deinflect_voice_stem(surface, stem, &features, out);
            }
            // Godan unvoiced euphonic stems: `っ` (う/つ/る), `い` (く), `し` (す)
            if let Some(base) = stem.strip_suffix('っ')
                && !base.is_empty()
            {
                for u_char in ['う', 'つ', 'る'] {
                    push_verified(
                        out,
                        surface,
                        format!("{base}{u_char}"),
                        UPos::Verb,
                        features.clone(),
                        base.len(),
                    );
                }
            } else if let Some(base) = stem.strip_suffix('い')
                && !base.is_empty()
            {
                push_verified(
                    out,
                    surface,
                    format!("{base}く"),
                    UPos::Verb,
                    features.clone(),
                    base.len(),
                );
            } else if let Some(base) = stem.strip_suffix('し')
                && !base.is_empty()
            {
                push_verified(
                    out,
                    surface,
                    format!("{base}す"),
                    UPos::Verb,
                    features.clone(),
                    base.len(),
                );
            }
        }
    }

    const VOICED_TE_ENDINGS: &[(&str, &[&str])] = &[
        (
            "でいませんでした",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        (
            "でませんでした",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Past"],
        ),
        (
            "でいません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        (
            "でません",
            &["Aspect=Prog", "Polite=Form", "Polarity=Neg", "Tense=Pres"],
        ),
        ("でいました", &["Aspect=Prog", "Polite=Form", "Tense=Past"]),
        ("でました", &["Aspect=Prog", "Polite=Form", "Tense=Past"]),
        ("でいます", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        ("でます", &["Aspect=Prog", "Polite=Form", "Tense=Pres"]),
        (
            "でいなかった",
            &["Aspect=Prog", "Polarity=Neg", "Tense=Past"],
        ),
        ("でなかった", &["Aspect=Prog", "Polarity=Neg", "Tense=Past"]),
        ("でいない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        ("でない", &["Aspect=Prog", "Polarity=Neg", "Tense=Pres"]),
        ("でいた", &["Aspect=Prog", "Tense=Past"]),
        ("でた", &["Aspect=Prog", "Tense=Past"]),
        ("でいる", &["Aspect=Prog", "Tense=Pres"]),
        ("でる", &["Aspect=Prog", "Tense=Pres"]),
        ("じゃった", &["Aspect=Perf", "Tense=Past"]),
        ("じゃう", &["Aspect=Perf", "Tense=Pres"]),
        ("だ", &["Tense=Past"]),
        ("で", &["VerbForm=Conv"]),
    ];
    for &(ending, specs) in VOICED_TE_ENDINGS {
        if let Some(stem) = surface.strip_suffix(ending)
            && !stem.is_empty()
        {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            if let Some(base) = stem.strip_suffix('ん')
                && !base.is_empty()
            {
                for u_char in ['ぬ', 'ぶ', 'む'] {
                    push_verified(
                        out,
                        surface,
                        format!("{base}{u_char}"),
                        UPos::Verb,
                        features.clone(),
                        base.len(),
                    );
                }
            } else if let Some(base) = stem.strip_suffix('い')
                && !base.is_empty()
            {
                push_verified(
                    out,
                    surface,
                    format!("{base}ぐ"),
                    UPos::Verb,
                    features.clone(),
                    base.len(),
                );
            }
        }
    }

    // 4. Plain potential present (`読める`, `言える`, `食べられる`, `食べれる`),
    // passive (`読まれる`/`食べられた`), and causative (`読ませる`/`食べさせる`).
    if let Some(stem) = surface.strip_suffix('る')
        && !stem.is_empty()
    {
        let pres = vec![feat("Tense=Pres")];
        deinflect_potential_stem(surface, stem, &pres, out);
        deinflect_voice_stem(surface, stem, &pres, out);
    }
    if let Some(stem) = surface.strip_suffix('た')
        && !stem.is_empty()
    {
        let past = vec![feat("Tense=Past")];
        deinflect_voice_stem(surface, stem, &past, out);
    }

    // 5. Conditional (`〜ば` affirmative, `〜なければ` negative).
    if let Some(stem) = surface.strip_suffix("なければ")
        && !stem.is_empty()
    {
        let neg_cnd = vec![feat("Mood=Cnd"), feat("Polarity=Neg")];
        if stem == "来" {
            push_verified(
                out,
                surface,
                "来る".to_string(),
                UPos::Verb,
                neg_cnd.clone(),
                0,
            );
        } else if stem == "こ" {
            push_verified(
                out,
                surface,
                "くる".to_string(),
                UPos::Verb,
                neg_cnd.clone(),
                0,
            );
        } else if let Some(prefix) = stem.strip_suffix('し')
            && (prefix.is_empty() || prefix.chars().last().is_some_and(is_cjk_or_katakana))
        {
            push_verified(
                out,
                surface,
                format!("{prefix}する"),
                UPos::Verb,
                neg_cnd.clone(),
                prefix.len(),
            );
        }
        push_verified(
            out,
            surface,
            format!("{stem}る"),
            UPos::Verb,
            neg_cnd.clone(),
            stem.len(),
        );
        if let Some(last) = stem.chars().last() {
            let base = &stem[..stem.len() - last.len_utf8()];
            if !base.is_empty() {
                for row in GodanRow::ALL {
                    if row.a() == last {
                        push_verified(
                            out,
                            surface,
                            format!("{base}{}", row.u()),
                            UPos::Verb,
                            neg_cnd.clone(),
                            base.len(),
                        );
                    }
                }
            }
        }
    } else if let Some(stem) = surface.strip_suffix('ば')
        && !stem.is_empty()
    {
        let cnd = vec![feat("Mood=Cnd")];
        if let Some(ichidan_stem) = stem.strip_suffix('れ')
            && !ichidan_stem.is_empty()
        {
            push_verified(
                out,
                surface,
                format!("{ichidan_stem}る"),
                UPos::Verb,
                cnd.clone(),
                ichidan_stem.len(),
            );
        }
        if let Some(last) = stem.chars().last() {
            let base = &stem[..stem.len() - last.len_utf8()];
            if !base.is_empty() {
                for row in GodanRow::ALL {
                    if row.e() == last {
                        push_verified(
                            out,
                            surface,
                            format!("{base}{}", row.u()),
                            UPos::Verb,
                            cnd.clone(),
                            base.len(),
                        );
                    }
                }
            }
        }
    }

    // 6. Plain imperative (`読め`/`見ろ`/`行け`) and negative prohibitive
    //    (`読むな`/`見るな`/`行くな`).
    if let Some(lemma) = surface.strip_suffix('な')
        && !lemma.is_empty()
    {
        push_verified(
            out,
            surface,
            lemma.to_string(),
            UPos::Verb,
            vec![feat("Mood=Imp"), feat("Polarity=Neg")],
            lemma.len(),
        );
    }
    if let Some(stem) = surface.strip_suffix('ろ')
        && !stem.is_empty()
    {
        push_verified(
            out,
            surface,
            format!("{stem}る"),
            UPos::Verb,
            vec![feat("Mood=Imp")],
            stem.len(),
        );
    }
    if let Some(last) = surface.chars().last() {
        let base = &surface[..surface.len() - last.len_utf8()];
        if !base.is_empty() {
            let imp = vec![feat("Mood=Imp")];
            for row in GodanRow::ALL {
                if row.e() == last {
                    push_verified(
                        out,
                        surface,
                        format!("{base}{}", row.u()),
                        UPos::Verb,
                        imp.clone(),
                        base.len(),
                    );
                }
            }
        }
    }
}

fn deinflect_potential_stem(
    surface: &str,
    pot_stem: &str,
    base_features: &[Feature],
    out: &mut Vec<Deinflected>,
) {
    let mut features = base_features.to_vec();
    if !features.iter().any(|f| f.name == FeatureName::MOOD) {
        features.push(feat("Mood=Pot"));
    }
    // Ichidan standard (`〜られ`) and colloquial ra-nuki (`〜れ`).
    for marker in ["られ", "れ"] {
        if let Some(base) = pot_stem.strip_suffix(marker)
            && !base.is_empty()
        {
            push_verified(
                out,
                surface,
                format!("{base}る"),
                UPos::Verb,
                features.clone(),
                base.len(),
            );
        }
    }
    // Godan e-stem (`言え`, `読め`).
    if let Some(last) = pot_stem.chars().last() {
        let base = &pot_stem[..pot_stem.len() - last.len_utf8()];
        if !base.is_empty() {
            for row in GodanRow::ALL {
                if row.e() == last {
                    push_verified(
                        out,
                        surface,
                        format!("{base}{}", row.u()),
                        UPos::Verb,
                        features.clone(),
                        base.len(),
                    );
                }
            }
        }
    }
}

fn deinflect_voice_stem(
    surface: &str,
    derived_stem: &str,
    base_features: &[Feature],
    out: &mut Vec<Deinflected>,
) {
    // Passive (`〜られ` for Ichidan/来る, `〜され` for する, `a-row + れ` for Godan).
    if let Some(after_re) = derived_stem.strip_suffix('れ') {
        let mut features = base_features.to_vec();
        features.push(feat("Voice=Pass"));
        if derived_stem == "来られ" {
            push_verified(
                out,
                surface,
                "来る".to_string(),
                UPos::Verb,
                features.clone(),
                '来'.len_utf8(),
            );
        } else if derived_stem == "こられ" {
            push_verified(
                out,
                surface,
                "くる".to_string(),
                UPos::Verb,
                features.clone(),
                0,
            );
        }
        if let Some(prefix) = after_re.strip_suffix('さ')
            && (prefix.is_empty() || prefix.chars().last().is_some_and(is_cjk_or_katakana))
        {
            push_verified(
                out,
                surface,
                format!("{prefix}する"),
                UPos::Verb,
                features.clone(),
                prefix.len(),
            );
        }
        if let Some(ichidan_base) = after_re.strip_suffix('ら')
            && !ichidan_base.is_empty()
        {
            push_verified(
                out,
                surface,
                format!("{ichidan_base}る"),
                UPos::Verb,
                features.clone(),
                ichidan_base.len(),
            );
        }
        if let Some(last) = after_re.chars().last() {
            let base = &after_re[..after_re.len() - last.len_utf8()];
            if !base.is_empty() {
                for row in GodanRow::ALL {
                    if row.a() == last {
                        push_verified(
                            out,
                            surface,
                            format!("{base}{}", row.u()),
                            UPos::Verb,
                            features.clone(),
                            base.len(),
                        );
                    }
                }
            }
        }
    }
    // Causative (`〜させ` for Ichidan/する/来る, `a-row + せ` for Godan).
    if let Some(after_se) = derived_stem.strip_suffix('せ') {
        let mut features = base_features.to_vec();
        features.push(feat("Voice=Cau"));
        if derived_stem == "来させ" {
            push_verified(
                out,
                surface,
                "来る".to_string(),
                UPos::Verb,
                features.clone(),
                '来'.len_utf8(),
            );
        } else if derived_stem == "こさせ" {
            push_verified(
                out,
                surface,
                "くる".to_string(),
                UPos::Verb,
                features.clone(),
                0,
            );
        }
        if let Some(prefix) = after_se.strip_suffix('さ')
            && (prefix.is_empty() || prefix.chars().last().is_some_and(is_cjk_or_katakana))
        {
            push_verified(
                out,
                surface,
                format!("{prefix}する"),
                UPos::Verb,
                features.clone(),
                prefix.len(),
            );
        }
        if let Some(ichidan_base) = after_se.strip_suffix('さ')
            && !ichidan_base.is_empty()
        {
            push_verified(
                out,
                surface,
                format!("{ichidan_base}る"),
                UPos::Verb,
                features.clone(),
                ichidan_base.len(),
            );
        }
        if let Some(last) = after_se.chars().last() {
            let base = &after_se[..after_se.len() - last.len_utf8()];
            if !base.is_empty() {
                for row in GodanRow::ALL {
                    if row.a() == last {
                        push_verified(
                            out,
                            surface,
                            format!("{base}{}", row.u()),
                            UPos::Verb,
                            features.clone(),
                            base.len(),
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn godan_ichidan_irregular_and_i_adjective_roundtrip() {
        let cases: &[(&str, UPos, &[&str], &str)] = &[
            (
                "読む",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres"],
                "読まない",
            ),
            ("読む", UPos::Verb, &["Tense=Past"], "読んだ"),
            (
                "読む",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Past"],
                "読まなかった",
            ),
            ("読む", UPos::Verb, &["VerbForm=Conv"], "読んで"),
            (
                "読む",
                UPos::Verb,
                &["Polite=Form", "Tense=Pres"],
                "読みます",
            ),
            (
                "読む",
                UPos::Verb,
                &["Mood=Pot", "Polarity=Neg", "Tense=Pres"],
                "読めない",
            ),
            (
                "読む",
                UPos::Verb,
                &["Aspect=Perf", "Tense=Pres"],
                "読んじゃう",
            ),
            (
                "言う",
                UPos::Verb,
                &["Mood=Pot", "Polarity=Neg", "Tense=Pres"],
                "言えない",
            ),
            (
                "わかる",
                UPos::Verb,
                &["Polarity=Neg", "VerbForm=Conv"],
                "わからず",
            ),
            ("逢う", UPos::Verb, &["VerbForm=Conv"], "逢って"),
            (
                "なる",
                UPos::Verb,
                &["Aspect=Perf", "Tense=Pres"],
                "なっちゃう",
            ),
            ("行く", UPos::Verb, &["Tense=Past"], "行った"),
            (
                "食べる",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres"],
                "食べない",
            ),
            ("食べる", UPos::Verb, &["Tense=Past"], "食べた"),
            (
                "見る",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Past"],
                "見なかった",
            ),
            ("暮れる", UPos::Verb, &["Tense=Past"], "暮れた"),
            (
                "する",
                UPos::Verb,
                &["Mood=Pot", "Polarity=Neg", "Tense=Pres"],
                "できない",
            ),
            (
                "来る",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres"],
                "来ない",
            ),
            (
                "大きい",
                UPos::Adj,
                &["Polarity=Neg", "Tense=Pres"],
                "大きくない",
            ),
            ("大きい", UPos::Adj, &["Tense=Past"], "大きかった"),
            (
                "大きい",
                UPos::Adj,
                &["Polarity=Neg", "Tense=Past"],
                "大きくなかった",
            ),
            (
                "いい",
                UPos::Adj,
                &["Polarity=Neg", "Tense=Pres"],
                "よくない",
            ),
            (
                "いい",
                UPos::Adj,
                &["Polarity=Neg", "VerbForm=Conv"],
                "よくなくて",
            ),
            // Negative conditionals (Bug 4)
            (
                "読む",
                UPos::Verb,
                &["Mood=Cnd", "Polarity=Neg"],
                "読まなければ",
            ),
            (
                "食べる",
                UPos::Verb,
                &["Mood=Cnd", "Polarity=Neg"],
                "食べなければ",
            ),
            (
                "ある",
                UPos::Verb,
                &["Mood=Cnd", "Polarity=Neg"],
                "なければ",
            ),
            (
                "大きい",
                UPos::Adj,
                &["Mood=Cnd", "Polarity=Neg"],
                "大きくなければ",
            ),
            // Negative existential `ある` (Bug 5)
            ("ある", UPos::Verb, &["Polarity=Neg", "Tense=Pres"], "ない"),
            (
                "ある",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Past"],
                "なかった",
            ),
            // Negative & polite passives / causatives (Bug 6)
            (
                "読む",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres", "Voice=Pass"],
                "読まれない",
            ),
            (
                "読む",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Past", "Voice=Pass"],
                "読まれなかった",
            ),
            (
                "読む",
                UPos::Verb,
                &["Polite=Form", "Tense=Pres", "Voice=Pass"],
                "読まれます",
            ),
            (
                "読む",
                UPos::Verb,
                &["Polite=Form", "Tense=Pres", "Voice=Cau"],
                "読ませます",
            ),
            (
                "読む",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres", "Voice=Cau"],
                "読ませない",
            ),
            (
                "する",
                UPos::Verb,
                &["Polite=Form", "Polarity=Neg", "Tense=Pres", "Voice=Pass"],
                "されません",
            ),
            (
                "する",
                UPos::Verb,
                &["Polarity=Neg", "Tense=Pres", "Voice=Cau"],
                "させない",
            ),
        ];
        for &(lemma, upos, specs, expected) in cases {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            let got = inflect(lemma, upos, &features).expect("inflects");
            assert_eq!(got, expected, "inflect({lemma}, {specs:?})");
            let back = deinflect(expected);
            assert!(
                back.iter().any(|c| {
                    c.lemma == lemma
                        && c.upos == upos
                        && features.iter().all(|f| c.features.contains(f))
                }),
                "deinflect({expected}) did not recover {lemma} ({upos:?}) with {specs:?}: {back:?}"
            );
        }

        // Literary negative existential `あらず` still recovers `ある`
        // (`Polarity=Neg|VerbForm=Conv`) alongside colloquial `なくて`.
        let arazu = deinflect("あらず");
        assert!(
            arazu.iter().any(|c| {
                c.lemma == "ある"
                    && c.upos == UPos::Verb
                    && c.features.contains(&feat("Polarity=Neg"))
                    && c.features.contains(&feat("VerbForm=Conv"))
            }),
            "deinflect(あらず) must recover ある (Polarity=Neg|VerbForm=Conv): {arazu:?}"
        );

        // Plain imperative (`読め`/`見ろ`/`食べろ`/`行け`/`しろ`/`来い`) and
        // negative prohibitive (`読むな`/`見るな`/`するな`/`来るな`) roundtrip cleanly.
        for &(lemma, specs, expected) in &[
            ("読む", &["Mood=Imp"][..], "読め"),
            ("見る", &["Mood=Imp"][..], "見ろ"),
            ("食べる", &["Mood=Imp"][..], "食べろ"),
            ("行く", &["Mood=Imp"][..], "行け"),
            ("する", &["Mood=Imp"][..], "しろ"),
            ("来る", &["Mood=Imp"][..], "来い"),
            ("読む", &["Mood=Imp", "Polarity=Neg"][..], "読むな"),
            ("見る", &["Mood=Imp", "Polarity=Neg"][..], "見るな"),
            ("する", &["Mood=Imp", "Polarity=Neg"][..], "するな"),
            ("来る", &["Mood=Imp", "Polarity=Neg"][..], "来るな"),
        ] {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            assert_eq!(
                inflect(lemma, UPos::Verb, &features).as_deref(),
                Some(expected)
            );
            let back = deinflect(expected);
            assert!(
                back.iter().any(|c| {
                    c.lemma == lemma
                        && c.upos == UPos::Verb
                        && features.iter().all(|f| c.features.contains(f))
                }),
                "deinflect({expected}) did not recover {lemma} with {specs:?}: {back:?}"
            );
        }

        // Unsupported feature combinations must return `None` rather than
        // silently omitting a requested distinction.
        for &(lemma, upos, specs) in &[
            ("読む", UPos::Verb, &["Mood=Cnd", "Tense=Past"][..]),
            ("読む", UPos::Verb, &["Mood=Cnd", "Polite=Form"][..]),
            ("読む", UPos::Verb, &["Aspect=Perf", "Polarity=Neg"][..]),
            ("読む", UPos::Verb, &["Voice=Pass", "Mood=Pot"][..]),
            ("読む", UPos::Verb, &["Mood=Sub"][..]),
            ("読む", UPos::Verb, &["Mood=Imp", "Tense=Past"][..]),
            ("読む", UPos::Verb, &["Tense=Fut"][..]),
            ("読む", UPos::Verb, &["VerbForm=Inf"][..]),
            ("大きい", UPos::Adj, &["Mood=Cnd", "Tense=Past"][..]),
            ("大きい", UPos::Adj, &["Voice=Pass"][..]),
        ] {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            assert_eq!(
                inflect(lemma, upos, &features),
                None,
                "unsupported bundle ({lemma}, {specs:?}) must return None"
            );
        }
    }
}
