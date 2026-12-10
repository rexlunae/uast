use crate::flat_buffer_table::{Table, read};
use crate::{FgbColumn, FgbColumnType, FgbHeader, HeaderError};
use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, CoordinateDimension, CrsAuthority, CrsId, Envelope, GeoNode,
    GeometryKind, NodeId, NodeType, Ordinate, Position, Span, TreeBuilder,
};

/// The magic bytes before the version's patch byte: `fgb`, major version 3, `fgb`.
const MAGIC: &[u8; 7] = b"fgb\x03fgb";

/// A reader for a FlatGeobuf file's header: the magic bytes, the header's
/// length, and the header itself, a FlatBuffers table read field by field.
///
/// Each field present is a leaf over its bytes — a string over its text, a
/// number over its value — and the envelope an `Envelope` node. Features and
/// the spatial index follow the header and are not read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FgbParser;

/// The header's box, `[minX, minY, maxX, maxY]` with a z range and then an m
/// range after it when the header says the features have them. A box with a
/// NaN or an infinity bounds nothing, and one of another length is not read.
fn envelope_of(values: &[Ordinate], has_z: bool, has_m: bool) -> Option<Envelope> {
    if !values.iter().all(|value| value.value().is_finite()) {
        return None;
    }
    let full = 4 + 2 * (usize::from(has_z) + usize::from(has_m));
    let (dimension, extra) = if values.len() == full {
        (CoordinateDimension::of(has_z, has_m), &values[4..])
    } else if values.len() == 4 {
        (CoordinateDimension::Xy, &values[4..4])
    } else {
        return None;
    };
    let mut min = vec![values[0], values[1]];
    let mut max = vec![values[2], values[3]];
    for &[low, high] in extra.as_chunks::<2>().0 {
        min.push(low);
        max.push(high);
    }
    Envelope::new(
        Position::of_ordinates(dimension, &min)?,
        Position::of_ordinates(dimension, &max)?,
    )
}

