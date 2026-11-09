//! Behaviour of the FMI reader.

use uast_core::{
    AttributeValue, BaseDimension, Causality, Dimension, Initial, ModelNode, NodeId, NodeType,
    Tree, Variability,
};

use crate::{FmiAttribute, FmiError, FmiIssue, FmiParser, FmiType, FmiVersion};

const FMI2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<fmiModelDescription fmiVersion="2.0" modelName="BouncingBall" guid="{1}">
  <UnitDefinitions>
    <Unit name="m"><BaseUnit m="1"/></Unit>
    <Unit name="m/s"><BaseUnit m="1" s="-1"/></Unit>
    <Unit name="m/s2"><BaseUnit m="1" s="-2"/></Unit>
  </UnitDefinitions>
  <TypeDefinitions>
    <SimpleType name="Position"><Real quantity="Position" unit="m"/></SimpleType>
    <SimpleType name="Velocity"><Real unit="m/s"/></SimpleType>
  </TypeDefinitions>
  <ModelVariables>
    <ScalarVariable name="time" valueReference="0" causality="independent"><Real/></ScalarVariable>
    <ScalarVariable name="h" valueReference="1" causality="output" initial="exact"><Real start="1" declaredType="Position"/></ScalarVariable>
    <ScalarVariable name="der(h)" valueReference="2"><Real derivative="2" declaredType="Velocity"/></ScalarVariable>
    <ScalarVariable name="g" valueReference="3" causality="parameter" variability="fixed"><Real start="-9.81" unit="m/s2"/></ScalarVariable>
    <ScalarVariable name="n" valueReference="0" causality="output" variability="discrete"><Integer/></ScalarVariable>
  </ModelVariables>
  <ModelStructure>
    <Outputs><Unknown index="2" dependencies=""/><Unknown index="6"/></Outputs>
    <Derivatives><Unknown index="3" dependencies="2"/></Derivatives>
  </ModelStructure>
</fmiModelDescription>
"#;

const FMI3: &str = r#"<fmiModelDescription fmiVersion="3.0" modelName="BouncingBall" instantiationToken="{1}">
  <UnitDefinitions>
    <Unit name="m"><BaseUnit m="1"/><DisplayUnit name="ft" factor="3.28"/></Unit>
    <Unit name="m/s"><BaseUnit m="1" s="-1"/></Unit>
    <Unit name="degC"><BaseUnit K="1" offset="273.15"/></Unit>
  </UnitDefinitions>
  <TypeDefinitions>
    <Float64Type name="Position" unit="m"/>
  </TypeDefinitions>
  <ModelVariables>
    <Float64 name="time" valueReference="0" causality="independent" variability="continuous"/>
    <Float64 name="h" valueReference="1" causality="output" declaredType="Position" start="1"/>
    <Float64 name="der(h)" valueReference="2" derivative="1" unit="m/s"/>
    <Int32 name="count" valueReference="3" causality="structuralParameter" variability="fixed" start="2"/>
    <Boolean name="on" valueReference="4" causality="input"/>
  </ModelVariables>
  <ModelStructure>
    <Output valueReference="1"/>
    <ContinuousStateDerivative valueReference="2" dependencies="1"/>
    <EventIndicator valueReference="1"/>
  </ModelStructure>
</fmiModelDescription>"#;

fn kinds(tree: &Tree, kind: ModelNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| ModelNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

fn text<'a>(tree: &'a Tree, id: NodeId, key: &str) -> Option<&'a str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// The tokens, in order, spell the document: re-typing loses nothing.
fn assert_lossless(source: &str, tree: &Tree) {
    tree.check().unwrap();
    let mut rebuilt = String::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type == NodeType::TOKEN {
            rebuilt.push_str(&source[node.span.start as usize..node.span.end as usize]);
        }
    }
    assert_eq!(rebuilt, source);
}

