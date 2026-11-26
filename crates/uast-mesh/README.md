# uast-mesh

Polygon meshes and 3D scene formats read into the `mesh` dialect of
[uast-core](https://crates.io/crates/uast-core): STL, Wavefront OBJ, PLY, OFF,
glTF 2.0, 3MF, COLLADA and X3D. One node vocabulary (`Mesh`, `Vertex`,
`Face`, `Normal`, `Group`, `Scene`, `SceneNode`, `Primitive`, `Accessor`, ...)
serves every format, and the tree's `language` attribute (`code:stl`,
`code:ply`) says which syntax it was read from.

Every reader is lossless. A text format is lossless by token: every byte is
in exactly one token. A binary format is lossless by byte span: every byte is
still in exactly one token, and a number's token carries the `value` it
decodes to, since its bytes are not its text. JSON and XML formats are read
by [uast-json](https://crates.io/crates/uast-json) and
[uast-xml](https://crates.io/crates/uast-xml) first, and the elements the
format defines are re-typed in place. Alongside the tree, each reader returns
the geometry (vertices and faces) and checks the references and counts the
file states twice, keeping a verdict on the node where one applies. A mesh
has no unit unless its format states one.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model.

## Formats

`MeshParser` reads the five formats `MeshFormat` names, detecting the format
from the content (`MeshFormat::detect`) or taking it from the caller
(`read_as`), into a `MeshDocument`: the tree, the vertices in file order, and
each face as indices into them.

- **STL**, ASCII and binary. A binary file is told from text by its length
  (84 bytes plus 50 per facet), checked before the `solid` keyword because
  binary headers often begin with it too. Each facet adds its three corners
  as vertices of their own. Bytes past the declared facets are kept as a
  `trailing` token; a short file is refused.
- **Wavefront OBJ**: `v`, `vt`, `vn`, `f` (with negative, relative indices),
  `o` and `g` groups that hold the faces after them, line continuations, and
  the other statements (`mtllib`, `usemtl`, `s`, `l`) as `Statement` nodes.
- **PLY**, ASCII and binary in both byte orders: the header's elements and
  properties, list properties, and each value checked against its declared
  type. Faces take their corners from `vertex_indices` or `vertex_index`.
- **OFF** and its variants (`COFF`, `NOFF`, `STOFF`), checked against the
  counts the header declares.
- **glTF 2.0**, as a `.gltf` document or a GLB file (also `GltfParser`).

Three more formats have readers of their own, because their documents carry
more than one mesh:

- **glTF 2.0** (`GltfParser`, `GltfDocument`): scenes, nodes, meshes and their
  primitives, accessors, buffer views and buffers re-typed with their `index`.
  Geometry is decoded from a GLB's binary chunk or a `data:` URI; an external
  buffer file is not followed. Each accessor and buffer view carries
  `bounds_ok`, each buffer `length_ok`, and a GLB asset `length_ok` against
  the file. Dangling references, invalid values, out-of-range vertex indices
  and unaligned chunks are `GltfIssue`s. `MeshDocument::from` joins the
  primitives into one mesh.
- **3MF** (`ThreeMfParser`), by the 3MF Core specification 1.3: the package is
  unzipped (stored or deflated entries, CRC-checked, parts capped at 256 MiB),
  the model part found through `_rels/.rels`, and its unit, objects,
  components and build items read. Duplicate ids, references to objects not
  yet defined, out-of-range and repeated triangle vertices, and invalid
  values are `ThreeMfIssue`s. `parse_model` reads a model part on its own.
- **COLLADA** 1.4 and 1.5 (`ColladaParser`): the asset's unit (as a UCUM
  `Unit` when it is one) and up axis, each geometry's sources and primitives
  (`triangles`, `polylist`, `polygons`, `lines`, strips and fans) with their
  counts and indices checked, `#id` references resolved, and the visual
  scenes.
- **X3D** in its XML encoding (`X3dParser`): the profile and version, the
  scene graph, and its geometry nodes (`IndexedFaceSet`, `TriangleSet`,
  `Box`, `Extrusion`, ...). `DEF`/`USE` names are checked per scope (a
  prototype body is its own), a `USE` against the type of what it names, and
  `ROUTE` endpoints and index fields against what they index. The classic
  VRML and binary encodings are not read.

Declared counts are checked against `MeshLimits` (ten million items by
default) before anything is read, so a header cannot claim more than a
reader will hold.

## Usage

```toml
[dependencies]
uast-mesh = "0.1"
```

```rust
use uast_mesh::{MeshError, MeshFormat, MeshParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let obj = "o square\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3\nf -4 -2 -1\n";
let document = MeshParser::default().read(obj.as_bytes())?;
assert_eq!(document.format, MeshFormat::Obj);
assert_eq!(document.vertices[2], [1.0, 1.0, 0.0]);
assert_eq!(document.faces, vec![vec![0, 1, 2], vec![0, 2, 3]]);

// A face that names a vertex the file does not have is refused.
let broken = MeshParser::default().read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 5\n");
assert!(matches!(broken, Err(MeshError::IndexOutOfRange { index: 5, .. })));
# Ok(())
# }
```

A 3MF model whose build names an object it does not define is read, and the
dangling reference is reported:

```rust
use uast_mesh::{ThreeMfIssue, ThreeMfParser};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let model = r#"<model unit="millimeter"
    xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model"><mesh>
      <vertices>
        <vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/>
      </vertices>
      <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
    </mesh></object>
  </resources>
  <build><item objectid="1"/><item objectid="7"/></build>
</model>"#;
let document = ThreeMfParser::parse_model(model)?;
assert_eq!(document.objects[0].triangles, 1);
assert_eq!(document.items.len(), 2);
assert!(matches!(
    document.issues[..],
    [ThreeMfIssue::DanglingReference { id: 7, .. }]
));
# Ok(())
# }
```

## Through `uast-grammar`

The `mesh` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports `ColladaDocument`, `ColladaError`, `ColladaIssue`,
`ColladaParser`, `GltfDocument`, `GltfError`, `GltfIssue`, `GltfParser`,
`MeshDocument`, `MeshError`, `MeshFormat`, `MeshLimits`, `MeshParser`,
`ThreeMfDocument`, `ThreeMfError`, `ThreeMfIssue`, `ThreeMfParser`,
`X3dDocument`, `X3dError`, `X3dIssue` and `X3dParser` at the crate root
(`uast_grammar::MeshParser`). The table and enum types (`GltfAccessor`,
`ThreeMfObject`, `X3dGeometryKind`, `UpAxis`, `PrimitiveMode`, ...) are not
re-exported; use this crate for them. `MeshNode` comes from `uast-core` and is
re-exported as `uast_grammar::MeshNode`.

## License

MIT. See [LICENSE](LICENSE).
