//! Tests of the Modelica reader.

use uast_core::{AttributeValue, Causality, ModelNode, NodeType, Variability};

use crate::test_support::{assert_lossless, kinds, text};
use crate::{FlowPrefix, ModelIssue, ModelicaError, ModelicaParser, ModelicaRestriction};

const CIRCUIT: &str = r#"within Demo.Electrical;
// A pin and a resistor, the way the standard library writes them.
package Circuits "Simple circuits"
  import SI = Demo.Units;
  type Voltage = Real(final quantity = "ElectricPotential", final unit = "V");
  type Current = Real(final unit = "A") "Electric current";

  connector Pin "An electrical pin"
    Voltage v "Potential at the pin";
    flow Current i "Current into the pin";
  end Pin;

  partial model OnePort
    Voltage v;
    Current i;
    Pin p, n;
  equation
    v = p.v - n.v;
    0 = p.i + n.i;
    i = p.i;
  end OnePort;

  model Resistor "Ideal linear resistor"
    extends OnePort;
    parameter Real R(unit = "Ohm", min = 0) = 1 "Resistance";
  equation
    v = R*i;
    annotation (Documentation(info = "<html>R \"ideal\"</html>"));
  end Resistor;

  model Circuit
    Resistor r1(R = 10), r2;
    Pin ground;
    discrete Integer count(start = 0);
    output Real x;
    input Boolean on;
  initial equation
    x = 0;
  equation
    connect(r1.n, r2.p) annotation (Line(points = {{0, 0}, {10, 0}}));
    connect(r2.n, ground);
    der(x) = if on then -x else 0;
    when x > 1 then
      count = pre(count) + 1;
    elsewhen x < -1 then
      count = 0;
    end when;
    for k in 1:2 loop
      if k > 1 and on then
        assert(x < 10, "too big");
      else
        assert(x > -10, "too small");
      end if;
    end for;
  end Circuit;

  function twice
    input Real u;
    output Real y;
  protected
    Real t;
  algorithm
    t := 2*u;
    y := t;
    if y > 1 then
      y := 1;
    end if;
    while y > 1 loop
      y := y - 1;
    end while;
  end twice;
end Circuits;
"#;