#[test]
fn an_fmi_2_description_is_its_xml_retyped() {
    let document = FmiParser::parse(FMI2).unwrap();
    assert_eq!(document.version, FmiVersion::V2);
    assert_eq!(document.model_name.as_deref(), Some("BouncingBall"));
    let tree = &document.tree;
    assert_lossless(FMI2, tree);
    assert_eq!(text(tree, tree.root(), "language"), Some("code:fmi@2.0"));
    assert_eq!(
        text(tree, tree.root(), "language")
            .unwrap()
            .parse::<uast_core::SourceLanguage>()
            .map(|language| language.to_string())
            .ok()
            .as_deref(),
        Some("code:fmi@2.0")
    );

    let model = kinds(tree, ModelNode::Model);
    assert_eq!(model.len(), 1);
    assert_eq!(text(tree, model[0], "name"), Some("BouncingBall"));
    assert_eq!(kinds(tree, ModelNode::UnitDefinition).len(), 3);
    assert_eq!(kinds(tree, ModelNode::TypeDefinition).len(), 2);
    assert_eq!(kinds(tree, ModelNode::Dependency).len(), 3);

    let variables = kinds(tree, ModelNode::Variable);
    assert_eq!(variables.len(), 5);
    assert_eq!(text(tree, variables[1], "unit"), Some("m"));
    assert_eq!(text(tree, variables[1], "causality"), Some("output"));
    assert_eq!(text(tree, variables[1], "variability"), Some("continuous"));
    assert_eq!(
        tree.node(variables[3]).attribute("value_reference"),
        Some(&AttributeValue::Integer(3))
    );

    // `der(h)` takes FMI's defaults and its declared type's unit.
    let derivative = &document.variables[2];
    assert_eq!(derivative.causality, Causality::Local);
    assert_eq!(derivative.variability, Variability::Continuous);
    assert_eq!(derivative.unit.as_deref(), Some("m/s"));
    assert_eq!(document.variables[4].variable_type, FmiType::Integer);

    // An FMI 2.0 alias shares a value reference; only the dangling index 6 is an issue.
    assert_eq!(
        document.issues,
        [FmiIssue::DanglingReference {
            offset: FMI2.find(r#"index="6""#).unwrap() as u64,
            reference: 6,
        }]
    );
    let dependencies = kinds(tree, ModelNode::Dependency);
    let ok: Vec<_> = dependencies
        .iter()
        .map(|&id| tree.node(id).attribute("reference_ok").cloned())
        .collect();
    assert_eq!(
        ok,
        [
            Some(AttributeValue::Flag(true)),
            Some(AttributeValue::Flag(false)),
            Some(AttributeValue::Flag(true)),
        ]
    );
    assert_eq!(text(tree, dependencies[2], "kind"), Some("derivative"));
}

#[test]
fn base_units_are_dimensions_checked_against_ucum_names() {
    let document = FmiParser::parse(FMI2).unwrap();
    let acceleration = &document.units[2];
    assert_eq!(acceleration.name, "m/s2");
    let mut exponents = [0i8; 8];
    exponents[BaseDimension::Length.index()] = 1;
    exponents[BaseDimension::Time.index()] = -2;
    assert_eq!(acceleration.dimension, Some(Dimension::new(exponents)));
    assert_eq!(acceleration.dimension_ok, Some(true));
    let unit = kinds(&document.tree, ModelNode::UnitDefinition)[2];
    assert_eq!(
        document.tree.node(unit).attribute("dimension_ok"),
        Some(&AttributeValue::Flag(true))
    );

    // A name that says one thing and a base unit that says another.
    let source = FMI2.replace(r#"<BaseUnit m="1" s="-1"/>"#, r#"<BaseUnit kg="1"/>"#);
    let document = FmiParser::parse(&source).unwrap();
    assert_eq!(document.units[1].dimension_ok, Some(false));
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        FmiIssue::DimensionMismatch { name, .. } if name == "m/s"
    )));
}

