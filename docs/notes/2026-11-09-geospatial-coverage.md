# Geospatial data: gaps and a plan to cover them

*2026-11-09. Erica asked for the UAST to handle geospatial data. This note
audits what the UAST can say about a map today, decides the shape geospatial
trees take, and orders the work into pull requests in the way the
language-coverage ([2026-11-06](2026-11-06-language-coverage-gaps.md)) and
network-protocol ([2026-11-09](2026-11-09-network-protocol-coverage.md)) plans
did. A parallel thread covers physical models; the two meet at units of
measure, noted below.*

"Geospatial data" is a family of formats that agree on one model and disagree
on everything else. Almost every vector format is a spelling of the OGC Simple
Features geometry model (ISO 19125): a point, a line string, a polygon made of
rings, and their multi- and collection forms, with two to four ordinates per
position, in a coordinate reference system. GeoJSON writes it as JSON, WKT as
text, WKB as bytes, a shapefile as fixed records, KML and GML as XML. Rasters
are the second half: an image plus the facts that pin its pixels to the earth.
So the question this note asks is: **for each common format, can the UAST read
a file into a tree without loss, say what geometry it holds in the shared
model, say what coordinate reference system the numbers are in, and check the
claims the file makes about itself?**

## What the UAST can say about geospatial data today

Almost nothing.

| Question | Today | Why |
|---|---|---|
| Name a geospatial format | **No.** `code:geojson`, `code:wkt`, `code:kml` are all rejected | none is in `GrammarName::LISTED` and none has a dialect |
| Read a GeoJSON file | Only as plain JSON | `uast-json` gives `Object`/`Array`/`Number` nodes; nothing says that an array of arrays is a polygon's rings |
| Read WKT or WKB | **No** | no reader; WKB has no `FileFormat` and no byte-order type to read it with |
| Read a shapefile, GeoPackage, GeoTIFF | **No** | none is a `FileFormat`; TIFF is, but only by signature, and nothing reads its tags |
| Read KML, GML, GPX | **No** | they are XML, and the repository has no XML reader |
| Say what geometry a tree holds | **No** | no geometry type, kind or dimension exists |
| Say what the coordinates mean | **No** | no coordinate reference system type; EPSG codes, OGC URNs and WKT CRS definitions are opaque text |
| Check a geometry | **No** | ring closure, minimum point counts, winding order and bounding boxes are claims nobody verifies |
| Hold a coordinate exactly | Only as text | `AttributeValue` has no floating-point value, and binary formats store IEEE doubles |

The core is ready for much of this. D1 gave every artificial language a
`code:<name>[@<version>]` identity. D6 lets a node open an embedded language,
which is how a KML file's `<coordinates>` text or a GeoPackage's geometry blob
becomes a geometry subtree. The disk family established the claim-and-verdict
pattern a bounding box or a shapefile's record length needs. And the protocol
work brings byte spans for binary trees and a shared `ByteOrder`, which WKB
needs on every geometry, since each one states its own byte order.

## Gaps

### S1. Geospatial formats cannot be named (blocker)

None of the formats is a registered grammar. Versions matter: GeoJSON's 2008
draft allowed any CRS through a `crs` member, and RFC 7946 (2016) removed it
and fixed WGS 84 longitude–latitude; WKT for geometry (ISO 19125) and WKT for
coordinate reference systems (ISO 19162, "WKT2", 2015 and 2019) are different
grammars with one name; GML 2, 3.1 and 3.2 differ in their element names. The
`@<version>` form covers this: `code:geojson@2008`, `code:geojson` (RFC 7946),
`code:wkt-crs@2019`, `code:gml@3.2`.

The binary containers need `FileFormat`s with signatures: a shapefile opens
with the big-endian file code 9994, a FlatGeobuf with `fgb\x03`, PMTiles with
`PMTiles`, a GeoPackage is an SQLite file whose header's application id is
`GPKG`. KML, GPX and GML are XML, and GeoJSON is JSON, so they are found by
extension and by their root element or `type` member rather than by magic.

### S2. No geometry model (blocker)

The Simple Features model is a closed set with defined semantics, so it is
types, not strings:

- `GeometryKind`: the seven of RFC 7946 (`Point`, `LineString`, `Polygon`,
  `MultiPoint`, `MultiLineString`, `MultiPolygon`, `GeometryCollection`) and
  the ISO 19125 / SQL/MM additions WKT and WKB carry (`CircularString`,
  `CompoundCurve`, `CurvePolygon`, `MultiCurve`, `MultiSurface`,
  `PolyhedralSurface`, `Tin`, `Triangle`). Each has its WKB type code, which
  is how binary formats name it.
- `CoordinateDimension`: `XY`, `XYZ`, `XYM`, `XYZM`. A measure (`M`) is not a
  height, so a three-ordinate position is two different things, and a reader
  that guessed would put a distance along a road into the elevation.
- `Position`: two to four ordinates. An ordinate is an IEEE double; it is held
  as its bits in a newtype (`Ordinate`) so that `Position` keeps `Eq` and a
  `NaN` — which WKB uses for an empty point — survives a round trip.
- `Geometry`: a typed value of the model, built from a tree, so a caller can
  ask for a polygon's exterior ring without walking JSON arrays.
- `Envelope`: a bounding box per dimension; GeoJSON's `bbox`, a shapefile's
  header and record boxes, and a GeoPackage header's envelope are all one.

### S3. No coordinate reference system

A coordinate means nothing without its CRS, and the CRS is named five ways:
an EPSG code (`4326`), an OGC URN (`urn:ogc:def:crs:EPSG::4326`), an OGC URL
(`http://www.opengis.net/def/crs/EPSG/0/4326`), an OGC name (`CRS84`), or a
full definition in WKT CRS or a PROJ string. A shapefile's `.prj` holds the
WKT1 form; a GeoTIFF builds one from GeoKeys.

`CrsId` is a type: an authority (`Epsg`, `Ogc`, `Esri`, `Iau`, or an open
`Other`) and a code, parsed from all three reference spellings so that the
three are one value. A small built-in table of the common codes (WGS 84, its
3D form, Web Mercator, ETRS89, NAD83, NAD27, the UTM zones) gives each its
name, whether it is geographic, projected or geocentric, and its **axis
order**. Axis order is the classic geospatial bug: EPSG:4326 is officially
latitude first, CRS84 and GeoJSON are longitude first, and WKT and WKB carry
no axis information at all. The table says which is which, so a reader can
report the order a file's numbers are in rather than assume it.

The full CRS grammar (WKT2, ISO 19162) is a bracketed keyword language, and
it gets its own reader into a tree, as WKT geometry does.

Units are where this meets the physical-models thread: a projected CRS's
linear unit (metre, US survey foot) and a geographic CRS's angular unit
(degree, grad) are units of measure. That thread adds `Unit` and `Dimension`
to `uast-core` with exact conversion factors, so the CRS's unit is a `Unit`,
and the only geospatial addition is the lookup from EPSG's unit-of-measure
codes (9001 metre, 9102 degree, …) to it. There is one unit type, not two.

### S4. Geometry is not a tree

The model needs a node vocabulary so that every format's tree says the same
thing about the same polygon. One **`geo` dialect** carries it:

| Kind | Children | What it is |
|---|---|---|
| `FeatureCollection` | `Feature`* | A set of features: a GeoJSON collection, a shapefile, a GeoPackage table, a KML folder |
| `Feature` | `Geometry`?, `Properties`? | A geometry with attributes and an optional id |
| `Properties` | ⟨any⟩ | The attribute record, in whatever data nodes the format writes it in |
| `Point` … `Triangle` | per kind | One node kind per `GeometryKind`, so the geometry's kind is its type, not an attribute |
| `Ring` | `Position`* | A linear ring of a polygon; `closed`, `orientation` and `orientation_ok` verdicts |
| `Position` | ordinate leaves | One coordinate tuple |
| `Envelope` | ordinate leaves | A bounding box, with a `contains_ok` verdict against the geometry it bounds |
| `Crs` | ⟨any⟩ | A reference to a CRS, or a definition of one |

