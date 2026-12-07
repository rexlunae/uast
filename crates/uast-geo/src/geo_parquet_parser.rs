use crate::parquet_key_value::ParquetKeyValue;
use crate::parquet_schema_element::ParquetSchemaElement;
use crate::thrift_compact::{BINARY, I32, I64, LIST, STRUCT, ThriftCursor};
use crate::{
    GeoParquet, GeoParquetColumn, GeoParquetEdges, GeoParquetEncoding, GeoParquetGeometryType,
    HeaderError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uast_core::{
    AttributeKey, AttributeValue, CrsAuthority, CrsId, Envelope, NodeId, NodeType, Position, Span,
    TreeBuilder,
};

/// The magic a Parquet file starts and ends with.
const MAGIC: &[u8; 4] = b"PAR1";

/// A reader for a GeoParquet file's footer.
///
/// The footer is Thrift's compact protocol; the reader walks the `FileMetaData`
/// struct for the schema's names, the row count and the key-value metadata, and
/// reads the `geo` key's JSON value. The tree holds the two magics, the footer as
/// a `Group` (role `file-metadata`) whose key-value pairs are `Member`s over
/// their key and value bytes (the `geo` value marked `language=code:json`), and
/// the footer length. The body carries `primary_column_ok` and `columns_ok`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoParquetParser;

impl GeoParquetParser {
    /// Reads a whole GeoParquet file.
    pub fn parse(bytes: &[u8]) -> Result<GeoParquet, HeaderError> {
        let length = bytes.len();
        if length < 12 {
            return Err(HeaderError::Truncated {
                offset: length,
                needed: 12 - length,
            });
        }
        if &bytes[..4] != MAGIC || &bytes[length - 4..] != MAGIC {
            return Err(HeaderError::BadMagic {
                expected: "a Parquet file",
            });
        }
        let footer_length =
            u32::from_le_bytes(bytes[length - 8..length - 4].try_into().expect("4")) as usize;
        let footer_start = (length - 8)
            .checked_sub(footer_length)
            .filter(|&start| start >= 4)
            .ok_or(HeaderError::BadStructure {
                offset: length - 8,
                expected: "a footer length inside the file",
            })?;
        let footer = &bytes[footer_start..length - 8];
        let bad = |offset: usize| HeaderError::BadStructure {
            offset: footer_start + offset,
            expected: "Parquet file metadata",
        };

        let mut cursor = ThriftCursor::new(footer);
        let mut schema = Vec::new();
        let mut row_count = 0;
        let mut pairs = Vec::new();
        let mut last = 0;
        while let Some((id, wire)) = cursor.field(last).ok_or_else(|| bad(cursor.offset))? {
            match (id, wire) {
                (2, LIST) => {
                    schema = schema_elements(&mut cursor).ok_or_else(|| bad(cursor.offset))?
                }
                (3, I64) => row_count = cursor.zigzag().ok_or_else(|| bad(cursor.offset))?,
                (5, LIST) => pairs = key_values(&mut cursor).ok_or_else(|| bad(cursor.offset))?,
                _ => cursor.skip(wire).ok_or_else(|| bad(cursor.offset))?,
            }
            last = id;
        }
        let schema_columns = top_level_names(&schema);

        let geo = pairs
            .iter()
            .find(|pair| pair.key.1 == "geo")
            .and_then(|pair| pair.value.as_ref())
            .ok_or(HeaderError::BadMagic {
                expected: "GeoParquet's \"geo\" metadata",
            })?;
        let metadata: Value =
            serde_json::from_str(&geo.1).map_err(|_| HeaderError::BadStructure {
                offset: footer_start + geo.0,
                expected: "the \"geo\" metadata as a JSON object",
            })?;
        let text =
            |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        let malformed = |expected: &'static str| HeaderError::BadStructure {
            offset: footer_start + geo.0,
            expected,
        };
        // The specification requires all three.
        let version = text(&metadata, "version")
            .ok_or_else(|| malformed("\"geo\" metadata with a version"))?;
        let primary_column = text(&metadata, "primary_column")
            .ok_or_else(|| malformed("\"geo\" metadata with a primary column"))?;
        let described = metadata
            .get("columns")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed("\"geo\" metadata with columns"))?;
        let mut columns = Vec::new();
        for (name, column) in described {
            // Every entry is counted, so one that is not a string is judged
            // as a type that is not known.
            let written: &[Value] = column
                .get("geometry_types")
                .and_then(Value::as_array)
                .map_or(&[], Vec::as_slice);
            let geometry_types: Vec<GeoParquetGeometryType> = written
                .iter()
                .filter_map(|name| name.as_str().and_then(GeoParquetGeometryType::of_name))
                .collect();
            let edges = match column.get("edges") {
                None => GeoParquetEdges::Planar,
                Some(edges) => edges
                    .as_str()
                    .and_then(GeoParquetEdges::of_name)
                    .ok_or_else(|| malformed("edges that are planar or spherical"))?,
            };
            columns.push(GeoParquetColumn {
                name: name.clone(),
                encoding: GeoParquetEncoding::of_name(
                    column
                        .get("encoding")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
                geometry_types_ok: geometry_types.len() == written.len(),
                geometry_types,
                crs: match column.get("crs") {
                    None => Some(CrsId::crs84()),
                    Some(projjson) => projjson_id(projjson),
                },
                bbox: column.get("bbox").and_then(bbox),
                edges,
                in_schema: schema_columns.contains(name),
            });
        }
        let primary_column_ok = schema_columns.contains(&primary_column)
            && columns.iter().any(|column| column.name == primary_column);
        let columns_ok = columns.iter().all(|column| column.in_schema);

        let mut builder = TreeBuilder::new();
        let magic = |builder: &mut TreeBuilder, at: usize| {
            builder.push_leaf(
                NodeType::STRING,
                span(at, at + 4),
                vec![(
                    "value".to_string(),
                    AttributeValue::Text("PAR1".to_string()),
                )],
            )
        };
        let head = magic(&mut builder, 0)?;
        let mut members = Vec::new();
        for pair in &pairs {
            let at = |offset: usize| footer_start + offset;
            let key = builder.push_leaf(
                NodeType::STRING,
                span(at(pair.key.0), at(pair.key.0) + pair.key.1.len()),
                vec![(
                    "value".to_string(),
                    AttributeValue::Text(pair.key.1.clone()),
                )],
            )?;
            let mut children = vec![key];
            let mut start = at(pair.key.0);
            let mut end = start + pair.key.1.len();
            if let Some((offset, value)) = &pair.value {
                let attributes = if pair.key.1 == "geo" {
                    vec![(
                        AttributeKey::Language.into(),
                        AttributeValue::Text("code:json".to_string()),
                    )]
                } else {
                    Vec::new()
                };
                let value_end = at(*offset) + value.len();
                let value_node = builder.push_leaf(
                    NodeType::STRING,
                    span(at(*offset), value_end),
                    attributes,
                )?;
                // Thrift names fields by id, so a value may come before its
                // key; the member spans both, and its children keep byte order.
                if at(*offset) < start {
                    children.insert(0, value_node);
                } else {
                    children.push(value_node);
                }
                start = start.min(at(*offset));
                end = end.max(value_end);
            }
            members.push(builder.push(
                NodeType::MEMBER,
                span(start, end),
                Vec::new(),
                &children,
            )?);
        }
        let metadata_node = builder.push(
            NodeType::GROUP,
            span(footer_start, length - 8),
            vec![(
                "role".to_string(),
                AttributeValue::Text("file-metadata".to_string()),
            )],
            &members,
        )?;
        let footer_length_node = builder.push_leaf(
            NodeType::NUMBER,
            span(length - 8, length - 4),
            vec![(
                "value".to_string(),
                AttributeValue::Integer(footer_length as i64),
            )],
        )?;
        let tail = magic(&mut builder, length - 4)?;
        let body: NodeId = builder.push(
            NodeType::GROUP,
            span(0, length),
            vec![
                ("columns_ok".to_string(), AttributeValue::Flag(columns_ok)),
                (
                    "primary_column_ok".to_string(),
                    AttributeValue::Flag(primary_column_ok),
                ),
                (
                    "role".to_string(),
                    AttributeValue::Text("parquet".to_string()),
                ),
            ],
            &[head, metadata_node, footer_length_node, tail],
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, length),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text("code:geoparquet".to_string()),
            )],
            &[body],
        )?;
        Ok(GeoParquet {
            tree: builder.finish(root)?,
            version,
            primary_column,
            columns,
            schema_columns,
            row_count,
            primary_column_ok,
        })
    }
}

