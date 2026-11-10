//! Reads a CellML document's XML tree into the model dialect.

use std::collections::{HashMap, HashSet};

use uast_core::{Causality, Dimension, ModelNode, NodeId};
use uast_math::ContentMathmlReader;
use uast_xml::XmlParser;

use crate::mathml::all_names;
use crate::si_unit;
use crate::unit_progress::Progress;
use crate::xml_model::{Attributes, XmlModel, flag, text};
use crate::{
    CellmlDocument, CellmlError, CellmlVersion, DefinedUnit, EquationKind, ModelEquation,
    ModelIssue, ModelVariable, VariableRole,
};

/// A unit's scope and name: the component it is defined in, or `None` for
/// the model.
type UnitKey = (Option<String>, String);

struct Reader<'a> {
    model: XmlModel<'a>,
    version: CellmlVersion,
    /// Each unit the model defines, by scope and name.
    unit_elements: HashMap<UnitKey, NodeId>,
    imported_units: HashSet<String>,
    imported_components: HashSet<String>,
    dimensions: HashMap<UnitKey, Progress>,
    /// Each component's variables.
    variables_of: HashMap<String, HashSet<String>>,
    units: Vec<DefinedUnit>,
    components: Vec<String>,
    variables: Vec<ModelVariable>,
    equations: Vec<ModelEquation>,
    issues: Vec<ModelIssue>,
}

pub(crate) fn read(source: &str) -> Result<CellmlDocument, CellmlError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("model") {
        return Err(CellmlError::NotCellml { offset });
    }
    let version = xml
        .namespace(root)
        .and_then(CellmlVersion::from_namespace)
        .ok_or(CellmlError::Unsupported { offset })?;
    let model_name = xml
        .attribute_value(root, "name")
        .map(|name| name.trim().to_string());

    let mut reader = Reader {
        model: XmlModel::new(xml, Some(version.namespace())),
        version,
        unit_elements: HashMap::new(),
        imported_units: HashSet::new(),
        imported_components: HashSet::new(),
        dimensions: HashMap::new(),
        variables_of: HashMap::new(),
        units: Vec::new(),
        components: Vec::new(),
        variables: Vec::new(),
        equations: Vec::new(),
        issues: Vec::new(),
    };
    let mut attributes = Vec::new();
    if let Some(name) = &model_name {
        attributes.push(text("name", name.clone()));
    }
    reader.model.mark(root, ModelNode::Model, attributes);
    reader.read_imports(root);
    reader.declare_units(root);
    reader.read_units(root);
    reader.declare_components(root);
    for component in reader.model.elements(root, "component") {
        reader.read_component(component);
    }
    for connection in reader.model.elements(root, "connection") {
        reader.read_connection(connection);
    }
    reader.read_hierarchy(root);

    // Imported units are read first, but the list follows the document.
    reader.units.sort_by_key(|unit| unit.offset);
    let tree = reader.model.build(&version.language())?;
    Ok(CellmlDocument {
        tree,
        version,
        model_name,
        units: reader.units,
        components: reader.components,
        variables: reader.variables,
        equations: reader.equations,
        issues: reader.issues,
    })
}

