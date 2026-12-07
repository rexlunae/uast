//! Reads a model description's XML tree into the model dialect.

use std::collections::{HashMap, HashSet};

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, BaseDimension, Causality, Decimal, Dimension,
    Initial, ModelNode, NodeId, NodeType, Unit, Variability,
};
use uast_xml::{XmlDocument, XmlParser};

use crate::{
    FmiAttribute, FmiDependencyKind, FmiDocument, FmiError, FmiIssue, FmiType, FmiTypeDefinition,
    FmiUnit, FmiVariable, FmiVersion,
};

type Attributes = Vec<(String, AttributeValue)>;

fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

fn flag(key: &str, value: bool) -> (String, AttributeValue) {
    (key.to_string(), AttributeValue::Flag(value))
}

/// Whether FMI allows a variable with this causality to have this
/// variability (FMI 2.0 §2.2.7 and FMI 3.0 §2.4.7.4).
fn allowed(causality: Causality, variability: Variability) -> bool {
    use Causality as C;
    use Variability as V;
    match variability {
        V::Constant => matches!(causality, C::Output | C::Local),
        V::Fixed | V::Tunable => matches!(
            causality,
            C::Parameter | C::CalculatedParameter | C::Local | C::StructuralParameter
        ),
        V::Discrete => matches!(causality, C::Input | C::Output | C::Local),
        V::Continuous => matches!(causality, C::Input | C::Output | C::Local | C::Independent),
    }
}

/// The `initial` a variable has when it does not state one (FMI 2.0
/// §2.2.7 and FMI 3.0 §2.4.7.5): `exact` for a parameter or a constant,
/// `calculated` for what the model computes, and none for an input or the
/// independent variable, which take no `initial`.
fn default_initial(causality: Causality, variability: Variability) -> Option<Initial> {
    use Causality as C;
    use Variability as V;
    match (causality, variability) {
        (C::Parameter | C::StructuralParameter, _) => Some(Initial::Exact),
        (C::CalculatedParameter, _) => Some(Initial::Calculated),
        (C::Output | C::Local, V::Constant) => Some(Initial::Exact),
        (C::Output | C::Local, _) => Some(Initial::Calculated),
        (C::Input | C::Independent, _) => None,
    }
}

/// A real number as written when `Decimal` holds it (up to 38 significant
/// digits), and otherwise the nearest double; `None` when it is not a
/// finite number.
fn exact_or_nearest(text: &str) -> Option<Decimal> {
    if let Ok(exact) = text.parse() {
        return Some(exact);
    }
    let nearest = text.parse::<f64>().ok().filter(|value| value.is_finite())?;
    format!("{nearest:e}").parse().ok()
}

struct Reader<'a> {
    xml: XmlDocument<'a>,
    version: FmiVersion,
    retype: HashMap<NodeId, (ModelNode, Attributes)>,
    units: Vec<FmiUnit>,
    /// Each type definition's position in `type_definitions`, by name.
    types: HashMap<String, usize>,
    type_definitions: Vec<FmiTypeDefinition>,
    variables: Vec<FmiVariable>,
    /// Every variable's value reference, for checking FMI 3.0 references.
    value_references: HashSet<u64>,
    issues: Vec<FmiIssue>,
}

pub(crate) fn read(source: &str) -> Result<FmiDocument, FmiError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("fmiModelDescription") {
        return Err(FmiError::NotFmi { offset });
    }
    let version = xml
        .attribute_value(root, "fmiVersion")
        .and_then(|value| FmiVersion::from_attribute(&value))
        .ok_or(FmiError::Unsupported { offset })?;
    let model_name = xml
        .attribute_value(root, "modelName")
        .map(|name| name.into_owned());

    let mut reader = Reader {
        xml,
        version,
        retype: HashMap::new(),
        units: Vec::new(),
        types: HashMap::new(),
        type_definitions: Vec::new(),
        variables: Vec::new(),
        value_references: HashSet::new(),
        issues: Vec::new(),
    };
    let mut attributes = vec![text("fmi_version", version.name())];
    if let Some(name) = &model_name {
        attributes.push(text("name", name.clone()));
    }
    reader.retype.insert(root, (ModelNode::Model, attributes));
    reader.read_units(root);
    reader.read_types(root);
    let elements = reader.read_variables(root);
    reader.read_structure(root, &elements);

    let tree = reader.build()?;
    Ok(FmiDocument {
        tree,
        version,
        model_name,
        units: reader.units,
        type_definitions: reader.type_definitions,
        variables: reader.variables,
        issues: reader.issues,
    })
}

impl<'a> Reader<'a> {
    fn offset(&self, id: NodeId) -> u64 {
        self.xml.tree().node(id).span.start
    }