The geometry kinds **specialize** the core data types (spec 0001 §7.1) when
the format is a data language: a GeoJSON `Polygon`'s `coordinates` array is
still an `Array` to a consumer that knows only JSON, and a geo-aware consumer
sees a polygon. That keeps losslessness for free. Text formats keep spec
0001's token rule — every byte of a WKT string is in exactly one token — and
binary formats are lossless by span, as the protocol plan decided: a node's
span is the bytes it was read from, and an ordinate leaf carries its value as
the shortest decimal that round-trips the double.

Dialect ids are taken when a PR merges, not when it is written, as agreed with
the instruction-set and protocol threads. This note says "the `geo` dialect",
not a number.

### S5. Geometry claims are not checked

A geometry makes claims that a reader can verify and that real files
routinely break: a ring is closed (first position equals last), a ring has at
least four positions and a line string at least two, RFC 7946's exterior rings
are counter-clockwise and holes clockwise, a `bbox` contains what it bounds, a
shapefile record's stated length matches its content, a GeoPackage header's
envelope matches its geometry. Following the disk family, the reader keeps the
claim **and** the verdict, and does not refuse a file for breaking one: a
polygon whose ring is wound the wrong way is still the polygon the file holds.

Validity in the full OGC sense (no self-intersection, holes inside the shell)
is computational geometry rather than reading, and it is out of scope here.

### S6. No binary vector formats

WKB (ISO and OGC), PostGIS's EWKB (an SRID and Z/M flags in the type word),
the GeoPackage geometry header (`GP`, flags, SRID, envelope, then WKB), the
shapefile family (`.shp` records, `.shx` index, `.dbf` attributes, `.prj` CRS,
`.cpg` encoding), and FlatGeobuf. WKB is the common core: it is what a
GeoPackage, a GeoParquet column, a SpatiaLite blob and PostGIS all store, so
it is one reader that every container calls.

The shapefile is also the family's mixed-endian specimen: its file header is
big-endian and its records' contents little-endian, in the same file.

### S7. No XML formats

KML, GPX and GML are the most common geospatial files that are not JSON, and
all three are XML. The repository has no XML reader, and three threads need
one: this one, physical models (FMI, SBML, URDF) and mathematical notation
(MathML). One shared, lossless reader (elements, attributes, text, comments,
CDATA, processing instructions; no DTD processing) is built once by whichever
thread gets there first, and the three formats are dialect mappings over it:
a KML `<Placemark>` is a `Feature`, its `<coordinates>` text is a list of
`Position`s.

CityGML and 3D Tiles describe buildings as solids and meshes. The
physical-models thread adds a mesh dialect for glTF, OBJ and STL, and those
formats' geometry would reuse it rather than extending the `geo` dialect into
volumes; they stay *Named* in this plan.

### S8. No rasters

A GeoTIFF is a TIFF whose tags pin its pixels to the earth: a model tiepoint
and pixel scale, or a full transformation matrix, and a GeoKey directory that
names the CRS. Reading it needs a TIFF reader of its own (the image file
directory, tag types, both byte orders, BigTIFF), which is shared with any
later TIFF work. The pixels themselves are not geometry and stay unread; the
tree holds the georeferencing. A world file (`.tfw`, `.jgw`) states the same
affine transform in six lines of text beside any image, and is read the same
way.

### S9. Spatial indexes and tiles are opaque

Geohash, Open Location Code, MGRS, H3 and S2 cell ids are encodings of a place
as a string or an integer, and each decodes to a cell with a centre and
bounds. They are closed, defined encodings, so they are types. Tiled formats
(Mapbox Vector Tiles, PMTiles, MBTiles) and columnar ones (GeoParquet) are
named in this plan and read to their headers; their payloads are protobuf,
compressed tiles or Parquet pages, each a reader beyond this plan.

## Depth of support

As in the protocol plan, every format gets one of three depths:

- **Full** — every structure read into the tree, the shared geometry model
  built from it, its CRS named, and its claims checked.
- **Header** — the container's own header and its CRS; the payload is named
  but not decoded.
- **Named** — the format has an identity and, where it has one, a signature;
  its contents stay opaque.