/// `FileMetaData.schema`: a list of `SchemaElement` structs, of which only the
/// name (field 4) and child count (field 5) matter here.
fn schema_elements(cursor: &mut ThriftCursor) -> Option<Vec<ParquetSchemaElement>> {
    let (size, element) = cursor.list()?;
    if element != STRUCT {
        return None;
    }
    let mut elements = Vec::with_capacity(size);
    for _ in 0..size {
        let mut name = String::new();
        let mut children = 0;
        let mut last = 0;
        while let Some((id, wire)) = cursor.field(last)? {
            match (id, wire) {
                (4, BINARY) => name = String::from_utf8(cursor.binary()?.1.to_vec()).ok()?,
                (5, I32) => children = usize::try_from(cursor.zigzag()?).ok()?,
                _ => cursor.skip(wire)?,
            }
            last = id;
        }
        elements.push(ParquetSchemaElement { name, children });
    }
    Some(elements)
}

/// `FileMetaData.key_value_metadata`: a list of `KeyValue { 1: key, 2: value }`.
fn key_values(cursor: &mut ThriftCursor) -> Option<Vec<ParquetKeyValue>> {
    let (size, element) = cursor.list()?;
    if element != STRUCT {
        return None;
    }
    let mut pairs = Vec::with_capacity(size);
    for _ in 0..size {
        let mut key = None;
        let mut value = None;
        let mut last = 0;
        while let Some((id, wire)) = cursor.field(last)? {
            match (id, wire) {
                (1, BINARY) => {
                    let (at, bytes) = cursor.binary()?;
                    key = Some((at, String::from_utf8(bytes.to_vec()).ok()?));
                }
                (2, BINARY) => {
                    let (at, bytes) = cursor.binary()?;
                    value = Some((at, String::from_utf8(bytes.to_vec()).ok()?));
                }
                _ => cursor.skip(wire)?,
            }
            last = id;
        }
        pairs.push(ParquetKeyValue { key: key?, value });
    }
    Some(pairs)
}

