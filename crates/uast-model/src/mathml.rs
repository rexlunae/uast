//! The names a MathML expression uses.

use std::collections::HashSet;

use uast_core::NodeId;

use crate::xml_model::XmlModel;

/// Each `ci` below `math` that a `bvar` does not bind, with its offset.
///
/// A name bound by a `bvar` (a lambda's argument, an integral's variable)
/// is local to the expression, so it names nothing in the model.
pub(crate) fn free_names(model: &XmlModel<'_>, math: NodeId) -> Vec<(String, u64)> {
    let elements = model.descendants(math);
    let bound: HashSet<String> = elements
        .iter()
        .filter(|&&element| model.local(element) == "bvar")
        .flat_map(|&bvar| model.elements(bvar, "ci"))
        .map(|ci| model.xml.text(ci).trim().to_string())
        .collect();
    elements
        .into_iter()
        .filter(|&element| model.local(element) == "ci")
        .map(|ci| (model.xml.text(ci).trim().to_string(), model.offset(ci)))
        .filter(|(name, _)| !bound.contains(name))
        .collect()
}

/// Every `ci` below `math`, bound or free, with its offset.
pub(crate) fn all_names(model: &XmlModel<'_>, math: NodeId) -> Vec<(String, u64)> {
    model
        .descendants(math)
        .into_iter()
        .filter(|&element| model.local(element) == "ci")
        .map(|ci| (model.xml.text(ci).trim().to_string(), model.offset(ci)))
        .collect()
}
