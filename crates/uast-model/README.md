# uast-model

Equation-based and rigid-body models read into the `model` dialect of
[uast-core](https://crates.io/crates/uast-core). The equation-based formats
are FMI model descriptions, SBML, CellML and Modelica source; the rigid-body
formats are URDF, SDFormat and MJCF. Each reader returns a lossless tree and
typed tables of what the model declares (variables, units, equations, classes,
bodies, joints), and checks the references, units and physical constraints
the format implies. A model that breaks a rule is still read: the rule is
listed as an issue with its byte offset, and the node it concerns carries a
verdict (`reference_ok`, `dimension_ok`) where one applies.

The XML formats are read by [uast-xml](https://crates.io/crates/uast-xml)
first, so the tree keeps every byte, and the elements the format defines are
then re-typed in place (`Model`, `Variable`, `UnitDefinition`, `Equation`,
`Reaction`, `Component`, `Connection`, `Body`, `Joint`, `Inertia`, `Frame`,
...); elements of other namespaces stay XML. Modelica is read by its own
lexer, with every byte a token. Units are `uast-core`'s exact `Unit` and
`Dimension` types, and SBML and CellML equations keep their Content MathML as
written while [uast-math](https://crates.io/crates/uast-math) reads its
meaning.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model. The plan
behind it is in
[docs/notes/2026-11-09-physical-model-coverage.md](https://github.com/rexlunae/uast/blob/main/docs/notes/2026-11-09-physical-model-coverage.md).

## Equation-based models

- **FMI 2.0 and 3.0** (`FmiParser`): a `modelDescription.xml`, not the `.fmu`
  archive around it. Units carry the dimension their `BaseUnit` gives and,
  when the name is UCUM, whether the name has that dimension
  (`dimension_ok`); factors and offsets are kept as written, as decimals.
  Variables (FMI 2.0 `ScalarVariable`, FMI 3.0 `Float64`, `Int32`, ...) carry
  their type, causality, variability, initial, value reference and unit, with
  FMI's defaults applied. Model-structure entries are checked against the
  variables. Issues: a causality and variability FMI does not combine, a
  continuous non-float, a shared value reference (FMI 3.0), an undefined unit
  or type, a dangling reference, a unit whose name and base unit disagree.
- **SBML** Level 2 (Versions 1 to 5) and Level 3 (Versions 1 and 2) core
  (`SbmlParser`): unit definitions with their dimensions; compartments,
  species, parameters and local parameters; reactions and their reactants,
  products and modifiers; rules, initial assignments, kinetic laws,
  constraints, function definitions and events. Issues: duplicate ids,
  undefined units, references that name nothing (a `ci` inside an equation
  included), a non-numeric initial quantity, a quantity defined twice, and a
  change to a `constant` quantity. Package elements stay XML.
- **CellML 1.0, 1.1 and 2.0** (`CellmlParser`): units worked out through the
  units they are defined in terms of (a cycle is an issue), components and
  their variables with interfaces, equations, connections and
  `map_variables`, and CellML 2.0 resets. Issues: duplicate names, undefined
  or cyclic units, and names that name nothing.
- **Modelica 3.x** (`ModelicaParser`): a `.mo` file read to its class
  structure: classes of every restriction with their full names, `partial`,
  `encapsulated` and `extends`; components with their type, prefixes
  (`input`, `output`, `parameter`, `constant`, `discrete`, `flow`, `stream`)
  and unit; `connect` equations; and equation and algorithm sections.
  Equations are kept as tokens, not parsed into expressions. Issues: duplicate
  names, a `connect` end that names nothing, an `end` that names another
  class, and an invalid string escape.

Every SBML and CellML equation is a `ModelEquation` with its `EquationKind`
(assignment, rate, algebraic, initial, rate law, trigger, delay, priority,
constraint, function), its target and scope, the span of its MathML
(`ModelEquation::mathml` returns the text), and its meaning as a
`uast_math::MathExpression`.

## Rigid-body models

URDF, SDFormat and MJCF documents read into a `RobotDocument`: bodies with
mass (a `Quantity` in kilograms), inertia tensor and shapes (visual,
collision or both), and joints with kind, parent, child, axis and limits.
Every format checks that values are numbers, that a mass is not negative,
that the moments of inertia satisfy the triangle inequality, that a lower
limit is not above the upper, and that the names it uses name something.

- **URDF** (`UrdfParser`): links, joints, origins, materials, mimics and
  transmissions. Numbers are SI with angles in radians. The joints must form a
  tree: a link with two parents, a loop, or a second root link is an issue,
  and a revolute or prismatic joint needs limits.
- **SDFormat** from 1.4 (`SdformatParser`): nested models with `::`-scoped
  names, links, joints, frames and poses, with `relative_to`, `attached_to`
  and canonical links checked. Names that may come from an included file are
  taken as known.
- **MJCF** (`MjcfParser`): bodies, geoms, joints, sites and frames, with
  attributes filled from their `default` class as MuJoCo does. A limited
  `hinge` is `Revolute` and an unlimited one `Continuous`; ranges are in the
  unit the `compiler` names. References from actuators, sensors, equalities,
  contacts and tendons are checked, except in a model that includes,
  replicates or attaches other content.

## Usage

```toml
[dependencies]
uast-model = "0.1"
uast-core = "0.1"
```

A URDF arm, read, and the same arm with a joint whose child does not exist:

```rust
use uast_core::JointKind;
use uast_model::{ModelIssue, UrdfParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let urdf = r#"<robot name="arm">
  <link name="base">
    <inertial>
      <mass value="2.5"/>
      <inertia ixx="0.01" ixy="0" ixz="0" iyy="0.01" iyz="0" izz="0.02"/>
    </inertial>
  </link>
  <link name="upper"/>
  <joint name="shoulder" type="revolute">
    <parent link="base"/><child link="upper"/>
    <limit lower="-1.57" upper="1.57" effort="10" velocity="1"/>
  </joint>
</robot>"#;
let robot = UrdfParser::parse(urdf)?;
assert!(robot.issues.is_empty());
assert_eq!(robot.bodies[0].mass.as_ref().unwrap().to_string(), "2.5 kg");
assert_eq!(robot.joints[0].kind, Some(JointKind::Revolute));
assert_eq!(robot.joints[0].lower.as_ref().unwrap().to_string(), "-1.57 rad");

let broken = urdf.replace(r#"<child link="upper"/>"#, r#"<child link="ghost"/>"#);
let robot = UrdfParser::parse(&broken)?;
assert!(robot.issues.iter().any(|issue| matches!(
    issue,
    ModelIssue::DanglingReference { reference, .. } if reference == "ghost"
)));
# Ok(())
# }
```

An FMI 3.0 description whose unit `m/s` is defined as a mass:

```rust
use uast_model::{FmiIssue, FmiParser, FmiVersion};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = r#"<fmiModelDescription fmiVersion="3.0" modelName="Ball" instantiationToken="{1}">
  <UnitDefinitions>
    <Unit name="m"><BaseUnit m="1"/></Unit>
    <Unit name="m/s"><BaseUnit kg="1"/></Unit>
  </UnitDefinitions>
  <ModelVariables>
    <Float64 name="h" valueReference="1" causality="output" unit="m"/>
    <Float64 name="v" valueReference="2" unit="m/s"/>
  </ModelVariables>
</fmiModelDescription>"#;
let document = FmiParser::parse(source)?;
assert_eq!(document.version, FmiVersion::V3);
assert_eq!(document.variables.len(), 2);
assert_eq!(document.units[0].dimension_ok, Some(true));
assert_eq!(document.units[1].dimension_ok, Some(false));
assert!(document.issues.iter().any(|issue| matches!(
    issue,
    FmiIssue::DimensionMismatch { name, .. } if name == "m/s"
)));
# Ok(())
# }
```

Modelica source, read to its classes and components:

```rust
use uast_model::{FlowPrefix, ModelicaParser, ModelicaRestriction};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = r#"package Circuit
  connector Pin
    Real v;
    flow Real i;
  end Pin;
  model Resistor
    Pin p, n;
    parameter Real R(unit = "Ohm") = 1;
  equation
    p.v - n.v = R * p.i;
  end Resistor;
end Circuit;
"#;
let document = ModelicaParser::parse(source)?;
assert!(document.issues.is_empty());
let classes: Vec<_> = document.classes.iter().map(|c| (c.name.as_str(), c.restriction)).collect();
assert_eq!(classes, [
    ("Circuit", ModelicaRestriction::Package),
    ("Circuit.Pin", ModelicaRestriction::Connector),
    ("Circuit.Resistor", ModelicaRestriction::Model),
]);
let i = document.components.iter().find(|c| c.name == "i").unwrap();
assert_eq!(i.flow, Some(FlowPrefix::Flow));
let r = document.components.iter().find(|c| c.name == "R").unwrap();
assert_eq!(r.unit.as_deref(), Some("Ohm"));
# Ok(())
# }
```

## Through `uast-grammar`

The `model` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports `CellmlDocument`, `CellmlError`, `CellmlParser`,
`CellmlVersion`, `FlowPrefix`, `FmiDocument`, `FmiError`, `FmiIssue`,
`FmiParser`, `FmiVersion`, `MjcfParser`, `ModelEquation`, `ModelIssue`,
`ModelicaClass`, `ModelicaComponent`, `ModelicaConnection`,
`ModelicaDocument`, `ModelicaError`, `ModelicaParser`, `ModelicaRestriction`,
`RigidBody`, `RigidJoint`, `RobotDocument`, `RobotError`, `RobotFormat`,
`SbmlDocument`, `SbmlError`, `SbmlParser`, `SdformatParser` and `UrdfParser`
at the crate root (`uast_grammar::UrdfParser`). The remaining table and enum
types (`FmiVariable`, `FmiUnit`, `ModelVariable`, `DefinedUnit`,
`EquationKind`, `VariableRole`, `InertiaTensor`, `BodyShape`, ...) are not
re-exported; use this crate for them.

## License

MIT. See [LICENSE](LICENSE).