## Plan

Each step is one pull request, in this order.

| Step | Scope | Closes |
|---|---|---|
| G0 | This note, and every catalog format named: `code:` grammar names with versions where they differ, and `FileFormat`s with signatures for the binary containers | S1 |
| G1 | The geometry model in `uast-core`: `GeometryKind`, `CoordinateDimension`, `Ordinate`, `Position`, `Envelope`, `Geometry`, and the `geo` dialect node vocabulary | S2, S4 |
| G2 | Coordinate reference systems: `CrsId` and its authorities, parsing every reference spelling, the built-in table with kind, axis order and unit | S3 |
| G3 | A `uast-geo` crate and the GeoJSON reader (RFC 7946 and the 2008 draft) over `uast-json`, with geometry checks | S5 |
| G4 | WKT and EWKT for geometry: a lossless reader, and a writer from `Geometry` | — |
| G5 | WKB, EWKB and the GeoPackage geometry blob, over the shared `ByteOrder` | S6 |
| G6 | The shapefile family: `.shp`, `.shx`, `.dbf`, `.prj`, `.cpg` | S6 |
| G7 | WKT CRS (WKT1 as in `.prj` files, and ISO 19162 WKT2) into a tree, resolved to a `CrsId` where it names one | S3 |
| G8 | KML, GPX and GML (simple-features profile) over the shared XML reader | S7 |
| G9 | TIFF's file directory and GeoTIFF's georeferencing, and world files | S8 |
| G10 | Cell encodings (geohash, Open Location Code, MGRS, H3, S2) as types; headers of FlatGeobuf, PMTiles, MBTiles, GeoParquet, TopoJSON | S9 |

## Catalog

The sample. *Depth* is the target after the plan; the step is where it lands.

### Vector, text

| Format | Version(s) | Depth | Step |
|---|---|---|---|
| GeoJSON | RFC 7946; 2008 draft | Full | G3 |
| WKT, EWKT (geometry) | ISO 19125, SQL/MM | Full | G4 |
| TopoJSON | 1.0 | Header | G10 |
| KML | 2.2 | Full (simple features) | G8 |
| GPX | 1.0, 1.1 | Full | G8 |
| GML | 2, 3.1, 3.2 | Full (simple-features profile) | G8 |
| CityJSON, CityGML, 3D Tiles, CZML, OSM XML | — | Named | G0 |

### Vector, binary

| Format | Version(s) | Depth | Step |
|---|---|---|---|
| WKB | OGC, ISO | Full | G5 |
| EWKB | PostGIS | Full | G5 |
| GeoPackage geometry blob | 1.0–1.4 | Full | G5 |
| GeoPackage file | 1.0–1.4 | Named (an SQLite file; tables are a database reader's work) | G0 |
| Shapefile (`.shp`, `.shx`, `.dbf`, `.prj`, `.cpg`) | ESRI 1998 | Full | G6 |
| FlatGeobuf | 3 | Header | G10 |
| GeoParquet | 1.0, 1.1 | Header | G10 |
| Mapbox Vector Tiles, PMTiles, MBTiles | MVT 2, PMTiles 3 | Header | G10 |
| OSM PBF | — | Named | G0 |

### Coordinate reference systems

| Format | Version(s) | Depth | Step |
|---|---|---|---|
| EPSG code, OGC URN and URL, CRS84 | — | Full | G2 |
| WKT CRS | WKT1 (OGC 01-009, ESRI), WKT2 (ISO 19162:2015, 2019) | Full | G7 |
| PROJ string | — | Named | G0 |

### Raster

| Format | Version(s) | Depth | Step |
|---|---|---|---|
| GeoTIFF, Cloud-Optimized GeoTIFF | 1.0, 1.1 | Full (georeferencing; pixels unread) | G9 |
| World file | — | Full | G9 |

### Cell encodings

| Encoding | Depth | Step |
|---|---|---|
| Geohash | Full | G10 |
| Open Location Code (plus codes) | Full | G10 |
| MGRS | Full | G10 |
| H3, S2 | Full (cell ids, level, parent) | G10 |