/// The names of the root's children: the schema is the tree flattened depth
/// first, each element followed by its descendants.
fn top_level_names(schema: &[ParquetSchemaElement]) -> Vec<String> {
    fn skip(schema: &[ParquetSchemaElement], at: usize, depth: usize) -> usize {
        let Some(element) = schema.get(at) else {
            return at;
        };
        let mut next = at + 1;
        if depth < 64 {
            // A count larger than the elements left ends at the last one.
            for _ in 0..element.children {
                if next >= schema.len() {
                    break;
                }
                next = skip(schema, next, depth + 1);
            }
        }
        next
    }
    let Some(root) = schema.first() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut at = 1;
    for _ in 0..root.children {
        let Some(element) = schema.get(at) else {
            break;
        };
        names.push(element.name.clone());
        at = skip(schema, at, 1);
    }
    names
}

/// The CRS a PROJJSON object names through its `id`.
fn projjson_id(projjson: &Value) -> Option<CrsId> {
    let id = projjson.get("id")?;
    let authority = CrsAuthority::of_name(id.get("authority")?.as_str()?)?;
    let code = match id.get("code")? {
        Value::Number(code) => code.to_string(),
        Value::String(code) => code.clone(),
        _ => return None,
    };
    CrsId::new(authority, &code).ok()
}

/// A `bbox` of four or six numbers, low corner then high.
fn bbox(value: &Value) -> Option<Envelope> {
    let numbers: Vec<f64> = value
        .as_array()?
        .iter()
        .map(Value::as_f64)
        .collect::<Option<_>>()?;
    let (min, max) = match numbers[..] {
        [x0, y0, x1, y1] => (Position::xy(x0, y0), Position::xy(x1, y1)),
        [x0, y0, z0, x1, y1, z1] => (Position::xyz(x0, y0, z0), Position::xyz(x1, y1, z1)),
        _ => return None,
    };
    Envelope::new(min, max)
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).expect("start precedes end")
}

#[cfg(test)]
mod tests {
    use super::GeoParquetParser;
    use crate::{GeoParquetEdges, GeoParquetEncoding, GeoParquetGeometryType, HeaderError};
    use uast_core::{AttributeValue, CrsId, GeometryKind, NodeType, Position};

    /// A file pyarrow 26 wrote: one row, columns `name` and `geometry` (WKB),
    /// with `geo` metadata naming EPSG:4326 and an `ARROW:schema` key before it.
    const POINTS: &[u8] = include_bytes!("../tests/data/points.parquet");

