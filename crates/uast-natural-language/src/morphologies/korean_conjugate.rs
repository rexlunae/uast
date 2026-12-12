use uast_core::{Feature, FeatureName, UPos};

/// A candidate morphological reading produced by reverse de-inflection of a
/// Korean verb or adjective surface form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deinflected {
    pub(crate) lemma: String,
    pub(crate) upos: UPos,
    pub(crate) features: Vec<Feature>,
}

const HANGUL_BASE: u32 = 0xAC00;
const HANGUL_END: u32 = 0xD7A3;
const VOWEL_COUNT: u32 = 21;
const TAIL_COUNT: u32 = 28;
const LEAD_STRIDE: u32 = VOWEL_COUNT * TAIL_COUNT;

const VOWEL_A: u32 = 0; // ㅏ
const VOWEL_EO: u32 = 4; // ㅓ
const VOWEL_YEO: u32 = 6; // ㅕ
const VOWEL_O: u32 = 8; // ㅗ
const VOWEL_WA: u32 = 9; // ㅘ
const VOWEL_U: u32 = 13; // ㅜ
const VOWEL_WO: u32 = 14; // ㅝ
const VOWEL_EU: u32 = 18; // ㅡ
const VOWEL_I: u32 = 20; // ㅣ

const TAIL_NONE: u32 = 0;
const TAIL_N: u32 = 4; // ㄴ
const TAIL_L: u32 = 8; // ㄹ
const TAIL_SS: u32 = 20; // ㅆ

fn split_hangul(ch: char) -> Option<(u32, u32, u32)> {
    let code = ch as u32;
    if !(HANGUL_BASE..=HANGUL_END).contains(&code) {
        return None;
    }
    let offset = code - HANGUL_BASE;
    let lead = offset / LEAD_STRIDE;
    let vowel = (offset % LEAD_STRIDE) / TAIL_COUNT;
    let tail = offset % TAIL_COUNT;
    Some((lead, vowel, tail))
}

fn compose_hangul(lead: u32, vowel: u32, tail: u32) -> Option<char> {
    if lead < 19 && vowel < VOWEL_COUNT && tail < TAIL_COUNT {
        char::from_u32(HANGUL_BASE + lead * LEAD_STRIDE + vowel * TAIL_COUNT + tail)
    } else {
        None
    }
}

fn pop_last_char(s: &str) -> Option<(&str, char)> {
    let ch = s.chars().next_back()?;
    Some((&s[..s.len() - ch.len_utf8()], ch))
}

fn is_bright_vowel(vowel: u32) -> bool {
    matches!(vowel, VOWEL_A | VOWEL_O)
}

fn feat(spec: &str) -> Feature {
    spec.parse().expect("valid static UD feature")
}

/// Computes the Korean past-tense stem (`-았`/`-었`/`했`/contracted) of a
/// dictionary stem (lemma without trailing `다`).
fn past_stem(stem: &str) -> Option<String> {
    let (prefix, last) = pop_last_char(stem)?;
    if last == '하' {
        return Some(format!("{prefix}했"));
    }
    let (lead, vowel, tail) = split_hangul(last)?;
    if tail == TAIL_NONE {
        let contracted = match vowel {
            VOWEL_A => compose_hangul(lead, VOWEL_A, TAIL_SS)?,
            VOWEL_EO => compose_hangul(lead, VOWEL_EO, TAIL_SS)?,
            VOWEL_O => compose_hangul(lead, VOWEL_WA, TAIL_SS)?,
            VOWEL_U => compose_hangul(lead, VOWEL_WO, TAIL_SS)?,
            VOWEL_I => compose_hangul(lead, VOWEL_YEO, TAIL_SS)?,
            VOWEL_EU => {
                let prev_bright = pop_last_char(prefix)
                    .and_then(|(_, ch)| split_hangul(ch))
                    .is_some_and(|(_, v, _)| is_bright_vowel(v));
                let target_v = if prev_bright { VOWEL_A } else { VOWEL_EO };
                compose_hangul(lead, target_v, TAIL_SS)?
            }
            _ => return Some(format!("{stem}었")),
        };
        return Some(format!("{prefix}{contracted}"));
    }
    if is_bright_vowel(vowel) {
        Some(format!("{stem}았"))
    } else {
        Some(format!("{stem}었"))
    }
}

