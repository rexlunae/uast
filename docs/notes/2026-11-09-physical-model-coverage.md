# Physical models: gaps and a plan to cover them

*2026-11-09. Erica asked for the UAST to handle physical models (alongside
geospatial data, which a separate plan covers). This note says what "physical
model" is taken to mean, audits what the UAST can say about one today, decides
the shapes such trees take, and orders the work into pull requests the way the
language-coverage and network-protocol plans did.*

## What "physical model" means here

The phrase has three common readings, and a universal tree has to serve all
three because they meet in the same files:

1. **Quantities.** A physical value is a number *with a unit*, and the unit
   has a dimension: `9.81 m/s²` is an acceleration, and `9.81` alone is not a
   physical fact. Every other reading depends on this one.
2. **Equation-based models** of physical systems: a set of variables
   (states, parameters, inputs, outputs) with units, related by equations and
   connected through ports. Modelica, the FMI `modelDescription.xml`, SBML,
   CellML and plain systems of ODEs are written this way.
3. **Geometric and mechanical models** of physical objects: meshes (STL, OBJ,
   PLY, glTF, 3MF), exact CAD exchange (STEP / ISO 10303-21, IGES), and
   rigid-body models that add mass, inertia and joints (URDF, SDFormat, MJCF).

Equations themselves — the expression trees inside a model — belong to the
mathematical-notation plan. This plan owns the *containers* that hold
equations and the quantities they range over, and hands equation bodies to the
math representation as embedded `code:mathml` (or its successor) subtrees
through D6's per-node `language` attribute. It builds no expression vocabulary
of its own.

The test question, as in the network plan: **for a representative format of
each reading, can the UAST name it, hold a file of it without loss, and answer
the physical questions — what unit, what dimension, what is connected to what,
where the geometry is — from types rather than from text?**

## What the UAST can say today

| Question | Today | Why |
|---|---|---|
| Hold `9.81 m/s²` as a quantity | **No.** It is a number token and a word token | no `Unit`, `Dimension` or `Quantity` type exists |
| Say two units are commensurable, or convert | **No** | as above |
| Name a model format | **No.** `code:modelica`, `code:stl`, `code:urdf` are rejected | `GrammarName::LISTED` has none of them |
| Recognise a model file | **No** | STL, PLY, glTF, STEP, FMU, 3MF are not `FileFormat`s |
| Read a mesh | Only an ASCII one as a flat `Document` | no vertex/face vocabulary |
| Read FMI, SBML, CellML, URDF | **No** | there is no XML reader in the workspace at all |
| Read a STEP file | As a flat `Document` | no Part 21 reader; entity references are invisible |
| Read Modelica | **No** | no grammar; no tree-sitter grammar is published to crates.io |

What the core already provides: D1's `code:<name>[@<version>]` identities
(FMI 2 and FMI 3, STEP AP203/AP214/AP242 and IFC schemas differ), D6's
embedded languages (an equation in MathML inside CellML; a JSON glTF with a
binary buffer), the JSON reader for glTF, and the disk family's
claim-and-verdict pattern for formats that state a fact twice (binary STL's
triangle count against its length; a glTF accessor's `count` against its
buffer view).

## Gaps

### Q1. No quantities (blocker)

Units are a closed vocabulary with defined semantics, so by the repository's
types-over-strings rule they are types. Added to `uast-core` so the
geospatial and math work share them:

- **`Dimension`** — integer exponents over the seven SI base dimensions
  (length, mass, time, current, temperature, amount, luminous intensity) plus
  **plane angle**, kept as its own component because FMI and UCUM both treat
  the radian as a base unit; `is_dimensionless` can ignore it. UCUM and FMI
  exponents are integers, so `Dimension` is `Copy + Eq` with no rationals.
- **`Rational`** — an exact i128 fraction, normalized, with checked
  arithmetic that returns `None` on overflow. Public in `uast-core` at
  `rational.rs`, because the math plan's meaning layer evaluates over the
  rationals with this same type.
- **`Factor`** — an *exact* conversion factor: a `Rational` × 10ᵏ × πʲ.
  Every SI-defined constant is an exact decimal since 2019, every customary
  unit is defined by an exact decimal or ratio, and the degree is π/180, so
  this covers the whole catalog without floats and keeps `Eq`. A product that
  overflows is an error, not a rounding.
- **`Prefix`** — the 24 SI prefixes (to ronna and quetta) and the IEC binary
  prefixes.
- **`UnitAtom`** — a catalog row: symbol, UCUM code, name, dimension, factor,
  and an offset for the affine temperature scales. The catalog covers the SI
  base and 22 named derived units, the units accepted for use with SI, UCUM's
  common non-SI units, and US customary / imperial units.
- **`Unit`** — what is written: an optional numeric factor and a product of
  `(prefix?, atom, exponent)` terms. Dimension and factor are *derived*, never
  stored beside it (one fact, one representation). It parses from UCUM
  (`kg.m/s2`, `[degF]`, `10*3/uL`) and from ordinary print
  (`kg·m/s²`, `m s^-1`, `km/h`, `µm`), and displays in both.
