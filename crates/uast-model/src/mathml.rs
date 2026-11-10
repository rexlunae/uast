//! The names a MathML expression uses.

use std::collections::HashSet;

use uast_core::NodeId;

use crate::xml_model::XmlModel;

/// The MathML children of an element; an annotation's content is not
/// MathML that the expression evaluates.
fn children(model: &XmlModel<'_>, element: NodeId) -> Vec<NodeId> {
    model
        .xml
        .child_elements(element)
        .into_iter()
        .filter(|&child| {
            model.is_mathml(child) && !matches!(model.local(child), "annotation" | "annotation-xml")
        })
        .collect()
}

fn name(model: &XmlModel<'_>, ci: NodeId) -> (String, u64) {
    (model.xml.text(ci).trim().to_string(), model.offset(ci))
}

/// Each `ci` below `math` that no enclosing `bvar` binds, with its offset.
///
/// A `bvar` binds its name in the element it is a child of (a lambda, an
/// integral, a sum), and only there: the same name outside that element
/// names something in the model.
pub(crate) fn free_names(model: &XmlModel<'_>, math: NodeId) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    free(model, math, &HashSet::new(), &mut found);
    found
}

fn free(
    model: &XmlModel<'_>,
    element: NodeId,
    bound: &HashSet<String>,
    found: &mut Vec<(String, u64)>,
) {
    let children = children(model, element);
    let mut inner = bound.clone();
    for &child in &children {
        if model.local(child) == "bvar" {
            for ci in children_named(model, child, "ci") {
                inner.insert(name(model, ci).0);
            }
        }
    }
    for child in children {
        match model.local(child) {
            "bvar" => {}
            "ci" => {
                let (text, offset) = name(model, child);
                if !inner.contains(&text) {
                    found.push((text, offset));
                }
            }
            _ => free(model, child, &inner, found),
        }
    }
}

fn children_named(model: &XmlModel<'_>, element: NodeId, local: &str) -> Vec<NodeId> {
    children(model, element)
        .into_iter()
        .filter(|&child| model.local(child) == local)
        .collect()
}

/// Every `ci` below `math`, bound or free, with its offset.
pub(crate) fn all_names(model: &XmlModel<'_>, math: NodeId) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    let mut stack = vec![math];
    while let Some(element) = stack.pop() {
        for child in children(model, element).into_iter().rev() {
            if model.local(child) == "ci" {
                found.push(name(model, child));
            } else {
                stack.push(child);
            }
        }
    }
    found.sort_by_key(|&(_, offset)| offset);
    found
}