    fn local(&self, id: NodeId) -> &'a str {
        self.xml.local_name(id).unwrap_or_default()
    }

    fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.xml
            .attribute_value(element, name)
            .map(|value| value.trim().to_string())
    }

    /// Where an attribute is, for an issue about it; the element when it is
    /// missing.
    fn at(&self, element: NodeId, name: &str) -> u64 {
        self.xml
            .attribute(element, None, name)
            .map_or_else(|| self.offset(element), |attribute| self.offset(attribute))
    }

    fn invalid(&mut self, element: NodeId, attribute: FmiAttribute) {
        self.issues.push(FmiIssue::InvalidValue {
            offset: self.at(element, attribute.name()),
            attribute,
        });
    }

    /// A number attribute, or `default` when it is absent; a value that is
    /// not a finite number is an issue and reads as the default.
    fn number(
        &mut self,
        element: NodeId,
        name: &str,
        attribute: FmiAttribute,
        default: Decimal,
    ) -> Decimal {
        let Some(value) = self.value(element, name) else {
            return default;
        };
        exact_or_nearest(&value).unwrap_or_else(|| {
            self.issues.push(FmiIssue::InvalidValue {
                offset: self.at(element, name),
                attribute,
            });
            default
        })
    }

    /// A 32-bit unsigned attribute: FMI's value references, indices and
    /// derivatives are all `uint32`.
    fn unsigned(&mut self, element: NodeId, attribute: FmiAttribute) -> Option<u64> {
        let value = self.value(element, attribute.name())?;
        let parsed = value.parse::<u32>().ok().map(u64::from);
        if parsed.is_none() {
            self.invalid(element, attribute);
        }
        parsed
    }

    fn children(&self, element: NodeId, local: &str) -> Vec<NodeId> {
        self.xml
            .child(element, None, local)
            .map(|list| self.xml.child_elements(list))
            .unwrap_or_default()
    }

    // ----- units and types -----

    fn read_units(&mut self, root: NodeId) {
        for unit in self.children(root, "UnitDefinitions") {
            if self.local(unit) != "Unit" {
                continue;
            }
            let name = self.value(unit, "name").unwrap_or_default();
            let base = self.xml.child(unit, None, "BaseUnit");
            let (dimension, factor, base_offset) = match base {
                None => (None, Decimal::from_integer(1), Decimal::from_integer(0)),
                Some(base) => {
                    let mut exponents = [0i8; 8];
                    for dimension in BaseDimension::ALL {
                        let key = dimension.fmi_attribute();
                        if let Some(value) = self.value(base, key) {
                            match value.parse::<i8>() {
                                Ok(exponent) => exponents[dimension.index()] = exponent,
                                Err(_) => self.issues.push(FmiIssue::InvalidValue {
                                    offset: self.at(base, key),
                                    attribute: FmiAttribute::Exponent,
                                }),
                            }
                        }
                    }
                    let factor = self.number(
                        base,
                        "factor",
                        FmiAttribute::Factor,
                        Decimal::from_integer(1),
                    );
                    let offset = self.number(
                        base,
                        "offset",
                        FmiAttribute::Offset,
                        Decimal::from_integer(0),
                    );
                    (Some(Dimension::new(exponents)), factor, offset)
                }
            };
            let dimension_ok = dimension.and_then(|dimension| {
                let named = Unit::from_ucum(&name).ok()?.dimension().ok()?;
                Some(named == dimension)
            });
            if dimension_ok == Some(false) {
                self.issues.push(FmiIssue::DimensionMismatch {
                    offset: self.offset(unit),
                    name: name.clone(),
                });
            }
            let mut attributes = vec![text("name", name.clone())];
            if let Some(dimension) = dimension {
                attributes.push(text("dimension", dimension.to_string()));
            }
            if let Some(ok) = dimension_ok {
                attributes.push(flag("dimension_ok", ok));
            }
            self.retype
                .insert(unit, (ModelNode::UnitDefinition, attributes));
            self.units.push(FmiUnit {
                offset: self.offset(unit),
                name,
                dimension,
                factor,
                base_offset,
                dimension_ok,
            });
        }
    }

    fn read_types(&mut self, root: NodeId) {
        for definition in self.children(root, "TypeDefinitions") {
            // FMI 2.0 wraps the type in a `SimpleType`; FMI 3.0 names it.
            let (holder, variable_type) = match self.version {
                FmiVersion::V2 if self.local(definition) == "SimpleType" => {
                    let found = self
                        .xml
                        .child_elements(definition)
                        .into_iter()
                        .find_map(|inner| {
                            FmiType::from_name(self.local(inner), FmiVersion::V2)
                                .map(|kind| (inner, kind))
                        });
                    let Some(found) = found else {
                        continue;
                    };
                    found
                }
                FmiVersion::V3 => match FmiType::from_definition(self.local(definition)) {
                    Some(kind) => (definition, kind),
                    None => continue,
                },
                _ => continue,
            };
            let name = self.value(definition, "name").unwrap_or_default();
            let unit = self.value(holder, "unit");
            self.retype.insert(
                definition,
                (ModelNode::TypeDefinition, vec![text("name", name.clone())]),
            );
            self.types.insert(name.clone(), self.type_definitions.len());
            self.type_definitions.push(FmiTypeDefinition {
                offset: self.offset(definition),
                name,
                variable_type,
                unit,
            });
        }
    }

    // ----- variables -----

    /// Reads the variables, returning each one's element and the element
    /// that holds its type's attributes.
    fn read_variables(&mut self, root: NodeId) -> Vec<(NodeId, NodeId)> {
        let mut elements = Vec::new();
        for element in self.children(root, "ModelVariables") {
            let typed = match self.version {
                FmiVersion::V2 => {
                    if self.local(element) != "ScalarVariable" {
                        continue;
                    }
                    let found = self
                        .xml
                        .child_elements(element)
                        .into_iter()
                        .find_map(|child| {
                            FmiType::from_name(self.local(child), FmiVersion::V2)
                                .map(|kind| (child, kind))
                        });
                    let Some(found) = found else { continue };
                    found
                }
                FmiVersion::V3 => {
                    let Some(kind) = FmiType::from_name(self.local(element), FmiVersion::V3) else {
                        continue;
                    };
                    (element, kind)
                }
            };
            elements.push((element, typed.0));
            self.variable(element, typed.0, typed.1);
        }

        // A value reference is shared only by an FMI 2.0 alias.
        if self.version == FmiVersion::V3 {
            let mut seen = HashSet::new();
            for variable in &self.variables {
                if let Some(reference) = variable.value_reference
                    && !seen.insert(reference)
                {
                    self.issues.push(FmiIssue::DuplicateValueReference {
                        offset: variable.offset,
                        value_reference: reference,
                    });
                }
            }
        }
        elements
    }

    fn variable(&mut self, element: NodeId, holder: NodeId, kind: FmiType) {
        let offset = self.offset(element);
        let name = self.value(element, "name").unwrap_or_default();
        if name.is_empty() {
            self.invalid(element, FmiAttribute::Name);
        }
        let value_reference = self.unsigned(element, FmiAttribute::ValueReference);
        if value_reference.is_none() && self.value(element, "valueReference").is_none() {
            self.invalid(element, FmiAttribute::ValueReference);
        }
        let causality = match self.value(element, "causality") {
            None => Causality::Local,
            Some(value) => Causality::from_name(&value)
                .filter(|causality| {
                    *causality != Causality::StructuralParameter || self.version == FmiVersion::V3
                })
                .unwrap_or_else(|| {
                    self.invalid(element, FmiAttribute::Causality);
                    Causality::Local
                }),
        };
        let stated = self.value(element, "variability");
        let variability = match &stated {
            // A float is continuous unless it says otherwise; anything else
            // is discrete.
            None if kind.is_float() => Variability::Continuous,
            None => Variability::Discrete,
            Some(value) => Variability::from_name(value).unwrap_or_else(|| {
                self.invalid(element, FmiAttribute::Variability);
                if kind.is_float() {
                    Variability::Continuous
                } else {
                    Variability::Discrete
                }
            }),
        };
        if stated.is_some() && variability == Variability::Continuous && !kind.is_float() {
            self.issues.push(FmiIssue::ContinuousNonFloat { offset });
        } else if kind != FmiType::Clock && !allowed(causality, variability) {
            self.issues.push(FmiIssue::InvalidCombination {
                offset,
                causality,
                variability,
            });
        }
        let initial = match self.value(element, "initial") {
            None => default_initial(causality, variability),
            Some(value) => {
                let initial = Initial::from_name(&value);
                if initial.is_none() {
                    self.invalid(element, FmiAttribute::Initial);
                }
                initial
            }
        };

        let declared_type = self.value(holder, "declaredType");
        let declared = declared_type
            .as_ref()
            .and_then(|name| self.types.get(name))
            .map(|&index| &self.type_definitions[index]);
        if let Some(name) = &declared_type
            && declared.is_none()
        {
            self.issues.push(FmiIssue::UndefinedType {
                offset: self.at(holder, "declaredType"),
                name: name.clone(),
            });
        }
        let unit = self
            .value(holder, "unit")
            .or_else(|| declared.and_then(|definition| definition.unit.clone()))
            .filter(|_| kind.has_unit());
        if let Some(unit) = &unit
            && !self.units.iter().any(|defined| &defined.name == unit)
        {
            self.issues.push(FmiIssue::UndefinedUnit {
                offset,
                unit: unit.clone(),
            });
        }

        let mut attributes = vec![
            text("name", name.clone()),
            text("type", kind.name()),
            text("causality", causality.name()),
            text("variability", variability.name()),
        ];
        if let Some(reference) = value_reference {
            attributes.push((
                "value_reference".to_string(),
                AttributeValue::Integer(reference as i64),
            ));
        }
        if let Some(initial) = initial {
            attributes.push(text("initial", initial.name()));
        }
        if let Some(unit) = &unit {
            attributes.push(text("unit", unit.clone()));
        }
        self.retype
            .insert(element, (ModelNode::Variable, attributes));
        self.variables.push(FmiVariable {
            offset,
            name,
            value_reference,
            variable_type: kind,
            causality,
            variability,
            initial,
            unit,
            declared_type,
        });
    }

    // ----- references -----

    /// Whether a reference names a variable: a 1-based index in FMI 2.0, a
    /// value reference in FMI 3.0.
    fn names_variable(&self, reference: u64) -> bool {
        match self.version {
            FmiVersion::V2 => reference >= 1 && reference <= self.variables.len() as u64,
            FmiVersion::V3 => self.value_references.contains(&reference),
        }
    }

    /// Checks a reference, listing it when it dangles.
    fn check(&mut self, offset: u64, reference: u64) -> bool {
        let ok = self.names_variable(reference);
        if !ok {
            self.issues
                .push(FmiIssue::DanglingReference { offset, reference });
        }
        ok
    }

    fn read_structure(&mut self, root: NodeId, elements: &[(NodeId, NodeId)]) {
        self.value_references = self
            .variables
            .iter()
            .filter_map(|variable| variable.value_reference)
            .collect();
        // A derivative names its state.
        for &(_, holder) in elements {
            if let Some(reference) = self.unsigned(holder, FmiAttribute::Derivative) {
                let offset = self.at(holder, "derivative");
                self.check(offset, reference);
            }
        }

        let mut entries = Vec::new();
        for child in self.children(root, "ModelStructure") {
            match self.version {
                FmiVersion::V2 => {
                    let Some(kind) = FmiDependencyKind::from_v2_list(self.local(child)) else {
                        continue;
                    };
                    for unknown in self.xml.child_elements(child) {
                        if self.local(unknown) == "Unknown" {
                            entries.push((unknown, kind, "index"));
                        }
                    }
                }
                FmiVersion::V3 => {
                    if let Some(kind) = FmiDependencyKind::from_v3_element(self.local(child)) {
                        entries.push((child, kind, "valueReference"));
                    }
                }
            }
        }
        for (entry, kind, key) in entries {
            let attribute = if key == "index" {
                FmiAttribute::Index
            } else {
                FmiAttribute::ValueReference
            };
            let mut ok = match self.value(entry, key) {
                None => {
                    self.invalid(entry, attribute);
                    false
                }
                Some(value) => match value.parse::<u32>().map(u64::from) {
                    Ok(reference) => self.check(self.at(entry, key), reference),
                    Err(_) => {
                        self.invalid(entry, attribute);
                        false
                    }
                },
            };
            if let Some(list) = self.value(entry, "dependencies") {
                let offset = self.at(entry, "dependencies");
                for word in list.split_ascii_whitespace() {
                    match word.parse::<u32>().map(u64::from) {
                        Ok(reference) => ok &= self.check(offset, reference),
                        Err(_) => {
                            self.invalid(entry, FmiAttribute::Dependencies);
                            ok = false;
                        }
                    }
                }
            }
            self.retype.insert(
                entry,
                (
                    ModelNode::Dependency,
                    vec![text("kind", kind.name()), flag("reference_ok", ok)],
                ),
            );
        }
    }

    // ----- the tree -----

    fn build(&mut self) -> Result<uast_core::Tree, FmiError> {
        let mut builder = uast_core::TreeBuilder::new();
        let root = self.xml.tree().root();
        let id = self.copy(&mut builder, root)?;
        Ok(builder.finish(id)?)
    }

    fn copy(
        &mut self,
        builder: &mut uast_core::TreeBuilder,
        id: NodeId,
    ) -> Result<NodeId, FmiError> {
        let children = self.xml.tree().node(id).children.clone();
        let mut copied = Vec::with_capacity(children.len());
        for child in children {
            copied.push(self.copy(builder, child)?);
        }
        let node = self.xml.tree().node(id);
        if node.node_type == NodeType::ROOT {
            let language = text(AttributeKey::Language, self.version.language());
            return Ok(builder.push(NodeType::ROOT, node.span, vec![language], &copied)?);
        }
        let (node_type, mut attributes) = match self.retype.remove(&id) {
            Some((kind, attributes)) => (kind.node_type(), attributes),
            None => (node.node_type, Vec::new()),
        };
        attributes.extend(node.attributes.iter().cloned());
        Ok(builder.push(node_type, node.span, attributes, &copied)?)
    }
}
