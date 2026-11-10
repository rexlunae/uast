//! Behaviour of the CellML reader.

use uast_core::{AttributeValue, BaseDimension, Causality, Dimension, ModelNode};

use crate::test_support::{assert_lossless, kinds, text};
use crate::{CellmlError, CellmlParser, CellmlVersion, EquationKind, ModelIssue};

const CELLML2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model xmlns="http://www.cellml.org/cellml/2.0#" name="leak">
  <units name="millivolt"><unit prefix="milli" units="volt"/></units>
  <units name="ms"><unit prefix="milli" units="second"/></units>
  <units name="mV_per_ms"><unit units="millivolt"/><unit units="ms" exponent="-1"/></units>
  <component name="environment">
    <variable name="t" units="ms" interface="public"/>
  </component>
  <component name="membrane">
    <variable name="t" units="ms" interface="public"/>
    <variable name="V" units="millivolt" initial_value="V0" interface="public"/>
    <variable name="V0" units="millivolt" initial_value="-75"/>
    <variable name="tau" units="ms" initial_value="10"/>
    <math xmlns="http://www.w3.org/1998/Math/MathML" xmlns:cellml="http://www.cellml.org/cellml/2.0#">
      <apply><eq/>
        <apply><diff/><bvar><ci>t</ci></bvar><ci>V</ci></apply>
        <apply><divide/><apply><minus/><ci>V0</ci><ci>V</ci></apply><ci>tau</ci></apply>
      </apply>
      <apply><eq/><ci>tau</ci><cn cellml:units="ms">10</cn></apply>
    </math>
    <reset variable="V" test_variable="V" order="1">
      <test_value><math xmlns="http://www.w3.org/1998/Math/MathML"><cn xmlns:cellml="http://www.cellml.org/cellml/2.0#" cellml:units="millivolt">0</cn></math></test_value>
      <reset_value><math xmlns="http://www.w3.org/1998/Math/MathML"><ci>V0</ci></math></reset_value>
    </reset>
  </component>
  <connection component_1="environment" component_2="membrane">
    <map_variables variable_1="t" variable_2="t"/>
  </connection>
  <encapsulation>
    <component_ref component="environment"><component_ref component="membrane"/></component_ref>
  </encapsulation>
</model>
"#;

#[test]
fn a_cellml_2_model_is_its_xml_retyped() {
    let document = CellmlParser::parse(CELLML2).unwrap();
    assert_eq!(document.version, CellmlVersion::V2_0);
    assert_eq!(document.model_name.as_deref(), Some("leak"));
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let tree = &document.tree;
    assert_lossless(CELLML2, tree);
    let language = text(tree, tree.root(), "language").unwrap();
    assert_eq!(language, "code:cellml@2.0");
    assert!(language.parse::<uast_core::SourceLanguage>().is_ok());

    assert_eq!(kinds(tree, ModelNode::Model).len(), 1);
    assert_eq!(document.components, ["environment", "membrane"]);
    assert_eq!(kinds(tree, ModelNode::Component).len(), 2);
    assert_eq!(kinds(tree, ModelNode::Variable).len(), 5);
    assert_eq!(kinds(tree, ModelNode::Event).len(), 1);

    // millivolt per millisecond is a voltage over a time.
    let volt = |power: i8| {
        let mut exponents = [0i8; 8];
        exponents[BaseDimension::Mass.index()] = power;
        exponents[BaseDimension::Length.index()] = 2 * power;
        exponents[BaseDimension::Time.index()] = -3 * power;
        exponents[BaseDimension::ElectricCurrent.index()] = -power;
        exponents
    };
    let mut rate = volt(1);
    rate[BaseDimension::Time.index()] -= 1;
    assert_eq!(document.units[2].dimension, Some(Dimension::new(rate)));

    let equations: Vec<_> = document
        .equations
        .iter()
        .map(|equation| (equation.kind, equation.target.as_deref()))
        .collect();
    assert_eq!(
        equations,
        [
            (EquationKind::Equation, None),
            (EquationKind::Equation, None),
            (EquationKind::Trigger, Some("V")),
            (EquationKind::Assignment, Some("V")),
        ]
    );
    let first = document.equations[0].mathml(CELLML2).unwrap();
    assert!(first.starts_with("<apply><eq/>") && first.ends_with("</apply>"));
    // And each reads as a meaning, with the units on its numbers left to
    // the model.
    let meanings: Vec<_> = document
        .equations
        .iter()
        .map(|equation| equation.meaning.as_ref().unwrap().to_string())
        .collect();
    assert_eq!(
        meanings,
        [
            "eq(diff(lambda[t](V))(t), divide(minus(V0, V), tau))",
            "eq(tau, 10)",
            "0",
            "V0"
        ]
    );

    let connections = kinds(tree, ModelNode::Connection);
    assert_eq!(connections.len(), 2);
    assert_eq!(text(tree, connections[0], "component_2"), Some("membrane"));
    assert_eq!(text(tree, connections[1], "variable_1"), Some("t"));
    for connection in connections {
        assert_eq!(
            tree.node(connection).attribute("reference_ok"),
            Some(&AttributeValue::Flag(true))
        );
    }
    assert_eq!(document.variables[2].initial_value.as_deref(), Some("V0"));
    assert_eq!(document.variables[2].causality, None);
}