#[test]
fn an_fmi_3_description_reads_typed_variables() {
    let document = FmiParser::parse(FMI3).unwrap();
    assert_eq!(document.version, FmiVersion::V3);
    assert_lossless(FMI3, &document.tree);
    assert_eq!(
        text(&document.tree, document.tree.root(), "language"),
        Some("code:fmi@3.0")
    );
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let types: Vec<_> = document
        .variables
        .iter()
        .map(|variable| variable.variable_type)
        .collect();
    assert_eq!(
        types,
        [
            FmiType::Float64,
            FmiType::Float64,
            FmiType::Float64,
            FmiType::Int32,
            FmiType::Boolean
        ]
    );
    // A non-float defaults to discrete.
    assert_eq!(document.variables[4].variability, Variability::Discrete);
    assert_eq!(
        document.variables[3].causality,
        Causality::StructuralParameter
    );
    assert_eq!(document.variables[1].unit.as_deref(), Some("m"));
    // `degC` is not UCUM, so its dimension is not checked against its name.
    assert_eq!(document.units[2].dimension_ok, None);
    assert_eq!(document.units[2].base_offset, "273.15".parse().unwrap());
    // Type definitions are listed with the type they refine.
    let definition = &document.type_definitions[0];
    assert_eq!(definition.name, "Position");
    assert_eq!(definition.variable_type, FmiType::Float64);
    assert_eq!(definition.unit.as_deref(), Some("m"));
    // FMI's default `initial`: none for the independent variable and the
    // input, `calculated` for an output, `exact` for a parameter.
    let initial: Vec<_> = document
        .variables
        .iter()
        .map(|variable| variable.initial)
        .collect();
    assert_eq!(
        initial,
        [
            None,
            Some(Initial::Calculated),
            Some(Initial::Calculated),
            Some(Initial::Exact),
            None
        ]
    );
    // The `Alias`-free FMI 3.0 description gives each variable its own reference.
    assert_eq!(kinds(&document.tree, ModelNode::Dependency).len(), 3);
}

#[test]
fn causality_and_variability_must_combine() {
    let source = FMI3.replace(
        r#"name="on" valueReference="4" causality="input""#,
        r#"name="on" valueReference="4" causality="parameter" variability="discrete""#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert_eq!(
        document.issues,
        [FmiIssue::InvalidCombination {
            offset: source.find("<Boolean").unwrap() as u64,
            causality: Causality::Parameter,
            variability: Variability::Discrete,
        }]
    );

    let source = FMI3.replace(
        r#"name="on" valueReference="4" causality="input""#,
        r#"name="on" valueReference="4" variability="continuous""#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert!(matches!(
        document.issues[..],
        [FmiIssue::ContinuousNonFloat { .. }]
    ));
}