/// A count as an integer, or as its digits when it is past `i64`.
fn count(value: u64) -> AttributeValue {
    i64::try_from(value).map_or_else(
        |_| AttributeValue::Text(value.to_string()),
        AttributeValue::Integer,
    )
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

impl FgbParser {
    /// Reads the header from the start of a file.
    pub fn parse(bytes: &[u8]) -> Result<FgbHeader, HeaderError> {
        if bytes.len() < 12 {
            return Err(HeaderError::Truncated {
                offset: bytes.len(),
                needed: 12 - bytes.len(),
            });
        }
        if &bytes[..7] != MAGIC {
            return Err(HeaderError::BadMagic {
                expected: "the FlatGeobuf 3 magic bytes",
            });
        }
        let length = u32::from_le_bytes(bytes[8..12].try_into().expect("4")) as usize;
        let end = 12usize.saturating_add(length);
        if end > bytes.len() {
            return Err(HeaderError::Truncated {
                offset: 12,
                needed: end - bytes.len(),
            });
        }
        // The FlatBuffer is the header's bytes alone; offsets count from its start.
        let buffer = &bytes[12..end];
        let root = u32::from_le_bytes(read::<4>(buffer, 0)?) as usize;
        let table = Table::at(buffer, root)?;

        let mut builder = TreeBuilder::new();
        let shift = |at: usize| at + 12;
        let text = |builder: &mut TreeBuilder,
                    (value, from, to): &(String, usize, usize)|
         -> Result<NodeId, HeaderError> {
            Ok(builder.push_leaf(
                NodeType::STRING,
                span(shift(*from), shift(*to)),
                vec![("value".to_string(), AttributeValue::Text(value.clone()))],
            )?)
        };
        let number = |builder: &mut TreeBuilder,
                      at: usize,
                      length: usize,
                      value: AttributeValue|
         -> Result<NodeId, HeaderError> {
            Ok(builder.push_leaf(
                NodeType::NUMBER,
                span(shift(at), shift(at + length)),
                vec![("value".to_string(), value)],
            )?)
        };

        let mut fields: Vec<(usize, NodeId)> = Vec::new();
        let mut attributes = vec![(
            "role".to_string(),
            AttributeValue::Text("fgb-header".to_string()),
        )];

        let name = table.string(0)?;
        if let Some(name) = &name {
            fields.push((name.1, text(&mut builder, name)?));
        }

        let envelope_values = match table.vector(1)? {
            Some((count, start)) if count >= 4 => {
                let mut leaves = Vec::new();
                let mut values = Vec::new();
                for index in 0..count {
                    let at = start + index * 8;
                    let value = f64::from_le_bytes(read::<8>(buffer, at)?);
                    let ordinate = Ordinate::new(value);
                    leaves.push(number(
                        &mut builder,
                        at,
                        8,
                        AttributeValue::Text(ordinate.to_string()),
                    )?);
                    values.push(ordinate);
                }
                // [minX, minY, maxX, maxY], with z and m ranges after when present.
                fields.push((
                    start,
                    builder.push(
                        GeoNode::Envelope.node_type(),
                        span(shift(start), shift(start + count * 8)),
                        Vec::new(),
                        &leaves,
                    )?,
                ));
                Some(values)
            }
            _ => None,
        };

        let geometry_kind = match table.byte(2)? {
            Some((code, at)) => {
                fields.push((
                    at,
                    number(&mut builder, at, 1, AttributeValue::Integer(code.into()))?,
                ));
                GeometryKind::of_wkb_code(code.into())
            }
            None => None,
        };
        let mut flag = |builder: &mut TreeBuilder, index: usize| -> Result<bool, HeaderError> {
            Ok(match table.byte(index)? {
                Some((value, at)) => {
                    fields.push((
                        at,
                        number(builder, at, 1, AttributeValue::Flag(value != 0))?,
                    ));
                    value != 0
                }
                None => false,
            })
        };
        let has_z = flag(&mut builder, 3)?;
        let has_m = flag(&mut builder, 4)?;
        // hasT and hasTM: leaves only, since a position has no time ordinate.
        flag(&mut builder, 5)?;
        flag(&mut builder, 6)?;
        let dimension = CoordinateDimension::of(has_z, has_m);
        let envelope = envelope_values.and_then(|values| envelope_of(&values, has_z, has_m));

        let mut columns = Vec::new();
        if let Some((count, start)) = table.vector(7)? {
            for index in 0..count {
                let slot = start + index * 4;
                let column_at = slot + u32::from_le_bytes(read::<4>(buffer, slot)?) as usize;
                let column = Table::at(buffer, column_at)?;
                let Some(column_name) = column.string(0)? else {
                    continue;
                };
                // The schema's default type is Byte, code 0.
                let type_byte = column.byte(1)?;
                let column_type = FgbColumnType::of_code(type_byte.map_or(0, |(code, _)| code));
                let nullable_byte = column.byte(7)?;
                let nullable = nullable_byte.is_none_or(|(value, _)| value != 0);
                if let Some((code, at)) = type_byte {
                    fields.push((
                        at,
                        number(&mut builder, at, 1, AttributeValue::Integer(code.into()))?,
                    ));
                }
                if let Some((value, at)) = nullable_byte {
                    fields.push((
                        at,
                        number(&mut builder, at, 1, AttributeValue::Flag(value != 0))?,
                    ));
                }
                let mut column_attributes = vec![
                    (
                        "role".to_string(),
                        AttributeValue::Text("column".to_string()),
                    ),
                    (
                        "value".to_string(),
                        AttributeValue::Text(column_name.0.clone()),
                    ),
                    ("nullable".to_string(), AttributeValue::Flag(nullable)),
                ];
                if let Some(column_type) = column_type {
                    column_attributes.push((
                        "type".to_string(),
                        AttributeValue::Text(column_type.name().to_string()),
                    ));
                }
                let leaf = builder.push_leaf(
                    NodeType::STRING,
                    span(shift(column_name.1), shift(column_name.2)),
                    column_attributes,
                )?;
                fields.push((column_name.1, leaf));
                columns.push(FgbColumn {
                    name: column_name.0,
                    column_type,
                    nullable,
                });
            }
        }

        let features_count = match table.field(8) {
            Some(at) => {
                let value = u64::from_le_bytes(read::<8>(buffer, at)?);
                fields.push((at, number(&mut builder, at, 8, count(value))?));
                value
            }
            None => 0,
        };
        let index_node_size = match table.field(9) {
            Some(at) => {
                let value = u16::from_le_bytes(read::<2>(buffer, at)?);
                fields.push((
                    at,
                    number(&mut builder, at, 2, AttributeValue::Integer(value.into()))?,
                ));
                value
            }
            None => 16,
        };

        let (mut crs, mut crs_wkt) = (None, None);
        if let Some(crs_at) = table.target(10)? {
            let crs_table = Table::at(buffer, crs_at)?;
            let org = crs_table.string(0)?;
            let code = match crs_table.field(1) {
                Some(at) => {
                    let code = i32::from_le_bytes(read::<4>(buffer, at)?);
                    fields.push((
                        at,
                        number(&mut builder, at, 4, AttributeValue::Integer(code.into()))?,
                    ));
                    Some(code)
                }
                None => None,
            };
            let code_string = crs_table.string(5)?;
            // The organisation, the name, the description and the code string.
            for index in [0, 2, 3, 5] {
                if let Some(value) = crs_table.string(index)? {
                    fields.push((value.1, text(&mut builder, &value)?));
                }
            }
            let authority = org
                .as_ref()
                .map_or(Some(CrsAuthority::Epsg), |(name, _, _)| {
                    CrsAuthority::of_name(name)
                });
            crs = match (authority, code, &code_string) {
                (Some(authority), _, Some((text, _, _))) => CrsId::new(authority, text).ok(),
                (Some(authority), Some(code), None) if code > 0 => {
                    CrsId::new(authority, &code.to_string()).ok()
                }
                _ => None,
            };
            if let Some(wkt) = crs_table.string(4)? {
                fields.push((wkt.1, text(&mut builder, &wkt)?));
                crs_wkt = Some(wkt.0);
            }
            if let Some(crs) = &crs {
                attributes.push(("crs".to_string(), AttributeValue::Text(crs.to_string())));
            }
        }
        let title = table.string(11)?;
        let description = table.string(12)?;
        let metadata = table.string(13)?;
        for value in [&title, &description, &metadata].into_iter().flatten() {
            fields.push((value.1, text(&mut builder, value)?));
        }

        // The magic and the length, then the fields in the order they lie.
        let magic = builder.push_leaf(
            NodeType::STRING,
            span(0, 8),
            vec![(
                "value".to_string(),
                AttributeValue::Text(String::from_utf8_lossy(&bytes[..8]).into_owned()),
            )],
        )?;
        let length_leaf = builder.push_leaf(
            NodeType::NUMBER,
            span(8, 12),
            vec![("value".to_string(), AttributeValue::Integer(length as i64))],
        )?;
        fields.sort_by_key(|(at, _)| *at);
        let field_nodes: Vec<NodeId> = fields.iter().map(|(_, node)| *node).collect();
        let header = builder.push(NodeType::GROUP, span(12, end), attributes, &field_nodes)?;
        let body = builder.push(
            NodeType::GROUP,
            span(0, end),
            vec![(
                "role".to_string(),
                AttributeValue::Text("flatgeobuf".to_string()),
            )],
            &[magic, length_leaf, header],
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text("code:flatgeobuf".to_string()),
            )],
            &[body],
        )?;
        Ok(FgbHeader {
            tree: builder.finish(root)?,
            version: (bytes[3], bytes[7]),
            name: name.map(|(text, _, _)| text),
            envelope,
            geometry_kind,
            dimension,
            columns,
            features_count,
            index_node_size,
            crs,
            crs_wkt,
            title: title.map(|(text, _, _)| text),
            description: description.map(|(text, _, _)| text),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FgbParser;
    use crate::{FgbColumnType, HeaderError};
    use uast_core::{CoordinateDimension, CrsId, GeometryKind, Position};

    /// A FlatBuffers field for the test writer: absent, inline bytes, or an
    /// offset to a blob (and the place in the blob it points at).
    enum Field {
        Absent,
        Scalar(Vec<u8>),
        Data(Vec<u8>, usize),
    }

    fn pad(bytes: &mut Vec<u8>, to: usize) {
        while !bytes.len().is_multiple_of(to) {
            bytes.push(0);
        }
    }

    /// A table as a relocatable blob: its vtable first, then the table, then
    /// the data its offsets point at. Returns the blob and where the table is.
    fn table(fields: Vec<Field>) -> (Vec<u8>, usize) {
        let mut body = vec![0u8; 4];
        let mut positions = Vec::new();
        for field in &fields {
            match field {
                Field::Absent => positions.push(0u16),
                Field::Scalar(bytes) => {
                    pad(&mut body, bytes.len().min(8));
                    positions.push(body.len() as u16);
                    body.extend(bytes);
                }
                Field::Data(..) => {
                    pad(&mut body, 4);
                    positions.push(body.len() as u16);
                    body.extend([0u8; 4]);
                }
            }
        }
        let mut blob = Vec::new();
        blob.extend(((4 + 2 * fields.len()) as u16).to_le_bytes());
        blob.extend((body.len() as u16).to_le_bytes());
        for position in &positions {
            blob.extend(position.to_le_bytes());
        }
        pad(&mut blob, 4);
        let start = blob.len();
        body[..4].copy_from_slice(&(start as i32).to_le_bytes());
        blob.extend(body);
        for (field, position) in fields.into_iter().zip(positions) {
            if let Field::Data(data, inner) = field {
                pad(&mut blob, 8);
                let at = blob.len();
                blob.extend(data);
                let slot = start + usize::from(position);
                let offset = (at + inner - slot) as u32;
                blob[slot..slot + 4].copy_from_slice(&offset.to_le_bytes());
            }
        }
        (blob, start)
    }

    fn string(text: &str) -> Field {
        let mut data = (text.len() as u32).to_le_bytes().to_vec();
        data.extend(text.as_bytes());
        data.push(0);
        Field::Data(data, 0)
    }

    fn tables(items: Vec<(Vec<u8>, usize)>) -> Field {
        let mut data = (items.len() as u32).to_le_bytes().to_vec();
        data.extend(vec![0u8; 4 * items.len()]);
        for (index, (blob, start)) in items.into_iter().enumerate() {
            pad(&mut data, 8);
            let at = data.len();
            data.extend(blob);
            let slot = 4 + 4 * index;
            let offset = (at + start - slot) as u32;
            data[slot..slot + 4].copy_from_slice(&offset.to_le_bytes());
        }
        Field::Data(data, 0)
    }

    fn file(header: Vec<Field>) -> Vec<u8> {
        let (blob, start) = table(header);
        let mut buffer = ((4 + start) as u32).to_le_bytes().to_vec();
        buffer.extend(blob);
        let mut bytes = b"fgb\x03fgb\x01".to_vec();
        bytes.extend((buffer.len() as u32).to_le_bytes());
        bytes.extend(buffer);
        bytes
    }

    fn countries() -> Vec<u8> {
        let envelope: Vec<u8> = std::iter::once(4u32.to_le_bytes().to_vec())
            .chain([-180.0f64, -85.6, 180.0, 83.6].map(|v| v.to_le_bytes().to_vec()))
            .flatten()
            .collect();
        let column = |name: &str, kind: u8| table(vec![string(name), Field::Scalar(vec![kind])]);
        let crs = table(vec![
            string("EPSG"),
            Field::Scalar(4326i32.to_le_bytes().to_vec()),
        ]);
        file(vec![
            string("countries"),
            Field::Data(envelope, 0),
            Field::Scalar(vec![6]),
            Field::Scalar(vec![0]),
            Field::Absent,
            Field::Absent,
            Field::Absent,
            tables(vec![column("id", 11), column("name", 11)]),
            Field::Scalar(179u64.to_le_bytes().to_vec()),
            Field::Absent,
            Field::Data(crs.0, crs.1),
        ])
    }

    #[test]
    fn the_header_declares_the_dataset() {
        let fgb = FgbParser::parse(&countries()).expect("the header reads");
        fgb.tree.check().expect("the tree is well formed");
        assert_eq!(fgb.version, (3, 1));
        assert_eq!(fgb.name.as_deref(), Some("countries"));
        assert_eq!(fgb.geometry_kind, Some(GeometryKind::MultiPolygon));
        assert_eq!(fgb.dimension, CoordinateDimension::Xy);
        assert_eq!(fgb.features_count, 179);
        assert_eq!(fgb.index_node_size, 16, "the default when absent");
        assert_eq!(fgb.columns.len(), 2);
        assert_eq!(fgb.columns[1].name, "name");
        assert!(fgb.columns[1].nullable);
        assert_eq!(fgb.columns[1].column_type, Some(FgbColumnType::String));
        assert_eq!(fgb.crs, Some(CrsId::epsg(4326)));
        let envelope = fgb.envelope.expect("an envelope");
        assert_eq!(envelope.max, Position::xy(180.0, 83.6));
    }

    #[test]
    fn a_box_keeps_its_heights() {
        let envelope: Vec<u8> = std::iter::once(6u32.to_le_bytes().to_vec())
            .chain([0.0f64, 0.0, 10.0, 10.0, 100.0, 200.0].map(|v| v.to_le_bytes().to_vec()))
            .flatten()
            .collect();
        let bytes = file(vec![
            string("hills"),
            Field::Data(envelope, 0),
            Field::Scalar(vec![3]),
            Field::Scalar(vec![1]),
        ]);
        let fgb = FgbParser::parse(&bytes).expect("the header reads");
        fgb.tree.check().expect("the tree is well formed");
        assert_eq!(fgb.dimension, CoordinateDimension::Xyz);
        let envelope = fgb.envelope.expect("an envelope");
        assert_eq!(envelope.min, Position::xyz(0.0, 0.0, 100.0));
        assert_eq!(envelope.max, Position::xyz(10.0, 10.0, 200.0));
    }

    #[test]
    fn every_field_is_a_leaf() {
        let fgb = FgbParser::parse(&countries()).unwrap();
        let header = fgb.tree.node(fgb.tree.body().unwrap()).children[2];
        // Name, the box, the kind, hasZ, two columns' names and types, the
        // count, the CRS organisation and its code.
        assert_eq!(fgb.tree.node(header).children.len(), 11);
    }

    #[test]
    fn a_box_that_bounds_nothing_is_dropped() {
        let nan = f64::NAN.to_le_bytes();
        let mut bytes = countries();
        let at = bytes
            .windows(8)
            .position(|w| w == (-180.0f64).to_le_bytes())
            .unwrap();
        bytes[at..at + 8].copy_from_slice(&nan);
        let fgb = FgbParser::parse(&bytes).expect("the header reads");
        assert_eq!(fgb.envelope, None);
    }

    #[test]
    fn other_bytes_are_refused() {
        let mut latin = countries();
        let at = latin.windows(9).position(|w| w == b"countries").unwrap();
        latin[at] = 0xFF;
        assert!(matches!(
            FgbParser::parse(&latin),
            Err(HeaderError::BadStructure {
                expected: "UTF-8 text",
                ..
            })
        ));
        assert!(matches!(
            FgbParser::parse(b"fgb\x02fgb\x00\0\0\0\0"),
            Err(HeaderError::BadMagic { .. })
        ));
        let mut short = countries();
        short.truncate(40);
        assert!(matches!(
            FgbParser::parse(&short),
            Err(HeaderError::Truncated { .. })
        ));
        // A table whose vtable offset points before the buffer.
        let mut negative = countries();
        let root = 12 + u32::from_le_bytes(negative[12..16].try_into().unwrap()) as usize;
        negative[root..root + 4].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(matches!(
            FgbParser::parse(&negative),
            Err(HeaderError::BadStructure { .. })
        ));
        // A root offset past the header.
        let mut broken = countries();
        broken[12..16].copy_from_slice(&9999u32.to_le_bytes());
        assert!(matches!(
            FgbParser::parse(&broken),
            Err(HeaderError::BadStructure { .. })
        ));
    }
}