- **`Decimal`** — a numeral as written, exactly: i128 significand, i32
  exponent. `Eq`, lossless for every literal a model file holds.
- **`Quantity`** — value, unit, optional standard uncertainty.

`ucum` becomes a listed grammar, so a unit string in a tree can say what
syntax it is in.

### Q2. Physical-model formats cannot be named or recognised

Every catalog format becomes a `code:` grammar name, versioned where versions
differ on the wire (`code:fmi@2.0`, `code:fmi@3.0`, `code:step@ap242`), and the
recognisable ones become `FileFormat`s with signatures: `solid ` (ASCII STL,
a weak claim — binary STL headers often start with it too), `ply\n`, `glTF`
(GLB), `ISO-10303-21;`, and zip-based FMU and 3MF named by extension and their
member layout.

### Q3. No vocabulary for geometry

Mesh formats differ in syntax and agree in shape. One **`mesh` dialect**
carries the shape, with the format named by `language`:

| Kind | Children | What it is |
|---|---|---|
| `Mesh` | `Header`?, (`Element` \| `Group`)* | one mesh file or glTF mesh |
| `Header` | tokens / `Property`* | STL's 80-byte header, PLY's header, OBJ's `mtllib` |
| `Element` | `Property`*, items | a PLY element declaration, a glTF accessor |
| `Vertex` | `Coordinate`+ | one position (and optional normal, texture coordinate, colour) |
| `Face` | `Index`+ or `Vertex`{3} | a polygon by index (OBJ, PLY) or a facet by value (STL) |
| `Normal` | `Coordinate`{3} | a declared normal, kept apart from a computed one |
| `Group` | `Face`* | an OBJ group or object, an STL `solid` |

Text formats are lossless by token as spec 0001 requires. Binary STL and PLY
are lossless by byte span, as the network plan decided for packets: every
node's span is the bytes it was read from, and the coverage check that every
byte is under some node is a test. A mesh with millions of facets is still one
node per facet; a size limit like `ParseLimits` bounds it.

Units: STL and OBJ have none, so a mesh's `unit` attribute is absent rather
than assumed millimetres; glTF fixes metres; 3MF states its unit. A caller may
supply one.

### Q4. No XML reader (shared infrastructure)

FMI, SBML, CellML, URDF, SDFormat, MJCF, 3MF, COLLADA and X3D are XML, and so
are MathML (math plan) and GML/KML (geospatial plan). A `uast-xml` crate reads
XML into a lossless tree — elements, attributes, text, comments, CDATA,
processing instructions, with namespaces resolved — built on `quick-xml`.
This plan builds it, early, because the math plan's MathML reader (its M4)
and the geospatial plan's KML/GPX/GML reader wait on it. It keeps a byte span
for every start tag, end tag, attribute name and value, text run, entity
reference, comment, CDATA section and processing instruction, with each
entity's resolved value beside its span, so MathML and the model formats stay
lossless.

### Q5. No vocabulary for equation-based models

FMI, Modelica, SBML and CellML differ in syntax and agree in shape: a model
has components; components have typed variables with units, causality
(parameter, input, output, local, independent) and variability (constant,
fixed, tunable, discrete, continuous); equations relate them; connections join
ports. One **`model` dialect**:

| Kind | Children | What it is |
|---|---|---|
| `Model` | `UnitDefinition`*, `Component`*, `Variable`*, `Equation`*, `Connection`* | an FMU, a Modelica class, an SBML model, a CellML model |
| `Component` | same as `Model` | a sub-model, compartment, or Modelica component |
| `Variable` | `Quantity`? (start / value) | name, `causality`, `variability`, `unit`, `initial` |
| `UnitDefinition` | — | a format's own unit name bound to a `Unit` |
| `Equation` | one embedded math subtree | an equation, rule, or reaction rate law |
| `Reaction` | `Participant`*, `Equation`? | SBML/CellML reactions with stoichiometry |
| `Connection` | 2+ references | Modelica `connect`, CellML connection, SBML species reference |
| `Port` | `Variable`* | a connector / interface |
| `Event` | `Equation`* | a when-clause, SBML event, FMI clock |

`Causality` and `Variability` are types (closed sets, FMI's names as the
canonical vocabulary). FMI's `<BaseUnit kg="1" m="1" s="-2"/>` is exactly a
`Dimension` plus `Factor`, which checks Q1 against a real standard.

### Q6. No rigid-body vocabulary

URDF, SDFormat and MJCF describe bodies with mass, inertia tensors, collision
and visual geometry, and joints with type, axis and limits. They become
`model` kinds `Body`, `Joint`, `Inertia`, `Geometry`, `Frame`, with
`JointKind` (fixed, revolute, continuous, prismatic, planar, floating, ball)
as a type and every number a `Quantity` in the format's fixed units (URDF is
SI with radians).

### Q7. Exact CAD is a reference graph

STEP Part 21 (ISO 10303-21) is a text format of instances `#12 = ENTITY(…);`
whose arguments reference other instances by number. The reader keeps every
byte as a token, gives each instance an `Instance` node with its entity name,
and resolves `#n` references to node ids with a verdict when one dangles. The
schema in `FILE_SCHEMA` (AP203, AP214, AP242, IFC2X3, IFC4) is the version.
B-rep semantics (faces, edges, NURBS surfaces) are read as entities, not
evaluated: evaluating geometry is out of scope. IGES (obsolete, fixed
80-column records) reads at header depth.

