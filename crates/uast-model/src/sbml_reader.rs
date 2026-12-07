//! Reads an SBML document's XML tree into the model dialect.

use std::collections::{HashMap, HashSet};

use uast_core::{Dimension, ModelNode, NodeId, Variability};
use uast_math::ContentMathmlReader;
use uast_xml::XmlParser;

use crate::mathml::free_names;
use crate::participant_role::ParticipantRole;
use crate::sbml_target::Target;
use crate::si_unit;
use crate::sid::Sid;
use crate::sid_kind::SidKind;
use crate::xml_model::{Attributes, XmlModel, flag, text};
use crate::{
    DefinedUnit, EquationKind, ModelEquation, ModelIssue, ModelVariable, SbmlDocument, SbmlError,
    VariableRole,
};

/// The units Level 2 predefines and a model may redefine.
const LEVEL2_UNITS: [&str; 5] = ["substance", "volume", "area", "length", "time"];

struct Reader<'a> {
    model: XmlModel<'a>,
    level: u8,
    ids: HashMap<String, Sid>,
    unit_names: HashSet<String>,
    units: Vec<DefinedUnit>,
    variables: Vec<ModelVariable>,
    equations: Vec<ModelEquation>,
    issues: Vec<ModelIssue>,
    /// What each rule and initial assignment defines, for the checks that
    /// need all of them.
    definitions: Vec<(EquationKind, String, u64)>,
}

pub(crate) fn read(source: &str) -> Result<SbmlDocument, SbmlError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("sbml") {
        return Err(SbmlError::NotSbml { offset });
    }
    let number = |name: &str| {
        xml.attribute_value(root, name)
            .and_then(|value| value.trim().parse::<u8>().ok())
    };
    let (level, version) = match (number("level"), number("version")) {
        (Some(2), Some(version @ 1..=5)) => (2, version),
        (Some(3), Some(version @ 1..=2)) => (3, version),
        _ => return Err(SbmlError::Unsupported { offset }),
    };

    let namespace = xml.namespace(root).map(str::to_string);
    let mut reader = Reader {
        model: XmlModel::new(xml, namespace.as_deref()),
        level,
        ids: HashMap::new(),
        unit_names: HashSet::new(),
        units: Vec::new(),
        variables: Vec::new(),
        equations: Vec::new(),
        issues: Vec::new(),
        definitions: Vec::new(),
    };
    let model = reader.model.element(root, "model");
    let model_id = model.and_then(|model| reader.model.value(model, "id"));
    if let Some(model) = model {
        reader.declare(model);
        reader.read_model(model);
        reader.check_definitions();
    }
    let tree = reader
        .model
        .build(&format!("code:sbml@{level}.{version}"))?;
    Ok(SbmlDocument {
        tree,
        level,
        version,
        model_id,
        units: reader.units,
        variables: reader.variables,
        equations: reader.equations,
        issues: reader.issues,
    })
}

/// An XML Schema `double`, as SBML writes numbers: a decimal with an
/// optional exponent, or exactly `INF`, `+INF`, `-INF` or `NaN`. Rust's
/// parser also takes spellings such as `infinity` and `nan`, which SBML does
/// not.
fn double(text: &str) -> Option<f64> {
    match text {
        "INF" | "+INF" => Some(f64::INFINITY),
        "-INF" => Some(f64::NEG_INFINITY),
        "NaN" => Some(f64::NAN),
        _ if text.bytes().all(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E')
        }) =>
        {
            text.parse().ok()
        }
        _ => None,
    }
}

