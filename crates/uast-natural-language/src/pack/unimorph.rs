use uast_core::{Feature, FeatureName, FeatureValue, LanguageError, UPos};

/// Maps a semicolon-delimited UniMorph feature bundle (for example
/// `"N;ACC;SG"` or `"V;IND;PST;3;SG"`) into a Universal Dependencies part of
/// speech and feature list.
///
/// Unrecognized UniMorph tags are returned as an error rather than silently
/// dropped, except when clearly skipped by a caller.
pub(super) fn parse_unimorph_tags(bundle: &str) -> Result<(UPos, Vec<Feature>), LanguageError> {
    let mut upos: Option<UPos> = None;
    let mut features: Vec<Feature> = Vec::new();
    let mut push = |name: FeatureName, value: FeatureValue| {
        if !features.iter().any(|existing| existing.name == name) {
            features.push(Feature::new(name, value));
        }
    };
    for raw in bundle
        .split(';')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
    {
        match raw {
            // Part of speech
            "N" => upos = Some(UPos::Noun),
            "PROPN" => upos = Some(UPos::Propn),
            "V" => upos = Some(UPos::Verb),
            "ADJ" => upos = Some(UPos::Adj),
            "ADV" => upos = Some(UPos::Adv),
            "DET" | "ART" => upos = Some(UPos::Det),
            "PRO" | "PRON" => upos = Some(UPos::Pron),
            "ADP" => upos = Some(UPos::Adp),
            "NUM" => upos = Some(UPos::Num),
            "AUX" => upos = Some(UPos::Aux),
            "PART" => upos = Some(UPos::Part),
            "CONJ" => upos = Some(UPos::Cconj),
            "INTJ" => upos = Some(UPos::Intj),

            // Number
            "SG" => push(FeatureName::NUMBER, FeatureValue::SING),
            "PL" => push(FeatureName::NUMBER, FeatureValue::PLUR),
            "DU" => push(FeatureName::NUMBER, "Dual".parse()?),

            // Gender
            "MASC" => push(FeatureName::GENDER, "Masc".parse()?),
            "FEM" => push(FeatureName::GENDER, "Fem".parse()?),
            "NEUT" => push(FeatureName::GENDER, "Neut".parse()?),

            // Case
            "NOM" => push(FeatureName::CASE, "Nom".parse()?),
            "ACC" => push(FeatureName::CASE, "Acc".parse()?),
            "GEN" => push(FeatureName::CASE, "Gen".parse()?),
            "DAT" => push(FeatureName::CASE, "Dat".parse()?),
            "INS" => push(FeatureName::CASE, "Ins".parse()?),
            "ESS" | "LOC" => push(FeatureName::CASE, "Loc".parse()?),
            "VOC" => push(FeatureName::CASE, "Voc".parse()?),
            "ABL" => push(FeatureName::CASE, "Abl".parse()?),
            "ALL" => push(FeatureName::CASE, "All".parse()?),
            "COM" => push(FeatureName::CASE, "Com".parse()?),
            "ERG" => push(FeatureName::CASE, "Erg".parse()?),
            "ABS" => push(FeatureName::CASE, "Abs".parse()?),

            // Definiteness
            "DEF" => push(FeatureName::DEFINITE, "Def".parse()?),
            "INDF" => push(FeatureName::DEFINITE, "Ind".parse()?),

            // Tense
            "PRS" => push(FeatureName::TENSE, "Pres".parse()?),
            "PST" => push(FeatureName::TENSE, "Past".parse()?),
            "FUT" => push(FeatureName::TENSE, "Fut".parse()?),

            // Person
            "1" => push(FeatureName::PERSON, FeatureValue::FIRST),
            "2" => push(FeatureName::PERSON, FeatureValue::SECOND),
            "3" => push(FeatureName::PERSON, FeatureValue::THIRD),

            // Mood
            "IND" => push(FeatureName::MOOD, "Ind".parse()?),
            "IMP" => push(FeatureName::MOOD, "Imp".parse()?),
            "SBJV" => push(FeatureName::MOOD, "Sub".parse()?),
            "COND" => push(FeatureName::MOOD, "Cnd".parse()?),

            // Verb form
            "FIN" => push(FeatureName::VERB_FORM, FeatureValue::FIN),
            "NFIN" | "INF" => push(FeatureName::VERB_FORM, FeatureValue::INF),
            "V.PTCP" | "PTCP" => push(FeatureName::VERB_FORM, FeatureValue::PART),
            "V.CVB" | "GER" => push(FeatureName::VERB_FORM, FeatureValue::GER),

            // Aspect & Voice & Polarity & Degree & Animacy & Politeness
            "IPFV" => push(FeatureName::ASPECT, "Imp".parse()?),
            "PFV" => push(FeatureName::ASPECT, "Perf".parse()?),
            "ACT" => push(FeatureName::VOICE, "Act".parse()?),
            "PASS" => push(FeatureName::VOICE, "Pass".parse()?),
            "NEG" => push(FeatureName::POLARITY, "Neg".parse()?),
            "POS" => push(FeatureName::POLARITY, "Pos".parse()?),
            "CMPR" => push(FeatureName::DEGREE, "Cmp".parse()?),
            "SPRL" => push(FeatureName::DEGREE, "Sup".parse()?),
            "ANIM" => push(FeatureName::ANIMACY, "Anim".parse()?),
            "INAN" => push(FeatureName::ANIMACY, "Inan".parse()?),
            "FORM" | "POL" => push(FeatureName::POLITE, "Form".parse()?),
            "INFM" => push(FeatureName::POLITE, "Infm".parse()?),

            // Valid UniMorph structural markers with no direct UD equivalent
            "MASC+FEM" | "LGSPEC1" | "LGSPEC2" | "LGSPEC3" => {}
            other => {
                return Err(LanguageError::new(format!(
                    "unsupported UniMorph feature tag {other:?} in {bundle:?}"
                )));
            }
        }
    }
    let upos = upos.ok_or_else(|| {
        LanguageError::new(format!(
            "UniMorph bundle {bundle:?} names no part of speech"
        ))
    })?;
    Ok((upos, features))
}
