# uast-geo

Geospatial formats read into the shared Simple Features geometry model and
the `geo` dialect of [uast-core](https://crates.io/crates/uast-core). Each
reader builds two things from one file: a tree whose geometry nodes are
`GeoNode` kinds (`Feature`, `Geometry(kind)`, `Ring`, `Position`, `Envelope`,
`Crs`, ...), and the typed values those nodes hold (`uast_core::Geometry`,
`CrsId`, `Envelope`). The claims a file makes about itself are checked and
the verdict is kept beside the claim: a ring wound the wrong way is still
read, carries `orientation_ok = false`, and is listed as an issue.

Text formats are lossless by token: every byte is in exactly one token, so
the text is the concatenation of the tree's leaves. Binary formats are
lossless by byte span: every node spans the bytes it was read from, and a
number leaf over an 8-byte double carries the shortest decimal that reads
back as the same double. JSON-based formats are read by
[uast-json](https://crates.io/crates/uast-json) and XML-based ones by
[uast-xml](https://crates.io/crates/uast-xml) first, and their geometry is
then re-typed in place, so a consumer that knows only JSON or XML still sees
the nodes it expects.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model. The
reasoning behind the design is in
[docs/notes/2026-11-09-geospatial-coverage.md](https://github.com/rexlunae/uast/blob/main/docs/notes/2026-11-09-geospatial-coverage.md).

## The shared model

These types live in `uast-core`, so every reader here, and any other crate,
speaks the same model:

- `Geometry`: the fifteen kinds of ISO 19125 and SQL/MM, from `Point` to
  `CurvePolygon`, `PolyhedralSurface`, `Tin` and `Triangle`.
- `Position` over `Ordinate`s (an IEEE double held as its bits, so a NaN
  survives and `Eq` holds), with `CoordinateDimension` `XY`, `XYZ`, `XYM` or
  `XYZM`; a measure is never mistaken for a height.
- `Envelope`, a bounding box per dimension.
- `CrsId`, an authority and a code, parsed from an EPSG code, an OGC URN or
  URL, or `CRS84`, with a built-in register of common systems giving each one's
  kind and axis order.
- `GeometryIssue`: an unclosed ring, too few positions, broken arcs, mixed
  dimensions, a ring wound against the format's rule, and the other
  structural rules a reader can check without computational geometry. Each
  issue carries a path from the geometry down to the offending part.
- Cell references: `Geohash`, `PlusCode`, `Mgrs` over `Utm`, `H3Index` and
  `S2CellId`. These are types in `uast-core`, not readers in this crate.

## Formats

### Vector text

- **GeoJSON** (`GeoJsonParser`): RFC 7946, and the 2008 specification when a
  document has a `crs` member. Only the positions GeoJSON defines are
  interpreted, so a `properties` object holding `"type": "Point"` stays data.
  Rings carry `closed` and `orientation`, and under RFC 7946 `orientation_ok`
  against the right-hand rule (the 2008 draft states none). A `bbox` is an
  `Envelope` with `contains_ok`.
- **WKT and EWKT** (`WktParser`, `WktWriter`): every kind of the model with
  `Z`, `M` and `ZM`, `EMPTY`, both spellings of a multipoint, and PostGIS's
  `SRID=n;` prefix and glued tags (`POINTM`). The writer emits ISO WKT with
  each ordinate as the shortest decimal that reads back the same, and refuses
  what WKT cannot spell (a NaN or infinite ordinate, mixed dimensions in one
  line).
- **TopoJSON** (`TopoJsonParser`): the JSON tree labelled `code:topojson`,
  arcs decoded to positions (quantized deltas summed and transformed), and
  every object's arc references checked (`arcs_ok`).

### Vector binary

- **WKB, EWKB and GeoPackage blobs** (`WkbParser`, `WkbWriter`): OGC and ISO
  WKB, PostGIS EWKB (SRID and Z/M flags), and the GeoPackage 1.0 to 1.4
  geometry header with its envelope checked (`contains_ok`). Each geometry
  states its own byte order, so a collection may mix them. A positive EWKB
  SRID is read as an EPSG code. The writer emits ISO WKB in either byte
  order.
- **Shapefiles** (`ShpParser`, `DbfParser`): the `.shp` main file (every
  shape type, `MultiPatch` included), its `.shx` index checked against it
  (`Shx::check`), and the `.dbf` dBASE III attribute table decoded in the
  encoding a `.cpg` names (`DbfEncoding::of_cpg`: UTF-8, Windows-1252,
  Latin-1) or the header's language driver implies. The header's file length,
  each box, each record's number, type and length, and the format's ring rule
  (exteriors clockwise, holes counter-clockwise) are checked. The `.prj` is
  WKT CRS, read by `WktCrsParser`.

### XML

KML, GPX and GML are read by `KmlParser`, `GpxParser` and `GmlParser` into a
`GeoXml`. The XML tree is kept, and the elements that carry geometry are
re-typed in place, keeping their XML attributes and gaining `element`, their
qualified name.

- **KML 2.2**: `Placemark` is a `Feature`, `Folder` and `Document` a
  `FeatureCollection`, and `Point`, `LineString`, `LinearRing`, `Polygon` and
  `MultiGeometry` are geometries in CRS84. Other namespaces (`gx:Track`) stay
  XML.
- **GPX 1.0 and 1.1**: a waypoint is a `Point`, a route a `LineString`, a
  track a `MultiLineString` of its segments; each point carries `range_ok`
  for its latitude and longitude.
- **GML 2, 3.1 and 3.2**, simple-features profile, found wherever it is
  embedded (a WFS response, a CityGML model). `pos`, `posList` (grouped by
  `srsDimension`) and GML 2 `coordinates` are read in the order written, which
  is the CRS's own axis order; a geometry's `srsName` becomes its `crs`.

### Coordinate reference systems

- **WKT CRS** (`WktCrsParser`): WKT 1 (OGC 01-009), the ESRI flavour found in
  `.prj` files, and WKT 2 (ISO 19162). The tree is lossless; from it come the
  kind, name, `CrsId`, axis order (stated, or WKT 1's default), datum,
  ellipsoid and projection. The kind and a stated axis order are checked
  against the register (`kind_ok`, `axis_order_ok`) when it knows the code.

### Rasters

- **TIFF and BigTIFF** (`TiffParser`): the header and every image file
  directory in either byte order, with each entry's values where they lie. The
  pixels are not read.
- **GeoTIFF** (`GeoTiffParser`): the first image's key directory with each
  key resolved, the model type (checked against the CRS's kind as `kind_ok`),
  raster type, EPSG CRS, citation, pixel scale, tie points and transformation,
  and the world file those imply (`GeoTiff::world_file`).
- **World files** (`WorldFileParser`): the six coefficients of a `.tfw`,
  `.jgw` or `.pgw`, lossless, with `WorldFile::pixel_to_world` and
  `WorldFile::to_text`.

### Headers of tiled and columnar formats

These are read to their headers; features, tiles and rows are not decoded.

- **FlatGeobuf** 3 (`FgbParser`): name, envelope, geometry kind, dimension,
  columns, feature count, index node size and CRS, from the FlatBuffers table.
- **PMTiles** 3 (`PmTilesParser`): the 127-byte header, with zoom order
  (`zoom_ok`), the centre inside the bounds (`contains_ok`) and, given the
  whole archive, every section inside it (`sections_ok`).
- **MBTiles** (`MbTilesParser`): the SQLite header's page size, page count,
  text encoding and application id (`application_id_ok`, `page_count_ok`).
- **GeoParquet** (`GeoParquetParser`): the Parquet footer walked as Thrift
  compact protocol, and the `geo` metadata: version, primary column, and each
  geometry column's encoding, types, CRS, bbox and edges, checked against the
  schema (`primary_column_ok`, `columns_ok`).

## Usage

```toml
[dependencies]
uast-geo = "0.1"
uast-core = "0.1"
```

EWKT in, WKB through, WKT out:

```rust
use uast_core::{ByteOrder, CrsId, GeometryKind};
use uast_geo::{WkbParser, WkbWriter, WktParser, WktWriter};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let read = WktParser::parse("SRID=4326;POLYGON((0 0,4 0,4 4,0 4,0 0))")?;
assert_eq!(read.geometry.kind(), GeometryKind::Polygon);
assert_eq!(read.crs, Some(CrsId::epsg(4326)));
assert!(read.issues.is_empty());

let wkb = WkbWriter::write(&read.geometry, ByteOrder::Little)?;
let back = WkbParser::parse(&wkb)?;
assert_eq!(back.geometry, read.geometry);
assert_eq!(WktWriter::write(&back.geometry)?, "POLYGON ((0 0, 4 0, 4 4, 0 4, 0 0))");
# Ok(())
# }
```

A GeoJSON polygon wound clockwise is read, and the RFC 7946 rule it breaks is
reported on its geometry:

```rust
use uast_core::{GeometryIssue, RingOrientation};
use uast_geo::{GeoJsonParser, GeoJsonVersion};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = r#"{"type": "Polygon",
  "coordinates": [[[0, 0], [0, 1], [1, 1], [1, 0], [0, 0]]]}"#;
let document = GeoJsonParser::parse(source)?;
assert_eq!(document.version, GeoJsonVersion::Rfc7946);
assert_eq!(document.geometries.len(), 1);
assert_eq!(
    document.issues[0].issue,
    GeometryIssue::WrongOrientation {
        path: vec![0],
        expected: RingOrientation::CounterClockwise,
        found: RingOrientation::Clockwise,
    }
);
# Ok(())
# }
```

An ESRI `.prj` names no code, so its axis order is WKT 1's default:

```rust
use uast_core::{AxisOrder, CrsKind};
use uast_geo::{WktCrsParser, WktCrsVersion};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let prj = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",
  SPHEROID["WGS_1984",6378137.0,298.257223563]],
  PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;
let crs = WktCrsParser::parse(prj)?;
assert_eq!(crs.version, WktCrsVersion::Wkt1Esri);
assert_eq!(crs.kind, Some(CrsKind::Geographic2D));
assert_eq!(crs.id, None);
assert_eq!(crs.axis_order, Some(AxisOrder::EastNorth));
assert!(!crs.axis_order_stated);
# Ok(())
# }
```

## Limits

- Validity in the full OGC sense (self-intersection, holes inside their
  shell) is computational geometry and is not checked.
- A GeoPackage file is an SQLite database; only its geometry blobs are read
  here. MBTiles likewise stops at the SQLite header.
- A 2008 GeoJSON `crs` given by link is not followed, and a GeoPackage blob's
  `srs_id` names a row of a table the blob does not carry, so neither yields a
  `CrsId`.
- WKB, WKT CRS and the GeoParquet Thrift walk refuse nesting deeper than 64
  levels.

## Through `uast-grammar`

The `geo` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports every public type of this crate at the crate root:
`uast_grammar::GeoJsonParser`, `uast_grammar::WktParser`,
`uast_grammar::ShpParser`, `uast_grammar::GeoTiffParser` and the rest. The
model types (`Geometry`, `CrsId`, `GeoNode`, the cell encodings) come from
`uast-core` and are re-exported there too.

## License

MIT. See [LICENSE](LICENSE).
