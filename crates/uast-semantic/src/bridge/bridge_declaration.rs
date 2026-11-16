use crate::bridge::{BridgeFunction, BridgeInclude, BridgeItem, BridgeSide};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// One bridge between two languages, as its declaration gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bridge {
    /// The name the declaration has on the side it is written in (the
    /// Rust module's name, `ffi`).
    pub name: String,
    /// The scopes of its file the declaration is written inside,
    /// outermost first (the modules around a `#[cxx::bridge]` module);
    /// empty when it is at the top of the file. What the declaring side
    /// defines for the bridge is found in the innermost of them.
    pub scope: Vec<String>,
    /// The namespace the bridge puts its items in on the foreign side,
    /// unless an item says otherwise ([`BridgeName::namespace`] holds
    /// each item's own, already worked out).
    ///
    /// [`BridgeName::namespace`]: crate::bridge::BridgeName::namespace
    pub namespace: Vec<String>,
    /// The files of the foreign side the declaration names as declaring
    /// what that side defines, in order.
    pub includes: Vec<BridgeInclude>,
    /// What the bridge declares, in order.
    pub items: Vec<BridgeItem>,
    /// The condition the whole declaration is under, as written
    /// (`cfg(...)`'s argument), when it has one.
    pub condition: Option<String>,
    pub span: Span,
}

impl Bridge {
    /// The functions `side` defines, which the other side calls.
    pub fn functions_of(&self, side: BridgeSide) -> impl Iterator<Item = &BridgeFunction> {
        self.items.iter().filter_map(move |item| match item {
            BridgeItem::Function(function) if function.defined_by == side => Some(function),
            _ => None,
        })
    }
}
