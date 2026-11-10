//! Behaviour of the SBML reader.

use uast_core::{AttributeValue, BaseDimension, Dimension, ModelNode, Variability};

use crate::test_support::{assert_lossless, kinds, text};
use crate::{EquationKind, ModelIssue, SbmlError, SbmlParser, VariableRole};

const MODEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2">
  <model id="decay" name="Decay" timeUnits="second">
    <listOfFunctionDefinitions>
      <functionDefinition id="half">
        <math xmlns="http://www.w3.org/1998/Math/MathML">
          <lambda><bvar><ci> x </ci></bvar><apply><divide/><ci> x </ci><cn> 2 </cn></apply></lambda>
        </math>
      </functionDefinition>
    </listOfFunctionDefinitions>
    <listOfUnitDefinitions>
      <unitDefinition id="molar">
        <listOfUnits>
          <unit kind="mole" exponent="1" scale="0" multiplier="1"/>
          <unit kind="litre" exponent="-1" scale="0" multiplier="1"/>
        </listOfUnits>
      </unitDefinition>
    </listOfUnitDefinitions>
    <listOfCompartments>
      <compartment id="cell" size="1" units="litre" constant="true"/>
    </listOfCompartments>
    <listOfSpecies>
      <species id="A" compartment="cell" initialAmount="10" substanceUnits="mole" hasOnlySubstanceUnits="false" boundaryCondition="false" constant="false"/>
      <species id="B" compartment="cell" initialAmount="0" substanceUnits="mole" hasOnlySubstanceUnits="false" boundaryCondition="false" constant="false"/>
    </listOfSpecies>
    <listOfParameters>
      <parameter id="total" units="mole" constant="false"/>
    </listOfParameters>
    <listOfRules>
      <assignmentRule variable="total">
        <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><plus/><ci> A </ci><ci> B </ci></apply></math>
      </assignmentRule>
    </listOfRules>
    <listOfReactions>
      <reaction id="r1" reversible="false">
        <listOfReactants><speciesReference species="A" stoichiometry="1" constant="true"/></listOfReactants>
        <listOfProducts><speciesReference species="B" stoichiometry="2" constant="true"/></listOfProducts>
        <kineticLaw>
          <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><times/><ci> k </ci><ci> A </ci><ci> cell </ci></apply></math>
          <listOfLocalParameters><localParameter id="k" value="0.1"/></listOfLocalParameters>
        </kineticLaw>
      </reaction>
    </listOfReactions>
    <listOfEvents>
      <event id="reset" useValuesFromTriggerTime="true">
        <trigger initialValue="false" persistent="true">
          <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><lt/><ci> A </ci><cn> 1 </cn></apply></math>
        </trigger>
        <listOfEventAssignments>
          <eventAssignment variable="A">
            <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><ci> half </ci><cn> 20 </cn></apply></math>
          </eventAssignment>
        </listOfEventAssignments>
      </event>
    </listOfEvents>
  </model>
</sbml>
"#;