## Depth of support

As in the network plan, each format gets one of three depths:

- **Full** — every construct in the tree, units resolved to `Unit`, claims
  checked.
- **Structure** — the format's structure and references; values kept as
  typed leaves where the format types them, entities not evaluated.
- **Named** — a grammar identity and file-format recognition; the content is
  a `Document` or an XML/JSON tree.

## Plan

Each step is one pull request. Dialect ids are taken at merge time, as agreed
with the network and instruction-set threads, so this note names dialects and
not numbers.

| Step | Scope | Closes |
|---|---|---|
| P0 | This note | — |
| P1 | Quantities in `uast-core`: `Rational`, `Decimal`, `Dimension`, `Factor`, `Prefix`, `UnitAtom` catalog, `Unit` with UCUM and print parsing, `Quantity`; `ucum` grammar name | Q1 |
| P2 | `uast-xml`: a lossless XML reader on `quick-xml`, shared with the math and geospatial plans | Q4 |
| P3 | Names and recognition: every catalog format a `code:` grammar name; STL, PLY, OBJ, glTF/GLB, STEP, IGES, 3MF, FMU as `FileFormat`s with signatures | Q2 |
| P4 | `uast-mesh` crate and the `mesh` dialect: STL (ASCII and binary, with the count-versus-length verdict), OBJ, PLY (ASCII and both binary byte orders), OFF | Q3 |
| P5 | glTF 2.0 and GLB over `uast-json`: scenes, nodes, meshes, accessors, buffer views, with accessor-bounds verdicts | Q3 |
| P6 | `model` dialect, `Causality`, `Variability`; FMI 2.0 and 3.0 `modelDescription.xml` (and the FMU zip layout), with unit definitions checked against `Dimension` | Q5 |
| P7 | SBML (levels 2–3) and CellML (1.1, 2.0), equations handed on as embedded MathML | Q5 |
| P8 | Rigid bodies: URDF, SDFormat, MJCF | Q6 |
| P9 | STEP Part 21 with resolved references; IGES at header depth | Q7 |
| P10 | Modelica: a reader of class structure (classes, components with modifiers and units, `connect`, equation sections), equations kept as text tokens pending the math reader | Q5 |
| P11 | 3MF (zip + XML), COLLADA and X3D at structure depth | Q3 |

P1 and P2 land first because the other plans wait on them: the geospatial
plan's CRS axis units and the math plan's exact arithmetic reuse P1, and both
reuse P2.

## Catalog

| Format | Reading | Status | Depth | Step |
|---|---|---|---|---|
| UCUM unit expressions | quantities | current | Full | P1 |
| SI print notation (`kg·m/s²`) | quantities | current | Full | P1 |
| STL ASCII, STL binary | mesh | current | Full | P4 |
| Wavefront OBJ (+ MTL named) | mesh | current | Full | P4 |
| PLY ASCII and binary | mesh | current | Full | P4 |
| OFF | mesh | legacy | Full | P4 |
| glTF 2.0, GLB | mesh / scene | current | Full | P5 |
| 3MF | mesh | current | Structure | P11 |
| COLLADA, X3D | scene | legacy / current | Structure | P11 |
| VRML 97 | scene | obsolete | Named | P3 |
| FBX, USD, Blender | scene | current | Named | P3 |
| STEP AP203 / AP214 / AP242, IFC | CAD | current | Structure | P9 |
| IGES | CAD | obsolete | Header | P9 |
| FMI 2.0, 3.0 (`modelDescription.xml`, FMU) | equation | current | Full | P6 |
| SBML L2, L3 | equation | current | Full | P7 |
| CellML 1.1, 2.0 | equation | current | Full | P7 |
| Modelica 3.x | equation | current | Structure | P10 |
| SSP (System Structure and Parameterization) | equation | current | Named | P3 |
| URDF | rigid body | current | Full | P8 |
| SDFormat | rigid body | current | Full | P8 |
| MJCF (MuJoCo) | rigid body | current | Full | P8 |
| OpenSCAD | CAD | current | Named | P3 |
| CIF (crystallography), PDB | molecular | current | Named | P3 |

## Coordination

- **Math notation** (agreed): owns expression trees and equation semantics
  (`math` dialect, `MathExpression`). Model formats embed its representation
  through D6. It reuses P1's `Rational` and `Decimal`; if it reaches its exact
  arithmetic step first it adds `Rational` in the same shape at the same path
  and P1 rebases onto it. It reuses P2 for MathML.
- **Geospatial** (agreed): CRS axis units reuse `Unit`; the geospatial plan
  adds the EPSG unit-of-measure lookup (9001 metre … 9201 unity) as a function
  over `Unit` in its CRS step. It reuses P2 for KML, GPX and GML; 3D city and
  terrain meshes may reuse the `mesh` dialect.
- **Network / instruction sets**: no overlap beyond the dialect-id rule.
