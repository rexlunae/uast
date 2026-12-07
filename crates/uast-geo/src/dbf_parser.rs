use crate::{Dbf, DbfEncoding, DbfField, DbfFieldType, DbfRecord, ShapefileError};
use serde::{Deserialize, Serialize};
use uast_core::{AttributeKey, AttributeValue, NodeId, NodeType, Span, TreeBuilder};

/// The record that ends the field descriptors.
const FIELD_TERMINATOR: u8 = 0x0D;
/// Each field descriptor is 32 bytes, after a 32-byte header.
const DESCRIPTOR_LENGTH: usize = 32;

type Attributes = Vec<(String, AttributeValue)>;

/// A reader for dBASE III tables, the `.dbf` that holds a shapefile's attributes.
///
/// Text is decoded with the encoding the caller gives — a shapefile's `.cpg`
/// read through [`DbfEncoding::of_cpg`] — or, without one, the encoding the
/// header's language driver byte implies. A value whose bytes cannot be read in
/// that encoding keeps its span and has no `value`. The header's record length
/// is checked against its fields (`record_length_ok`), and a record's deletion
/// flag against the two the format allows (`flag_ok`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbfParser;

impl DbfParser {
    /// Reads a `.dbf` table.
    pub fn parse(bytes: &[u8], encoding: Option<DbfEncoding>) -> Result<Dbf, ShapefileError> {
        if bytes.len() < DESCRIPTOR_LENGTH + 1 {
            return Err(ShapefileError::Truncated {
                offset: bytes.len(),
                needed: DESCRIPTOR_LENGTH + 1 - bytes.len(),
            });
        }
        let mut builder = TreeBuilder::new();
        let version = bytes[0];
        let last_update = date_of(
            u32::from(bytes[1]) + 1900,
            u32::from(bytes[2]),
            u32::from(bytes[3]),
        );
        let record_count = u32::from_le_bytes(bytes[4..8].try_into().expect("four bytes")) as usize;
        let header_length = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        let record_length = usize::from(u16::from_le_bytes([bytes[10], bytes[11]]));
        let encoding = encoding.or_else(|| DbfEncoding::of_language_driver(bytes[29]));
        if header_length > bytes.len() {
            return Err(ShapefileError::Truncated {
                offset: 8,
                needed: header_length - bytes.len(),
            });
        }

        let mut header_children = vec![
            integer(&mut builder, 0, 1, version.into())?,
            integer(&mut builder, 4, 8, record_count as i64)?,
            integer(&mut builder, 8, 10, header_length as i64)?,
            integer(&mut builder, 10, 12, record_length as i64)?,
        ];

        // The field descriptors, up to the terminator.
        let mut fields = Vec::new();
        let mut at = DESCRIPTOR_LENGTH;
        let mut offset = 1;
        loop {
            match bytes.get(at) {
                Some(&FIELD_TERMINATOR) if at < header_length => break,
                Some(_) if at + DESCRIPTOR_LENGTH <= header_length => {}
                _ => {
                    return Err(ShapefileError::BadHeader {
                        offset: at,
                        expected: "a field descriptor or the terminator 0x0D within the header",
                    });
                }
            }
            let descriptor = &bytes[at..at + DESCRIPTOR_LENGTH];
            let name_bytes = &descriptor[..11];
            let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(11);
            let field = DbfField {
                name: decode(&name_bytes[..name_end], encoding.as_ref()),
                field_type: DbfFieldType::of_code(descriptor[11]),
                length: descriptor[16],
                decimals: descriptor[17],
                offset,
            };
            offset += usize::from(field.length);
            let mut attributes = vec![(
                "role".to_string(),
                AttributeValue::Text("field".to_string()),
            )];
            if let Some(name) = &field.name {
                attributes.push(("name".to_string(), AttributeValue::Text(name.clone())));
            }
            attributes.extend([
                (
                    "type".to_string(),
                    AttributeValue::Text(char::from(field.field_type.code()).to_string()),
                ),
                (
                    "length".to_string(),
                    AttributeValue::Integer(field.length.into()),
                ),
                (
                    "decimals".to_string(),
                    AttributeValue::Integer(field.decimals.into()),
                ),
            ]);
            header_children.push(builder.push(
                NodeType::GROUP,
                span(at, at + DESCRIPTOR_LENGTH),
                attributes,
                &[],
            )?);
            fields.push(field);
            at += DESCRIPTOR_LENGTH;
        }
        let header = builder.push(
            NodeType::GROUP,
            span(0, header_length),
            vec![
                (
                    "role".to_string(),
                    AttributeValue::Text("header".to_string()),
                ),
                (
                    "record_length_ok".to_string(),
                    AttributeValue::Flag(offset == record_length),
                ),
            ],
            &header_children,
        )?;

        // The records; their count is refused before it is allocated when the
        // bytes cannot hold it.
        let records_end = record_count
            .checked_mul(record_length)
            .and_then(|length| length.checked_add(header_length))
            .unwrap_or(usize::MAX);
        if records_end > bytes.len() {
            return Err(ShapefileError::Truncated {
                offset: bytes.len(),
                needed: records_end.saturating_sub(bytes.len()),
            });
        }
        if record_count > 0 && offset > record_length {
            return Err(ShapefileError::BadHeader {
                offset: 10,
                expected: "a record length that holds every field",
            });
        }
        let mut children = vec![header];
        let mut records = Vec::with_capacity(record_count);
        for index in 0..record_count {
            let start = header_length + index * record_length;
            let record = &bytes[start..start + record_length];
            let deleted = record[0] == b'*';
            let mut values = Vec::with_capacity(fields.len());
            for field in &fields {
                let from = start + field.offset;
                let to = from + usize::from(field.length);
                values.push(value(
                    &mut builder,
                    field,
                    &bytes[from..to],
                    from,
                    encoding.as_ref(),
                )?);
            }
            let node = builder.push(
                NodeType::GROUP,
                span(start, start + record_length),
                vec![
                    (
                        "role".to_string(),
                        AttributeValue::Text("record".to_string()),
                    ),
                    ("deleted".to_string(), AttributeValue::Flag(deleted)),
                    (
                        "flag_ok".to_string(),
                        AttributeValue::Flag(matches!(record[0], b' ' | b'*')),
                    ),
                ],
                &values,
            )?;
            children.push(node);
            records.push(DbfRecord { node, deleted });
        }

        let mut attributes: Attributes = vec![(
            "role".to_string(),
            AttributeValue::Text("dbase".to_string()),
        )];
        if let Some(encoding) = &encoding {
            attributes.push((
                "encoding".to_string(),
                AttributeValue::Text(encoding_name(encoding)),
            ));
        }
        let body = builder.push(NodeType::GROUP, span(0, bytes.len()), attributes, &children)?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text("code:dbase".to_string()),
            )],
            &[body],
        )?;
        Ok(Dbf {
            tree: builder.finish(root)?,
            version,
            last_update,
            encoding,
            fields,
            records,
        })
    }
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