impl Reader<'_> {
    fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.model.value(element, name)
    }

    fn dangling(&mut self, element: NodeId, attribute: &str, reference: String) {
        self.issues.push(ModelIssue::DanglingReference {
            offset: self.model.at(element, attribute),
            reference,
        });
    }

    fn duplicate(&mut self, element: NodeId, id: String) {
        self.issues.push(ModelIssue::DuplicateId {
            offset: self.model.offset(element),
            id,
        });
    }

    // ----- imports -----

    fn read_imports(&mut self, root: NodeId) {
        for import in self.model.elements(root, "import") {
            for item in self.model.native_children(import) {
                let Some(name) = self.value(item, "name") else {
                    continue;
                };
                match self.model.local(item) {
                    "units" => {
                        if !self.imported_units.insert(name.clone()) {
                            self.duplicate(item, name.clone());
                        }
                        self.model.mark(
                            item,
                            ModelNode::UnitDefinition,
                            vec![text("name", name.clone()), flag("imported", true)],
                        );
                        self.units.push(DefinedUnit {
                            offset: self.model.offset(item),
                            name,
                            scope: None,
                            dimension: None,
                        });
                    }
                    "component" => {
                        if !self.imported_components.insert(name.clone()) {
                            self.duplicate(item, name.clone());
                        }
                        self.model.mark(
                            item,
                            ModelNode::Component,
                            vec![text("name", name), flag("imported", true)],
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // ----- units -----

    /// Each `units` element with its scope, in document order: the model's,
    /// then, in CellML 1.x, those inside components.
    fn unit_definitions(&self, root: NodeId) -> Vec<(Option<String>, NodeId)> {
        let mut found: Vec<_> = self
            .model
            .elements(root, "units")
            .into_iter()
            .map(|units| (None, units))
            .collect();
        for component in self.model.elements(root, "component") {
            let scope = self.value(component, "name").unwrap_or_default();
            for units in self.model.elements(component, "units") {
                found.push((Some(scope.clone()), units));
            }
        }
        found.sort_by_key(|&(_, units)| self.model.offset(units));
        found
    }

    fn declare_units(&mut self, root: NodeId) {
        for (scope, units) in self.unit_definitions(root) {
            let name = self.value(units, "name").unwrap_or_default();
            let clash = scope.is_none() && self.imported_units.contains(&name);
            if clash
                || self
                    .unit_elements
                    .contains_key(&(scope.clone(), name.clone()))
            {
                self.duplicate(units, name);
                continue;
            }
            self.unit_elements.insert((scope, name), units);
        }
    }

    /// The definition a unit name resolves to from `scope`: the component's
    /// own unit, then the model's.
    fn resolve(&self, scope: &Option<String>, name: &str) -> Option<UnitKey> {
        [scope.clone(), None]
            .into_iter()
            .map(|scope| (scope, name.to_string()))
            .find(|key| self.unit_elements.contains_key(key))
    }

    fn unit_known(&self, scope: &Option<String>, name: &str) -> bool {
        self.resolve(scope, name).is_some()
            || self.imported_units.contains(name)
            || si_unit::cellml(name).is_some()
    }

    fn read_units(&mut self, root: NodeId) {
        for (scope, units) in self.unit_definitions(root) {
            let name = self.value(units, "name").unwrap_or_default();
            let key = (scope.clone(), name.clone());
            let dimension = if self.unit_elements.get(&key) == Some(&units) {
                self.dimension(&key)
            } else {
                None
            };
            let mut attributes: Attributes = vec![text("name", name.clone())];
            if let Some(scope) = &scope {
                attributes.push(text("scope", scope.clone()));
            }
            if let Some(dimension) = dimension {
                attributes.push(text("dimension", dimension.to_string()));
            }
            self.model
                .mark(units, ModelNode::UnitDefinition, attributes);
            self.units.push(DefinedUnit {
                offset: self.model.offset(units),
                name,
                scope,
                dimension,
            });
        }
    }

    /// The dimension of the unit defined at `key`, worked out once through
    /// the units it is made of. A unit met again while it is being worked
    /// out is defined in terms of itself.
    fn dimension(&mut self, key: &UnitKey) -> Option<Dimension> {
        match self.dimensions.get(key) {
            Some(Progress::Done(dimension)) => return *dimension,
            Some(Progress::Open) => {
                let element = self.unit_elements[key];
                self.issues.push(ModelIssue::CyclicUnit {
                    offset: self.model.offset(element),
                    unit: key.1.clone(),
                });
                self.dimensions.insert(key.clone(), Progress::Done(None));
                return None;
            }
            None => {}
        }
        self.dimensions.insert(key.clone(), Progress::Open);
        let element = self.unit_elements[key];
        let mut dimension = Some(Dimension::default());
        if self.value(element, "base_units").as_deref() == Some("yes") {
            // A base unit the model introduces is a dimension of its own,
            // which the eight SI dimensions cannot state.
            dimension = None;
        }
        for part in self.model.elements(element, "unit") {
            let name = self.value(part, "units").unwrap_or_default();
            let base = if let Some(inner) = self.resolve(&key.0, &name) {
                self.dimension(&inner)
            } else if let Some(builtin) = si_unit::cellml(&name) {
                Some(builtin)
            } else {
                if !self.imported_units.contains(&name) {
                    self.issues.push(ModelIssue::UndefinedUnit {
                        offset: self.model.at(part, "units"),
                        unit: name,
                    });
                }
                None
            };
            let exponent = match self.value(part, "exponent") {
                None => Some(1.0),
                Some(value) => value.parse::<f64>().ok().or_else(|| {
                    self.issues.push(ModelIssue::InvalidValue {
                        offset: self.model.at(part, "exponent"),
                    });
                    None
                }),
            };
            if let Some(multiplier) = self.value(part, "multiplier")
                && multiplier.parse::<f64>().is_err()
            {
                self.issues.push(ModelIssue::InvalidValue {
                    offset: self.model.at(part, "multiplier"),
                });
            }
            let power = exponent
                .filter(|exponent| exponent.fract() == 0.0 && exponent.abs() <= f64::from(i8::MAX))
                .map(|exponent| exponent as i8);
            dimension = match (dimension, base, power) {
                (Some(dimension), Some(base), Some(power)) => base
                    .checked_pow(power)
                    .and_then(|part| dimension.checked_mul(part)),
                _ => None,
            };
        }
        if let Some(Progress::Done(found)) = self.dimensions.get(key) {
            // Found to be cyclic while its parts were worked out.
            return *found;
        }
        self.dimensions
            .insert(key.clone(), Progress::Done(dimension));
        dimension
    }

    // ----- components -----

    fn declare_components(&mut self, root: NodeId) {
        for component in self.model.elements(root, "component") {
            let name = self.value(component, "name").unwrap_or_default();
            if self.imported_components.contains(&name) || self.variables_of.contains_key(&name) {
                self.duplicate(component, name);
                continue;
            }
            let mut names = HashSet::new();
            for variable in self.model.elements(component, "variable") {
                let variable_name = self.value(variable, "name").unwrap_or_default();
                if !names.insert(variable_name.clone()) {
                    self.duplicate(variable, variable_name);
                }
            }
            self.variables_of.insert(name, names);
        }
    }

    fn has_variable(&self, component: &str, variable: &str) -> bool {
        self.variables_of
            .get(component)
            .is_some_and(|names| names.contains(variable))
    }

    fn read_component(&mut self, component: NodeId) {
        let name = self.value(component, "name").unwrap_or_default();
        self.model.mark(
            component,
            ModelNode::Component,
            vec![text("name", name.clone())],
        );
        self.components.push(name.clone());

        for variable in self.model.elements(component, "variable") {
            self.read_variable(variable, &name);
        }
        for math in self.model.maths(component) {
            for expression in self.model.xml.child_elements(math) {
                if !self.model.is_mathml(expression) {
                    continue;
                }
                self.equation(
                    expression,
                    Some(expression),
                    EquationKind::Equation,
                    None,
                    &name,
                );
            }
        }
        for reset in self.model.elements(component, "reset") {
            let mut attributes = Vec::new();
            let mut ok = true;
            let mut targets = Vec::new();
            for key in ["variable", "test_variable"] {
                let target = self.value(reset, key);
                if let Some(target) = &target {
                    attributes.push(text(key, target.clone()));
                    if !self.has_variable(&name, target) {
                        ok = false;
                        self.dangling(reset, key, target.clone());
                    }
                }
                targets.push(target);
            }
            if let Some(order) = self.value(reset, "order") {
                if order.parse::<i64>().is_err() {
                    self.issues.push(ModelIssue::InvalidValue {
                        offset: self.model.at(reset, "order"),
                    });
                }
                attributes.push(text("order", order));
            }
            attributes.push(flag("reference_ok", ok));
            self.model.mark(reset, ModelNode::Event, attributes);
            let [variable, test_variable]: [Option<String>; 2] =
                targets.try_into().expect("two targets");
            for element in self.model.native_children(reset) {
                let (kind, target) = match self.model.local(element) {
                    "reset_value" => (EquationKind::Assignment, variable.clone()),
                    "test_value" => (EquationKind::Trigger, test_variable.clone()),
                    _ => continue,
                };
                let math = self.model.math(element);
                self.equation(element, math, kind, target, &name);
            }
        }
    }

    fn read_variable(&mut self, variable: NodeId, component: &str) {
        let scope = Some(component.to_string());
        let name = self.value(variable, "name").unwrap_or_default();
        let unit = self.value(variable, "units");
        if let Some(unit) = &unit
            && !self.unit_known(&scope, unit)
        {
            self.issues.push(ModelIssue::UndefinedUnit {
                offset: self.model.at(variable, "units"),
                unit: unit.clone(),
            });
        }
        let causality = if self.version.is_1x() {
            for key in ["public_interface", "private_interface"] {
                if let Some(value) = self.value(variable, key)
                    && !matches!(value.as_str(), "in" | "out" | "none")
                {
                    self.issues.push(ModelIssue::InvalidValue {
                        offset: self.model.at(variable, key),
                    });
                }
            }
            Some(match self.value(variable, "public_interface").as_deref() {
                Some("in") => Causality::Input,
                Some("out") => Causality::Output,
                _ => Causality::Local,
            })
        } else {
            if let Some(value) = self.value(variable, "interface")
                && !matches!(
                    value.as_str(),
                    "none" | "public" | "private" | "public_and_private"
                )
            {
                self.issues.push(ModelIssue::InvalidValue {
                    offset: self.model.at(variable, "interface"),
                });
            }
            None
        };
        let initial_value = self.value(variable, "initial_value");
        if let Some(initial) = &initial_value
            && initial.parse::<f64>().is_err()
        {
            // CellML 2.0 may name another variable of the component; 1.x
            // takes only a number.
            if self.version.is_1x() {
                self.issues.push(ModelIssue::InvalidValue {
                    offset: self.model.at(variable, "initial_value"),
                });
            } else if !self.has_variable(component, initial) {
                self.dangling(variable, "initial_value", initial.clone());
            }
        }

        let mut attributes = vec![
            text("name", name.clone()),
            text("role", VariableRole::Variable.name()),
            text("scope", component),
        ];
        if let Some(unit) = &unit {
            attributes.push(text("unit", unit.clone()));
        }
        if let Some(causality) = causality {
            attributes.push(text("causality", causality.name()));
        }
        if let Some(initial) = &initial_value {
            attributes.push(text("initial_value", initial.clone()));
        }
        self.model.mark(variable, ModelNode::Variable, attributes);
        self.variables.push(ModelVariable {
            offset: self.model.offset(variable),
            name,
            scope,
            role: VariableRole::Variable,
            unit,
            causality,
            variability: None,
            initial_value,
        });
    }

    /// Re-types `element` as an equation of `kind` whose MathML is `math`,
    /// and checks that each `ci` in it is a variable of `component`.
    fn equation(
        &mut self,
        element: NodeId,
        math: Option<NodeId>,
        kind: EquationKind,
        target: Option<String>,
        component: &str,
    ) {
        let mut names_ok = true;
        if let Some(math) = math {
            for (name, offset) in all_names(&self.model, math) {
                if !self.has_variable(component, &name) {
                    names_ok = false;
                    self.issues.push(ModelIssue::DanglingReference {
                        offset,
                        reference: name,
                    });
                }
            }
        }
        let mut attributes = vec![text("kind", kind.name()), text("scope", component)];
        if let Some(target) = &target {
            attributes.push(text("target", target.clone()));
        }
        if math.is_some() {
            attributes.push(flag("names_ok", names_ok));
        }
        self.model.mark(element, ModelNode::Equation, attributes);
        self.equations.push(ModelEquation {
            offset: self.model.offset(element),
            kind,
            target,
            scope: Some(component.to_string()),
            math: math.map(|math| self.model.span(math)),
            meaning: math.map(|math| ContentMathmlReader::read_element(&self.model.xml, math)),
        });
    }

    // ----- connections and the hierarchy -----

    fn component_known(&self, name: &str) -> bool {
        self.variables_of.contains_key(name) || self.imported_components.contains(name)
    }

    fn read_connection(&mut self, connection: NodeId) {
        // CellML 1.x names the components in `map_components`; 2.0 on the
        // connection itself.
        let holder = if self.version.is_1x() {
            self.model.element(connection, "map_components")
        } else {
            Some(connection)
        };
        let mut components = [None, None];
        let mut ok = true;
        for (index, key) in ["component_1", "component_2"].into_iter().enumerate() {
            let name = holder.and_then(|holder| self.value(holder, key));
            match (&name, holder) {
                (Some(name), Some(holder)) if !self.component_known(name) => {
                    ok = false;
                    self.dangling(holder, key, name.clone());
                }
                (None, _) => ok = false,
                _ => {}
            }
            components[index] = name;
        }
        let mut attributes = Vec::new();
        for (key, name) in ["component_1", "component_2"].into_iter().zip(&components) {
            if let Some(name) = name {
                attributes.push(text(key, name.clone()));
            }
        }
        attributes.push(flag("reference_ok", ok));
        self.model
            .mark(connection, ModelNode::Connection, attributes);

        for map in self.model.elements(connection, "map_variables") {
            let mut ok = true;
            let mut attributes = Vec::new();
            for (key, component) in ["variable_1", "variable_2"].into_iter().zip(&components) {
                let Some(variable) = self.value(map, key) else {
                    ok = false;
                    continue;
                };
                attributes.push(text(key, variable.clone()));
                // A variable of an imported component is in another
                // document, so only a local component's can be checked; one
                // of a component that is not there at all cannot resolve.
                match component {
                    None => ok = false,
                    Some(component) if self.variables_of.contains_key(component) => {
                        if !self.has_variable(component, &variable) {
                            ok = false;
                            self.dangling(map, key, variable);
                        }
                    }
                    Some(component) => {
                        if !self.component_known(component) {
                            ok = false;
                        }
                    }
                }
            }
            attributes.push(flag("reference_ok", ok));
            self.model.mark(map, ModelNode::Connection, attributes);
        }
    }

    /// Checks the components a 1.x `group` or a 2.0 `encapsulation` names.
    fn read_hierarchy(&mut self, root: NodeId) {
        for element in self.model.descendants(root) {
            if self.model.local(element) != "component_ref" {
                continue;
            }
            if let Some(name) = self.value(element, "component")
                && !self.component_known(&name)
            {
                self.dangling(element, "component", name);
            }
        }
    }
}
