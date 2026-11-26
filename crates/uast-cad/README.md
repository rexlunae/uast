# uast-cad

Exact CAD and BIM exchange files read into the `cad` dialect of
[uast-core](https://crates.io/crates/uast-core): STEP (ISO 10303-21, the file
format of AP203, AP214, AP242 and IFC) and IGES. Both readers are lossless,
with every byte of the file in exactly one token, and both keep reading past a
rule the file breaks: the rule is listed as a `CadIssue` with its byte offset,
and the node it concerns carries a verdict where one applies. A file that
cannot be read at all is a `CadError`.

A STEP file is read to its instances. Each `#n = ENTITY(...);` is an
`Instance` node, and every reference token `#n` carries the `instance` number
it names and a `target` attribute pointing at that instance's node, so the
file's reference graph is in the tree. Entity semantics (what a
`CARTESIAN_POINT` or an `IFCWALL` means) are not interpreted: the schema is
named and the records kept, not checked against the EXPRESS schema. An IGES
file is read at the depth of its fixed-format sections; entity parameters are
kept as text.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model.

## STEP

- ISO 10303-21 editions 1 to 3: the `HEADER`, `DATA` sections (with or
  without edition 3's name and schema parameters), and edition 3's `ANCHOR`
  and `REFERENCE` sections. An anchor's `#n` resolves to its instance, and an
  instance the `REFERENCE` section places in another file is an instance with
  no entities, which references resolve to like any other.
- Simple and complex instances (`#4 = (LENGTH_UNIT() NAMED_UNIT(*) ...);`),
  each entity a `Record` node, nested lists `List` nodes and typed values
  (`LENGTH_MEASURE(25.4)`) `Typed` nodes. Strings keep their bytes and carry
  the decoded text (`\X2\` escapes and `''`) as `value` when it differs.
- The header's three required entities read into `StepHeader`: description,
  implementation level, name, time stamp, authors, organisations,
  preprocessor, originating system, authorisation and schemas.
- The first `FILE_SCHEMA` entry recognised as `StepSchema`: AP203, AP209,
  AP214, AP242, IFC 2x3, IFC 4 and IFC 4.3, matched by name with any object
  identifier ignored. The tree's language names it: `code:step@ap214`.
- Issues: a duplicate instance number (references resolve to the first), a
  reference to an undeclared instance, an invalid string escape, a missing
  header entity, and a header value of the wrong type.

## IGES

- Fixed-format files of 80-column lines: each line is a `Line` node with its
  data columns, section letter, sequence number and line end as tokens. A file
  without line ends is split into 80-column records. The compressed and
  binary forms are refused (`CadError::UnsupportedIges`).
- The start section's text, and the global section's parameters by IGES 5.3's
  numbering into `IgesGlobal`: delimiters, product and file names, systems,
  model scale, unit (as a `uast-core` `Unit`, from the units flag or name),
  dates, resolution, author, organisation and version (`IgesVersion`, from
  1.0 to 5.3; the tree's language is `code:iges@5.3`).
- Each pair of directory lines as an `Entry` node and an `IgesEntry`: entity
  type, form, parameter pointer and line count, and label.
- Issues: lines shorter than 80 columns, sections out of order, sequence
  numbers that skip, terminate counts that do not match the sections, a
  directory entry whose parameter lines are not where it says or do not point
  back at it (`pointer_ok` on the entry), a missing Global or Terminate
  section, and invalid field values.

## Usage

```toml
[dependencies]
uast-cad = "0.1"
uast-core = "0.1"
```

```rust
use uast_cad::{CadIssue, StepParser, StepSchema};
use uast_core::AttributeValue;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('A bracket'),'2;1');
FILE_NAME('bracket.stp','2026-11-09T12:00:00',('Ada'),(''),'uast','by hand',$);
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#1 = CARTESIAN_POINT('',(0.,0.,0.));
#2 = DIRECTION('z',(0.,0.,1.));
#3 = AXIS2_PLACEMENT_3D('',#1,#2,#9);
ENDSEC;
END-ISO-10303-21;
";
let document = StepParser::parse(source.as_bytes())?;
assert_eq!(document.schema, Some(StepSchema::Ap214));
assert_eq!(document.header.authors, ["Ada"]);
assert_eq!(document.instance(3).unwrap().entities, ["AXIS2_PLACEMENT_3D"]);

// The `#1` in #3 points at #1's node.
let tree = &document.tree;
let at = source.find("#1,").unwrap() as u64;
let reference = tree
    .pre_order_ids()
    .into_iter()
    .find(|&id| tree.node(id).span.start == at && tree.node(id).children.is_empty())
    .unwrap();
let target = document.instance(1).unwrap().node;
assert_eq!(tree.node(reference).attribute("target"), Some(&AttributeValue::NodeRef(target)));

// `#9` is declared nowhere.
let offset = source.find("#9").unwrap() as u64;
assert_eq!(document.issues, [CadIssue::DanglingReference { offset, instance: 9 }]);
# Ok(())
# }
```

`IgesParser::parse` takes the bytes of an IGES file the same way and returns
an `IgesDocument` with its `start`, `global`, `entries` and `issues`.

## Through `uast-grammar`

The `cad` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports every public type of this crate at the crate root:
`CadError`, `CadIssue`, `IgesDocument`, `IgesEntry`, `IgesGlobal`,
`IgesParser`, `IgesSection`, `IgesVersion`, `StepDocument`, `StepHeader`,
`StepHeaderEntity`, `StepInstance`, `StepParser` and `StepSchema`
(`uast_grammar::StepParser`).

## License

MIT. See [LICENSE](LICENSE).