const CELLML1: &str = r#"<model xmlns="http://www.cellml.org/cellml/1.1#" xmlns:xlink="http://www.w3.org/1999/xlink" name="imports">
  <import xlink:href="units.cellml">
    <units name="per_second" units_ref="per_second"/>
    <component name="source" component_ref="source"/>
  </import>
  <component name="sink">
    <units name="per_ms"><unit units="second" prefix="milli" exponent="-1"/></units>
    <variable name="k" units="per_ms" public_interface="in"/>
    <variable name="r" units="per_second" public_interface="out" initial_value="1"/>
    <variable name="local" units="dimensionless"/>
  </component>
  <connection>
    <map_components component_1="source" component_2="sink"/>
    <map_variables variable_1="k" variable_2="k"/>
  </connection>
  <group>
    <relationship_ref relationship="encapsulation"/>
    <component_ref component="source"><component_ref component="sink"/></component_ref>
  </group>
</model>"#;

#[test]
fn a_cellml_1_model_takes_causality_from_its_public_interface() {
    let document = CellmlParser::parse(CELLML1).unwrap();
    assert_eq!(document.version, CellmlVersion::V1_1);
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_lossless(CELLML1, &document.tree);
    let causality: Vec<_> = document
        .variables
        .iter()
        .map(|variable| variable.causality)
        .collect();
    assert_eq!(
        causality,
        [
            Some(Causality::Input),
            Some(Causality::Output),
            Some(Causality::Local)
        ]
    );
    // A component's own units are scoped to it.
    let per_ms = &document.units[1];
    assert_eq!(per_ms.scope.as_deref(), Some("sink"));
    let mut exponents = [0i8; 8];
    exponents[BaseDimension::Time.index()] = -1;
    assert_eq!(per_ms.dimension, Some(Dimension::new(exponents)));
    // An imported unit is defined, with a dimension this document cannot
    // see.
    assert_eq!(document.units[0].name, "per_second");
    assert_eq!(document.units[0].dimension, None);
    // The imported component is not one of the model's own.
    assert_eq!(document.components, ["sink"]);
    let tree = &document.tree;
    let imported = kinds(tree, ModelNode::Component)[0];
    assert_eq!(
        tree.node(imported).attribute("imported"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn broken_rules_are_issues_and_the_model_is_still_read() {
    let source = r#"<model xmlns="http://www.cellml.org/cellml/2.0#" name="broken">
  <units name="a"><unit units="b"/></units>
  <units name="b"><unit units="a"/></units>
  <units name="c"><unit units="furlong"/></units>
  <component name="x">
    <variable name="v" units="volt" interface="sideways" initial_value="w"/>
    <variable name="v" units="volt"/>
    <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><eq/><ci>v</ci><ci>ghost</ci></apply></math>
  </component>
  <component name="x"/>
  <connection component_1="x" component_2="y">
    <map_variables variable_1="u" variable_2="v"/>
  </connection>
</model>"#;
    let document = CellmlParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::CyclicUnit {
                offset: at(r#"<units name="a">"#),
                unit: "a".into(),
            },
            ModelIssue::UndefinedUnit {
                offset: at(r#"units="furlong""#),
                unit: "furlong".into(),
            },
            ModelIssue::DuplicateId {
                offset: at(r#"<variable name="v" units="volt"/>"#),
                id: "v".into(),
            },
            ModelIssue::DuplicateId {
                offset: at(r#"<component name="x"/>"#),
                id: "x".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"interface="sideways""#),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"initial_value="w""#),
                reference: "w".into(),
            },
            ModelIssue::DanglingReference {
                offset: at("<ci>ghost</ci>"),
                reference: "ghost".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"component_2="y""#),
                reference: "y".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"variable_1="u""#),
                reference: "u".into(),
            },
        ]
    );
    assert_lossless(source, &document.tree);
    assert_eq!(document.units[0].dimension, None);
    assert_eq!(document.units[1].dimension, None);
}

#[test]
fn documents_that_are_not_cellml_are_errors() {
    assert_eq!(
        CellmlParser::parse(r#"<sbml level="3" version="2"/>"#),
        Err(CellmlError::NotCellml { offset: 0 })
    );
    assert_eq!(
        CellmlParser::parse(r#"<model xmlns="http://www.cellml.org/cellml/9.9#"/>"#),
        Err(CellmlError::Unsupported { offset: 0 })
    );
    assert_eq!(
        CellmlParser::parse("<model/>"),
        Err(CellmlError::Unsupported { offset: 0 })
    );
    assert!(matches!(
        CellmlParser::parse("<model"),
        Err(CellmlError::Xml(_))
    ));
}

#[test]
#[ignore = "needs a folder of CellML documents named by UAST_CELLML_FIXTURES"]
fn reads_cellml_another_tool_wrote() {
    let folder = std::env::var("UAST_CELLML_FIXTURES").expect("UAST_CELLML_FIXTURES is set");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let document = CellmlParser::parse(&source)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_lossless(&source, &document.tree);
        if !document.issues.is_empty() {
            failures.push(format!("{}: {:?}", path.display(), document.issues));
        }
        // Every equation's MathML reads as a meaning. The math dialect has
        // no symbol for not-a-number, which a few test cases use.
        for equation in &document.equations {
            if let Some(meaning) = &equation.meaning
                && meaning.has_error()
                && !meaning.to_string().contains("notanumber")
            {
                failures.push(format!("{}: {meaning}", path.display()));
            }
        }
        eprintln!(
            "{}: {} units, {} variables, {} equations",
            path.display(),
            document.units.len(),
            document.variables.len(),
            document.equations.len()
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn units_follow_the_document_and_unknown_components_resolve_nothing() {
    let source = r#"<model xmlns="http://www.cellml.org/cellml/1.1#" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:x="urn:example:tool" name="order">
  <units name="per_ms"><unit units="second" prefix="milli" exponent="-1"/></units>
  <import xlink:href="units.cellml">
    <units name="per_second" units_ref="per_second"/>
    <x:units name="tool_only" units_ref="anything"/>
  </import>
  <component name="sink">
    <variable name="k" units="per_ms" public_interface="in"/>
    <x:variable name="hidden" units="nowhere"/>
  </component>
  <connection>
    <map_components component_1="absent" component_2="sink"/>
    <map_variables variable_1="k" variable_2="k"/>
  </connection>
</model>"#;
    let document = CellmlParser::parse(source).unwrap();
    let names: Vec<_> = document
        .units
        .iter()
        .map(|unit| unit.name.as_str())
        .collect();
    assert_eq!(names, ["per_ms", "per_second"]);
    let variables: Vec<_> = document.variables.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(variables, ["k"]);
    assert_eq!(
        document.issues,
        [ModelIssue::DanglingReference {
            offset: source.find(r#"component_1="absent""#).unwrap() as u64,
            reference: "absent".into(),
        }]
    );
    let maps = kinds(&document.tree, ModelNode::Connection);
    assert_eq!(maps.len(), 2);
    for map in maps {
        assert_eq!(
            document.tree.node(map).attribute("reference_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }
    assert_lossless(source, &document.tree);
}
