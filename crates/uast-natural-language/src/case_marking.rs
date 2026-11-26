use uast_core::{UPos, UniversalRelation};

/// How a clause says which part each phrase plays.
///
/// English, Spanish and German say it by place: the phrase before the verb is
/// the subject. Japanese says it by a particle after the phrase -- は marks the
/// topic, が the subject, を the object -- so the order carries almost nothing
/// and the clause reader has to read the markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaseMarking {
    /// Place alone, as the relation table gives it.
    None,
    /// A particle after the phrase, as *case* of the phrase's head. The first
    /// marker that matches a particle's form is the one it carries -- a
    /// particle may have more than one use -- and what the marker leaves
    /// unsettled, the table decides.
    Particles(Vec<CaseMarker>),
}

/// One particle, and the role it gives the phrase it follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseMarker {
    /// The particle as it is written: は.
    pub particle: String,
    /// The word class the particle is, so a reader can tell the particle's
    /// word from a noun that happens to be spelled the same.
    pub upos: UPos,
    /// The relation the particle gives its phrase, when it gives one.
    pub relation: Option<UniversalRelation>,
    /// What the particle says about the phrase. が is `Case=Nom` and を is
    /// `Case=Acc`; は marks prominence rather than case, so it is
    /// `Prominence=Top`.
    pub feature: String,
    /// The particle's own part in the clause: `case` for が, を and に,
    /// `discourse` for は.
    pub own: UniversalRelation,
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
                feature: feature.to_string(),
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