/// Forward-inflects a Korean verb or adjective dictionary lemma (`-다`) for
/// `Tense` (`Pres`/`Past`) and `Mood` (`Int`).
pub(crate) fn inflect(lemma: &str, upos: UPos, features: &[Feature]) -> Option<String> {
    if !matches!(upos, UPos::Verb | UPos::Adj) {
        return None;
    }
    let stem = lemma.strip_suffix('다')?;
    if stem.is_empty() {
        return None;
    }
    let is_past = features
        .iter()
        .any(|f| f.name == FeatureName::TENSE && f.values.iter().any(|v| v.as_str() == "Past"));
    let is_int = features
        .iter()
        .any(|f| f.name == FeatureName::MOOD && f.values.iter().any(|v| v.as_str() == "Int"));

    if is_past {
        let pstem = past_stem(stem)?;
        return if is_int {
            if upos == UPos::Verb {
                Some(format!("{pstem}느냐"))
            } else {
                Some(format!("{pstem}냐"))
            }
        } else {
            Some(format!("{pstem}다"))
        };
    }

    if is_int {
        return if upos == UPos::Verb {
            let (prefix, last) = pop_last_char(stem)?;
            if let Some((lead, vowel, tail)) = split_hangul(last)
                && tail == TAIL_L
            {
                let dropped = compose_hangul(lead, vowel, TAIL_NONE)?;
                return Some(format!("{prefix}{dropped}느냐"));
            }
            Some(format!("{stem}느냐"))
        } else {
            Some(format!("{stem}냐"))
        };
    }

    if upos == UPos::Adj {
        return Some(lemma.to_string());
    }

    // Plain declarative present of a Korean verb (`-는다` / `-ㄴ다`).
    let (prefix, last) = pop_last_char(stem)?;
    let (lead, vowel, tail) = split_hangul(last)?;
    if tail == TAIL_NONE || tail == TAIL_L {
        let with_n = compose_hangul(lead, vowel, TAIL_N)?;
        Some(format!("{prefix}{with_n}다"))
    } else {
        Some(format!("{stem}는다"))
    }
}

