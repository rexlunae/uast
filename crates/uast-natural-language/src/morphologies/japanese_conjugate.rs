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

fn has_feature_name(features: &[Feature], name: &str) -> bool {
    features.iter().any(|f| f.name.as_str() == name)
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

fn inflect_i_adjective(lemma: &str, features: &[Feature]) -> Option<String> {
    if !crate::translate::is_japanese_i_adjective(lemma) {
        return None;
    }
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let conv = feature_has(features, "VerbForm", "Conv");
    let polite = feature_has(features, "Polite", "Form");

    if !neg && !past && !conv && !polite {
        return Some(lemma.to_string());
    }
    let stem = if lemma == "いい" {
        "よ"
    } else {
        lemma.strip_suffix('い')?
    };
    let form = match (neg, past, conv, polite) {
        (false, false, false, true) => format!("{lemma}です"),
        (false, false, true, false) => format!("{stem}くて"),
        (false, true, false, false) => format!("{stem}かった"),
        (false, true, false, true) => format!("{stem}かったです"),
        (true, false, false, false) => format!("{stem}くない"),
        (true, false, false, true) => format!("{stem}くないです"),
        (true, true, false, false) => format!("{stem}くなかった"),
        (true, true, false, true) => format!("{stem}くなかったです"),
        _ => return None,
    };
    Some(form)
}

fn inflect_verb(lemma: &str, features: &[Feature]) -> Option<String> {
    let (class, stem) = classify_verb(lemma)?;
    let neg = feature_has(features, "Polarity", "Neg");
    let past = feature_has(features, "Tense", "Past");
    let polite = feature_has(features, "Polite", "Form");
    let pot = feature_has(features, "Mood", "Pot");
    let cnd = feature_has(features, "Mood", "Cnd");
    let conv = feature_has(features, "VerbForm", "Conv");
    let perf = feature_has(features, "Aspect", "Perf");
    let pass = feature_has(features, "Voice", "Pass");
    let cau = feature_has(features, "Voice", "Cau");

    // Plain non-past citation form.
    if !neg && !past && !polite && !pot && !cnd && !conv && !perf && !pass && !cau {
        if has_feature_name(features, "Mood")
            || has_feature_name(features, "Voice")
            || has_feature_name(features, "Aspect")
            || has_feature_name(features, "VerbForm")
        {
            return None;
        }
        return Some(lemma.to_string());
    }

    // Special case: `ある` plain negative is `ない` / `なかった`.
    if lemma == "ある" && neg && !polite && !pot && !cnd && !conv && !perf && !pass && !cau {
        return Some(if past { "なかった" } else { "ない" }.to_string());
    }

    // Potential mood conjugates like an Ichidan verb (`読める` -> `読めない`/`読めた`).
    if pot && !cnd && !perf && !pass && !cau {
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
    if (pass || cau) && !pot && !cnd && !perf {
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

    // Conditional `〜ば`.
    if cnd && !neg && !past && !polite && !conv && !perf {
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
    if perf && !neg && !polite && !conv {
        let (te_stem, voiced) = verb_te_stem(lemma, class, stem);
        let tail = match (voiced, past) {
            (false, false) => "ちゃう",
            (false, true) => "ちゃった",
            (true, false) => "じゃう",
            (true, true) => "じゃった",
        };
        return Some(format!("{te_stem}{tail}"));
    }

    // Literary negative converb `〜ず` (`わからず`, `食べず`, `せず`).
    if conv && neg && !past && !polite {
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

    // Te-form (`VerbForm=Conv`, affirmative).
    if conv && !neg && !past && !polite {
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
        let a_stem = match class {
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
        };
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
    // Allow informal ra-nuki Ichidan potential (`食べれる`/`食べれない`) in
    // addition to standard `inflect` output.
    let verified = inflect(&lemma, upos, &features).as_deref() == Some(surface)
        || is_ranuki_potential(surface, &lemma, upos, &features);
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
        ("される", &["Voice=Pass", "Tense=Pres"]),
        ("された", &["Voice=Pass", "Tense=Past"]),
        ("させる", &["Voice=Cau", "Tense=Pres"]),
        ("させた", &["Voice=Cau", "Tense=Past"]),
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
        ("いった", "いく", &["Tense=Past"]),
        ("いって", "いく", &["VerbForm=Conv"]),
        ("いっちゃう", "いく", &["Aspect=Perf", "Tense=Pres"]),
        ("いっちゃった", "いく", &["Aspect=Perf", "Tense=Past"]),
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

    // `いい` / `よい` irregular i-adjective.
    const II_FORMS: &[(&str, &[&str])] = &[
        ("よくない", &["Polarity=Neg", "Tense=Pres"]),
        ("よかった", &["Tense=Past"]),
        ("よくなかった", &["Polarity=Neg", "Tense=Past"]),
        ("よくて", &["VerbForm=Conv"]),
    ];
    for &(form, specs) in II_FORMS {
        if surface == form {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            for lemma in ["いい", "よい"] {
                push_verified(
                    out,
                    surface,
                    lemma.to_string(),
                    UPos::Adj,
                    features.clone(),
                    0,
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
        ("くなかった", &["Polarity=Neg", "Tense=Past"]),
        ("くないです", &["Polite=Form", "Polarity=Neg", "Tense=Pres"]),
        ("くない", &["Polarity=Neg", "Tense=Pres"]),
        ("かったです", &["Polite=Form", "Tense=Past"]),
        ("かった", &["Tense=Past"]),
        ("くて", &["VerbForm=Conv"]),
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
            // Potential polite (`読めます`/`食べられます`)
            deinflect_potential_stem(surface, stem, &features, out);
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
            // Potential negative (`言えない`, `読めなかった`, `食べられない`)
            deinflect_potential_stem(surface, stem, &features, out);
        }
    }

    // 3. Plain past / te-form / colloquial `〜ちゃう` / `〜じゃう`.
    const UNVOICED_TE_ENDINGS: &[(&str, &[&str])] = &[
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
            // Potential past/te (`読めた`, `言えた`, `食べられた`)
            if ending == "た" || ending == "て" {
                deinflect_potential_stem(surface, stem, &features, out);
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

    // 5. Conditional `〜ば`.
    if let Some(stem) = surface.strip_suffix('ば')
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
    // Passive (`〜られ` for Ichidan, `a-row + れ` for Godan).
    if let Some(after_re) = derived_stem.strip_suffix('れ') {
        let mut features = base_features.to_vec();
        features.push(feat("Voice=Pass"));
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
    // Causative (`〜させ` for Ichidan, `a-row + せ` for Godan).
    if let Some(after_se) = derived_stem.strip_suffix('せ') {
        let mut features = base_features.to_vec();
        features.push(feat("Voice=Cau"));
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
        ];
        for &(lemma, upos, specs, expected) in cases {
            let features: Vec<Feature> = specs.iter().map(|s| feat(s)).collect();
            let got = inflect(lemma, upos, &features).expect("inflects");
            assert_eq!(got, expected, "inflect({lemma}, {specs:?})");
            let back = deinflect(expected);
            assert!(
                back.iter().any(|c| c.lemma == lemma && c.upos == upos),
                "deinflect({expected}) did not recover {lemma} ({upos:?}): {back:?}"
            );
        }
    }
}
