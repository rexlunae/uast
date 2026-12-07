use crate::{HeaderError, PmTilesCompression, PmTilesHeader, PmTilesTileType};
use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, Envelope, GeoNode, NodeId, NodeType, Position, Span, TreeBuilder,
};

/// The header's length.
const HEADER_LENGTH: usize = 127;

/// A reader for a PMTiles archive's header.
///
/// Every field is a `Number` leaf over its bytes; the bounds are an `Envelope`
/// and the centre a `Position`. Given the whole archive, the reader checks that
/// each section lies inside it (`sections_ok`); it always checks that the zooms
/// are in order (`zoom_ok`) and that the centre is inside the bounds
/// (`contains_ok`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PmTilesParser;

impl PmTilesParser {
    /// Reads the header from the start of an archive, or from the header alone.
    pub fn parse(bytes: &[u8]) -> Result<PmTilesHeader, HeaderError> {
        if bytes.len() < HEADER_LENGTH {
            return Err(HeaderError::Truncated {
                offset: bytes.len(),
                needed: HEADER_LENGTH - bytes.len(),
            });
        }
        if &bytes[..7] != b"PMTiles" || bytes[7] != 3 {
            return Err(HeaderError::BadMagic {
                expected: "PMTiles version 3",
            });
        }
        let mut builder = TreeBuilder::new();
        let mut children = vec![builder.push_leaf(
            NodeType::STRING,
            span(0, 7),
            vec![(
                "value".to_string(),
                AttributeValue::Text("PMTiles".to_string()),
            )],
        )?];
        let leaf = |builder: &mut TreeBuilder, at: usize, length: usize, value: AttributeValue| {
            builder.push_leaf(
                NodeType::NUMBER,
                span(at, at + length),
                vec![("value".to_string(), value)],
            )
        };
        // A count past `i64` keeps its digits rather than wrapping.
        let count = |value: u64| {
            i64::try_from(value).map_or_else(
                |_| AttributeValue::Text(value.to_string()),
                AttributeValue::Integer,
            )
        };
        let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8"));
        let i32_at = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4"));
        children.push(leaf(&mut builder, 7, 1, AttributeValue::Integer(3))?);
        let mut words = [0u64; 11];
        for (index, word) in words.iter_mut().enumerate() {
            let at = 8 + index * 8;
            *word = u64_at(at);
            children.push(leaf(&mut builder, at, 8, count(*word))?);
        }
        for (at, &byte) in bytes.iter().enumerate().take(102).skip(96) {
            children.push(leaf(
                &mut builder,
                at,
                1,
                AttributeValue::Integer(byte.into()),
            )?);
        }
        let degrees = |at: usize| f64::from(i32_at(at)) / 1e7;
        let corner = |builder: &mut TreeBuilder, at: usize| -> Result<NodeId, HeaderError> {
            let x = leaf(builder, at, 4, AttributeValue::Integer(i32_at(at).into()))?;
            let y = leaf(
                builder,
                at + 4,
                4,
                AttributeValue::Integer(i32_at(at + 4).into()),
            )?;
            Ok(builder.push(
                GeoNode::Position.node_type(),
                span(at, at + 8),
                Vec::new(),
                &[x, y],
            )?)
        };
        let south_west = corner(&mut builder, 102)?;
        let north_east = corner(&mut builder, 110)?;
        let bounds = Envelope::new(
            Position::xy(degrees(102), degrees(106)),
            Position::xy(degrees(110), degrees(114)),
        )
        .expect("two-dimensional corners");
        let center = Position::xy(degrees(119), degrees(123));
        children.push(builder.push(
            GeoNode::Envelope.node_type(),
            span(102, 118),
            vec![(
                "contains_ok".to_string(),
                AttributeValue::Flag(bounds.contains(&center)),
            )],
            &[south_west, north_east],
        )?);
        children.push(leaf(
            &mut builder,
            118,
            1,
            AttributeValue::Integer(bytes[118].into()),
        )?);
        children.push(corner(&mut builder, 119)?);

        let sections = [
            (words[0], words[1]),
            (words[2], words[3]),
            (words[4], words[5]),
            (words[6], words[7]),
        ];
        let mut attributes = vec![
            (
                "role".to_string(),
                AttributeValue::Text("pmtiles-header".to_string()),
            ),
            (
                "zoom_ok".to_string(),
                AttributeValue::Flag(bytes[100] <= bytes[101]),
            ),
        ];
        let tile_type = PmTilesTileType::of_code(bytes[99]);
        let tile_compression = PmTilesCompression::of_code(bytes[98]);
        if let Some(tile_type) = tile_type {
            attributes.push((
                "tile_type".to_string(),
                AttributeValue::Text(tile_type.name().to_string()),
            ));
        }
        if let Some(compression) = tile_compression {
            attributes.push((
                "tile_compression".to_string(),
                AttributeValue::Text(compression.name().to_string()),
            ));
        }
        // A header read alone cannot say whether the sections fit.
        if bytes.len() > HEADER_LENGTH {
            let fits = sections.iter().all(|&(offset, length)| {
                offset
                    .checked_add(length)
                    .is_some_and(|end| end <= bytes.len() as u64)
            });
            attributes.push(("sections_ok".to_string(), AttributeValue::Flag(fits)));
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
                AttributeValue::Text("code:pmtiles".to_string()),
            )],
            &[body],
        )?;
        Ok(PmTilesHeader {
            tree: builder.finish(root)?,
            version: 3,
            root_directory: sections[0],
            metadata: sections[1],
            leaf_directories: sections[2],
            tile_data: sections[3],
            addressed_tiles: words[8],
            tile_entries: words[9],
            tile_contents: words[10],
            clustered: bytes[96] == 1,
            internal_compression: PmTilesCompression::of_code(bytes[97]),
            tile_compression,
            tile_type,
            min_zoom: bytes[100],
            max_zoom: bytes[101],
            bounds,
            center,
            center_zoom: bytes[118],
        })
    }
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