fn integer(
    builder: &mut TreeBuilder,
    start: usize,
    end: usize,
    value: i64,
) -> Result<NodeId, ShapefileError> {
    Ok(builder.push_leaf(
        NodeType::NUMBER,
        span(start, end),
        vec![("value".to_string(), AttributeValue::Integer(value))],
    )?)
}

fn encoding_name(encoding: &DbfEncoding) -> String {
    match encoding {
        DbfEncoding::Utf8 => "UTF-8".to_string(),
        DbfEncoding::Windows1252 => "windows-1252".to_string(),
        DbfEncoding::Latin1 => "ISO-8859-1".to_string(),
        DbfEncoding::Other(name) => name.clone(),
    }
}

/// Text in the table's encoding, or as ASCII when the encoding is unknown;
/// `None` when the bytes cannot be read that way.
fn decode(bytes: &[u8], encoding: Option<&DbfEncoding>) -> Option<String> {
    match encoding {
        Some(encoding) => encoding.decode(bytes),
        None => bytes
            .is_ascii()
            .then(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}

/// A date as YYYY-MM-DD, when the parts make one in the Gregorian calendar.
fn date_of(year: u32, month: u32, day: u32) -> Option<String> {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (1..=days)
        .contains(&day)
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// One value as a leaf over its field's bytes.
fn value(
    builder: &mut TreeBuilder,
    field: &DbfField,
    raw: &[u8],
    from: usize,
    encoding: Option<&DbfEncoding>,
) -> Result<NodeId, ShapefileError> {
    let at = span(from, from + raw.len());
    let blank = raw.iter().all(|&b| b == b' ' || b == 0);
    let ascii = || {
        std::str::from_utf8(raw)
            .ok()
            .map(|text| text.trim_matches(|c| c == ' ' || c == '\0'))
    };
    let leaf = |builder: &mut TreeBuilder, node_type, attributes: Attributes| {
        builder.push_leaf(node_type, at, attributes)
    };
    let node = match field.field_type {
        DbfFieldType::Numeric | DbfFieldType::Float if blank => {
            leaf(builder, NodeType::NULL, vec![])?
        }
        DbfFieldType::Numeric | DbfFieldType::Float => {
            let text = ascii().unwrap_or_default();
            leaf(
                builder,
                NodeType::NUMBER,
                vec![
                    ("value".to_string(), AttributeValue::Text(text.to_string())),
                    (
                        "number_ok".to_string(),
                        AttributeValue::Flag(text.parse::<f64>().is_ok()),
                    ),
                ],
            )?
        }
        DbfFieldType::Logical => match raw.first() {
            Some(b'T' | b't' | b'Y' | b'y') => leaf(
                builder,
                NodeType::BOOLEAN,
                vec![("value".to_string(), AttributeValue::Flag(true))],
            )?,
            Some(b'F' | b'f' | b'N' | b'n') => leaf(
                builder,
                NodeType::BOOLEAN,
                vec![("value".to_string(), AttributeValue::Flag(false))],
            )?,
            _ => leaf(builder, NodeType::NULL, vec![])?,
        },
        DbfFieldType::Date if blank => leaf(builder, NodeType::NULL, vec![])?,
        DbfFieldType::Date => {
            let parts = (raw.len() == 8 && raw.iter().all(u8::is_ascii_digit)).then(|| {
                let number = |range: std::ops::Range<usize>| {
                    std::str::from_utf8(&raw[range])
                        .expect("digits")
                        .parse::<u32>()
                        .expect("digits")
                };
                date_of(number(0..4), number(4..6), number(6..8))
            });
            let mut attributes = vec![(
                "date_ok".to_string(),
                AttributeValue::Flag(matches!(parts, Some(Some(_)))),
            )];
            if let Some(Some(date)) = parts {
                attributes.push(("value".to_string(), AttributeValue::Text(date)));
            }
            leaf(builder, NodeType::STRING, attributes)?
        }
        _ => {
            let end = raw
                .iter()
                .rposition(|&b| b != b' ' && b != 0)
                .map_or(0, |last| last + 1);
            let attributes = decode(&raw[..end], encoding)
                .map(|text| vec![("value".to_string(), AttributeValue::Text(text))])
                .unwrap_or_default();
            leaf(builder, NodeType::STRING, attributes)?
        }
    };
    Ok(node)
}

#[cfg(test)]
mod tests {
    use super::DbfParser;
    use crate::{DbfEncoding, DbfFieldType, ShapefileError};
    use uast_core::{AttributeValue, NodeType};

    /// A table of fields (name, type, length, decimals) and rows of raw values.
    fn table(fields: &[(&str, u8, u8, u8)], rows: &[(u8, &[&[u8]])], driver: u8) -> Vec<u8> {
        let record_length = 1 + fields.iter().map(|f| usize::from(f.2)).sum::<usize>();
        let header_length = 32 + 32 * fields.len() + 1;
        let mut bytes = vec![0x03, 126, 11, 9];
        bytes.extend((rows.len() as u32).to_le_bytes());
        bytes.extend((header_length as u16).to_le_bytes());
        bytes.extend((record_length as u16).to_le_bytes());
        bytes.extend([0u8; 17]);
        bytes.push(driver);
        bytes.extend([0u8; 2]);
        for (name, kind, length, decimals) in fields {
            let mut descriptor = [0u8; 32];
            descriptor[..name.len()].copy_from_slice(name.as_bytes());
            descriptor[11] = *kind;
            descriptor[16] = *length;
            descriptor[17] = *decimals;
            bytes.extend(descriptor);
        }
        bytes.push(0x0D);
        for (flag, values) in rows {
            bytes.push(*flag);
            for (value, field) in values.iter().zip(fields) {
                let mut padded = value.to_vec();
                padded.resize(usize::from(field.2), b' ');
                bytes.extend(padded);
            }
        }
        bytes.push(0x1A);
        bytes
    }

    #[test]
    fn names_are_decoded_and_dates_checked() {
        let mut bytes = table(
            &[("CAFE", b'D', 8, 0)],
            &[(b' ', &[b"20260230"]), (b' ', &[b"20240229"])],
            0x57,
        );
        bytes[32 + 3] = 0xC9; // CAF\xC9 in windows-1252
        let dbf = DbfParser::parse(&bytes, None).expect("the table reads");
        assert_eq!(dbf.fields[0].name.as_deref(), Some("CAF\u{c9}"));
        let tree = &dbf.tree;
        let date_ok = |record: usize| {
            let leaf = tree.node(dbf.records[record].node).children[0];
            tree.node(leaf).attribute("date_ok").cloned()
        };
        assert_eq!(
            date_ok(0),
            Some(AttributeValue::Flag(false)),
            "February 30th"
        );
        assert_eq!(date_ok(1), Some(AttributeValue::Flag(true)), "a leap day");

        let unknown = DbfParser::parse(
            &{
                let mut b = bytes.clone();
                b[29] = 0;
                b
            },
            None,
        )
        .expect("the table reads");
        assert_eq!(unknown.fields[0].name, None);
    }

    #[test]
    fn values_become_typed_leaves() {
        let fields = [
            ("NAME", b'C', 10, 0),
            ("POP", b'N', 8, 0),
            ("CAPITAL", b'L', 1, 0),
            ("FOUNDED", b'D', 8, 0),
        ];
        let bytes = table(
            &fields,
            &[
                (b' ', &[b"Caf\xe9", b"  123456", b"T", b"18500704"]),
                (b'*', &[b"", b"", b"?", b""]),
            ],
            0x57,
        );
        let dbf = DbfParser::parse(&bytes, None).expect("the table reads");
        dbf.tree.check().expect("the tree is well formed");
        assert_eq!(dbf.version, 0x03);
        assert_eq!(dbf.last_update.as_deref(), Some("2026-11-09"));
        assert_eq!(dbf.encoding, Some(DbfEncoding::Windows1252));
        assert_eq!(dbf.fields.len(), 4);
        assert_eq!(dbf.fields[1].field_type, DbfFieldType::Numeric);
        assert_eq!(dbf.fields[1].offset, 11);
        assert_eq!(dbf.records.len(), 2);
        assert!(!dbf.records[0].deleted && dbf.records[1].deleted);

        let tree = &dbf.tree;
        let first = &tree.node(dbf.records[0].node).children;
        let value = |id| tree.node(id).attribute("value").cloned();
        assert_eq!(
            value(first[0]),
            Some(AttributeValue::Text("Café".to_string()))
        );
        assert_eq!(tree.node(first[1]).node_type, NodeType::NUMBER);
        assert_eq!(
            value(first[1]),
            Some(AttributeValue::Text("123456".to_string()))
        );
        assert_eq!(value(first[2]), Some(AttributeValue::Flag(true)));
        assert_eq!(
            value(first[3]),
            Some(AttributeValue::Text("1850-07-04".to_string()))
        );

        let second = &tree.node(dbf.records[1].node).children;
        for blank in &second[1..] {
            assert_eq!(tree.node(*blank).node_type, NodeType::NULL);
        }
        let header = tree.node(tree.body().unwrap()).children[0];
        assert_eq!(
            tree.node(header).attribute("record_length_ok"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn a_cpg_overrides_the_driver_and_undecodable_text_keeps_its_span() {
        let bytes = table(&[("NAME", b'C', 6, 0)], &[(b' ', &[b"Caf\xe9"])], 0x57);
        let dbf = DbfParser::parse(&bytes, Some(DbfEncoding::Utf8)).unwrap();
        let leaf = dbf.tree.node(dbf.records[0].node).children[0];
        assert_eq!(dbf.tree.node(leaf).attribute("value"), None);
        assert_eq!(dbf.tree.node(leaf).span.len(), 6);
    }

    #[test]
    fn a_short_table_is_refused() {
        let mut bytes = table(&[("NAME", b'C', 6, 0)], &[(b' ', &[b"x"])], 0);
        // Claim a million records.
        bytes[4..8].copy_from_slice(&1_000_000u32.to_le_bytes());
        assert!(matches!(
            DbfParser::parse(&bytes, None),
            Err(ShapefileError::Truncated { .. })
        ));
        let mut unterminated = table(&[("NAME", b'C', 6, 0)], &[], 0);
        unterminated[64] = b'X';
        assert!(matches!(
            DbfParser::parse(&unterminated, None),
            Err(ShapefileError::BadHeader { .. })
        ));
    }
}