#[test]
fn an_sbml_model_is_its_xml_retyped() {
    let document = SbmlParser::parse(MODEL).unwrap();
    assert_eq!((document.level, document.version), (3, 2));
    assert_eq!(document.model_id.as_deref(), Some("decay"));
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let tree = &document.tree;
    assert_lossless(MODEL, tree);
    let language = text(tree, tree.root(), "language").unwrap();
    assert_eq!(language, "code:sbml@3.2");
    assert!(language.parse::<uast_core::SourceLanguage>().is_ok());

    assert_eq!(kinds(tree, ModelNode::Model).len(), 1);
    assert_eq!(kinds(tree, ModelNode::Reaction).len(), 1);
    assert_eq!(kinds(tree, ModelNode::Event).len(), 1);
    let participants = kinds(tree, ModelNode::Participant);
    assert_eq!(participants.len(), 2);
    assert_eq!(text(tree, participants[1], "role"), Some("product"));
    assert_eq!(text(tree, participants[1], "stoichiometry"), Some("2"));
    assert_eq!(
        tree.node(participants[0]).attribute("reference_ok"),
        Some(&AttributeValue::Flag(true))
    );

    // mol/L is an amount over a volume.
    let molar = &document.units[0];
    let mut exponents = [0i8; 8];
    exponents[BaseDimension::AmountOfSubstance.index()] = 1;
    exponents[BaseDimension::Length.index()] = -3;
    assert_eq!(molar.dimension, Some(Dimension::new(exponents)));

    let roles: Vec<_> = document
        .variables
        .iter()
        .map(|variable| (variable.name.as_str(), variable.role))
        .collect();
    assert_eq!(
        roles,
        [
            ("cell", VariableRole::Compartment),
            ("A", VariableRole::Species),
            ("B", VariableRole::Species),
            ("total", VariableRole::Parameter),
            ("k", VariableRole::LocalParameter),
        ]
    );
    assert_eq!(document.variables[0].variability, Some(Variability::Fixed));
    assert_eq!(
        document.variables[1].variability,
        Some(Variability::Continuous)
    );
    assert_eq!(document.variables[4].scope.as_deref(), Some("r1"));

    let equations: Vec<_> = document
        .equations
        .iter()
        .map(|equation| (equation.kind, equation.target.as_deref()))
        .collect();
    assert_eq!(
        equations,
        [
            (EquationKind::Function, Some("half")),
            (EquationKind::Assignment, Some("total")),
            (EquationKind::RateLaw, Some("r1")),
            (EquationKind::Trigger, None),
            (EquationKind::Assignment, Some("A")),
        ]
    );
    // Each equation's MathML is handed on as the text of its `math`.
    for equation in &document.equations {
        let mathml = equation.mathml(MODEL).unwrap();
        assert!(mathml.starts_with("<math") && mathml.ends_with("</math>"));
    }
    let meanings: Vec<_> = document
        .equations
        .iter()
        .map(|equation| equation.meaning.as_ref().unwrap().to_string())
        .collect();
    assert!(
        meanings.contains(&"times(k, A, cell)".to_string()),
        "{meanings:?}"
    );
    let rate_law = kinds(tree, ModelNode::Equation)[2];
    assert_eq!(text(tree, rate_law, "kind"), Some("rate_law"));
    assert_eq!(
        tree.node(rate_law).attribute("names_ok"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn level_2_defaults_apply() {
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level2/version4" level="2" version="4">
  <model id="m">
    <listOfCompartments><compartment id="c"/></listOfCompartments>
    <listOfSpecies><species id="S" compartment="c" initialConcentration="1" substanceUnits="substance"/></listOfSpecies>
    <listOfParameters><parameter id="p" value="2"/></listOfParameters>
    <listOfReactions>
      <reaction id="r">
        <listOfReactants><speciesReference species="S"/></listOfReactants>
        <kineticLaw>
          <math xmlns="http://www.w3.org/1998/Math/MathML"><apply><times/><ci> k </ci><ci> S </ci></apply></math>
          <listOfParameters><parameter id="k" value="1"/></listOfParameters>
        </kineticLaw>
      </reaction>
    </listOfReactions>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let variability: Vec<_> = document
        .variables
        .iter()
        .map(|variable| variable.variability)
        .collect();
    // Compartments and parameters default to constant, species do not.
    assert_eq!(
        variability,
        [
            Some(Variability::Fixed),
            Some(Variability::Continuous),
            Some(Variability::Fixed),
            Some(Variability::Fixed),
        ]
    );
    assert_eq!(document.variables[1].initial_value.as_deref(), Some("1"));
    let tree = &document.tree;
    let reaction = kinds(tree, ModelNode::Reaction)[0];
    assert_eq!(
        tree.node(reaction).attribute("reversible"),
        Some(&AttributeValue::Flag(true))
    );
    let reactant = kinds(tree, ModelNode::Participant)[0];
    assert_eq!(text(tree, reactant, "stoichiometry"), Some("1"));
}

#[test]
fn broken_rules_are_issues_and_the_model_is_still_read() {
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version1/core" level="3" version="1">
  <model id="m">
    <listOfCompartments><compartment id="c" constant="true"/></listOfCompartments>
    <listOfSpecies>
      <species id="S" compartment="nowhere" boundaryCondition="false" constant="true" hasOnlySubstanceUnits="false"/>
      <species id="c" compartment="c" boundaryCondition="false" constant="false" hasOnlySubstanceUnits="false"/>
    </listOfSpecies>
    <listOfParameters>
      <parameter id="p" units="furlong" constant="true"/>
      <parameter id="q" constant="false"/>
    </listOfParameters>
    <listOfInitialAssignments>
      <initialAssignment symbol="q"><math xmlns="http://www.w3.org/1998/Math/MathML"><cn> 1 </cn></math></initialAssignment>
    </listOfInitialAssignments>
    <listOfRules>
      <assignmentRule variable="p"><math xmlns="http://www.w3.org/1998/Math/MathML"><ci> ghost </ci></math></assignmentRule>
      <assignmentRule variable="q"><math xmlns="http://www.w3.org/1998/Math/MathML"><cn> 2 </cn></math></assignmentRule>
      <rateRule variable="missing"><math xmlns="http://www.w3.org/1998/Math/MathML"><cn> 0 </cn></math></rateRule>
    </listOfRules>
    <listOfReactions>
      <reaction id="r" reversible="false">
        <listOfReactants><speciesReference species="S" stoichiometry="two" constant="true"/></listOfReactants>
      </reaction>
    </listOfReactions>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    let at_inner = |needle: &str, inner: &str| at(needle) + needle.find(inner).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::DuplicateId {
                offset: at(r#"<species id="c""#),
                id: "c".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"compartment="nowhere""#),
                reference: "nowhere".into(),
            },
            ModelIssue::UndefinedUnit {
                offset: at(r#"units="furlong""#),
                unit: "furlong".into(),
            },
            ModelIssue::DanglingReference {
                offset: at_inner(r#"<ci> ghost </ci>"#, "<ci"),
                reference: "ghost".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"variable="missing""#),
                reference: "missing".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"stoichiometry="two""#),
            },
            ModelIssue::ConstantChanged {
                offset: at(r#"<speciesReference species="S""#),
                variable: "S".into(),
            },
            ModelIssue::ConstantChanged {
                offset: at(r#"variable="p""#),
                variable: "p".into(),
            },
            ModelIssue::MultipleDefinitions {
                offset: at(r#"variable="q""#),
                variable: "q".into(),
            },
        ]
    );
    let tree = &document.tree;
    assert_lossless(source, tree);
    let rate_rule = kinds(tree, ModelNode::Equation)[3];
    assert_eq!(text(tree, rate_rule, "kind"), Some("rate"));
    assert_eq!(
        tree.node(rate_rule).attribute("reference_ok"),
        Some(&AttributeValue::Flag(false))
    );
}

#[test]
fn a_rate_rule_may_have_an_initial_assignment() {
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2">
  <model>
    <listOfParameters><parameter id="x" constant="false"/></listOfParameters>
    <listOfInitialAssignments><initialAssignment symbol="x"><math xmlns="http://www.w3.org/1998/Math/MathML"><cn>1</cn></math></initialAssignment></listOfInitialAssignments>
    <listOfRules><rateRule variable="x"><math xmlns="http://www.w3.org/1998/Math/MathML"><cn>1</cn></math></rateRule></listOfRules>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.model_id, None);
    let kinds: Vec<_> = document
        .equations
        .iter()
        .map(|equation| equation.kind)
        .collect();
    assert_eq!(kinds, [EquationKind::Initial, EquationKind::Rate]);
}

#[test]
fn only_sbml_and_mathml_elements_are_read_as_such() {
    // A package's `species` is not an SBML species, and an annotation's
    // `ci` is not a name the equation uses.
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" xmlns:x="urn:example:package" level="3" version="2">
  <model>
    <listOfCompartments><compartment id="c" constant="true"/></listOfCompartments>
    <listOfSpecies>
      <species id="S" compartment="c" boundaryCondition="false" constant="false" hasOnlySubstanceUnits="false"/>
      <x:species id="ghost" compartment="nowhere"/>
    </listOfSpecies>
    <listOfRules>
      <x:rateRule variable="nothing"/>
      <assignmentRule variable="S">
        <math xmlns="http://www.w3.org/1998/Math/MathML">
          <semantics><ci>c</ci><annotation-xml encoding="text/xml"><ci>elsewhere</ci></annotation-xml></semantics>
        </math>
        <x:math><ci>nowhere</ci></x:math>
      </assignmentRule>
    </listOfRules>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    let names: Vec<_> = document.variables.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["c", "S"]);
    assert_eq!(document.equations.len(), 1);
    assert!(
        document.equations[0]
            .mathml(source)
            .unwrap()
            .starts_with("<math")
    );
    assert_lossless(source, &document.tree);
}

#[test]
fn initial_quantities_must_be_numbers() {
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2">
  <model>
    <listOfCompartments><compartment id="c" size="big" constant="true"/></listOfCompartments>
    <listOfSpecies>
      <species id="S" compartment="c" initialAmount="lots" boundaryCondition="false" constant="false" hasOnlySubstanceUnits="false"/>
      <species id="T" compartment="c" initialConcentration="INF" boundaryCondition="false" constant="false" hasOnlySubstanceUnits="false"/>
    </listOfSpecies>
    <listOfParameters>
      <parameter id="p" value="1e-3" constant="true"/>
      <parameter id="q" value="NaN" constant="true"/>
      <parameter id="r" value="-" constant="true"/>
      <parameter id="s" value="infinity" constant="true"/>
      <parameter id="t" value="-INF" constant="true"/>
    </listOfParameters>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::InvalidValue {
                offset: at(r#"size="big""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"initialAmount="lots""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"value="-""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"value="infinity""#)
            },
        ]
    );
    // The text is kept as written.
    let initial: Vec<_> = document
        .variables
        .iter()
        .map(|v| v.initial_value.as_deref())
        .collect();
    assert_eq!(
        initial,
        [
            Some("big"),
            Some("lots"),
            Some("INF"),
            Some("1e-3"),
            Some("NaN"),
            Some("-"),
            Some("infinity"),
            Some("-INF")
        ]
    );
}

#[test]
fn a_bound_variable_is_bound_only_where_it_is_declared() {
    // `x` is the lambda's argument inside the lambda, and a model name
    // outside it.
    let source = r#"<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2">
  <model>
    <listOfFunctionDefinitions>
      <functionDefinition id="f">
        <math xmlns="http://www.w3.org/1998/Math/MathML">
          <lambda><bvar><ci>x</ci></bvar><apply><times/><ci>x</ci><ci>x</ci></apply></lambda>
        </math>
      </functionDefinition>
    </listOfFunctionDefinitions>
    <listOfParameters><parameter id="p" constant="false"/></listOfParameters>
    <listOfRules>
      <assignmentRule variable="p">
        <math xmlns="http://www.w3.org/1998/Math/MathML">
          <apply><plus/>
            <apply><int/><bvar><ci>x</ci></bvar><lowlimit><cn>0</cn></lowlimit><uplimit><cn>1</cn></uplimit><ci>x</ci></apply>
            <ci>x</ci>
          </apply>
        </math>
      </assignmentRule>
    </listOfRules>
  </model>
</sbml>"#;
    let document = SbmlParser::parse(source).unwrap();
    let outer = source.rfind("<ci>x</ci>").unwrap() as u64;
    assert_eq!(
        document.issues,
        [ModelIssue::DanglingReference {
            offset: outer,
            reference: "x".into(),
        }]
    );
}

#[test]
fn documents_that_are_not_sbml_2_or_3_are_errors() {
    assert_eq!(
        SbmlParser::parse("<model/>"),
        Err(SbmlError::NotSbml { offset: 0 })
    );
    assert_eq!(
        SbmlParser::parse(r#"<sbml level="1" version="2"><model/></sbml>"#),
        Err(SbmlError::Unsupported { offset: 0 })
    );
    assert_eq!(
        SbmlParser::parse(r#"<sbml level="3" version="3"/>"#),
        Err(SbmlError::Unsupported { offset: 0 })
    );
    assert!(matches!(SbmlParser::parse("<sbml"), Err(SbmlError::Xml(_))));
}

#[test]
#[ignore = "needs a folder of SBML documents named by UAST_SBML_FIXTURES"]
fn reads_sbml_another_tool_wrote() {
    let folder = std::env::var("UAST_SBML_FIXTURES").expect("UAST_SBML_FIXTURES is set");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let document = SbmlParser::parse(&source)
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