#[cfg(test)]
mod tests {
    use super::PmTilesParser;
    use crate::{HeaderError, PmTilesCompression, PmTilesHeader, PmTilesTileType};
    use uast_core::{AttributeValue, Node, Position};

    fn body_of(pm: &PmTilesHeader) -> &Node {
        pm.tree.node(pm.tree.body().unwrap())
    }

    fn header(min_zoom: u8, max_zoom: u8, center: (i32, i32)) -> Vec<u8> {
        let mut bytes = b"PMTiles\x03".to_vec();
        for word in [127u64, 100, 227, 50, 0, 0, 277, 1000, 10, 10, 9] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend([1, 2, 2, 1, min_zoom, max_zoom]);
        for value in [-1_800_000_000i32, -850_000_000, 1_800_000_000, 850_000_000] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(3);
        bytes.extend(center.0.to_le_bytes());
        bytes.extend(center.1.to_le_bytes());
        bytes
    }

    #[test]
    fn the_header_says_where_everything_is() {
        let mut bytes = header(0, 14, (115_000_000, 480_000_000));
        bytes.resize(1277, 0);
        let pm = PmTilesParser::parse(&bytes).expect("the header reads");
        pm.tree.check().expect("the tree is well formed");
        assert_eq!(pm.root_directory, (127, 100));
        assert_eq!(pm.tile_data, (277, 1000));
        assert_eq!((pm.min_zoom, pm.max_zoom), (0, 14));
        assert_eq!(pm.tile_type, Some(PmTilesTileType::Mvt));
        assert_eq!(pm.tile_compression, Some(PmTilesCompression::Gzip));
        assert_eq!(
            body_of(&pm).attribute("tile_type"),
            Some(&AttributeValue::Text("mvt".to_string()))
        );
        assert_eq!(pm.center, Position::xy(11.5, 48.0));
        assert_eq!(pm.bounds.max, Position::xy(180.0, 85.0));
        let body = pm.tree.node(pm.tree.body().unwrap());
        assert_eq!(
            body.attribute("sections_ok"),
            Some(&AttributeValue::Flag(true))
        );
        assert_eq!(body.attribute("zoom_ok"), Some(&AttributeValue::Flag(true)));
    }

    #[test]
    fn claims_that_do_not_hold_are_judged() {
        let mut bytes = header(9, 2, (0, 0));
        bytes.resize(500, 0);
        let pm = PmTilesParser::parse(&bytes).unwrap();
        let body = pm.tree.node(pm.tree.body().unwrap());
        assert_eq!(
            body.attribute("sections_ok"),
            Some(&AttributeValue::Flag(false))
        );
        assert_eq!(
            body.attribute("zoom_ok"),
            Some(&AttributeValue::Flag(false))
        );

        let mut unknown = header(0, 1, (0, 0));
        unknown[99] = 0;
        let unknown = PmTilesParser::parse(&unknown).unwrap();
        assert_eq!(unknown.tile_type, None);
        assert_eq!(body_of(&unknown).attribute("tile_type"), None);

        let alone = PmTilesParser::parse(&header(0, 1, (0, 0))).unwrap();
        let body = alone.tree.node(alone.tree.body().unwrap());
        assert_eq!(body.attribute("sections_ok"), None);
    }

    #[test]
    fn other_bytes_are_refused() {
        assert!(matches!(
            PmTilesParser::parse(b"PMTiles\x03"),
            Err(HeaderError::Truncated { .. })
        ));
        let mut v2 = header(0, 1, (0, 0));
        v2[7] = 2;
        assert!(matches!(
            PmTilesParser::parse(&v2),
            Err(HeaderError::BadMagic { .. })
        ));
    }
}