impl Reader<'_> {
    fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.model.value(element, name)
    }

    /// A boolean attribute, or `default` when it is absent or not a boolean
    /// (which is an issue).
    fn boolean(&mut self, element: NodeId, name: &str, default: Option<bool>) -> Option<bool> {
        match self.value(element, name).as_deref() {
            None => default,
            Some("true" | "1") => Some(true),
            Some("false" | "0") => Some(false),
            Some(_) => {
                self.invalid(element, name);
                default
            }
        }
    }

    fn invalid(&mut self, element: NodeId, name: &str) {
        self.issues.push(ModelIssue::InvalidValue {
            offset: self.model.at(element, name),
        });
    }

    /// A number attribute; one that is not a number is an issue.
    fn number(&mut self, element: NodeId, name: &str) -> Option<f64> {
        let value = self.value(element, name)?;
        let parsed = double(&value);
        if parsed.is_none() {
            self.invalid(element, name);
        }
        parsed
    }

    /// A quantity's text as written, checked as an SBML `double` (which
    /// includes `INF`, `-INF` and `NaN`); one that is not a number is an
    /// issue.
    fn quantity(&mut self, element: NodeId, name: &str) -> Option<String> {
        let value = self.value(element, name)?;
        if double(&value).is_none() {
            self.invalid(element, name);
        }
        Some(value)
    }

    // ----- identifiers -----

    /// Records every `SId` the model declares, so that a reference can be
    /// checked wherever it appears.
    fn declare(&mut self, model: NodeId) {
        let level2 = self.level == 2;
        for function in self
            .model
            .listed(model, "listOfFunctionDefinitions", "functionDefinition")
        {
            self.register(function, SidKind::Function, None, false);
        }
        for definition in self
            .model
            .listed(model, "listOfUnitDefinitions", "unitDefinition")
        {
            if let Some(id) = self.value(definition, "id")
                && !self.unit_names.insert(id.clone())
            {
                self.issues.push(ModelIssue::DuplicateId {
                    offset: self.model.offset(definition),
                    id,
                });
            }
        }
        for compartment in self
            .model
            .listed(model, "listOfCompartments", "compartment")
        {
            let constant = self.boolean(compartment, "constant", level2.then_some(true));
            self.register(compartment, SidKind::Compartment, constant, false);
        }
        for species in self.model.listed(model, "listOfSpecies", "species") {
            let constant = self.boolean(species, "constant", level2.then_some(false));
            let boundary = self
                .boolean(species, "boundaryCondition", Some(false))
                .unwrap_or(false);
            self.register(species, SidKind::Species, constant, boundary);
        }
        for parameter in self.model.listed(model, "listOfParameters", "parameter") {
            let constant = self.boolean(parameter, "constant", level2.then_some(true));
            self.register(parameter, SidKind::Parameter, constant, false);
        }
        for reaction in self.model.listed(model, "listOfReactions", "reaction") {
            self.register(reaction, SidKind::Reaction, None, false);
            for list in ["listOfReactants", "listOfProducts"] {
                for reference in self.model.listed(reaction, list, "speciesReference") {
                    // Level 2 has no `constant` here; a stoichiometry is
                    // constant unless `stoichiometryMath` computes it.
                    let default = level2
                        .then(|| self.model.element(reference, "stoichiometryMath").is_none());
                    let constant = self.boolean(reference, "constant", default);
                    self.register(reference, SidKind::SpeciesReference, constant, false);
                }
            }
            for modifier in
                self.model
                    .listed(reaction, "listOfModifiers", "modifierSpeciesReference")
            {
                self.register(modifier, SidKind::SpeciesReference, Some(true), false);
            }
        }
        for event in self.model.listed(model, "listOfEvents", "event") {
            self.register(event, SidKind::Event, None, false);
        }
    }

    fn register(&mut self, element: NodeId, kind: SidKind, constant: Option<bool>, boundary: bool) {
        let Some(id) = self.value(element, "id") else {
            return;
        };
        if self.ids.contains_key(&id) {
            self.issues.push(ModelIssue::DuplicateId {
                offset: self.model.offset(element),
                id,
            });
            return;
        }
        self.ids.insert(
            id,
            Sid {
                kind,
                constant,
                boundary,
            },
        );
    }

    /// Checks that the attribute `name`, when present, names an `SId` of a
    /// kind `accept` takes; returns the name and whether it does.
    fn reference(
        &mut self,
        element: NodeId,
        name: &str,
        accept: fn(SidKind) -> bool,
    ) -> Option<Target> {
        let reference = self.value(element, name)?;
        let offset = self.model.at(element, name);
        let ok = self.ids.get(&reference).is_some_and(|sid| accept(sid.kind));
        if !ok {
            self.issues.push(ModelIssue::DanglingReference {
                offset,
                reference: reference.clone(),
            });
        }
        Some(Target {
            name: reference,
            offset,
            ok,
        })
    }

    /// Checks a unit attribute, when present; returns the unit.
    fn unit(&mut self, element: NodeId, name: &str) -> Option<String> {
        let unit = self.value(element, name)?;
        let known = self.unit_names.contains(&unit)
            || si_unit::sbml(&unit).is_some()
            || (self.level == 2 && LEVEL2_UNITS.contains(&unit.as_str()));
        if !known {
            self.issues.push(ModelIssue::UndefinedUnit {
                offset: self.model.at(element, name),
                unit: unit.clone(),
            });
        }
        Some(unit)
    }

    // ----- the model -----

    fn read_model(&mut self, model: NodeId) {
        let mut attributes = Vec::new();
        for key in ["id", "name"] {
            if let Some(value) = self.value(model, key) {
                attributes.push(text(key, value));
            }
        }
        self.model.mark(model, ModelNode::Model, attributes);
        for key in [
            "substanceUnits",
            "timeUnits",
            "volumeUnits",
            "areaUnits",
            "lengthUnits",
            "extentUnits",
        ] {
            self.unit(model, key);
        }
        let none = HashSet::new();

        for function in self
            .model
            .listed(model, "listOfFunctionDefinitions", "functionDefinition")
        {
            let target = self.value(function, "id").map(|name| Target {
                name,
                offset: self.model.offset(function),
                ok: true,
            });
            self.equation(function, EquationKind::Function, target, None, &none);
        }
        for definition in self
            .model
            .listed(model, "listOfUnitDefinitions", "unitDefinition")
        {
            self.unit_definition(definition);
        }
        for compartment in self
            .model
            .listed(model, "listOfCompartments", "compartment")
        {
            self.reference(compartment, "outside", |kind| kind == SidKind::Compartment);
            let unit = self.unit(compartment, "units");
            let initial = self.quantity(compartment, "size");
            self.variable(compartment, VariableRole::Compartment, unit, initial, None);
        }
        for species in self.model.listed(model, "listOfSpecies", "species") {
            self.reference(species, "compartment", |kind| kind == SidKind::Compartment);
            self.reference(species, "conversionFactor", |kind| {
                kind == SidKind::Parameter
            });
            self.unit(species, "spatialSizeUnits");
            let unit = self.unit(species, "substanceUnits");
            let amount = self.quantity(species, "initialAmount");
            let concentration = self.quantity(species, "initialConcentration");
            let initial = amount.or(concentration);
            self.variable(species, VariableRole::Species, unit, initial, None);
        }
        for parameter in self.model.listed(model, "listOfParameters", "parameter") {
            let unit = self.unit(parameter, "units");
            let initial = self.quantity(parameter, "value");
            self.variable(parameter, VariableRole::Parameter, unit, initial, None);
        }
        for assignment in self
            .model
            .listed(model, "listOfInitialAssignments", "initialAssignment")
        {
            let target = self.reference(assignment, "symbol", SidKind::assignable);
            self.define(EquationKind::Initial, target.as_ref());
            self.equation(assignment, EquationKind::Initial, target, None, &none);
        }
        if let Some(rules) = self.model.element(model, "listOfRules") {
            for rule in self.model.native_children(rules) {
                let (kind, target) = match self.model.local(rule) {
                    "assignmentRule" => (
                        EquationKind::Assignment,
                        self.reference(rule, "variable", SidKind::assignable),
                    ),
                    "rateRule" => (
                        EquationKind::Rate,
                        self.reference(rule, "variable", SidKind::assignable),
                    ),
                    "algebraicRule" => (EquationKind::Algebraic, None),
                    _ => continue,
                };
                self.define(kind, target.as_ref());
                self.equation(rule, kind, target, None, &none);
            }
        }
        for constraint in self.model.listed(model, "listOfConstraints", "constraint") {
            self.equation(constraint, EquationKind::Constraint, None, None, &none);
        }
        for reaction in self.model.listed(model, "listOfReactions", "reaction") {
            self.reaction(reaction);
        }
        for event in self.model.listed(model, "listOfEvents", "event") {
            self.event(event);
        }
    }

    fn unit_definition(&mut self, definition: NodeId) {
        let name = self.value(definition, "id").unwrap_or_default();
        let mut dimension = Some(Dimension::default());
        for part in self.model.listed(definition, "listOfUnits", "unit") {
            let kind = self.value(part, "kind").unwrap_or_default();
            let base = si_unit::sbml(&kind);
            if base.is_none() {
                self.issues.push(ModelIssue::UndefinedUnit {
                    offset: self.model.at(part, "kind"),
                    unit: kind,
                });
            }
            let exponent = match self.value(part, "exponent") {
                None if self.level == 2 => Some(1.0),
                None => None,
                Some(_) => self.number(part, "exponent"),
            };
            self.number(part, "scale");
            self.number(part, "multiplier");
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
        let mut attributes = vec![text("name", name.clone())];
        if let Some(dimension) = dimension {
            attributes.push(text("dimension", dimension.to_string()));
        }
        self.model
            .mark(definition, ModelNode::UnitDefinition, attributes);
        self.units.push(DefinedUnit {
            offset: self.model.offset(definition),
            name,
            scope: None,
            dimension,
        });
    }

    fn variable(
        &mut self,
        element: NodeId,
        role: VariableRole,
        unit: Option<String>,
        initial_value: Option<String>,
        scope: Option<String>,
    ) {
        let name = self.value(element, "id").unwrap_or_default();
        let constant = match role {
            VariableRole::LocalParameter => Some(true),
            _ => self.ids.get(&name).and_then(|sid| sid.constant),
        };
        let variability = constant.map(|constant| {
            if constant {
                Variability::Fixed
            } else {
                Variability::Continuous
            }
        });
        let mut attributes = vec![text("name", name.clone()), text("role", role.name())];
        if let Some(scope) = &scope {
            attributes.push(text("scope", scope.clone()));
        }
        if let Some(unit) = &unit {
            attributes.push(text("unit", unit.clone()));
        }
        if let Some(variability) = variability {
            attributes.push(text("variability", variability.name()));
        }
        self.model.mark(element, ModelNode::Variable, attributes);
        self.variables.push(ModelVariable {
            offset: self.model.offset(element),
            name,
            scope,
            role,
            unit,
            causality: None,
            variability,
            initial_value,
        });
    }

    /// Re-types `element` as an equation of `kind` and checks the names its
    /// MathML uses: each must be an `SId` of the model or one of `locals`.
    fn equation(
        &mut self,
        element: NodeId,
        kind: EquationKind,
        target: Option<Target>,
        scope: Option<String>,
        locals: &HashSet<String>,
    ) {
        let math = self.model.math(element);
        let mut names_ok = true;
        if let Some(math) = math {
            for (name, offset) in free_names(&self.model, math) {
                if !self.ids.contains_key(&name) && !locals.contains(&name) {
                    names_ok = false;
                    self.issues.push(ModelIssue::DanglingReference {
                        offset,
                        reference: name,
                    });
                }
            }
        }
        let mut attributes: Attributes = vec![text("kind", kind.name())];
        if let Some(target) = &target {
            attributes.push(text("target", target.name.clone()));
            attributes.push(flag("reference_ok", target.ok));
        }
        if math.is_some() {
            attributes.push(flag("names_ok", names_ok));
        }
        self.model.mark(element, ModelNode::Equation, attributes);
        self.equations.push(ModelEquation {
            offset: self.model.offset(element),
            kind,
            target: target.map(|target| target.name),
            scope,
            math: math.map(|math| self.model.span(math)),
            meaning: math.map(|math| ContentMathmlReader::read_element(&self.model.xml, math)),
        });
    }

    fn reaction(&mut self, reaction: NodeId) {
        let id = self.value(reaction, "id");
        let reversible = self.boolean(reaction, "reversible", (self.level == 2).then_some(true));
        self.boolean(reaction, "fast", None);
        self.reference(reaction, "compartment", |kind| kind == SidKind::Compartment);
        let mut attributes = Vec::new();
        if let Some(id) = &id {
            attributes.push(text("name", id.clone()));
        }
        if let Some(reversible) = reversible {
            attributes.push(flag("reversible", reversible));
        }
        self.model.mark(reaction, ModelNode::Reaction, attributes);

        for (list, role) in [
            ("listOfReactants", ParticipantRole::Reactant),
            ("listOfProducts", ParticipantRole::Product),
        ] {
            for reference in self.model.listed(reaction, list, "speciesReference") {
                let stoichiometry = match self.value(reference, "stoichiometry") {
                    Some(value) => {
                        self.number(reference, "stoichiometry");
                        Some(value)
                    }
                    None if self.level == 2
                        && self.model.element(reference, "stoichiometryMath").is_none() =>
                    {
                        Some("1".to_string())
                    }
                    None => None,
                };
                let species = self.participant(reference, role, stoichiometry);
                if let Some(species) = species
                    && let Some(sid) = self.ids.get(&species.name).copied()
                    && sid.constant == Some(true)
                    && !sid.boundary
                {
                    self.issues.push(ModelIssue::ConstantChanged {
                        offset: self.model.offset(reference),
                        variable: species.name,
                    });
                }
            }
        }
        for modifier in self
            .model
            .listed(reaction, "listOfModifiers", "modifierSpeciesReference")
        {
            self.participant(modifier, ParticipantRole::Modifier, None);
        }

        if let Some(law) = self.model.element(reaction, "kineticLaw") {
            for key in ["substanceUnits", "timeUnits"] {
                self.unit(law, key);
            }
            let mut locals = HashSet::new();
            let parameters = match self.level {
                2 => self.model.listed(law, "listOfParameters", "parameter"),
                _ => self
                    .model
                    .listed(law, "listOfLocalParameters", "localParameter"),
            };
            for parameter in parameters {
                if let Some(name) = self.value(parameter, "id")
                    && !locals.insert(name.clone())
                {
                    self.issues.push(ModelIssue::DuplicateId {
                        offset: self.model.offset(parameter),
                        id: name,
                    });
                }
                let unit = self.unit(parameter, "units");
                let initial = self.quantity(parameter, "value");
                self.variable(
                    parameter,
                    VariableRole::LocalParameter,
                    unit,
                    initial,
                    id.clone(),
                );
            }
            let target = id.clone().map(|name| Target {
                name,
                offset: self.model.offset(reaction),
                ok: true,
            });
            self.equation(law, EquationKind::RateLaw, target, id, &locals);
        }
    }

    /// Re-types a species reference as a `Participant`; returns the species
    /// it names.
    fn participant(
        &mut self,
        reference: NodeId,
        role: ParticipantRole,
        stoichiometry: Option<String>,
    ) -> Option<Target> {
        let species = self.reference(reference, "species", |kind| kind == SidKind::Species);
        let mut attributes = vec![text("role", role.name())];
        if let Some(species) = &species {
            attributes.push(text("species", species.name.clone()));
        }
        if let Some(stoichiometry) = stoichiometry {
            attributes.push(text("stoichiometry", stoichiometry));
        }
        attributes.push(flag(
            "reference_ok",
            species.as_ref().is_some_and(|species| species.ok),
        ));
        self.model
            .mark(reference, ModelNode::Participant, attributes);
        species
    }

    fn event(&mut self, event: NodeId) {
        let mut attributes = Vec::new();
        if let Some(id) = self.value(event, "id") {
            attributes.push(text("name", id));
        }
        self.unit(event, "timeUnits");
        self.model.mark(event, ModelNode::Event, attributes);
        let none = HashSet::new();
        for (local, kind) in [
            ("trigger", EquationKind::Trigger),
            ("delay", EquationKind::Delay),
            ("priority", EquationKind::Priority),
        ] {
            if let Some(element) = self.model.element(event, local) {
                self.equation(element, kind, None, None, &none);
            }
        }
        for assignment in self
            .model
            .listed(event, "listOfEventAssignments", "eventAssignment")
        {
            let target = self.reference(assignment, "variable", SidKind::assignable);
            if let Some(target) = &target {
                self.constant_changed(&target.name, target.offset);
            }
            self.equation(assignment, EquationKind::Assignment, target, None, &none);
        }
    }

    /// Notes what a rule or initial assignment defines, for
    /// [`Self::check_definitions`].
    fn define(&mut self, kind: EquationKind, target: Option<&Target>) {
        if let Some(target) = target {
            self.definitions
                .push((kind, target.name.clone(), target.offset));
        }
    }

    fn constant_changed(&mut self, variable: &str, offset: u64) {
        if self
            .ids
            .get(variable)
            .is_some_and(|sid| sid.constant == Some(true))
        {
            self.issues.push(ModelIssue::ConstantChanged {
                offset,
                variable: variable.to_string(),
            });
        }
    }

    /// A quantity has at most one assignment rule, rate rule or initial
    /// assignment, except that a rate rule may have an initial assignment;
    /// and neither rule may set a constant.
    fn check_definitions(&mut self) {
        let definitions = std::mem::take(&mut self.definitions);
        let mut seen: HashMap<&str, Vec<EquationKind>> = HashMap::new();
        for (kind, variable, offset) in &definitions {
            if *kind != EquationKind::Initial {
                self.constant_changed(variable, *offset);
            }
            let earlier = seen.entry(variable).or_default();
            let clash = earlier.iter().any(|previous| {
                !matches!(
                    (previous, kind),
                    (EquationKind::Rate, EquationKind::Initial)
                        | (EquationKind::Initial, EquationKind::Rate)
                )
            });
            if clash {
                self.issues.push(ModelIssue::MultipleDefinitions {
                    offset: *offset,
                    variable: variable.clone(),
                });
            }
            earlier.push(*kind);
        }
    }
}
