mod case_marker;

pub use case_marker::CaseMarker;

use serde::{Deserialize, Serialize};
use uast_core::{UPos, UniversalRelation};

/// How a clause says which part each phrase plays.
///
/// English, Spanish and German say it by place: the phrase before the verb is
/// the subject. Japanese says it by a particle after the phrase -- は marks the
/// topic, が the subject, を the object -- so the order carries almost nothing
/// and the clause reader has to read the markers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaseMarking {
    /// Place alone, as the relation table gives it.
    None,
    /// A particle after the phrase, as *case* of the phrase's head. The first
    /// marker that matches a particle's form is the one it carries -- a
    /// particle may have more than one use -- and what the marker leaves
    /// unsettled, the table decides.
    Particles(Vec<CaseMarker>),
}

impl CaseMarking {
    /// A language that marks nothing by particle.
    pub fn none() -> Self {
        Self::None
    }

    /// The Japanese particles: は the topic, が the subject, を the object, に
    /// the dative and the place a thing is at, の the possessor, と the
    /// coordinator, and へ the direction.
    ///
    /// Only the particles whose role is the same in every clause are listed.
    /// で, から and より are left out on purpose: で is the copula's form as well
    /// as the particle of place and means, and a table cannot say which a given
    /// sentence meant. A phrase marked by nothing at all is read by its place,
    /// which is how Japanese reads the rest.
    pub fn particles() -> Self {
        let marker = |particle: &str,
                      relation: Option<UniversalRelation>,
                      feature: &str,
                      own: UniversalRelation| {
            CaseMarker {
                particle: particle.to_string(),
                upos: UPos::Adp,
                relation,
                feature: feature.parse().expect("a UD feature this crate writes"),
                own,
            }
        };
        Self::Particles(vec![
            marker("は", None, "Prominence=Top", UniversalRelation::Discourse),
            marker(
                "が",
                Some(UniversalRelation::Nsubj),
                "Case=Nom",
                UniversalRelation::Case,
            ),
            marker(
                "を",
                Some(UniversalRelation::Obj),
                "Case=Acc",
                UniversalRelation::Case,
            ),
            marker(
                "に",
                Some(UniversalRelation::Iobj),
                "Case=Dat",
                UniversalRelation::Case,
            ),
            marker(
                "の",
                Some(UniversalRelation::Nmod),
                "Case=Gen",
                UniversalRelation::Case,
            ),
            marker(
                "と",
                Some(UniversalRelation::Conj),
                "Case=Com",
                UniversalRelation::Cc,
            ),
            marker(
                "へ",
                Some(UniversalRelation::Obl),
                "Case=All",
                UniversalRelation::Case,
            ),
        ])
    }

    /// The Korean particles: 이/가 the subject, 을/를 the object, 에 the dative
    /// and the place a thing is at, 의 the possessor, 와/과 the instrument and
    /// the coordination, and 한테 the dative of a person.
    ///
    /// Korean's particles are josa: a particle has two shapes and the right one
    /// is the one that suits the final sound of the noun before it -- 이 after
    /// a consonant, 가 after a vowel; 을 after a consonant, 를 after a vowel.
    /// Both shapes are listed, with the same relation, the same feature and the
    /// same part of the clause, because the two are one particle written two
    /// ways and this crate's lexicon holds a particle as a word of its own
    /// without knowing what stands before it. Which shape a given noun takes is
    /// therefore the text's, not the table's: an entry is written as the
    /// sentence writes it.
    ///
    /// Only the particles whose role is the same in every clause are listed. The
    /// topic particles 은/는 are left out on purpose: a topic is not a role --
    /// the phrase it marks is as often the object as the subject -- and the
    /// verb-final reader answers a particle that names no role by the phrase's
    /// place, so an entry for one would take the topic's phrase away from that
    /// reading instead of leaving it to it.
    pub fn korean() -> Self {
        let marker = |particle: &str,
                      relation: Option<UniversalRelation>,
                      feature: &str,
                      own: UniversalRelation| {
            CaseMarker {
                particle: particle.to_string(),
                upos: UPos::Adp,
                relation,
                feature: feature.parse().expect("a UD feature this crate writes"),
                own,
            }
        };
        let nominative = Some(UniversalRelation::Nsubj);
        let accusative = Some(UniversalRelation::Obj);
        let dative = Some(UniversalRelation::Iobj);
        let genitive = Some(UniversalRelation::Nmod);
        let comitative = Some(UniversalRelation::Conj);
        Self::Particles(vec![
            marker("이", nominative, "Case=Nom", UniversalRelation::Case),
            marker("가", nominative, "Case=Nom", UniversalRelation::Case),
            marker("을", accusative, "Case=Acc", UniversalRelation::Case),
            marker("를", accusative, "Case=Acc", UniversalRelation::Case),
            marker("에", dative, "Case=Dat", UniversalRelation::Case),
            marker("한테", dative, "Case=Dat", UniversalRelation::Case),
            marker("의", genitive, "Case=Gen", UniversalRelation::Case),
            marker("와", comitative, "Case=Com", UniversalRelation::Cc),
            marker("과", comitative, "Case=Com", UniversalRelation::Cc),
        ])
    }

    /// The marker written `particle`, when this language has one.
    pub fn marker(&self, particle: &str) -> Option<&CaseMarker> {
        match self {
            Self::None => None,
            Self::Particles(markers) => markers.iter().find(|marker| marker.particle == particle),
        }
    }

    /// Whether the language marks its phrases at all.
    pub fn marks(&self) -> bool {
        matches!(self, Self::Particles(markers) if !markers.is_empty())
    }
}