    #[test]
    fn the_geo_metadata_is_read() {
        let file = GeoParquetParser::parse(POINTS).unwrap();
        file.tree.check().unwrap();
        assert_eq!(file.version, "1.1.0");
        assert_eq!(file.primary_column, "geometry");
        assert_eq!(file.schema_columns, ["name", "geometry"]);
        assert_eq!(file.row_count, 1);
        assert!(file.primary_column_ok);
        let column = &file.columns[0];
        assert_eq!(column.encoding, GeoParquetEncoding::Wkb);
        assert_eq!(
            column.geometry_types,
            [GeoParquetGeometryType {
                kind: GeometryKind::Point,
                z: false
            }]
        );
        assert!(column.geometry_types_ok);
        assert_eq!(column.edges, GeoParquetEdges::Planar);
        assert_eq!(column.crs, Some(CrsId::epsg(4326)));
        assert!(column.in_schema);
        assert!(column.bbox.unwrap().contains(&Position::xy(2.35, 48.85)));

        // The `geo` value is a JSON leaf over its own bytes.
        let geo = file
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| {
                file.tree
                    .node(id)
                    .attribute(uast_core::AttributeKey::Language)
                    == Some(&AttributeValue::Text("code:json".to_string()))
            })
            .unwrap();
        let span = file.tree.node(geo).span;
        let text = std::str::from_utf8(&POINTS[span.start as usize..span.end as usize]).unwrap();
        assert!(text.starts_with('{') && text.contains("primary_column"));
        assert_eq!(file.tree.node(geo).node_type, NodeType::STRING);
    }

    #[test]
    fn a_missing_primary_column_is_a_verdict() {
        let renamed: Vec<u8> = replace(
            POINTS,
            b"\"primary_column\": \"geometry\"",
            b"\"primary_column\": \"geometrx\"",
        );
        let file = GeoParquetParser::parse(&renamed).unwrap();
        assert!(!file.primary_column_ok);
        let body = file.tree.node(file.tree.body().unwrap());
        assert_eq!(
            body.attribute("primary_column_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn other_files_are_refused() {
        assert!(matches!(
            GeoParquetParser::parse(b"PAR1"),
            Err(HeaderError::Truncated { .. })
        ));
        assert!(matches!(
            GeoParquetParser::parse(b"PAR1\0\0\0\0\xff\0\0\0PAR1"),
            Err(HeaderError::BadStructure { .. })
        ));
        let unversioned = replace(POINTS, b"\"version\"", b"\"versiom\"");
        assert!(matches!(
            GeoParquetParser::parse(&unversioned),
            Err(HeaderError::BadStructure { .. })
        ));
        let plain = replace(POINTS, b"\x03geo", b"\x03gex");
        assert!(matches!(
            GeoParquetParser::parse(&plain),
            Err(HeaderError::BadMagic { .. })
        ));
        // A cut footer is refused, never read past.
        let mut cut = POINTS.to_vec();
        let length = cut.len();
        cut[length - 8..length - 4].copy_from_slice(&40u32.to_le_bytes());
        assert!(GeoParquetParser::parse(&cut).is_err());
    }

    /// A Parquet file around a footer written by hand: a root with one child
    /// that claims `i32::MAX` children of its own, and one metadata entry that
    /// writes its value (field 2) before its key (field 1).
    fn hand_written(geo: &str) -> Vec<u8> {
        fn varint(mut value: u64, out: &mut Vec<u8>) {
            while value >= 0x80 {
                out.push((value as u8) | 0x80);
                value >>= 7;
            }
            out.push(value as u8);
        }
        fn binary(text: &str, out: &mut Vec<u8>) {
            varint(text.len() as u64, out);
            out.extend_from_slice(text.as_bytes());
        }
        let mut footer = vec![0x29, 0x2c];
        footer.push(0x48);
        binary("root", &mut footer);
        footer.extend_from_slice(&[0x15, 0x02, 0x00]);
        footer.push(0x48);
        binary("geometry", &mut footer);
        footer.push(0x15);
        varint(u64::from(u32::MAX - 1), &mut footer);
        footer.push(0x00);
        footer.extend_from_slice(&[0x39, 0x1c, 0x28]);
        binary(geo, &mut footer);
        footer.extend_from_slice(&[0x08, 0x02]);
        binary("geo", &mut footer);
        footer.extend_from_slice(&[0x00, 0x00]);
        let mut file = b"PAR1".to_vec();
        file.extend_from_slice(&footer);
        file.extend_from_slice(&(footer.len() as u32).to_le_bytes());
        file.extend_from_slice(b"PAR1");
        file
    }

    #[test]
    fn hand_written_footers_are_read_in_any_field_order() {
        let file = GeoParquetParser::parse(&hand_written(
            r#"{"version":"1.1.0","primary_column":"geometry","columns":{"geometry":{"encoding":"WKB","geometry_types":[42]}}}"#,
        ))
        .unwrap();
        file.tree.check().unwrap();
        // The oversized child count ends at the last element.
        assert_eq!(file.schema_columns, ["geometry"]);
        assert!(file.primary_column_ok);
        // An entry that is not a string is a type that is not known.
        assert!(file.columns[0].geometry_types.is_empty());
        assert!(!file.columns[0].geometry_types_ok);
    }

    /// The bytes with one same-length run replaced.
    fn replace(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let at = bytes
            .windows(from.len())
            .position(|window| window == from)
            .expect("the run is there");
        let mut out = bytes.to_vec();
        out[at..at + from.len()].copy_from_slice(to);
        out
    }
}