#[test]
fn modelica_classes_components_and_equations_are_read() {
    let document = ModelicaParser::parse(CIRCUIT).unwrap();
    let tree = &document.tree;
    assert_lossless(CIRCUIT, tree);
    assert_eq!(document.issues, []);
    assert_eq!(document.within.as_deref(), Some("Demo.Electrical"));
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:modelica".into()))
    );

    let names: Vec<_> = document
        .classes
        .iter()
        .map(|class| (class.name.as_str(), class.restriction))
        .collect();
    use ModelicaRestriction as R;
    assert_eq!(
        names,
        [
            ("Demo.Electrical.Circuits", R::Package),
            ("Demo.Electrical.Circuits.Voltage", R::Type),
            ("Demo.Electrical.Circuits.Current", R::Type),
            ("Demo.Electrical.Circuits.Pin", R::Connector),
            ("Demo.Electrical.Circuits.OnePort", R::Model),
            ("Demo.Electrical.Circuits.Resistor", R::Model),
            ("Demo.Electrical.Circuits.Circuit", R::Model),
            ("Demo.Electrical.Circuits.twice", R::Function),
        ]
    );
    assert!(document.classes[4].partial);
    assert_eq!(document.classes[5].extends, ["OnePort"]);
    assert_eq!(document.classes[1].extends, ["Real"]);
    assert_eq!(
        tree.node(document.classes[0].node).node_type,
        NodeType::MODULE
    );
    assert_eq!(
        tree.node(document.classes[3].node).node_type,
        ModelNode::Port.node_type()
    );
    assert_eq!(
        tree.node(document.classes[7].node).node_type,
        ModelNode::Model.node_type()
    );

    let find = |class: &str, name: &str| {
        document
            .components
            .iter()
            .find(|c| c.class.ends_with(class) && c.name == name)
            .unwrap_or_else(|| panic!("{class}.{name}"))
    };
    let i = find("Pin", "i");
    assert_eq!(
        (i.flow, i.unit.as_deref(), i.variable),
        (Some(FlowPrefix::Flow), Some("A"), true)
    );
    let r = find("Resistor", "R");
    assert_eq!(
        (r.causality, r.variability, r.unit.as_deref()),
        (
            Some(Causality::Parameter),
            Some(Variability::Fixed),
            Some("Ohm")
        )
    );
    assert_eq!(text(tree, r.node, "ucum"), Some("Ohm"));
    let r1 = find("Circuit", "r1");
    assert!(!r1.variable);
    assert_eq!(
        tree.node(r1.node).node_type,
        ModelNode::Component.node_type()
    );
    assert_eq!(find("Circuit", "r2").type_name, "Resistor");
    assert_eq!(
        find("Circuit", "count").variability,
        Some(Variability::Discrete)
    );
    assert_eq!(find("Circuit", "x").causality, Some(Causality::Output));
    assert_eq!(find("Circuit", "on").causality, Some(Causality::Input));
    assert_eq!(
        tree.node(find("Circuit", "x").node).node_type,
        ModelNode::Variable.node_type()
    );

    let ends: Vec<_> = document
        .connections
        .iter()
        .map(|c| (c.from.as_str(), c.to.as_str()))
        .collect();
    assert_eq!(ends, [("r1.n", "r2.p"), ("r2.n", "ground")]);
    assert_eq!(kinds(tree, ModelNode::Connection).len(), 2);
    assert_eq!(kinds(tree, ModelNode::Event).len(), 1);
    // Three in OnePort, one in Resistor, then the initial equation, der,
    // the two inside when, for, if, and the two asserts.
    assert_eq!(kinds(tree, ModelNode::Equation).len(), 12);
    let count = |node_type: NodeType| {
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| tree.node(id).node_type == node_type)
            .count()
    };
    assert_eq!(count(NodeType::ASSIGNMENT), 4);
    assert_eq!(count(NodeType::LOOP), 1);
    assert_eq!(count(NodeType::DECORATOR), 2);
    let clauses: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter_map(|id| text(tree, id, "clause").or_else(|| text(tree, id, "form")))
        .collect();
    assert_eq!(
        clauses,
        [
            "within",
            "import",
            "component",
            "component",
            "component",
            "component",
            "component",
            "extends",
            "component",
            "modification",
            "component",
            "component",
            "component",
            "component",
            "component",
            "modification",
            "when",
            "for",
            "if",
            "component",
            "component",
            "component",
            "if",
            "while"
        ]
    );
    let sections: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::BLOCK)
        .map(|id| text(tree, id, "section").unwrap().to_string())
        .collect();
    assert_eq!(
        sections,
        [
            "equation",
            "equation",
            "initial equation",
            "equation",
            "protected",
            "algorithm"
        ]
    );
}

#[test]
fn broken_modelica_rules_are_issues() {
    let source = "model A\n  Real x;\n  Real x;\n  Pin p;\nequation\n  connect(p, q.n);\nend B;\n";
    let document = ModelicaParser::parse(source).unwrap();
    assert_lossless(source, &document.tree);
    assert_eq!(
        document.issues,
        [
            ModelIssue::DuplicateId {
                offset: source.rfind("x;").unwrap() as u64,
                id: "x".into()
            },
            ModelIssue::DanglingReference {
                offset: source.find("connect").unwrap() as u64,
                reference: "q.n".into()
            },
            ModelIssue::MismatchedEnd {
                offset: source.find("B;").unwrap() as u64,
                expected: "A".into(),
                found: "B".into()
            },
        ]
    );
    // A bad escape in a string.
    let source = "model A \"bad \\q escape\" end A;";
    let document = ModelicaParser::parse(source).unwrap();
    assert_eq!(document.issues, [ModelIssue::InvalidValue { offset: 8 }]);
}

#[test]
fn modelica_names_resolve_by_scope() {
    // An inner type shadows an outer one, and a leading dot names from the top.
    let source = r#"package P
  type T = Real(unit = "m");
  model A
    type T = Real(unit = "s");
    T x;
  end A;
  model B
    .P.T y;
    T z = f(unit = "kg");
    Real w = g(unit = "kg");
    Real[2] v(each unit = "N");
  end B;
end P;
"#;
    let document = ModelicaParser::parse(source).unwrap();
    assert_eq!(document.issues, []);
    let units: Vec<_> = document
        .components
        .iter()
        .map(|c| (c.name.as_str(), c.variable, c.unit.as_deref()))
        .collect();
    assert_eq!(
        units,
        [
            ("x", true, Some("s")),
            ("y", true, Some("m")),
            ("z", true, Some("m")),
            ("w", true, None),
            ("v", true, Some("N")),
        ]
    );
}