/// Recovers candidate dictionary stems (without trailing `다`) from a Korean
/// past-tense stem (`-았`/`-었`/`했`/contracted).
fn recover_past_stems(pstem: &str) -> Vec<String> {
    let mut stems = Vec::new();
    if let Some(prefix) = pstem.strip_suffix('했') {
        stems.push(format!("{prefix}하"));
    }
    if let Some(stem) = pstem.strip_suffix('았')
        && !stem.is_empty()
    {
        stems.push(stem.to_string());
    }
    if let Some(stem) = pstem.strip_suffix('었')
        && !stem.is_empty()
    {
        stems.push(stem.to_string());
    }
    if let Some((prefix, last)) = pop_last_char(pstem)
        && let Some((lead, vowel, tail)) = split_hangul(last)
        && tail == TAIL_SS
    {
        match vowel {
            VOWEL_A => {
                if let Some(ch) = compose_hangul(lead, VOWEL_A, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
                if let Some(ch) = compose_hangul(lead, VOWEL_EU, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_EO => {
                if let Some(ch) = compose_hangul(lead, VOWEL_EO, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
                if let Some(ch) = compose_hangul(lead, VOWEL_EU, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_WA => {
                if let Some(ch) = compose_hangul(lead, VOWEL_O, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_WO => {
                if let Some(ch) = compose_hangul(lead, VOWEL_U, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_YEO => {
                if let Some(ch) = compose_hangul(lead, VOWEL_I, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            _ => {}
        }
    }
    stems
}

/// Recovers candidate dictionary stems from a Korean polite `-아요`/`-어요`
/// stem (after stripping trailing `요`).
fn recover_ao_stems(ao_stem: &str) -> Vec<String> {
    let mut stems = Vec::new();
    if let Some(prefix) = ao_stem.strip_suffix('해') {
        stems.push(format!("{prefix}하"));
    }
    if let Some(stem) = ao_stem.strip_suffix('아')
        && !stem.is_empty()
    {
        stems.push(stem.to_string());
    }
    if let Some(stem) = ao_stem.strip_suffix('어')
        && !stem.is_empty()
    {
        stems.push(stem.to_string());
    }
    if let Some((prefix, last)) = pop_last_char(ao_stem)
        && let Some((lead, vowel, tail)) = split_hangul(last)
        && tail == TAIL_NONE
    {
        match vowel {
            VOWEL_A => {
                stems.push(ao_stem.to_string());
                if let Some(ch) = compose_hangul(lead, VOWEL_EU, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_EO => {
                stems.push(ao_stem.to_string());
                if let Some(ch) = compose_hangul(lead, VOWEL_EU, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_WA => {
                if let Some(ch) = compose_hangul(lead, VOWEL_O, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_WO => {
                if let Some(ch) = compose_hangul(lead, VOWEL_U, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            VOWEL_YEO => {
                if let Some(ch) = compose_hangul(lead, VOWEL_I, TAIL_NONE) {
                    stems.push(format!("{prefix}{ch}"));
                }
            }
            _ => {}
        }
    }
    stems
}

/// Reverse-deinflects a Korean verb or adjective surface form into candidate
/// `(lemma, UPos, features)` readings. Callers verify each candidate against
/// known lexicon lemmas.
pub(crate) fn deinflect(form: &str) -> Vec<Deinflected> {
    let mut out = Vec::new();
    if form.chars().count() < 2 {
        return out;
    }

    // 1. Plain declarative endings (`-다`).
    if let Some(body) = form.strip_suffix('다') {
        // Past declarative (`읽었다`, `봤다`, `보았다`, `컸다`, `했다`).
        for stem in recover_past_stems(body) {
            let lemma = format!("{stem}다");
            for upos in [UPos::Verb, UPos::Adj] {
                out.push(Deinflected {
                    lemma: lemma.clone(),
                    upos,
                    features: vec![feat("Tense=Past")],
                });
            }
        }
        // Present declarative verb with closed syllable (`읽는다`).
        if let Some(stem) = body.strip_suffix('는')
            && !stem.is_empty()
        {
            out.push(Deinflected {
                lemma: format!("{stem}다"),
                upos: UPos::Verb,
                features: vec![feat("Tense=Pres")],
            });
        }
        // Present declarative verb with open / ㄹ stem (`본다`, `간다`, `산다`).
        if let Some((prefix, last)) = pop_last_char(body)
            && let Some((lead, vowel, tail)) = split_hangul(last)
            && tail == TAIL_N
        {
            if let Some(open) = compose_hangul(lead, vowel, TAIL_NONE) {
                out.push(Deinflected {
                    lemma: format!("{prefix}{open}다"),
                    upos: UPos::Verb,
                    features: vec![feat("Tense=Pres")],
                });
            }
            if let Some(l_stem) = compose_hangul(lead, vowel, TAIL_L) {
                out.push(Deinflected {
                    lemma: format!("{prefix}{l_stem}다"),
                    upos: UPos::Verb,
                    features: vec![feat("Tense=Pres")],
                });
            }
        }
        // Adjective citation form used as present predicate (`크다`, `작다`).
        if !body.is_empty() {
            out.push(Deinflected {
                lemma: form.to_string(),
                upos: UPos::Adj,
                features: vec![feat("Tense=Pres")],
            });
        }
    }

    // 2. Plain interrogative endings (`-느냐`, `-냐`, `-니`).
    for (suffix, allow_adj) in [("느냐", false), ("냐", true), ("니", true)] {
        if let Some(body) = form.strip_suffix(suffix)
            && !body.is_empty()
        {
            // Past interrogative (`읽었느냐`, `봤느냐`, `컸냐`).
            for stem in recover_past_stems(body) {
                let lemma = format!("{stem}다");
                out.push(Deinflected {
                    lemma: lemma.clone(),
                    upos: UPos::Verb,
                    features: vec![feat("Mood=Int"), feat("Tense=Past")],
                });
                if allow_adj {
                    out.push(Deinflected {
                        lemma,
                        upos: UPos::Adj,
                        features: vec![feat("Mood=Int"), feat("Tense=Past")],
                    });
                }
            }
            // Present interrogative (`읽느냐`, `보느냐`, `크냐`, `사느냐` -> `살다`).
            out.push(Deinflected {
                lemma: format!("{body}다"),
                upos: UPos::Verb,
                features: vec![feat("Mood=Int"), feat("Tense=Pres")],
            });
            if allow_adj {
                out.push(Deinflected {
                    lemma: format!("{body}다"),
                    upos: UPos::Adj,
                    features: vec![feat("Mood=Int"), feat("Tense=Pres")],
                });
            }
            if let Some((prefix, last)) = pop_last_char(body)
                && let Some((lead, vowel, tail)) = split_hangul(last)
                && tail == TAIL_NONE
                && let Some(l_stem) = compose_hangul(lead, vowel, TAIL_L)
            {
                out.push(Deinflected {
                    lemma: format!("{prefix}{l_stem}다"),
                    upos: UPos::Verb,
                    features: vec![feat("Mood=Int"), feat("Tense=Pres")],
                });
            }
        }
    }

    // 3. Polite `-아요`/`-어요` and past `-았어요`/`-었어요` endings.
    if let Some(body) = form.strip_suffix('요')
        && !body.is_empty()
    {
        if let Some(pstem) = body.strip_suffix('어') {
            for stem in recover_past_stems(pstem) {
                let lemma = format!("{stem}다");
                for upos in [UPos::Verb, UPos::Adj] {
                    out.push(Deinflected {
                        lemma: lemma.clone(),
                        upos,
                        features: vec![feat("Tense=Past")],
                    });
                }
            }
        }
        for stem in recover_ao_stems(body) {
            let lemma = format!("{stem}다");
            for upos in [UPos::Verb, UPos::Adj] {
                out.push(Deinflected {
                    lemma: lemma.clone(),
                    upos,
                    features: vec![feat("Tense=Pres")],
                });
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::{deinflect, inflect};
    use uast_core::{Feature, UPos};

    fn feats(items: &[&str]) -> Vec<Feature> {
        items.iter().map(|s| s.parse().unwrap()).collect()
    }

    #[test]
    fn korean_verb_and_adjective_conjugation_roundtrips() {
        assert_eq!(
            inflect("읽다", UPos::Verb, &feats(&["Tense=Pres"])).as_deref(),
            Some("읽는다")
        );
        assert_eq!(
            inflect("보다", UPos::Verb, &feats(&["Tense=Pres"])).as_deref(),
            Some("본다")
        );
        assert_eq!(
            inflect("읽다", UPos::Verb, &feats(&["Tense=Past"])).as_deref(),
            Some("읽었다")
        );
        assert_eq!(
            inflect("보다", UPos::Verb, &feats(&["Tense=Past"])).as_deref(),
            Some("봤다")
        );
        assert_eq!(
            inflect("크다", UPos::Adj, &feats(&["Tense=Past"])).as_deref(),
            Some("컸다")
        );
        assert_eq!(
            inflect("조용하다", UPos::Adj, &feats(&["Tense=Past"])).as_deref(),
            Some("조용했다")
        );
        assert_eq!(
            inflect("읽다", UPos::Verb, &feats(&["Mood=Int", "Tense=Pres"])).as_deref(),
            Some("읽느냐")
        );
        assert_eq!(
            inflect("읽다", UPos::Verb, &feats(&["Mood=Int", "Tense=Past"])).as_deref(),
            Some("읽었느냐")
        );
        assert_eq!(
            inflect("크다", UPos::Adj, &feats(&["Mood=Int", "Tense=Past"])).as_deref(),
            Some("컸냐")
        );

        assert!(deinflect("읽었다").iter().any(|d| d.lemma == "읽다"
            && d.upos == UPos::Verb
            && d.features.iter().any(|f| f.to_string() == "Tense=Past")));
        assert!(deinflect("보았다").iter().any(|d| d.lemma == "보다"
            && d.upos == UPos::Verb
            && d.features.iter().any(|f| f.to_string() == "Tense=Past")));
        assert!(deinflect("봤어요").iter().any(|d| d.lemma == "보다"
            && d.upos == UPos::Verb
            && d.features.iter().any(|f| f.to_string() == "Tense=Past")));
        assert!(deinflect("컸다").iter().any(|d| d.lemma == "크다"
            && d.upos == UPos::Adj
            && d.features.iter().any(|f| f.to_string() == "Tense=Past")));
        assert!(deinflect("읽었느냐").iter().any(|d| d.lemma == "읽다"
            && d.upos == UPos::Verb
            && d.features.iter().any(|f| f.to_string() == "Mood=Int")));
    }
}