#[test]
fn values_and_names_are_checked() {
    let source = FMI3
        .replace(
            r#"causality="output" declaredType="Position""#,
            r#"causality="out" declaredType="Place""#,
        )
        .replace(r#"unit="m/s""#, r#"unit="km/h""#)
        .replace(
            r#"name="on" valueReference="4""#,
            r#"name="on" valueReference="3""#,
        )
        .replace(r#"derivative="1""#, r#"derivative="9""#);
    let document = FmiParser::parse(&source).unwrap();
    let issues = &document.issues;
    assert!(issues.iter().any(|issue| matches!(
        issue,
        FmiIssue::InvalidValue {
            attribute: FmiAttribute::Causality,
            ..
        }
    )));
    assert!(issues.iter().any(|issue| matches!(
        issue,
        FmiIssue::UndefinedType { name, .. } if name == "Place"
    )));
    assert!(issues.iter().any(|issue| matches!(
        issue,
        FmiIssue::UndefinedUnit { unit, .. } if unit == "km/h"
    )));
    assert!(issues.iter().any(|issue| matches!(
        issue,
        FmiIssue::DuplicateValueReference {
            value_reference: 3,
            ..
        }
    )));
    assert!(
        issues
            .iter()
            .any(|issue| matches!(issue, FmiIssue::DanglingReference { reference: 9, .. }))
    );
}

#[test]
fn a_factor_is_kept_exactly_as_written() {
    let source = FMI3.replace(
        r#"<BaseUnit m="1"/><DisplayUnit"#,
        r#"<BaseUnit m="1" factor="0.1234567890123456789"/><DisplayUnit"#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert_eq!(
        document.units[0].factor.to_string(),
        "0.1234567890123456789"
    );

    // Past 38 digits it is still a factor, the nearest double.
    let source = FMI3.replace(
        r#"<BaseUnit m="1"/><DisplayUnit"#,
        r#"<BaseUnit m="1" factor="0.1234567890123456789012345678901234567890"/><DisplayUnit"#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.units[0].factor.to_f64(), 0.123_456_789_012_345_68);

    let source = FMI3.replace(
        r#"<BaseUnit m="1"/><DisplayUnit"#,
        r#"<BaseUnit m="1" factor="INF"/><DisplayUnit"#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert!(matches!(
        document.issues[..],
        [FmiIssue::InvalidValue {
            attribute: FmiAttribute::Factor,
            ..
        }]
    ));
}

#[test]
fn references_are_32_bit() {
    let source = FMI3.replace(
        r#"name="on" valueReference="4""#,
        r#"name="on" valueReference="4294967296""#,
    );
    let document = FmiParser::parse(&source).unwrap();
    assert_eq!(
        document.issues,
        [FmiIssue::InvalidValue {
            offset: source.find(r#"valueReference="4294967296""#).unwrap() as u64,
            attribute: FmiAttribute::ValueReference,
        }]
    );
    assert_eq!(document.variables[4].value_reference, None);
}

#[test]
fn only_fmi_2_and_3_model_descriptions_are_read() {
    assert!(matches!(
        FmiParser::parse(r#"<fmiModelDescription fmiVersion="1.0"/>"#),
        Err(FmiError::Unsupported { offset: 0 })
    ));
    assert!(matches!(
        FmiParser::parse(r#"<fmiModelDescription/>"#),
        Err(FmiError::Unsupported { .. })
    ));
    assert!(matches!(
        FmiParser::parse(r#"<sbml/>"#),
        Err(FmiError::NotFmi { offset: 0 })
    ));
    assert!(matches!(
        FmiParser::parse(r#"<fmiModelDescription"#),
        Err(FmiError::Xml(_))
    ));
    assert_eq!(
        FmiVersion::from_attribute("3.0-beta.2"),
        Some(FmiVersion::V3)
    );
    assert_eq!(FmiVersion::from_attribute("2.0.4"), Some(FmiVersion::V2));
    assert_eq!(FmiVersion::from_attribute("20"), None);
    assert_eq!(FmiVersion::from_attribute("3.01"), None);
    assert_eq!(FmiVersion::from_attribute("3.0."), None);
    assert_eq!(FmiVersion::from_attribute("3.0-"), None);
    assert_eq!(FmiVersion::from_attribute("2.0-rc1"), None);
    assert_eq!(FmiVersion::from_attribute("3.0.1"), Some(FmiVersion::V3));
    assert_eq!(FmiVersion::from_attribute("2.0"), Some(FmiVersion::V2));
}

#[test]
fn the_versions_name_their_own_types() {
    assert_eq!(
        FmiType::from_name("Real", FmiVersion::V2),
        Some(FmiType::Real)
    );
    assert_eq!(FmiType::from_name("Real", FmiVersion::V3), None);
    assert_eq!(FmiType::from_name("Float64", FmiVersion::V2), None);
    assert_eq!(
        FmiType::from_definition("UInt16Type"),
        Some(FmiType::UInt16)
    );
    assert!(!FmiType::Boolean.has_unit());
}

#[test]
#[ignore = "needs a folder of model descriptions named by UAST_FMI_FIXTURES"]
fn reads_model_descriptions_another_tool_wrote() {
    let folder = std::env::var("UAST_FMI_FIXTURES").expect("UAST_FMI_FIXTURES is set");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let document =
            FmiParser::parse(&source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_lossless(&source, &document.tree);
        assert!(
            document.issues.is_empty(),
            "{}: {:?}",
            path.display(),
            document.issues
        );
        eprintln!(
            "{}: {} units, {} variables",
            path.display(),
            document.units.len(),
            document.variables.len()
        );
    }
}