#[test]
fn modelica_connect_ends_resolve_through_local_connectors() {
    let source = r#"package P
  connector Pin
    Real v;
    flow Real i;
  end Pin;
  expandable connector Bus
  end Bus;
  model A
    Pin p, 'p.q';
    Pin[2] ps;
    Bus bus;
    model Inner
    end Inner;
  equation
    connect(p.v, 'p.q'.v);
    connect(ps[1].i, ps[2].i);
    connect(bus.anything, p.v);
    connect(p.noSuchMember, Inner);
  end A;
end P;
"#;
    let document = ModelicaParser::parse(source).unwrap();
    let offset = source.rfind("connect").unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::DanglingReference {
                offset,
                reference: "p.noSuchMember".into()
            },
            ModelIssue::DanglingReference {
                offset,
                reference: "Inner".into()
            },
        ]
    );
}

#[test]
fn unreadable_modelica_is_an_error() {
    assert_eq!(
        ModelicaParser::parse("model A Real x; end A"),
        Err(ModelicaError::Unexpected { offset: 21 })
    );
    assert_eq!(
        ModelicaParser::parse("model A \"open"),
        Err(ModelicaError::Unterminated { offset: 8 })
    );
    assert_eq!(
        ModelicaParser::parse("model A /* open"),
        Err(ModelicaError::Unterminated { offset: 8 })
    );
    assert_eq!(
        ModelicaParser::parse("model A Real x; equation x = 1;"),
        Err(ModelicaError::Unexpected { offset: 31 })
    );
    assert_eq!(
        ModelicaParser::parse("model A Real x = 1); end A;"),
        Err(ModelicaError::Unexpected { offset: 18 })
    );
    assert_eq!(
        ModelicaParser::parse("model A Real x = (1]; end A;"),
        Err(ModelicaError::Unexpected { offset: 19 })
    );
    assert_eq!(
        ModelicaParser::parse("model A Real x = #; end A;"),
        Err(ModelicaError::Unexpected { offset: 17 })
    );
    let deep = format!("{}{}", "model A ".repeat(300), "end A; ".repeat(300));
    assert!(matches!(
        ModelicaParser::parse(&deep),
        Err(ModelicaError::Unexpected { .. })
    ));
}

#[test]
fn modelica_units_are_read_as_ucum() {
    let source = "model U\n  Real t(unit=\"degC\");\n  Real a(unit=\"m/s2\");\n  Real r(unit=\"rev/min\");\nend U;";
    let document = ModelicaParser::parse(source).unwrap();
    let tree = &document.tree;
    let ucum: Vec<_> = document
        .components
        .iter()
        .map(|c| text(tree, c.node, "ucum"))
        .collect();
    assert_eq!(ucum, [Some("Cel"), Some("m/s2"), None]);
    assert_eq!(document.components[2].unit.as_deref(), Some("rev/min"));
}

/// Reads every `.mo` file under the folder `UAST_MODELICA_FIXTURES` names,
/// such as a checkout of the Modelica Standard Library, and requires each
/// to read losslessly with no issues.
#[test]
#[ignore = "needs a folder of Modelica files named by UAST_MODELICA_FIXTURES"]
fn reads_modelica_files_other_tools_wrote() {
    let folder = std::env::var("UAST_MODELICA_FIXTURES").expect("UAST_MODELICA_FIXTURES");
    let mut pending = vec![std::path::PathBuf::from(folder)];
    let mut files = Vec::new();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            for entry in std::fs::read_dir(&path).unwrap() {
                pending.push(entry.unwrap().path());
            }
        } else if path.extension().is_some_and(|ext| ext == "mo") {
            files.push(path);
        }
    }
    files.sort();
    assert!(!files.is_empty());
    let mut failures = Vec::new();
    let (mut classes, mut components, mut connections) = (0, 0, 0);
    for path in &files {
        let source = std::fs::read_to_string(path).unwrap();
        match ModelicaParser::parse(&source) {
            Ok(document) => {
                assert_lossless(&source, &document.tree);
                if !document.issues.is_empty() {
                    failures.push(format!(
                        "{}: {:?}",
                        path.display(),
                        &document.issues[..document.issues.len().min(3)]
                    ));
                }
                classes += document.classes.len();
                components += document.components.len();
                connections += document.connections.len();
            }
            Err(error) => failures.push(format!("{}: {error}", path.display())),
        }
    }
    println!(
        "{} files: {classes} classes, {components} components, {connections} connections",
        files.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
