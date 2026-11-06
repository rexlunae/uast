//! The metadata blocks every squashfs table is made of.

use std::collections::HashMap;
use std::io::{Read, Seek};

use crate::disk_source::Source;
use crate::{DiskError, SquashfsCompression};

/// The most bytes one metadata block holds once decompressed.
pub(crate) const METADATA_BYTES: usize = 8192;

/// The error for a metadata block this reader cannot decompress.
pub(crate) const UNDECODED: DiskError = DiskError::Unsupported {
    what: "metadata compressed with a compressor this reader does not decode",
};

/// A position in a table of metadata blocks: the block's address in the image, and an offset
/// into that block once it is decompressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Position {
    pub block: u64,
    pub offset: usize,
}

impl Position {
    /// The position a metadata reference names, relative to a table's start.
    ///
    /// A reference packs the block's offset from the table start into its upper bits and the
    /// offset within the decompressed block into its low sixteen.
    pub(crate) fn of_reference(table: u64, reference: u64) -> Self {
        Self {
            block: table + (reference >> 16),
            offset: (reference & 0xFFFF) as usize,
        }
    }
}

/// Reads through metadata blocks, decompressing each one once.
///
/// A metadata block is a two-byte header — bit 15 set when the block is stored as it is, and the
/// stored length in the low fifteen bits — then that many bytes. Tables are runs of these blocks
/// back to back, and a structure may straddle two of them, so reading is done through a position
/// that moves on to the next block when one runs out.
pub(crate) struct Metadata<'a, R> {
    source: &'a mut Source<R>,
    compression: SquashfsCompression,
    /// Each block's decompressed bytes and where the next block starts.
    blocks: HashMap<u64, (Vec<u8>, u64)>,
}

impl<'a, R: Read + Seek> Metadata<'a, R> {
    pub(crate) fn new(source: &'a mut Source<R>, compression: SquashfsCompression) -> Self {
        Self {
            source,
            compression,
            blocks: HashMap::new(),
        }
    }

    /// The source the blocks are read from.
    pub(crate) fn source(&mut self) -> &mut Source<R> {
        self.source
    }

    /// `count` bytes from `position`, which moves past them.
    pub(crate) fn read(
        &mut self,
        position: &mut Position,
        count: usize,
    ) -> Result<Vec<u8>, DiskError> {
        let mut bytes = Vec::with_capacity(count.min(METADATA_BYTES));
        while bytes.len() < count {
            let (block, next) = self.block(position.block)?;
            if position.offset >= block.len() {
                if position.offset > block.len() {
                    return Err(DiskError::OutOfBounds {
                        what: "metadata reference",
                        offset: position.block,
                        length: position.offset as u64,
                    });
                }
                position.block = next;
                position.offset = 0;
                continue;
            }
            let take = (count - bytes.len()).min(block.len() - position.offset);
            bytes.extend_from_slice(&block[position.offset..position.offset + take]);
            position.offset += take;
        }

        Ok(bytes)
    }

    /// A little-endian 16-bit field.
    pub(crate) fn u16(&mut self, position: &mut Position) -> Result<u16, DiskError> {
        let bytes = self.read(position, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// A little-endian 32-bit field.
    pub(crate) fn u32(&mut self, position: &mut Position) -> Result<u32, DiskError> {
        let bytes = self.read(position, 4)?;
        Ok(u32::from_le_bytes(bytes[..4].try_into().unwrap_or([0; 4])))
    }

    /// A little-endian 64-bit field.
    pub(crate) fn u64(&mut self, position: &mut Position) -> Result<u64, DiskError> {
        let bytes = self.read(position, 8)?;
        Ok(u64::from_le_bytes(bytes[..8].try_into().unwrap_or([0; 8])))
    }

    /// One block's decompressed bytes and where the next block starts.
    fn block(&mut self, at: u64) -> Result<(&[u8], u64), DiskError> {
        if !self.blocks.contains_key(&at) {
            let header = self.source.bytes_at(at, 2, "metadata block header")?;
            let word = u16::from_le_bytes([header[0], header[1]]);
            let stored = u64::from(word & 0x7FFF);
            if stored == 0 {
                return Err(DiskError::Unknown {
                    what: "metadata block length",
                    value: 0,
                });
            }
            let raw = self.source.bytes_at(at + 2, stored, "metadata block")?;
            let bytes = if word & 0x8000 != 0 {
                raw
            } else {
                decompress(self.compression, &raw, METADATA_BYTES)?
            };
            self.blocks.insert(at, (bytes, at + 2 + stored));
        }

        let (bytes, next) = &self.blocks[&at];
        Ok((bytes, *next))
    }
}

/// Decompresses one block, which may not grow past `limit` bytes.
pub(crate) fn decompress(
    compression: SquashfsCompression,
    bytes: &[u8],
    limit: usize,
) -> Result<Vec<u8>, DiskError> {
    if !compression.is_decodable() {
        return Err(UNDECODED);
    }

    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, limit).map_err(|_| {
        DiskError::Undecodable {
            what: "deflate stream",
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Metadata, Position};
    use crate::SquashfsCompression;
    use crate::disk_source::Source;
    use std::io::Cursor;

    /// Two uncompressed metadata blocks, back to back.
    fn blocks(first: &[u8], second: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for block in [first, second] {
            bytes.extend_from_slice(&(0x8000u16 | block.len() as u16).to_le_bytes());
            bytes.extend_from_slice(block);
        }
        bytes
    }

    #[test]
    fn a_read_straddles_two_blocks() {
        let bytes = blocks(&[1, 2, 3], &[4, 5, 6]);
        let mut source = Source::open(Cursor::new(&bytes)).expect("a source");
        let mut metadata = Metadata::new(&mut source, SquashfsCompression::Gzip);

        let mut position = Position {
            block: 0,
            offset: 1,
        };
        assert_eq!(metadata.read(&mut position, 4), Ok(vec![2, 3, 4, 5]));
        assert_eq!(
            position,
            Position {
                block: 5,
                offset: 2
            }
        );
        assert_eq!(metadata.read(&mut position, 1), Ok(vec![6]));
        assert!(metadata.read(&mut position, 1).is_err());
    }

    #[test]
    fn a_reference_is_a_block_and_an_offset() {
        assert_eq!(
            Position::of_reference(1000, (24 << 16) | 7),
            Position {
                block: 1024,
                offset: 7
            }
        );
    }

    #[test]
    fn a_compressed_block_is_inflated_and_an_unknown_compressor_is_refused() {
        // "squash" deflated by zlib at level 6.
        let stream = miniz_oxide::deflate::compress_to_vec_zlib(b"squash", 6);
        let mut bytes = (stream.len() as u16).to_le_bytes().to_vec();
        bytes.extend_from_slice(&stream);

        let mut source = Source::open(Cursor::new(&bytes)).expect("a source");
        let mut metadata = Metadata::new(&mut source, SquashfsCompression::Gzip);
        let mut position = Position {
            block: 0,
            offset: 0,
        };
        assert_eq!(metadata.read(&mut position, 6), Ok(b"squash".to_vec()));

        let mut source = Source::open(Cursor::new(&bytes)).expect("a source");
        let mut metadata = Metadata::new(&mut source, SquashfsCompression::Zstd);
        let mut position = Position {
            block: 0,
            offset: 0,
        };
        assert_eq!(metadata.read(&mut position, 6), Err(super::UNDECODED));
    }
}
