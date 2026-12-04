# UAST Dialect Registry

Assigned dialect ids for node-type identity pairs (dialect id, type id) per
[spec 0001 §7.3](0001-universal-ast-specification.md).

Ids are assigned by this repository, first come first served. To request an
id, open a PR adding a row below with: id, dialect name, spec or grammar
reference, contact, and specialization declarations (which core categories
the dialect's types specialize).

| Id | Dialect | Status | Reference | Specializations |
|---|---|---|---|---|
| 0 | core (spec 0001) | frozen at spec 1.0.0 freeze | [0001](0001-universal-ast-specification.md) | — |
| 1 | rust | reserved (parser exists in-repo) | `crates/uast-rust` | TBD |
| 2 | typescript | reserved (parser exists in-repo) | `crates/uast-typescript` | TBD |
| 3 | javascript | reserved (parser exists in-repo) | `crates/uast-javascript` | TBD |
| 4 | json | implemented in-repo | [`uast_json::JsonParser`](../crates/uast-json/src/lib.rs) | core `Object`/`Array`/`String`/`Number`/`Boolean`/`Null` |
| 5 | python | reserved (body uses core types) | `sllm-parse` | core `Module` and statement types |
| 6 | yaml | reserved (body uses core types) | `sllm-parse` | core data types |
| 7 | tsx | reserved (distinct grammar from TypeScript) | `uast-treesitter` | core types; accepts JSX |

| 8 | java | reserved identity; parser integration pending | Java Language Specification | TBD |
| 9 | ada | reserved identity; parser integration pending | Ada Reference Manual | TBD |
| 10 | chat | grammar defined by the model checkpoints (added tokens) | [`uast-core::MarkupNode`](../crates/uast-core/src/tree/markup_node.rs) | core `Group`, `Token`, `Spoken` |
| 11 | gguf | grammar defined by the model checkpoint container | [`uast_gguf::GgufNode`](../crates/uast-gguf/src/lib.rs) | core `Root`, `Token` |
| 12 | safetensors | grammar defined by the model checkpoint container | [`uast_safetensors::SafetensorsNode`](../crates/uast-safetensors/src/lib.rs) | core `Root`, `Token` |
| 13 | gpt | the GUID partition table | [`uast_disk::GptNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 14 | mbr | the master boot record | [`uast_disk::MbrNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 15 | iso9660 | the filesystem a disc image carries | [`uast_disk::Iso9660Node`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 16 | qcow2 | a disk image that maps a virtual disk onto a file | [`uast_disk::Qcow2Node`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 17 | vhd | a virtual disk stated in a footer at the end of the file | [`uast_disk::VhdNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 18 | vhdx | a virtual disk stated in two headers and a region table | [`uast_disk::VhdxNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 19 | tokenizer | the vocabulary, merges and pipeline a checkpoint ships in `tokenizer.json` | [`uast_tokenizer::TokenizerNode`](../crates/uast-tokenizer/src/lib.rs) | core `Root`, `Token` |
| 20 | vdi | a virtual disk stated after a comment line, with a block map | [`uast_disk::VdiNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 21 | vmdk | a virtual disk described in text and stored in extents | [`uast_disk::VmdkNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 22 | squashfs | a compressed read-only filesystem | [`uast_disk::SquashfsNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 23 | ext4 | the Linux extended filesystem (ext2, ext3, ext4) | [`uast_disk::Ext4Node`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 24 | fat | the FAT12, FAT16 and FAT32 filesystems | [`uast_disk::FatNode`](../crates/uast-disk/src/lib.rs) | core `Root`, `Token` |
| 25 | machine | machine code and assembly language, for every instruction set | [`uast_core::MachineNode`](../crates/uast-core/src/tree/machine_node.rs) | core `Root`; `Program` specializes `Module` |
| 26 | math | a formula's layout, whatever notation wrote it | [`uast_core::MathNode`](../crates/uast-core/src/math/math_node.rs) | core `Root`, `Token`, `Error`, `Hole` |
| 27 | geo | the Simple Features geometry model shared by the geospatial formats | [`uast_core::GeoNode`](../crates/uast-core/src/tree/geo_node.rs) | core `Object`, `Array`, `Number` (in data languages) |
| 28 | wire | captures, packets and protocol data units, shared by every network protocol | [`uast_core::WireNode`](../crates/uast-core/src/tree/wire_node.rs), [`uast_net`](../crates/uast-net/src/lib.rs) | core `Root`, `Token` |
| 29 | xml | XML 1.0 with namespaces: elements, attributes, text, references | [`uast_core::XmlNode`](../crates/uast-core/src/tree/xml_node.rs), read by [`uast_xml::XmlParser`](../crates/uast-xml/src/xml_parser.rs) | core `Root`, `Token` |
| 30 | mesh | polygon meshes and scenes: STL, OBJ, PLY, OFF, glTF 2.0 and 3MF | [`uast_core::MeshNode`](../crates/uast-core/src/tree/mesh_node.rs), read by [`uast_mesh::MeshParser`](../crates/uast-mesh/src/mesh_parser.rs) and [`ThreeMfParser`](../crates/uast-mesh/src/three_mf_parser.rs) | core `Root`, `Token`; `xml` |
| 31 | object | executables, libraries and object files (ELF, PE/COFF, Mach-O, XCOFF) and the archives that collect them | [`uast_core::ObjectNode`](../crates/uast-core/src/tree/object_node.rs), [`uast_object`](../crates/uast-object/src/lib.rs) | core `Root`; a code `Section` opens a `machine` `Program` |
| 32 | model | equation-based models (FMI 2.0 and 3.0 model descriptions, SBML Levels 2 and 3, CellML 1.0, 1.1 and 2.0, Modelica 3.x source) and rigid-body models (URDF, SDFormat, MJCF) | [`uast_core::ModelNode`](../crates/uast-core/src/model/model_node.rs), read by [`uast_model::FmiParser`](../crates/uast-model/src/fmi_parser.rs), [`SbmlParser`](../crates/uast-model/src/sbml_parser.rs), [`CellmlParser`](../crates/uast-model/src/cellml_parser.rs), [`ModelicaParser`](../crates/uast-model/src/modelica_parser.rs), [`UrdfParser`](../crates/uast-model/src/urdf_parser.rs), [`SdformatParser`](../crates/uast-model/src/sdformat_parser.rs) and [`MjcfParser`](../crates/uast-model/src/mjcf_parser.rs) | core `Root`, `Token`, `Module`, `Group`, `Block`, `Decorator`, `Assignment`, `ExpressionStatement`, `Loop`; `xml` |
| 33 | cad | exact CAD and BIM exchange: STEP (ISO 10303-21, as AP203, AP214, AP242 and IFC files are written) and IGES | [`uast_core::CadNode`](../crates/uast-core/src/tree/cad_node.rs), read by [`uast_cad::StepParser`](../crates/uast-cad/src/step_parser.rs) and [`IgesParser`](../crates/uast-cad/src/iges_parser.rs) | core `Root`, `Token` |
| 34 | pickle | Python's object serialization, protocols 0 to 5, read as the object graph its opcodes build | [`uast_core::PickleNode`](../crates/uast-core/src/tree/pickle_node.rs), read by [`uast_pickle::PickleParser`](../crates/uast-pickle/src/pickle_parser.rs) and written by [`PickleWriter`](../crates/uast-pickle/src/pickle_writer.rs) | core `Root` |
| 35 | cfb | Microsoft Compound File Binary structured storage | [`uast_cfb`](../../crates/uast-cfb/src/lib.rs) | core `Root` |

Dialects `13`–`18` and `20`–`24` name a disk rather than a file: the two schemes that say how a
disk is divided, the filesystem a disc image carries, and the image format that
maps a virtual disk onto a file. They share one property no other dialect has —
there is no text anywhere in the artifact — so every node carries an empty span
and every fact is an attribute, and the trees are pure structure.

The six that have readers share a second property worth naming: the format states
a claim about itself and a way to check it. A GUID table carries a checksum over its
header and one over its entry array; a master boot record ends with a signature; an
ISO 9660 image stores every number **twice** and the two copies must agree; a qcow2
image doubles as an allocation table whose entries *are* the claim. The reader keeps
the claim *and* the verdict, because they are two facts.

`16` is the first dialect whose nodes answer a question the others cannot: where a
region of a virtual disk **is**. A cluster is in the file, compressed in it, absent
because it is zeros, or absent because the image this one was built from holds it —
so a `Cluster` names a byte range, or a `level` up a backing chain, or neither.

Two of those states cost the format more than a flag. A cluster that is *unwritten*
has no bytes anywhere in this file, so the node says nothing rather than naming an
empty range. A cluster that is *compressed* names only where its stream **begins**:
the table does not record how long a stream is, so the node carries `stream_offset`
and no `end` — the length is a property of the stream, not of the mapping. The entry
tables are also read against the layouts this reader interprets, not just their
widths: an image whose incompatible features put the payloads in a separate file or
widen the level-2 entries is refused, because following the ordinary tables would
report offsets that are wrong rather than missing.

`17` is the first dialect whose *signature is not at the front of the file*. A VHD
states itself in a 512-byte footer that is the last thing in the image, so a prefix
alone cannot name one: the format needed `FileFormat::of_signature`, which takes both
ends, and a `Signature` type that says which end it lives at. A dynamic image writes a
copy of the footer at the start too, and a fixed one does not — so the *same* format is
findable from a prefix or not depending on which kind it is, which is exactly the fact
that a prefix-only sniffer cannot express.

The footer is also the third claim-and-verdict pair in this family, and it is checked
over the footer's own bytes: the checksum is the complement of their sum with the
checksum field counted as zero. A wrong one is kept with its verdict rather than
refused, because what the footer says is still what the file says.

Where qcow2 addresses *clusters*, VHD addresses **blocks**, and a block has four
states rather than two: in the file with some of its sectors written, in the file with
none of them, absent with nothing behind it, or absent with a parent image behind it.
The last two look identical in the allocation table and mean different things — a
dynamic image's absent block reads as zeros, a differencing image's is its parent's —
so they are different node states. A block names its data range, which begins after
its own bitmap: the bitmap is one bit per 512-byte sector, padded to a whole sector,
and it is what says how much of the block was actually written.

That bitmap is why the reader has two ways in. `read_block` answers one block of the
image's own granularity, with the sectors the bitmap does not mark zeroed — and
refused, rather than zeroed, in a differencing image, where they are the parent's.
`read_bytes` answers any range of the virtual disk, spanning blocks and holes, which
is the only sensible way to read a **fixed** image: it has no block table at all, so
it has no blocks, and its payload is the run in front of the footer. Modelling that
run as "one block" would make reading block zero an allocation the size of the disk.
The footer's declared size and the file's length are also one fact written twice, so a
fixed image keeps the claim and its verdict rather than silently using the shorter.

`18` is the first dialect whose truth is written **twice on purpose and differently**. Every
disk format here has a redundant copy of something; VHDX is the first whose two copies are
*generations*: two headers, each with a sequence number, and the larger number is the current
one — so "which copy describes the image" is a fact to report rather than a position to assume.
Both are nodes, one of them carries `current`, and a copy that fails its checksum is still
reported while never being the one believed. The payload is the same idea one level down: the
header's `data_write_guid` is reissued whenever the payload changes, so two generations of a
file written between them disagree there — which is why "the copies agree" is defined over what
names the file and its log, not over every field.

The copies are also why damage is survivable. A header whose signature is gone is not a header,
so it is reported as *absent* rather than parsed anyway, and the other copy describes the image;
the tree then carries one header node and says the copies do not agree. The region table is the
one place the two copies must both fail before the file is refused, because a region map is what
says where everything else is: following a damaged one would put every block in the wrong place.

The checksum is the family's second polynomial. `crc32` is the ISO-HDLC one every archive tool
calls CRC-32 and the GUID table uses; VHDX uses **CRC-32C**, Castagnoli's, which is a different
polynomial over the same bytes — the same nine bytes give `0xCBF43926` and `0xE3069283`. Both
are written out in `disk_crc32` with their published check values, because a reader that used
the wrong loop would report every header of a sound file as corrupt.

And the block states are six, not three: absent, undefined, zero, unmapped, fully present and
partially present. Four of them name no bytes in the file and all four read as zeros, which is
why they collapse into zeros when a range is read — but the *tree* keeps them apart, because a
block the format says is undefined is a different fact from one it says is zero.

Two things this reader deliberately refuses rather than approximates. A **differencing** image
keeps a sector-bitmap entry beside each chunk of table entries and reads the blocks it has not
written from its parent: walking its table as if it were plain would silently shift every block
index past the first chunk boundary, and its absent blocks would come back as zeros rather than
as the parent's bytes. And a header that **names a log** says the file was being written when it
stopped, so the tables below it are the state before the interrupted write — replaying is not
implemented, so the image is refused instead of described by tables that do not say what the
disk holds.

`20` is VirtualBox's VDI, and the first format that opens with **text**: a line naming the tool
that wrote the image, kept as the image's `creator`, with the signature after it at byte 64. That
is why `FileFormat::of_magic` is documented as finding a signature *in* a prefix rather than at
its start. Its map is the one place in the family where the file stores blocks in the order they
were first written: an entry is a slot number in the data area, so the map is what puts the
blocks back in disk order. It has two absences, never written and **discarded**, and they are
different facts in a differencing image — a discarded block is zeros, an unwritten one is its
parent's. There is no checksum; the redundant fact is the header's count of allocated blocks,
kept with its verdict as `allocated_ok`. Per-block metadata (`block_extra`) would move every
address and is refused rather than ignored.

`21` is VMware's VMDK, the first member of the disk family whose facts are partly **text**: a
descriptor of `key=value` lines and extent lines says what the disk is and which files hold it.
It is read into typed fields rather than given a text dialect, because its lines are facts about
the structure, not text the tree should index — so the descriptor is a node with attributes, one
`Extent` child per line, and the open `ddb.*` keys as attributes under their own names. A sparse
extent maps the disk in grains through a directory of grain tables; a disk has millions of
grains, so a `GrainTable` lists only the grains that are stored, compressed or explicitly zero,
and *counts* the unwritten ones. The format repeats two facts and both are kept with their
verdict: the redundant grain tables (`redundant_ok`), and the capacity the header states beside
the extent line its embedded descriptor states (`capacity_ok`). A compressed grain names where
its stream begins and ends, from the marker in front of it; reading one is refused, because
this crate does not inflate. A descriptor names its extent files and a parent by name, so one
file is read at a time and following those names is the caller's step.

`22` is squashfs, the first **filesystem** in the family and the first format whose structure
is compressed: only the superblock is plain, and the inode, directory, fragment and id tables
are runs of metadata blocks that are each compressed on their own. The reader decodes deflate
(`mksquashfs`'s default) through one small dependency, `miniz_oxide`, and reads any table stored
uncompressed whatever the compressor. An image whose tables are compressed with something else
still reads to its superblock and says `decoded = false`, rather than failing or reporting an
empty filesystem. The tree is the inodes: a directory's `Entry` children name the inodes it
holds, and a file's `Block` children say where each data block is and whether it is compressed
or sparse, with a small file's tail in a `Fragment`. Data blocks are located, not decompressed.
The block size is stated twice, as a number and as its logarithm, and the two must agree.

`23` is ext4, and the first format where reading one file means **following a tree**: an inode
roots an extent tree whose interior entries name blocks holding the next level and whose leaves
map runs of the file onto the volume. The shape is the file's layout, so it is in the tree as
`ExtentIndex` and `Extent` nodes rather than flattened. ext2 and ext3 volumes are the same
structure with a block map instead of extents; the map's runs are read into the same `Extent`
type, and the inode's `layout` says which of the five ways (extents, blocks, inline, fast
symlink, none) its data is mapped. Only the inodes a walk from the root reaches are read, so the
tree is the namespace, and each inode is read once whatever names it. With `metadata_csum` the
claim-and-verdict pair is kept at four levels — superblock, group descriptor, inode and extent
block — each a CRC-32C chained from a seed the UUID gives. An **incompat** feature this reader
does not interpret changes the layout by definition, so a volume that sets one is refused.

`24` is FAT, where a file's data is a **chain** rather than a tree: each cluster's entry in the
allocation table names the next. A chain is kept as `Run` nodes, one per stretch of consecutive
clusters, so a file in three fragments is three runs, with a `chain_ok` verdict on whether the
chain ends at an end mark — without a loop, a free or bad cluster, or a cluster past the volume
— after as many clusters as the entry's length needs. The width (12, 16 or 32 bits) follows from
the cluster count as the format defines, and the boot sector's type string is kept as a claim
beside it (`fs_type_ok`); the copies of the table are compared (`fats_agree`). An entry keeps
both its 8.3 name and its long name, since the long name is a separate run of entries that
carries a checksum of the short one, and `long_name_ok` says whether it still matches. Entries
nest as the directories do.


`26` is the first dialect that is **shared by notations**. A formula written in LaTeX,
AsciiMath, plain Unicode, UnicodeMath or MathML has one layout — a fraction is a
`Fraction` whichever spelling made it — so the root's `language` names the notation
(`code:latex`, `code:asciimath`, `code:unicodemath`, `code:mathml`) and the body is a
`math` `Formula`. The kinds follow Presentation MathML: `Formula` `0x01`, `Row` `0x02`,
`Identifier` `0x03`, `Number` `0x04`, `Operator` `0x05`, `Text` `0x06`, `Space` `0x07`,
`Fraction` `0x08`, `Radical` `0x09`, `Script` `0x0A`, `UnderOver` `0x0B`, `Prescript`
`0x0C`, `Fenced` `0x0D`, `Table` `0x0E`, `TableRow` `0x0F`, `TableCell` `0x10` and
`Styled` `0x11`. The syntax that builds a node is `Token` children of it, so the tree
is lossless, and a leaf's `value` is the symbol meant rather than its spelling:
`\alpha`, `α` and `&alpha;` are all `α`, and a mathematical alphanumeric such as `ℝ`
is its base letter `R` with `variant` `double-struck`. It is the first dialect whose
production rules `Tree::check` enforces: leaves stay leaves, a `Fraction` has two
operands, a `Fenced` is two fences around a `Row`, and a `Table` holds only rows.
What a formula *means* is not in the spine; it is `uast_math::MathExpression`.
`29` is XML, the syntax under MathML, SVG, and the XML model and map formats (FMI,
SBML, CellML, URDF, KML, GML). It is the first text dialect in the registry that is
lossless *by token*: every byte of a document is in exactly one token, so the tokens
in order are the document, and every tag, attribute, text run, reference, comment,
CDATA section and processing instruction is a node with its span. Names stay in the
source and are read through spans; the two facts the text does not state directly
are attributes — the `namespace` a prefix resolves to, and the decoded `value` of
text whose source differs from it (references, line ends, attribute-value
normalization). A reference to an entity no internal subset declares (a MathML or
HTML entity, say) stays undecoded and its text says `complete = false`, so a reader
that knows the entity set can finish the job. `xml` moved from the listed grammars to
this table when it gained the id.

`30` is one vocabulary for the polygon-mesh formats, which differ in syntax and
agree in shape: `Vertex`, `Face`, `Normal`, `TextureCoordinate` and `Group`, with
`Header`, `Element`, `Property` and `Data` for the formats that declare their layout
(PLY) and `Statement` for lines that are not geometry (OBJ's `mtllib`). Which
format a tree came from is its `language` (`code:stl`, `code:ply`), not a dialect of
its own. Text is lossless by token; binary STL and PLY are lossless by byte span, as
the disk dialects are, with each number's token carrying the `value` its bytes
decode to and the `Mesh` stating its `byte_order`. A binary STL is told from text by
its length, which must be 84 bytes plus 50 per declared facet, because binary headers
often open with `solid` too. None of these formats states a unit, so a `Mesh` read
from one carries no `unit` attribute rather than an assumed millimetre.

glTF 2.0 adds `Asset`, `Scene`, `SceneNode`, `Primitive`, `Accessor`, `BufferView`
and `Buffer` (`0x0D`, `0x0F-0x14`), each carrying its `index`, and `Chunk` (`0x0E`)
for a GLB file's chunks. A `.gltf` document is the JSON tree of dialect `4` with
those objects re-typed, so its spans are the JSON's; only the positions glTF defines
are re-typed, and an `extras` object stays data. A GLB file is lossless by byte span:
its 12-byte `Header`, each chunk's length and type, and the binary chunk's data are
tokens, and the JSON chunk is the JSON tree at its offsets in the file. The facts
glTF states twice are verdicts on the node that states them: an `Accessor`'s
`bounds_ok` (its last element, at its stride, ends inside its buffer view), a
`BufferView`'s `bounds_ok`, a `Buffer`'s `length_ok` against the bytes a binary chunk
or `data:` URI holds, and a GLB `Asset`'s `length_ok` against the file.

A 3MF package is a zip archive; its `_rels/.rels` names the 3D model part, which is
inflated and read as XML, and the tree is that part's XML tree, lossless over the
part's bytes, with 3MF Core's elements re-typed: the `model` is a `Mesh` carrying its
`unit` as UCUM (millimetres when unstated), an `object` a `Group` carrying `id` and
`object_type`, a `vertex` a `Vertex`, a `triangle` a `Face` carrying `indices_ok`
(three distinct vertices of its mesh), the `build` a `Scene`, and a build `item` or a
`component` a `SceneNode` carrying `reference_ok`. A component may place only an
object defined before it. Elements of extension namespaces stay XML. The root names
`code:3mf`.

A COLLADA 1.4 or 1.5 document is read as XML, and the tree is its XML tree with the
elements COLLADA defines for geometry and scenes re-typed: the `COLLADA` root is an
`Asset`, its `asset` a `Header` carrying `meter`, `up_axis` and, when the length is a
UCUM unit, `unit`; a `geometry` is a `Group` carrying `id`, its `mesh` a `Mesh`, a
`source` an `Accessor` carrying `count_ok` (its array holds the values its `count`
says, and its accessor reads no further), and a `triangles`, `polylist`, `lines` or
other primitive a `Primitive` carrying its `kind`, `count_ok` (its `<p>` and `vcount`
hold the indices its `count` implies, at the stride its inputs' offsets make) and
`indices_ok` (each index lies inside the source its input reads, through `vertices`);
a `visual_scene` is a `Scene` and a `node` a `SceneNode`. Every `#id` in a `url`,
`source` or `target` must name an element of the document, and ids must be unique.
The root names `code:collada`.

An X3D scene in its XML encoding is read the same way. The `X3D` root is an `Asset`,
its `head` a `Header` and its `Scene` a `Scene`; a grouping node (`Transform`, `Group`,
`Switch`, `LOD`, `Collision`, `Billboard`, `Anchor` and the CAD, geospatial and H-Anim
groups) is a `SceneNode`, a `Shape` a `Group`, a geometry node a `Primitive`, a
`Coordinate` an `Accessor`, and `Normal` and `TextureCoordinate` the kinds of those
names. An indexed geometry node's `Primitive` carries `indices_ok`: its coordinate
indices lie inside its `Coordinate`, reached directly or through `USE`. For a face or
line set, its colour, normal and texture-coordinate indices also lie inside the node
they index and are at least as long as their per-vertex or per-face binding needs,
with a per-vertex list's `-1`s where `coordIndex` has them. A field a prototype
supplies through `IS` is not counted and gets no verdict. A `USE`
must name a node of the same type that a `DEF` before it defines in the same scope,
and so must a `ROUTE`'s two ends, which may name any node of the scope or one an `IMPORT` brings in. A prototype's
body is a scope of its own. The root names `code:x3d`.

`32` is one vocabulary for equation-based models, which differ in syntax and agree in
shape: a `Model` of `Component`s, typed `Variable`s with a causality, a variability
and a unit, `UnitDefinition`s and `TypeDefinition`s, `Equation`s, `Reaction`s with
their `Participant`s, `Connection`s, `Port`s, `Event`s and declared `Dependency`s.
`Causality`, `Variability` and `Initial` are closed types whose names are FMI's. A
model read from XML keeps its XML: each kind re-types the element that states it, so
its tags, attributes and text stay as `xml` children and the tree is as lossless as
the XML tree. An FMI `Variable` carries its effective `causality`, `variability`,
`initial`, `type`, `value_reference` and `unit`, with FMI's defaults applied; a
`UnitDefinition` carries the `dimension` its `BaseUnit` gives and, when its name is
UCUM, `dimension_ok`; a model-structure `Dependency` carries `reference_ok`.
An SBML or CellML `Equation` carries its `kind` (a rule, rate law, trigger, CellML
equation and so on) and `names_ok`, whether every `ci` in its MathML names something
in scope, a `bvar` binding its name only inside the element it belongs to. Its MathML
is Content MathML and stays `xml` as written; the reader reports its span and reads its
meaning with the `math` dialect's `ContentMathmlReader`, which takes the pragmatic markup
SBML and CellML write as MathML 3 §4.6 rewrites it into Strict form. A `Reaction`'s `Participant`s carry
their `role` and `stoichiometry`; a CellML `Connection` carries the two names it joins;
every reference carries `reference_ok`.

Modelica is read from its source text, so its tree holds the tokens themselves, and
the root names `code:modelica`. A class is a `Model` carrying its `name` and
`restriction` (`model`, `block`, `function`, `operator record` and so on), and
`partial` where it is; a `connector` is a `Port`, a `type` a `TypeDefinition`, and a
`package` a core `Module`. A component clause is a core `Group` (`clause` =
`component`, with its `type`) holding one node per declaration: a `Variable` when its
type is `Real`, `Integer`, `Boolean`, `String` or a type the file defines, otherwise a
`Component`. Each carries its `name` and, where stated, `causality`, `variability`
(FMI's names: `parameter` is `fixed`), `flow` (`flow` or `stream`), `unit` and, when
the unit reads as UCUM, `ucum`. `extends`, `import` and `within` clauses are `Group`s;
`public`, `protected`, `external` and equation and algorithm sections are `Block`s
carrying their `section`. An equation is an `Equation`, with `form` = `if` or `for` when
it holds others; a `when` clause is an `Event`; `connect(a, b)` is a `Connection`
carrying `from` and `to`. Algorithm statements are core `Assignment`s,
`ExpressionStatement`s, `Loop`s and, for `if`, `Group`s. Annotations are `Decorator`s.
Expressions stay tokens.

URDF, SDFormat and MJCF share the rigid-body kinds `Body`, `Joint`, `Inertia`,
`Geometry` and `Frame`. A `Joint` carries its `kind`, a `JointKind` name (`fixed`,
`revolute`, `continuous`, `prismatic`, `planar`, `floating`, `ball`, `screw`,
`universal`, `revolute2`, `gearbox`), with the `parent` and `child` bodies it joins and
`reference_ok`. An `Inertia` carries the `mass` in kilograms. A `Geometry` carries its
`kind`, a `ShapeKind` name, and its `role` (`visual`, `collision`, or `both` for an MJCF
`geom`). URDF `origin`s, SDFormat `pose`s and `frame`s, and MJCF `site`s and `frame`s are
`Frame`s. The roots name `code:urdf`, `code:sdformat@1.9` (the document's version) and
`code:mjcf`.

`33` is exact CAD exchange, whose files are graphs rather than trees. A STEP file
(ISO 10303-21, which IFC files also are) is an `Exchange` of `Section`s (`HEADER`,
`DATA`, `ANCHOR`, `REFERENCE`, `SIGNATURE`, as `keyword`) holding numbered `Instance`s,
`#12 = CARTESIAN_POINT('',(0.,0.,1.));`. An `Instance` carries its `instance` number, and
its `entity` when it is simple; it holds a `Record` (an entity name and its parameters,
carrying `entity`) or, when complex, one `Record` per part. Nested lists are `List`s and
typed values, `IFCLABEL('Wall')`, are `Typed` nodes carrying `type`. A reference token
`#12` carries the `instance` it names and a `target` that is that `Instance` node, even
when the instance comes later in the file, so the reference graph is in the tree; one
that names nothing is an issue. A string token whose escapes (`\X2\…\X0\` and the rest)
decode to other text carries that text as `value`. The schema in `FILE_SCHEMA` is the
version: `code:step@ap214`, `code:step@ifc4`. Geometry is read as entities and their
parameters, not evaluated. An IGES file is read by its fixed 80-column lines: each is a
`Line` carrying its `sequence`, in a `Section` whose `keyword` is its column-73 letter;
two directory lines are an `Entry` carrying `entity_type`, `form` and `pointer_ok`, and
the global section's parameters (delimiters, names, unit, version) are read beside the
tree. The root names `code:iges@5.3`, the version the global section states.

`34` is pickle, Python's object serialization. A pickle is a program for a stack
machine, and what it means is the object graph its opcodes build, so the tree is that
graph and not the opcodes. The root names `code:pickle` and holds one `Pickle`, which
carries the `protocol` its `PROTO` opcode names, over the value. Plain values are
`None`, `Bool`, `Int` (`value`, or `digits` past 64 bits), `Float` (`bits`), `Str`
(`value`), `Bytes` and `ByteArray` (`latin1`, the bytes as the code points U+0000 to
U+00FF). Containers hold their elements as children: `Tuple`, `List`, `Set`,
`FrozenSet`, and `Dict` of `Entry` key and value pairs. A class or function is a
`Global` carrying `module` and `name`. An object is the node that makes it — a `Call`
(`REDUCE`: callable and argument tuple), a `New` (`NEWOBJ`, `NEWOBJ_EX`: class, argument
tuple and optional `Keywords`) or an `Instance` (`INST`, `OBJ`) — followed by its fills,
in the order the pickle applies them: `Extend` (items appended), `Update` (entries set),
`Build` (the state) and `Effect` (a call for its effect that takes the object, as a
reduce's state setter is). A `List`, `Dict`, `Extend` or `Update` whose items were added otherwise than CPython
adds them (one at a time in protocol 0, a thousand at a time from 1 on) carries
`batches`: the opcodes that added them, in order and separated by spaces — `1` for
`APPEND` or `SETITEM`, `[n]` for `APPENDS` or `SETITEMS` of n, `(n)` first for a `LIST`
or `DICT` made with n — since what a later item's hooks see of the container depends on
them, and the writer spells them again. The second use of a shared or recursive object is a `Ref`
whose `target` is the node that defines it; a definition comes before its references in
pre-order, except that a reference may name an ancestor still being made (a tuple that
holds a list that holds the tuple). The memo, the marks and the framing are how the
opcodes say this, not what they say, so they are not in the tree: `uast_pickle`
reads them and writes them again as CPython does. Plain values are not shared, as
CPython never memoizes them. A persistent id is a `Persistent` over its value, a
registered extension an `Extension` carrying `code`, and an out-of-band buffer a
`Buffer` carrying `index` and `readonly`. A pickle is binary, so every node's span is
empty and every fact is an attribute.

Dialect `12` names the other container the checkpoints are written in: a 64-bit
header length, a JSON header of tensor descriptors, and a payload the descriptors
address. Its type ids `0x01-0x04` are the four parts of that container, read by
`uast-safetensors`.

Both container dialects answer a question a checkpoint raises and one file cannot: a
release too large for one file is written as numbered shards, so one file is a *slice*
of a checkpoint. Each has a `Set` node (type id `0x05`) over one body per file, which
is why no node needs a reference to the shard it lives in — containment says it. The
two differ in where the map comes from: a GGUF shard states its own number in its
metadata, while a safetensors release states the join *outside* itself, in
`model.safetensors.index.json`, so the reader checks the two statements against each
other and reports a name the index does not cover rather than assuming the index is
complete.

Both container dialects leave their root's `language` attribute out. A container
is not text and has no language to name: the attribute is a language tag whose
default is already `und`, so writing anything there either fails to parse
(`safetensors` is eleven characters in one subtag) or claims a language the file
does not have (`gguf`). The dialect is the body node's `(dialect, type)` pair,
which is what a dialect id is for, and `LanguageBearing::grammar` for a tree falls
back to that pair when the root names no language — so `tree.dialect()` answers
`gguf` for a checkpoint and `safetensors` for a sharded one.

Dialect `4` is implemented by `uast-json`: the body uses the core data types, and
every leaf carries the byte span of the text it came from, so a string's value is
read from the source rather than copied into an attribute.

Dialect `11` names the container the checkpoints are written in: a header, a table
of metadata key-value pairs and a table of tensor descriptors, read by
`uast-gguf`. Its type ids `0x01-0x04` are the four parts of that container, and
`0x05` is the `Set` that holds one `Model` per file when a checkpoint is written
as a sequence of them — so a sharded checkpoint is one tree, and a tensor's shard
is the model node it sits under rather than a reference to it.

Dialect `10` is the one id in this table whose grammar is not a programming or
data language: it is the chat markup that DeepSeek-V4.1 writes with `<｜…｜>`
delimiters and Qwen3 writes with `<|…|>`, recorded because UAST is the
interchange format for tree-native language models and a conversation is one of
the trees they produce. Its type ids `0x01–0x0C` are the block classes observed
in those tokenizers; the spelling of a delimiter is not part of the identity, so
both checkpoints parse into the same kinds.

Identity does not imply parser support. The human language tag `ada`
(Adangme) remains a `LanguageTag`; `SourceLanguage::ADA` names the programming
grammar. The wire identity is `code:ada` for the grammar and `natural:ada`
for Adangme (spec 0001 §4.3). The `natural:` escape exists only for the eleven
frozen legacy bare names; other human tags keep their BCP 47 spelling.

`28` is the dialect shared by the most languages. `machine` (25) is shared by every
instruction set, and `wire` is the shape a hundred-odd network protocols have in common — a
header of fields, a list of options, a payload that is the next protocol's unit, or a
text message's start line, header fields and body — and which protocol a node is in
is its `language` attribute (`code:tcp`, `code:http@1.1`), not its dialect. A
protocol therefore costs a name in the list below, never an id.

Its spans are the second departure from the disk family. A disk structure is large
and nobody asks where its fields are, so those dialects carry empty spans; a packet
is small and *where* a field is is the first question, so every wire node's span is
the bytes it was read from, and a field narrower than a byte adds `bit_offset` and
`bits`. A binary unit is lossless by span: every byte of the message is in a field,
an option, a payload or a trailer, which `uast_net::uncovered` checks. A payload no
reader decodes stays a `Payload` that says why (`unknown`, `undecoded`, `encrypted`,
`malformed`, `truncated`, `data`, `fragment`), and names its protocol when that is known.

`object` (31) follows `wire`'s pattern for file formats. ELF, PE/COFF, Mach-O,
XCOFF and `ar` hold the same things in different layouts (a header naming the
processor, sections placed at addresses, segments, symbols, relocations), so they
share one vocabulary. Which format an `Image` is in is its `language` attribute
(`code:elf`, `code:pe`, `code:coff`, `code:mach-o`, `code:xcoff`, `code:ar`),
and those names are on the list below. A section of code nests a `machine`
`Program` (language `code:machine`) holding its decoded instructions, labelled
with the symbol table. Nodes span the file bytes they were read from where those
form one range: the header, a section's contents, an archive member. Segments,
symbols and relocations have no range of their own, so they carry empty spans.

## Languages without a dialect id

Most artificial languages need no node vocabulary of their own: a tree-sitter
grammar, for example, lands in the spine as core types and `Group` nodes whose
`role` is the grammar's node kind. Those languages still need a name, so the
registry also keeps a list of grammar names with no id —
[`GrammarName::LISTED`](../../crates/uast-core/src/language/grammar_name.rs) —
written `code:<name>` like any other. Adding a language to that list is a data
change. A language moves from the list to the table above only when it gains a
typed vocabulary, and a name lives in exactly one of the two places.

Network protocols are on that list too: `code:tcp`, `code:http@2`,
`code:ssl@3.0`, current and obsolete alike. They share one node vocabulary
rather than spending an id each, and each protocol's layer, wire encoding,
byte-order rule, status and defining standard are in the
[`Protocol`](../../crates/uast-core/src/language/protocol/protocol.rs) catalog,
keyed by the name. A protocol whose grammar fixes its byte order states it
there once; only a protocol whose messages declare their own order (pcap,
DCE/RPC, X11) carries a `byte_order` attribute in its trees, and a unit of a
fixed-order protocol nested where another order is in force (a big-endian IP
packet in a little-endian capture) states its own, so the inherited answer is
never an order its fields were not read in. A frame whose link type fixes an order the capture's does not
(`LINKTYPE_LOOP`, OpenBSD's always big-endian loopback) states it on the
frame's unit for the same reason, and the record header beside it keeps the
capture's.

## Rules

1. Ids `1–65535` are assignable; `0` is permanently core. Ids are assigned
   in order, so the assigned ids are always a prefix of the space.
2. A dialect owns its type-id space (`0–255`) privately; pairs are unique
   across the registry.
3. Ids are never reused. Retired dialects are marked retired and their ids
   stay reserved.

`25` is one vocabulary for two forms of one language. A disassembler reading
bytes and an assembly reader reading text build the same shape — `Program`,
`Section`, `Label`, `Instruction`, `Mnemonic`, `Operand` and the operand kinds
— so the two trees of one program can be compared node for node. The
instruction set is not a dialect: it is the `isa` attribute, naming a row of
`uast_core::InstructionSet`, of the `Program` or `Section` it governs, because
one vocabulary serves every instruction set and a single object file can hold
code for several (Arm and Thumb, a host and its GPU kernels). In a machine-code
tree an `Instruction` spans its encoding bytes and its parts carry attributes,
since an operand's bits are rarely a byte range of their own; in an assembly
tree every node spans its text. The byte order is stated with `byte_order`
(spec 0001 §4.4) only for an instruction set that has more than one
(`InstructionSet::stated_byte_order`). The processor the code is for is the
`processor` attribute where a file or a reader says: a row of `uast_core::Processor`
(an x86-64 level, an Arm profile, a model, a GPU generation) or a RISC-V ISA string
(`uast_core::RiscvIsaString`). A reader on a processor keeps an instruction the
processor lacks as `Data`, its `needs` naming the missing features as LLVM does
(`avx512f`, `sve`).

Dialect `27` is not one format's grammar but the **model** several formats spell: GeoJSON,
WKT, WKB, a shapefile, KML and GML all write the OGC Simple Features geometry, so each reader
builds the same `geo` nodes and a polygon is the same subtree whichever file it came from. A
geometry's kind is its node type, and the type id is `0x10` plus the kind's WKB code (`0x11`
`Point` through `0x21` `Triangle`), so the binary numbering and the tree numbering agree; the
abstract WKB codes 13 and 14 name no type. Around the geometries are `FeatureCollection`,
`Feature` and `Properties`; below them `Ring` and `Position`, whose children are the ordinates;
beside them `Envelope` and `Crs`. In a data language the kinds specialize the core data types —
a GeoJSON feature is an `Object`, a polygon's coordinates an `Array` — so a consumer that knows
only JSON reads the same tree. The format a subtree was read from is its `language`
(`code:geojson`, `code:wkt`), not a dialect of its own.
