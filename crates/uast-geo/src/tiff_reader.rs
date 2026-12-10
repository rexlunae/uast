//! The cursor a TIFF's header and directories are read with.

use crate::{Tiff, TiffDirectory, TiffEntry, TiffError, TiffFieldType};
use std::collections::HashSet;
use uast_core::{
    AttributeKey, AttributeValue, ByteOrder, NodeId, NodeType, Ordinate, Span, TreeBuilder,
};

/// How many directories the reader follows: a pyramid has a few dozen.
const DIRECTORY_LIMIT: usize = 1024;

type Attributes = Vec<(String, AttributeValue)>;

/// An entry's values: their leaves, as numbers, and as text.
type Values = (Vec<NodeId>, Vec<Ordinate>, Option<String>);

/// A cursor over a TIFF's bytes and the tree being built from them.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    order: ByteOrder,
    big: bool,
    builder: TreeBuilder,
    /// Nodes that are the body's children, by where they start.
    parts: Vec<(u64, NodeId)>,
    /// An entry's out-of-line values, waiting for the entry's node.
    pending: Option<(u64, u64, Vec<NodeId>)>,
}

impl<'a> Reader<'a> {
    /// Reads the file, naming its tree `code:geotiff` when it is read for its
    /// georeferencing and `code:tiff` otherwise.
    pub(crate) fn read(bytes: &'a [u8], georeferenced: bool) -> Result<Tiff, TiffError> {
        let order = match bytes.get(..2) {
            Some(b"II") => ByteOrder::Little,
            Some(b"MM") => ByteOrder::Big,
            Some(_) => {
                return Err(TiffError::BadHeader {
                    offset: 0,
                    expected: "the byte order mark II or MM",
                });
            }
            None => {
                return Err(TiffError::Truncated {
                    offset: 0,
                    needed: 8,
                });
            }
        };
        let mut reader = Self {
            bytes,
            order,
            big: false,
            builder: TreeBuilder::new(),
            parts: Vec::new(),
            pending: None,
        };
        reader.room(0, 8)?;
        let mark = reader.builder.push_leaf(
            NodeType::STRING,
            span(0, 2),
            vec![(
                "value".to_string(),
                AttributeValue::Text(String::from_utf8_lossy(&bytes[..2]).into_owned()),
            )],
        )?;
        let version = reader.u16(2)?;
        let mut header = vec![mark, reader.integer(2, 2, version.into())?];
        let first = match version {
            42 => {
                let first = reader.u32(4)?;
                header.push(reader.integer(4, 4, first.into())?);
                u64::from(first)
            }
            43 => {
                reader.big = true;
                reader.room(0, 16)?;
                let (size, reserved) = (reader.u16(4)?, reader.u16(6)?);
                if size != 8 || reserved != 0 {
                    return Err(TiffError::BadHeader {
                        offset: 4,
                        expected: "BigTIFF's offset size 8 and a reserved 0",
                    });
                }
                header.push(reader.integer(4, 2, 8)?);
                header.push(reader.integer(6, 2, 0)?);
                let first = reader.u64(8)?;
                header.push(reader.integer(8, 8, first as i64)?);
                first
            }
            _ => {
                return Err(TiffError::BadHeader {
                    offset: 2,
                    expected: "the version 42 (TIFF) or 43 (BigTIFF)",
                });
            }
        };
        let header_length = if reader.big { 16 } else { 8 };
        let header = reader.builder.push(
            NodeType::GROUP,
            span(0, header_length),
            vec![
                (
                    "role".to_string(),
                    AttributeValue::Text("header".to_string()),
                ),
                (
                    AttributeKey::ByteOrder.into(),
                    AttributeValue::Text(order.name().to_string()),
                ),
            ],
            &header,
        )?;
        reader.parts.push((0, header));

        let mut directories = Vec::new();
        let mut seen = HashSet::new();
        let mut next = first;
        while next != 0 {
            if !seen.insert(next) || directories.len() >= DIRECTORY_LIMIT {
                return Err(TiffError::DirectoryLoop { offset: next });
            }
            let (directory, following) = reader.directory(next)?;
            directories.push(directory);
            next = following;
        }

        reader.parts.sort_by_key(|(start, _)| *start);
        let children: Vec<NodeId> = reader.parts.iter().map(|(_, node)| *node).collect();
        let body = reader.builder.push(
            NodeType::GROUP,
            span(0, bytes.len() as u64),
            vec![("role".to_string(), AttributeValue::Text("tiff".to_string()))],
            &children,
        )?;
        let root = reader.builder.push(
            NodeType::ROOT,
            span(0, bytes.len() as u64),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(
                    if georeferenced {
                        "code:geotiff"
                    } else {
                        "code:tiff"
                    }
                    .to_string(),
                ),
            )],
            &[body],
        )?;
        Ok(Tiff {
            tree: reader.builder.finish(root)?,
            byte_order: order,
            big: reader.big,
            directories,
        })
    }

    /// One directory: its count, its entries, and the offset of the next.
    fn directory(&mut self, offset: u64) -> Result<(TiffDirectory, u64), TiffError> {
        let (count_size, entry_size, next_size) = if self.big { (8, 20, 8) } else { (2, 12, 4) };
        self.room(offset, count_size)?;
        let count = if self.big {
            self.u64(offset)?
        } else {
            u64::from(self.u16(offset)?)
        };
        let length = count
            .checked_mul(entry_size)
            .and_then(|entries| entries.checked_add(count_size + next_size))
            .ok_or(TiffError::Truncated {
                offset,
                needed: u64::MAX,
            })?;
        self.room(offset, length)?;

        let mut children = vec![self.integer(offset, count_size, count as i64)?];
        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count {
            let at = offset + count_size + index * entry_size;
            let entry = self.entry(at)?;
            children.push(entry.node);
            entries.push(entry);
        }
        let next_at = offset + count_size + count * entry_size;
        let next = if self.big {
            self.u64(next_at)?
        } else {
            u64::from(self.u32(next_at)?)
        };
        children.push(self.integer(next_at, next_size, next as i64)?);
        let node = self.builder.push(
            NodeType::GROUP,
            span(offset, offset + length),
            vec![("role".to_string(), AttributeValue::Text("ifd".to_string()))],
            &children,
        )?;
        self.parts.push((offset, node));
        Ok((
            TiffDirectory {
                node,
                offset,
                entries,
            },
            next,
        ))
    }

    /// One entry: tag, type, count, and the value field, which holds the values
    /// when they fit and their offset when they do not.
    fn entry(&mut self, at: u64) -> Result<TiffEntry, TiffError> {
        let (count_size, field_size) = if self.big { (8, 8) } else { (4, 4) };
        let tag = self.u16(at)?;
        let code = self.u16(at + 2)?;
        let count = if self.big {
            self.u64(at + 4)?
        } else {
            u64::from(self.u32(at + 4)?)
        };
        let field_at = at + 4 + count_size;
        let mut children = vec![
            self.integer(at, 2, tag.into())?,
            self.integer(at + 2, 2, code.into())?,
            self.integer(at + 4, count_size, count as i64)?,
        ];
        let field_type = TiffFieldType::of_code(code);
        let length =
            match field_type {
                // A known type whose count overflows claims more bytes than any
                // file holds.
                Some(t) => Some(count.checked_mul(t.size() as u64).ok_or(
                    TiffError::Truncated {
                        offset: at + 4,
                        needed: u64::MAX,
                    },
                )?),
                None => None,
            };

        let mut numbers = Vec::new();
        let mut text = None;
        let mut out_of_line = false;
        match (field_type, length) {
            (Some(field_type), Some(length)) => {
                let values_at = if length <= field_size {
                    field_at
                } else {
                    let offset = if self.big {
                        self.u64(field_at)?
                    } else {
                        u64::from(self.u32(field_at)?)
                    };
                    children.push(self.integer(field_at, field_size, offset as i64)?);
                    out_of_line = true;
                    offset
                };
                self.room(values_at, length)?;
                let (leaves, read_numbers, read_text) =
                    self.values(values_at, field_type, count, length)?;
                numbers = read_numbers;
                text = read_text;
                if !out_of_line {
                    children.extend(leaves);
                } else {
                    // The values lie elsewhere; they are a part of their own,
                    // which says whose values it holds once the entry exists.
                    self.pending = Some((values_at, length, leaves));
                }
            }
            _ => {
                // An unknown type: the value field is kept as bytes.
                children.push(self.builder.push_leaf(
                    NodeType::GROUP,
                    span(field_at, field_at + field_size),
                    vec![(
                        "role".to_string(),
                        AttributeValue::Text("value-field".to_string()),
                    )],
                )?);
            }
        }

        let mut attributes: Attributes =
            vec![("tag".to_string(), AttributeValue::Integer(tag.into()))];
        if let Some(name) = tag_name(tag) {
            attributes.push((
                "tag_name".to_string(),
                AttributeValue::Text(name.to_string()),
            ));
        }
        let node = self.builder.push(
            NodeType::GROUP,
            span(at, field_at + field_size),
            attributes,
            &children,
        )?;
        if let Some((values_at, length, leaves)) = self.pending.take() {
            let values = self.builder.push(
                NodeType::GROUP,
                span(values_at, values_at + length),
                vec![
                    (
                        "role".to_string(),
                        AttributeValue::Text("values".to_string()),
                    ),
                    ("entry".to_string(), AttributeValue::NodeRef(node)),
                ],
                &leaves,
            )?;
            self.parts.push((values_at, values));
        }
        Ok(TiffEntry {
            node,
            tag,
            field_type,
            count,
            numbers,
            text,
        })
    }

    /// The values of an entry, as leaves and as numbers or text.
    fn values(
        &mut self,
        at: u64,
        field_type: TiffFieldType,
        count: u64,
        length: u64,
    ) -> Result<Values, TiffError> {
        if field_type.is_bytes() {
            let bytes = &self.bytes[at as usize..(at + length) as usize];
            let text = (field_type == TiffFieldType::Ascii).then(|| {
                let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
                String::from_utf8_lossy(trimmed).replace('\0', "|")
            });
            let mut attributes = Vec::new();
            if let Some(text) = &text {
                attributes.push(("value".to_string(), AttributeValue::Text(text.clone())));
            }
            let node_type = if text.is_some() {
                NodeType::STRING
            } else {
                NodeType::GROUP
            };
            let leaf = self
                .builder
                .push_leaf(node_type, span(at, at + length), attributes)?;
            return Ok((vec![leaf], Vec::new(), text));
        }
        if count > TiffEntry::VALUE_LIMIT {
            let leaf = self.builder.push_leaf(
                NodeType::GROUP,
                span(at, at + length),
                vec![("count".to_string(), AttributeValue::Integer(count as i64))],
            )?;
            return Ok((vec![leaf], Vec::new(), None));
        }
        let size = field_type.size() as u64;
        let mut leaves = Vec::with_capacity(count as usize);
        let mut numbers = Vec::with_capacity(count as usize);
        for index in 0..count {
            let start = at + index * size;
            let value = self.number(start, field_type)?;
            leaves.push(self.builder.push_leaf(
                NodeType::NUMBER,
                span(start, start + size),
                vec![("value".to_string(), AttributeValue::Text(value.to_string()))],
            )?);
            numbers.push(value);
        }
        Ok((leaves, numbers, None))
    }

    /// One numeric value: a rational as its quotient.
    fn number(&self, at: u64, field_type: TiffFieldType) -> Result<Ordinate, TiffError> {
        let value = match field_type {
            TiffFieldType::Short => f64::from(self.u16(at)?),
            TiffFieldType::SShort => f64::from(self.u16(at)? as i16),
            TiffFieldType::Long | TiffFieldType::Ifd => f64::from(self.u32(at)?),
            TiffFieldType::SLong => f64::from(self.u32(at)? as i32),
            TiffFieldType::Rational => f64::from(self.u32(at)?) / f64::from(self.u32(at + 4)?),
            TiffFieldType::SRational => {
                f64::from(self.u32(at)? as i32) / f64::from(self.u32(at + 4)? as i32)
            }
            TiffFieldType::Float => f64::from(f32::from_bits(self.u32(at)?)),
            TiffFieldType::Double => f64::from_bits(self.u64(at)?),
            TiffFieldType::Long8 | TiffFieldType::Ifd8 => self.u64(at)? as f64,
            TiffFieldType::SLong8 => self.u64(at)? as i64 as f64,
            TiffFieldType::SByte => f64::from(self.bytes[at as usize] as i8),
            TiffFieldType::Byte | TiffFieldType::Ascii | TiffFieldType::Undefined => {
                f64::from(self.bytes[at as usize])
            }
        };
        Ok(Ordinate::new(value))
    }

    // ----- bytes -----

    fn room(&self, at: u64, length: u64) -> Result<(), TiffError> {
        let end = at.saturating_add(length);
        let size = self.bytes.len() as u64;
        if end > size {
            return Err(TiffError::Truncated {
                offset: at,
                needed: end - size,
            });
        }
        Ok(())
    }

    fn slice(&self, at: u64, length: u64) -> Result<&'a [u8], TiffError> {
        self.room(at, length)?;
        Ok(&self.bytes[at as usize..(at + length) as usize])
    }

    fn u16(&self, at: u64) -> Result<u16, TiffError> {
        Ok(self.order.read_u16(self.slice(at, 2)?).expect("two bytes"))
    }

    fn u32(&self, at: u64) -> Result<u32, TiffError> {
        Ok(self.order.read_u32(self.slice(at, 4)?).expect("four bytes"))
    }

    fn u64(&self, at: u64) -> Result<u64, TiffError> {
        Ok(self
            .order
            .read_u64(self.slice(at, 8)?)
            .expect("eight bytes"))
    }

    fn integer(&mut self, at: u64, length: u64, value: i64) -> Result<NodeId, TiffError> {
        Ok(self.builder.push_leaf(
            NodeType::NUMBER,
            span(at, at + length),
            vec![("value".to_string(), AttributeValue::Integer(value))],
        )?)
    }
}

fn span(start: u64, end: u64) -> Span {
    Span::new(start, end).unwrap_or(Span::EMPTY)
}

/// The names of the tags a georeferenced TIFF's reader looks at.
fn tag_name(tag: u16) -> Option<&'static str> {
    Some(match tag {
        256 => "ImageWidth",
        257 => "ImageLength",
        258 => "BitsPerSample",
        259 => "Compression",
        262 => "PhotometricInterpretation",
        273 => "StripOffsets",
        277 => "SamplesPerPixel",
        278 => "RowsPerStrip",
        279 => "StripByteCounts",
        284 => "PlanarConfiguration",
        305 => "Software",
        306 => "DateTime",
        322 => "TileWidth",
        323 => "TileLength",
        324 => "TileOffsets",
        325 => "TileByteCounts",
        339 => "SampleFormat",
        33550 => "ModelPixelScaleTag",
        33922 => "ModelTiepointTag",
        34264 => "ModelTransformationTag",
        34735 => "GeoKeyDirectoryTag",
        34736 => "GeoDoubleParamsTag",
        34737 => "GeoAsciiParamsTag",
        42112 => "GDAL_METADATA",
        42113 => "GDAL_NODATA",
        _ => return None,
    })
}
