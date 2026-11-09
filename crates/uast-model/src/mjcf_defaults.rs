//! MJCF's default classes.

use std::collections::HashMap;

use uast_core::NodeId;

use crate::xml_model::XmlModel;

/// The name of the class every MJCF element falls back to.
pub(crate) const MAIN: &str = "main";

/// MJCF's `default` classes: each holds attribute values for elements by
/// tag, and falls back to the class it is nested in.
#[derive(Debug, Default)]
pub(crate) struct MjcfDefaults {
    /// Each class's `default` element and the class it is nested in.
    classes: HashMap<String, (NodeId, Option<String>)>,
}

impl MjcfDefaults {
    /// Collects the classes under a top-level `default`, which is `main`.
    /// Returns each nested `default` that repeats a class name, or names
    /// none.
    pub(crate) fn collect(&mut self, model: &XmlModel<'_>, top: NodeId) -> Vec<NodeId> {
        let mut repeated = Vec::new();
        let name = model
            .value(top, "class")
            .unwrap_or_else(|| MAIN.to_string());
        self.add(model, top, name, None, &mut repeated);
        repeated
    }

    fn add(
        &mut self,
        model: &XmlModel<'_>,
        element: NodeId,
        name: String,
        parent: Option<String>,
        repeated: &mut Vec<NodeId>,
    ) {
        if self.classes.contains_key(&name) {
            repeated.push(element);
            return;
        }
        self.classes.insert(name.clone(), (element, parent));
        for child in model.elements(element, "default") {
            match model.value(child, "class") {
                Some(class) => self.add(model, child, class, Some(name.clone()), repeated),
                None => repeated.push(child),
            }
        }
    }

    /// Whether a class is defined.
    pub(crate) fn has(&self, class: &str) -> bool {
        class == MAIN || self.classes.contains_key(class)
    }

    /// The value `class` gives attribute `name` of a `tag` element, looking
    /// through the classes it is nested in.
    pub(crate) fn attribute(
        &self,
        model: &XmlModel<'_>,
        class: &str,
        tag: &str,
        name: &str,
    ) -> Option<String> {
        let mut at = Some(class.to_string());
        while let Some(class) = at {
            let (element, parent) = self.classes.get(&class)?;
            if let Some(value) = model
                .element(*element, tag)
                .and_then(|defaults| model.value(defaults, name))
            {
                return Some(value);
            }
            at = parent.clone();
        }
        None
    }
}
