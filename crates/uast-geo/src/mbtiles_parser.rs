use crate::{HeaderError, MbTilesHeader, SqliteTextEncoding};
use serde::{Deserialize, Serialize};
use uast_core::{AttributeKey, AttributeValue, NodeType, Span, TreeBuilder};

/// The SQLite header's length.
const HEADER_LENGTH: usize = 100;

/// The bytes every SQLite 3 database starts with.
const MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// A reader for the SQLite header an MBTiles file starts with.
///
/// The magic is a `String` leaf; the page size, page count, text encoding and
/// application id are big-endian `Number` leaves over their bytes, each with a
/// `field` attribute; the bytes between them are left uncovered. The body
/// carries `application_id_ok`, and `page_count_ok` when the whole file is given
/// and its page count is current.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MbTilesParser;

impl MbTilesParser {
    /// Reads the header from the start of a file, or from the header alone.
    pub fn parse(bytes: &[u8]) -> Result<MbTilesHeader, HeaderError> {
        if bytes.len() < HEADER_LENGTH {
            return Err(HeaderError::Truncated {
                offset: bytes.len(),
                needed: HEADER_LENGTH - bytes.len(),
            });
        }
        if &bytes[..16] != MAGIC {
            return Err(HeaderError::BadMagic {
                expected: "an SQLite 3 database",
            });
        }
        let u16_at = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4"));
        let page_size = match u16_at(16) {
            1 => 65536,
            size => u32::from(size),
        };
        let page_count = u32_at(28);
        let page_size_ok = page_size.is_power_of_two() && (512..=65536).contains(&page_size);
        let text_encoding_code = u32_at(56);
        let text_encoding = SqliteTextEncoding::of_code(text_encoding_code);
        let application_id = u32_at(68);
        let application_id_ok = application_id == MbTilesHeader::APPLICATION_ID;

        let mut builder = TreeBuilder::new();
        let mut children = vec![builder.push_leaf(
            NodeType::STRING,
            span(0, 16),
            vec![(
                "value".to_string(),
                AttributeValue::Text("SQLite format 3".to_string()),
            )],
        )?];
        for (at, length, name, value) in [
            (16, 2, "page_size", page_size),
            (28, 4, "page_count", page_count),
            (56, 4, "text_encoding", text_encoding_code),
            (68, 4, "application_id", application_id),
        ] {
            children.push(builder.push_leaf(
                NodeType::NUMBER,
                span(at, at + length),
                vec![
                    ("field".to_string(), AttributeValue::Text(name.to_string())),
                    ("value".to_string(), AttributeValue::Integer(value.into())),
                ],
            )?);
        }

        let mut attributes = vec![
            (
                "application_id_ok".to_string(),
                AttributeValue::Flag(application_id_ok),
            ),
            (
                "page_size_ok".to_string(),
                AttributeValue::Flag(page_size_ok),
            ),
            (
                "role".to_string(),
                AttributeValue::Text("sqlite-header".to_string()),
            ),
        ];
        // A header read alone cannot say whether the page count fits the file,
        // and SQLite trusts the count only while the change counter (byte 24)
        // matches the version it is valid for (byte 92): a stale count is no
        // claim, so it is not judged.
        if bytes.len() > HEADER_LENGTH && u32_at(24) == u32_at(92) {
            let size = u64::from(page_size) * u64::from(page_count);
            attributes.insert(
                1,
                (
                    "page_count_ok".to_string(),
                    AttributeValue::Flag(size == bytes.len() as u64),
                ),
            );
        }
        let body = builder.push(
            NodeType::GROUP,
            span(0, HEADER_LENGTH),
            attributes,
            &children,
        )?;
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len()),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text("code:mbtiles".to_string()),
            )],
            &[body],
        )?;
        Ok(MbTilesHeader {
            tree: builder.finish(root)?,
            page_size,
            page_size_ok,
            page_count,
            text_encoding,
            application_id,
            application_id_ok,
        })
    }
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).expect("start precedes end")
}

#[cfg(test)]
mod tests {
    use super::MbTilesParser;
    use crate::{HeaderError, MbTilesHeader, SqliteTextEncoding};
    use uast_core::AttributeValue;

    /// A one-page database's header, as SQLite writes it after
    /// `PRAGMA application_id = 0x4d504258`.
    fn header(application_id: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; 4096];
        bytes[..16].copy_from_slice(b"SQLite format 3\0");
        bytes[16..18].copy_from_slice(&4096u16.to_be_bytes());
        bytes[18] = 1;
        bytes[19] = 1;
        bytes[21] = 64;
        bytes[22] = 32;
        bytes[23] = 32;
        bytes[28..32].copy_from_slice(&1u32.to_be_bytes());
        bytes[56..60].copy_from_slice(&1u32.to_be_bytes());
        bytes[68..72].copy_from_slice(&application_id.to_be_bytes());
        bytes
    }

    #[test]
    fn the_header_names_mbtiles() {
        let file = header(MbTilesHeader::APPLICATION_ID);
        let read = MbTilesParser::parse(&file).unwrap();
        read.tree.check().unwrap();
        assert_eq!(read.page_size, 4096);
        assert_eq!(read.page_count, 1);
        assert_eq!(read.text_encoding, Some(SqliteTextEncoding::Utf8));
        assert!(read.page_size_ok);
        assert!(read.application_id_ok);
        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(
            body.attribute("page_count_ok"),
            Some(&AttributeValue::Flag(true))
        );
        assert_eq!(body.children.len(), 5);
        assert_eq!(read.tree.node(body.children[4]).span.start, 68);
    }

    #[test]
    fn a_plain_database_is_read_with_a_verdict() {
        let mut odd = header(0);
        odd[16..18].copy_from_slice(&1000u16.to_be_bytes());
        odd[59] = 9;
        let read = MbTilesParser::parse(&odd[..100]).unwrap();
        assert!(!read.application_id_ok);
        assert!(!read.page_size_ok);
        assert_eq!(read.text_encoding, None);
        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(body.attribute("page_count_ok"), None);
    }

    #[test]
    fn a_stale_page_count_is_not_judged() {
        // The change counter has moved past the version the count is valid
        // for, so the count of 0 is no claim about the one-page file.
        let mut stale = header(MbTilesHeader::APPLICATION_ID);
        stale[28..32].copy_from_slice(&0u32.to_be_bytes());
        stale[27] = 2;
        stale[95] = 1;
        let read = MbTilesParser::parse(&stale).unwrap();
        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(body.attribute("page_count_ok"), None);
        // With the counters matching, the same count is judged and fails.
        stale[95] = 2;
        let read = MbTilesParser::parse(&stale).unwrap();
        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(
            body.attribute("page_count_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn other_bytes_are_refused() {
        assert!(matches!(
            MbTilesParser::parse(&[0; 100]),
            Err(HeaderError::BadMagic { .. })
        ));
        assert!(matches!(
            MbTilesParser::parse(b"SQLite format 3\0"),
            Err(HeaderError::Truncated { .. })
        ));
    }
}
