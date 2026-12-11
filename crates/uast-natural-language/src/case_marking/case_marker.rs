use serde::{Deserialize, Serialize};
use uast_core::{Feature, UPos, UniversalRelation};

/// One particle, and the role it gives the phrase it follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// `Prominence=Top`. It is a feature, not its spelling: the reader uses it
    /// as one and a string here would only be parsed again downstream.
    pub feature: Feature,
    /// The particle's own part in the clause: `case` for が, を and に,
    /// `discourse` for は.
    pub own: UniversalRelation,
}
