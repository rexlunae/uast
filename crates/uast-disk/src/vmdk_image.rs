//! One file of a VMDK disk, read into the parts it declares.

use std::io::{Read, Seek};

use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder, Uast, VmdkNode};

use crate::disk_source::{MAX_STRUCTURE_BYTES, Source};
use crate::{
    DiskError, VmdkDescriptor, VmdkExtent, VmdkGrain, VmdkGrainState, VmdkGrainTable, VmdkHeader,
};

/// The largest grain this reader accepts, which is also what bounds one grain's read.
const MAX_GRAIN_BYTES: u64 = 256 << 20;
/// How many bytes a compressed grain's marker takes before its stream: a sector number and a
/// length.
const MARKER_BYTES: u64 = 12;

/// One file of a VMDK disk: a sparse extent, a descriptor, or a sparse extent carrying its own
/// descriptor.
///
/// The family states a disk in two layers. The **descriptor** is text: it names the disk's
/// shape and the extent files that hold it, in order. A **sparse extent** is binary: a header,
/// a grain directory naming grain tables, and the grains those tables map. A monolithic sparse
/// disk is one file holding both; a flat or split disk is a descriptor beside its extents. This
/// reads whichever one file it is given, and the descriptor's extent lines say which other
/// files the disk needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkImage {
    /// The sparse extent's header, when the file is a sparse extent.
    pub header: Option<VmdkHeader>,
    /// The descriptor, whether it is the whole file or embedded in a sparse extent.
    pub descriptor: Option<VmdkDescriptor>,
    /// The grain tables, in directory order, when the file is a sparse extent.
    pub grain_tables: Vec<VmdkGrainTable>,
    /// Whether the redundant grain tables map every grain as the primary ones do, when the
    /// extent keeps a redundant copy.
    pub redundant_ok: Option<bool>,
    /// How long the file is.
    pub file_bytes: u64,
}

impl VmdkImage {
    /// Reads one file of a VMDK disk.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Self, DiskError> {
        let mut source = Source::open(reader)?;
        let file_bytes = source.length();
        let head = source.bytes_at(0, file_bytes.min(VmdkHeader::BYTES), "header")?;

        if !head.starts_with(&VmdkHeader::MAGIC) {
            // Not a sparse extent: a descriptor is a small text file, and anything else is not
            // this format.
            if !head.starts_with(VmdkDescriptor::FIRST_LINE.as_bytes()) {
                return Err(DiskError::BadMagic {
                    expected: "KDMV or a descriptor",
                    found: [0, 1, 2, 3].map(|at| head.get(at).copied().unwrap_or(0)),
                });
            }
            let text = source.bytes_at(0, file_bytes, "descriptor")?;
            let descriptor = VmdkDescriptor::parse(&String::from_utf8_lossy(&text))?;

            return Ok(Self {
                header: None,
                descriptor: Some(descriptor),
                grain_tables: Vec::new(),
                redundant_ok: None,
                file_bytes,
            });
        }

        let header = VmdkHeader::parse(&head)?;
        check(&header)?;
        let descriptor = embedded_descriptor(&mut source, &header)?;
        let directory_offset = directory_offset(&mut source, &header)?;
        let grain_tables = grain_tables_of(&mut source, &header, directory_offset)?;
        let redundant_ok = redundant_check(&mut source, &header, &grain_tables)?;

        Ok(Self {
            header: Some(header),
            descriptor,
            grain_tables,
            redundant_ok,
            file_bytes,
        })
    }

    /// How large the disk is, in bytes: from the extent's capacity, or else the descriptor's
    /// extents added up.
    pub fn virtual_bytes(&self) -> u64 {
        match (&self.header, &self.descriptor) {
            (Some(header), _) => header.capacity.saturating_mul(512),
            (None, Some(descriptor)) => descriptor.virtual_bytes(),
            (None, None) => 0,
        }
    }

    /// How many bytes one grain covers, when the file is a sparse extent.
    pub fn grain_bytes(&self) -> Option<u64> {
        self.header.as_ref().map(VmdkHeader::grain_bytes)
    }

    /// The extents the descriptor names, when there is a descriptor.
    pub fn extents(&self) -> &[VmdkExtent] {
        self.descriptor
            .as_ref()
            .map_or(&[], |descriptor| descriptor.extents.as_slice())
    }

    /// Whether the embedded descriptor's extents add up to the capacity the header states.
    ///
    /// A monolithic sparse extent states its size twice — once in binary, once in its own
    /// descriptor's extent line — so the claim is kept with its verdict.
    pub fn capacity_ok(&self) -> Option<bool> {
        let header = self.header.as_ref()?;
        let descriptor = self.descriptor.as_ref()?;
        Some(descriptor.virtual_bytes() == header.capacity.saturating_mul(512))
    }

    /// How many grains this file holds bytes for.
    pub fn present(&self) -> usize {
        self.grain_tables.iter().map(VmdkGrainTable::present).sum()
    }

    /// What one grain is, by its number on the disk.
    pub fn grain_state(&self, index: u64) -> Option<VmdkGrainState> {
        let header = self.header.as_ref()?;
        if index >= header.capacity.div_ceil(header.grain_sectors) {
            return None;
        }
        let table = usize::try_from(index / header.grains_per_table()).ok()?;
        let table = self.grain_tables.get(table)?;

        Some(match self.grain(table, index) {
            Some(grain) => grain.state,
            None => self.unwritten(),
        })
    }

    /// The bytes of one range of the disk, as this file holds them.
    ///
    /// A sparse extent's uncompressed grains are read; a zero or unwritten grain reads as
    /// zeros when nothing is beneath the disk. A compressed grain, a grain that belongs to a
    /// parent, and a descriptor's extents in other files cannot be answered from this file
    /// alone, so the read is refused rather than filled with zeros that would be wrong.
    pub fn read_bytes<R: Read + Seek>(
        &self,
        reader: R,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, DiskError> {
        let Some(header) = &self.header else {
            return Err(DiskError::Unsupported {
                what: "read through a descriptor, whose extents are other files",
            });
        };
        let end = offset.checked_add(length).ok_or(DiskError::Truncated)?;
        if end > self.virtual_bytes() {
            return Err(DiskError::OutOfBounds {
                what: "range of the virtual disk",
                offset,
                length,
            });
        }
        if length > MAX_STRUCTURE_BYTES.max(header.grain_bytes()) {
            return Err(DiskError::Oversized {
                what: "range of the virtual disk",
                declared: length,
                limit: MAX_STRUCTURE_BYTES.max(header.grain_bytes()),
            });
        }

        let mut source = Source::open(reader)?;
        let grain_bytes = header.grain_bytes();
        let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
        let mut at = offset;
        while at < end {
            let index = at / grain_bytes;
            let within = at % grain_bytes;
            let take = usize::try_from((grain_bytes - within).min(end - at))
                .map_err(|_| DiskError::Truncated)?;
            let table = usize::try_from(index / header.grains_per_table())
                .ok()
                .and_then(|table| self.grain_tables.get(table))
                .ok_or(DiskError::Missing {
                    what: "grain table",
                })?;
            let grain = self.grain(table, index);
            let state = grain.map_or(self.unwritten(), |grain| grain.state);

            match (state, grain.and_then(VmdkGrain::range)) {
                (VmdkGrainState::Present, Some((begin, _))) => {
                    let start = bytes.len();
                    bytes.resize(start + take, 0);
                    source.read_at(begin + within, &mut bytes[start..])?;
                }
                (state, _) if state.reads_as_zeros() => bytes.resize(bytes.len() + take, 0),
                (VmdkGrainState::Compressed, _) => {
                    return Err(DiskError::Unsupported {
                        what: "compressed grain",
                    });
                }
                (VmdkGrainState::Undetermined, _) => {
                    return Err(DiskError::Missing {
                        what: "descriptor that says whether an unwritten grain is zeros or a parent's",
                    });
                }
                _ => {
                    return Err(DiskError::Unsupported {
                        what: "grain of a child disk that lives in its parent",
                    });
                }
            }
            at += take as u64;
        }

        Ok(bytes)
    }

    /// The grain a table lists under `index`, when it lists one.
    fn grain<'a>(&self, table: &'a VmdkGrainTable, index: u64) -> Option<&'a VmdkGrain> {
        table
            .grains
            .binary_search_by_key(&index, |grain| grain.index)
            .ok()
            .map(|at| &table.grains[at])
    }

    /// What an unwritten grain is in this disk.
    ///
    /// Only a descriptor says whether the disk has a parent. An extent that carries none — one
    /// file of a split disk — cannot say, so its unwritten grains are undetermined rather than
    /// zeros.
    fn unwritten(&self) -> VmdkGrainState {
        match &self.descriptor {
            Some(descriptor) => unwritten_state(descriptor.has_parent()),
            None => VmdkGrainState::Undetermined,
        }
    }

    /// The file as a spine tree, under a root that names the dialect.
    pub fn to_uast(&self) -> Result<Uast, DiskError> {
        let mut builder = TreeBuilder::new();
        let mut children = Vec::new();
        if let Some(header) = &self.header {
            children.push(push_header(&mut builder, header)?);
        }
        if let Some(descriptor) = &self.descriptor {
            children.push(push_descriptor(&mut builder, descriptor)?);
        }
        if let Some(header) = &self.header {
            for table in &self.grain_tables {
                children.push(push_table(&mut builder, table, header.grain_bytes())?);
            }
        }

        let mut attributes = vec![
            (
                "file".to_string(),
                AttributeValue::Text(
                    if self.header.is_some() {
                        "sparse"
                    } else {
                        "descriptor"
                    }
                    .to_string(),
                ),
            ),
            (
                "virtual_bytes".to_string(),
                AttributeValue::Integer(integer(self.virtual_bytes())),
            ),
        ];
        if let Some(descriptor) = &self.descriptor {
            attributes.push((
                "create_type".to_string(),
                AttributeValue::Text(descriptor.create_type.name().to_string()),
            ));
        }
        if let Some(grain_bytes) = self.grain_bytes() {
            attributes.push((
                "grain_bytes".to_string(),
                AttributeValue::Integer(integer(grain_bytes)),
            ));
            attributes.push((
                "present".to_string(),
                AttributeValue::Integer(integer(self.present() as u64)),
            ));
        }
        if let Some(ok) = self.capacity_ok() {
            attributes.push(("capacity_ok".to_string(), AttributeValue::Flag(ok)));
        }
        if let Some(ok) = self.redundant_ok {
            attributes.push(("redundant_ok".to_string(), AttributeValue::Flag(ok)));
        }

        let image = builder.push(
            VmdkNode::Image.node_type(),
            Span::EMPTY,
            attributes,
            &children,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[image])?;

        builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(DiskError::Tree)
    }
}

/// Refuses a header whose tables this reader would misread or over-allocate for.
fn check(header: &VmdkHeader) -> Result<(), DiskError> {
    let grain_bytes = header.grain_bytes();
    if !header.grain_sectors.is_power_of_two() || grain_bytes > MAX_GRAIN_BYTES {
        return Err(DiskError::Unknown {
            what: "grain size",
            value: header.grain_sectors,
        });
    }
    if header.entries_per_table == 0
        || u64::from(header.entries_per_table) * 4 > MAX_STRUCTURE_BYTES
    {
        return Err(DiskError::Unknown {
            what: "grain table length",
            value: u64::from(header.entries_per_table),
        });
    }
    if header.tables().saturating_mul(4) > MAX_STRUCTURE_BYTES {
        return Err(DiskError::Oversized {
            what: "grain directory",
            declared: header.tables().saturating_mul(4),
            limit: MAX_STRUCTURE_BYTES,
        });
    }
    if header.has(VmdkHeader::COMPRESSED) && header.compression != 1 {
        return Err(DiskError::Unknown {
            what: "grain compression",
            value: u64::from(header.compression),
        });
    }

    Ok(())
}

/// The descriptor a sparse extent carries, when it carries one.
fn embedded_descriptor<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VmdkHeader,
) -> Result<Option<VmdkDescriptor>, DiskError> {
    if header.descriptor_offset == 0 || header.descriptor_sectors == 0 {
        return Ok(None);
    }

    let bytes = source.bytes_at(
        sectors(header.descriptor_offset)?,
        sectors(header.descriptor_sectors)?,
        "embedded descriptor",
    )?;
    // The descriptor is padded out to its sectors with NULs.
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    if bytes[..end].iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }

    VmdkDescriptor::parse(&String::from_utf8_lossy(&bytes[..end])).map(Some)
}

/// Where the grain directory is.
///
/// A stream-optimized extent is written front to back, so its header cannot know where the
/// directory will be: it says "at the end", and the copy of the header in the footer — one
/// sector before the end-of-stream marker — has the real offset.
fn directory_offset<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VmdkHeader,
) -> Result<u64, DiskError> {
    if header.directory_offset != VmdkHeader::DIRECTORY_AT_END {
        return Ok(header.directory_offset);
    }

    let footer_at = source
        .length()
        .checked_sub(2 * VmdkHeader::BYTES)
        .ok_or(DiskError::Truncated)?;
    let footer = VmdkHeader::parse(&source.bytes_at(footer_at, VmdkHeader::BYTES, "footer")?)?;
    if footer.directory_offset == VmdkHeader::DIRECTORY_AT_END {
        return Err(DiskError::Missing {
            what: "grain directory offset in the footer",
        });
    }

    Ok(footer.directory_offset)
}

/// The grain tables, read through the directory.
fn grain_tables_of<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VmdkHeader,
    directory_offset: u64,
) -> Result<Vec<VmdkGrainTable>, DiskError> {
    let directory = entries(source, directory_offset, header.tables(), "grain directory")?;
    let redundant =
        if header.has(VmdkHeader::REDUNDANT_TABLES) && header.redundant_directory_offset != 0 {
            Some(entries(
                source,
                header.redundant_directory_offset,
                header.tables(),
                "redundant grain directory",
            )?)
        } else {
            None
        };
    let grains = header.capacity.div_ceil(header.grain_sectors);
    let per_table = header.grains_per_table();

    let mut tables = Vec::with_capacity(directory.len());
    for (index, entry) in directory.iter().enumerate() {
        let index_u32 = u32::try_from(index).unwrap_or(u32::MAX);
        let first = index as u64 * per_table;
        let covered = per_table.min(grains.saturating_sub(first));
        let redundant_begin = redundant
            .as_ref()
            .and_then(|redundant| redundant.get(index))
            .filter(|entry| **entry != 0)
            .map(|entry| u64::from(*entry) * 512);

        // A directory entry of zero is a table that was never needed: none of its grains was
        // written.
        if *entry == 0 {
            tables.push(VmdkGrainTable {
                index: index_u32,
                begin: None,
                redundant_begin,
                grains: Vec::new(),
                unwritten: covered,
            });
            continue;
        }

        let begin = sectors(u64::from(*entry))?;
        let table = entries(source, u64::from(*entry), per_table, "grain table")?;
        let mut listed = Vec::new();
        let mut unwritten = 0;
        for (slot, entry) in table.iter().enumerate().take(covered as usize) {
            let grain = first + slot as u64;
            match *entry {
                0 => unwritten += 1,
                1 if header.has(VmdkHeader::ZERO_GRAINS) => listed.push(VmdkGrain {
                    index: grain,
                    state: VmdkGrainState::Zero,
                    begin: None,
                    end: None,
                }),
                address => listed.push(grain_at(source, header, grain, address)?),
            }
        }

        tables.push(VmdkGrainTable {
            index: index_u32,
            begin: Some(begin),
            redundant_begin,
            grains: listed,
            unwritten,
        });
    }

    Ok(tables)
}

/// One grain the table gives an address.
fn grain_at<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VmdkHeader,
    index: u64,
    address: u32,
) -> Result<VmdkGrain, DiskError> {
    let at = sectors(u64::from(address))?;

    let (state, begin, end) = if header.has(VmdkHeader::COMPRESSED) {
        // A compressed grain starts with a marker: the sector it belongs at, then the length of
        // the stream. The table records only where the marker is.
        let marker = source.bytes_at(at, MARKER_BYTES, "grain marker")?;
        let lba = u64::from_le_bytes(marker[..8].try_into().unwrap_or([0; 8]));
        let length = u32::from_le_bytes(marker[8..12].try_into().unwrap_or([0; 4]));
        let expected = index.saturating_mul(header.grain_sectors);
        if lba != expected {
            return Err(DiskError::Disagreement {
                what: "grain table and grain marker sectors",
                first: expected,
                second: lba,
            });
        }
        let begin = at + MARKER_BYTES;
        (VmdkGrainState::Compressed, begin, begin + u64::from(length))
    } else {
        (
            VmdkGrainState::Present,
            at,
            at.checked_add(header.grain_bytes())
                .ok_or(DiskError::Truncated)?,
        )
    };

    if end > source.length() {
        return Err(DiskError::OutOfBounds {
            what: "grain",
            offset: begin,
            length: end - begin,
        });
    }

    Ok(VmdkGrain {
        index,
        state,
        begin: Some(begin),
        end: Some(end),
    })
}

/// Whether the redundant tables map every grain as the primary ones do.
fn redundant_check<R: Read + Seek>(
    source: &mut Source<R>,
    header: &VmdkHeader,
    tables: &[VmdkGrainTable],
) -> Result<Option<bool>, DiskError> {
    if !header.has(VmdkHeader::REDUNDANT_TABLES) || header.redundant_directory_offset == 0 {
        return Ok(None);
    }

    for table in tables {
        let (primary, redundant) = match (table.begin, table.redundant_begin) {
            (None, None) => continue,
            (Some(primary), Some(redundant)) => (primary, redundant),
            _ => return Ok(Some(false)),
        };
        let bytes = u64::from(header.entries_per_table) * 4;
        if source.bytes_at(primary, bytes, "grain table")?
            != source.bytes_at(redundant, bytes, "redundant grain table")?
        {
            return Ok(Some(false));
        }
    }

    Ok(Some(true))
}

/// `count` little-endian 32-bit entries at sector `offset`.
fn entries<R: Read + Seek>(
    source: &mut Source<R>,
    offset: u64,
    count: u64,
    what: &'static str,
) -> Result<Vec<u32>, DiskError> {
    let bytes = source.bytes_at(sectors(offset)?, count.saturating_mul(4), what)?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|entry| u32::from_le_bytes(*entry))
        .collect())
}

/// A sector number as a byte offset.
fn sectors(count: u64) -> Result<u64, DiskError> {
    count.checked_mul(512).ok_or(DiskError::Truncated)
}

/// What a grain never written is, given whether a parent is beneath the disk.
fn unwritten_state(has_parent: bool) -> VmdkGrainState {
    if has_parent {
        VmdkGrainState::Parent { level: 1 }
    } else {
        VmdkGrainState::Unallocated
    }
}

/// The header node.
fn push_header(builder: &mut TreeBuilder, header: &VmdkHeader) -> Result<NodeId, DiskError> {
    let attributes = vec![
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(header.version)),
        ),
        (
            "flags".to_string(),
            AttributeValue::Integer(i64::from(header.flags)),
        ),
        (
            "capacity_sectors".to_string(),
            AttributeValue::Integer(integer(header.capacity)),
        ),
        (
            "grain_sectors".to_string(),
            AttributeValue::Integer(integer(header.grain_sectors)),
        ),
        (
            "entries_per_table".to_string(),
            AttributeValue::Integer(i64::from(header.entries_per_table)),
        ),
        (
            "directory_offset".to_string(),
            AttributeValue::Integer(integer(header.directory_offset)),
        ),
        (
            "redundant_directory_offset".to_string(),
            AttributeValue::Integer(integer(header.redundant_directory_offset)),
        ),
        (
            "overhead_sectors".to_string(),
            AttributeValue::Integer(integer(header.overhead_sectors)),
        ),
        (
            "compressed".to_string(),
            AttributeValue::Flag(header.has(VmdkHeader::COMPRESSED)),
        ),
        (
            "unclean_shutdown".to_string(),
            AttributeValue::Flag(header.unclean_shutdown),
        ),
        (
            "newlines_ok".to_string(),
            AttributeValue::Flag(header.newlines_ok),
        ),
    ];

    Ok(builder.push_leaf(VmdkNode::Header.node_type(), Span::EMPTY, attributes)?)
}

/// The descriptor node, with one child per extent.
fn push_descriptor(
    builder: &mut TreeBuilder,
    descriptor: &VmdkDescriptor,
) -> Result<NodeId, DiskError> {
    let mut extents = Vec::with_capacity(descriptor.extents.len());
    for (index, extent) in descriptor.extents.iter().enumerate() {
        let mut attributes = vec![
            (
                "index".to_string(),
                AttributeValue::Integer(integer(index as u64)),
            ),
            (
                "access".to_string(),
                AttributeValue::Text(extent.access.name().to_string()),
            ),
            (
                "sectors".to_string(),
                AttributeValue::Integer(integer(extent.sectors)),
            ),
            (
                "kind".to_string(),
                AttributeValue::Text(extent.kind.name().to_string()),
            ),
        ];
        if let Some(file) = &extent.file {
            attributes.push(("file".to_string(), AttributeValue::Text(file.clone())));
        }
        if let Some(offset) = extent.offset {
            attributes.push((
                "offset_sectors".to_string(),
                AttributeValue::Integer(integer(offset)),
            ));
        }
        extents.push(builder.push_leaf(VmdkNode::Extent.node_type(), Span::EMPTY, attributes)?);
    }

    let mut attributes = vec![
        (
            "version".to_string(),
            AttributeValue::Integer(i64::from(descriptor.version)),
        ),
        (
            "cid".to_string(),
            AttributeValue::Text(format!("{:08x}", descriptor.cid)),
        ),
        (
            "create_type".to_string(),
            AttributeValue::Text(descriptor.create_type.name().to_string()),
        ),
    ];
    if let Some(parent) = descriptor.parent_cid {
        attributes.push((
            "parent_cid".to_string(),
            AttributeValue::Text(format!("{parent:08x}")),
        ));
    }
    if let Some(hint) = &descriptor.parent_file_name_hint {
        attributes.push((
            "parent_file".to_string(),
            AttributeValue::Text(hint.clone()),
        ));
    }
    for (key, value) in descriptor.settings.iter().chain(&descriptor.ddb) {
        attributes.push((key.clone(), AttributeValue::Text(value.clone())));
    }

    Ok(builder.push(
        VmdkNode::Descriptor.node_type(),
        Span::EMPTY,
        attributes,
        &extents,
    )?)
}

/// One grain table node, with one child per grain it lists.
fn push_table(
    builder: &mut TreeBuilder,
    table: &VmdkGrainTable,
    grain_bytes: u64,
) -> Result<NodeId, DiskError> {
    let mut grains = Vec::with_capacity(table.grains.len());
    for grain in &table.grains {
        let mut attributes = vec![
            (
                "index".to_string(),
                AttributeValue::Integer(integer(grain.index)),
            ),
            (
                "virtual_byte".to_string(),
                AttributeValue::Integer(integer(grain.index.saturating_mul(grain_bytes))),
            ),
            (
                "state".to_string(),
                AttributeValue::Text(grain.state.name().to_string()),
            ),
        ];
        if let Some((begin, end)) = grain.range() {
            attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
            attributes.push(("end".to_string(), AttributeValue::Integer(integer(end))));
        }
        grains.push(builder.push_leaf(VmdkNode::Grain.node_type(), Span::EMPTY, attributes)?);
    }

    let mut attributes = vec![
        (
            "index".to_string(),
            AttributeValue::Integer(i64::from(table.index)),
        ),
        (
            "unwritten".to_string(),
            AttributeValue::Integer(integer(table.unwritten)),
        ),
    ];
    if let Some(begin) = table.begin {
        attributes.push(("begin".to_string(), AttributeValue::Integer(integer(begin))));
    }
    if let Some(begin) = table.redundant_begin {
        attributes.push((
            "redundant_begin".to_string(),
            AttributeValue::Integer(integer(begin)),
        ));
    }

    Ok(builder.push(
        VmdkNode::GrainTable.node_type(),
        Span::EMPTY,
        attributes,
        &grains,
    )?)
}

/// A file offset as a tree attribute.
fn integer(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::VmdkImage;
    use crate::{DiskError, VmdkCreateType, VmdkExtentKind, VmdkGrainState, VmdkHeader};
    use std::io::Cursor;
    use uast_core::{AttributeValue, DialectId, Uast, VmdkNode};

    /// Eight sectors to a grain and four grains to a table, so the images stay small.
    const GRAIN_SECTORS: u64 = 8;
    const GRAIN: usize = 4096;
    const PER_TABLE: u32 = 4;

    const DESCRIPTOR_AT: u64 = 1;
    const DIRECTORY_AT: u64 = 4;
    const REDUNDANT_AT: u64 = 5;
    /// The first table's sector; table `n` is at `TABLES_AT + n`, its copy two sectors on.
    const TABLES_AT: u64 = 6;

    fn descriptor(sectors: u64, parent: &str) -> String {
        format!(
            "# Disk DescriptorFile\nversion=1\nCID=0000002a\nparentCID={parent}\n\
             createType=\"monolithicSparse\"\n# Extent description\n\
             RW {sectors} SPARSE \"disk.vmdk\"\n#DDB\nddb.adapterType = \"ide\"\n"
        )
    }

    /// A sparse extent with two tables and redundant copies.
    ///
    /// Each entry is a grain's table entry: `None` for never written, `Some(1)` for a zero grain,
    /// and `Some(n)` (n ≥ 2) for a grain stored with the byte `n` repeated.
    fn sparse(grains: &[Option<u8>], flags: u32, parent: &str) -> Vec<u8> {
        let capacity = grains.len() as u64 * GRAIN_SECTORS;
        let tables = grains.len().div_ceil(PER_TABLE as usize);
        let data_at = (TABLES_AT as usize + 2 * tables) * 512;
        let mut bytes = vec![0u8; data_at];

        bytes[..4].copy_from_slice(&VmdkHeader::MAGIC);
        bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&flags.to_le_bytes());
        bytes[12..20].copy_from_slice(&capacity.to_le_bytes());
        bytes[20..28].copy_from_slice(&GRAIN_SECTORS.to_le_bytes());
        bytes[28..36].copy_from_slice(&DESCRIPTOR_AT.to_le_bytes());
        bytes[36..44].copy_from_slice(&3u64.to_le_bytes());
        bytes[44..48].copy_from_slice(&PER_TABLE.to_le_bytes());
        bytes[48..56].copy_from_slice(&REDUNDANT_AT.to_le_bytes());
        bytes[56..64].copy_from_slice(&DIRECTORY_AT.to_le_bytes());
        bytes[64..72].copy_from_slice(&(data_at as u64 / 512).to_le_bytes());
        bytes[73..77].copy_from_slice(b"\n \r\n");

        let text = descriptor(capacity, parent);
        bytes[512..512 + text.len()].copy_from_slice(text.as_bytes());

        for table in 0..tables {
            let primary = TABLES_AT as usize + table;
            let copy = TABLES_AT as usize + tables + table;
            let entry = |at: usize| at..at + 4;
            bytes[entry(DIRECTORY_AT as usize * 512 + 4 * table)]
                .copy_from_slice(&(primary as u32).to_le_bytes());
            bytes[entry(REDUNDANT_AT as usize * 512 + 4 * table)]
                .copy_from_slice(&(copy as u32).to_le_bytes());
        }

        for (index, grain) in grains.iter().enumerate() {
            let table = index / PER_TABLE as usize;
            let slot = index % PER_TABLE as usize;
            let value = match grain {
                None => 0u32,
                Some(1) => 1,
                Some(fill) => {
                    let at = bytes.len();
                    bytes.extend(std::iter::repeat_n(*fill, GRAIN));
                    (at / 512) as u32
                }
            };
            for base in [
                TABLES_AT as usize + table,
                TABLES_AT as usize + tables + table,
            ] {
                let at = base * 512 + 4 * slot;
                bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        bytes
    }

    const FLAGS: u32 = 1 | VmdkHeader::REDUNDANT_TABLES | VmdkHeader::ZERO_GRAINS;
    const NO_PARENT: &str = "ffffffff";

    #[test]
    fn a_sparse_extent_lists_the_grains_it_holds() {
        let bytes = sparse(
            &[Some(7), None, Some(1), None, None, Some(9)],
            FLAGS,
            NO_PARENT,
        );
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(image.virtual_bytes(), 6 * GRAIN as u64);
        assert_eq!(image.grain_bytes(), Some(GRAIN as u64));
        assert_eq!(image.grain_tables.len(), 2);
        assert_eq!(image.present(), 2);
        assert_eq!(image.redundant_ok, Some(true));
        assert_eq!(image.capacity_ok(), Some(true));

        // The first table lists the stored grain and the zero grain and counts the rest; the
        // second covers only the two grains the disk has.
        assert_eq!(image.grain_tables[0].grains.len(), 2);
        assert_eq!(image.grain_tables[0].unwritten, 2);
        assert_eq!(image.grain_tables[1].grains.len(), 1);
        assert_eq!(image.grain_tables[1].unwritten, 1);

        assert_eq!(image.grain_state(0), Some(VmdkGrainState::Present));
        assert_eq!(image.grain_state(1), Some(VmdkGrainState::Unallocated));
        assert_eq!(image.grain_state(2), Some(VmdkGrainState::Zero));
        assert_eq!(image.grain_state(5), Some(VmdkGrainState::Present));
        assert_eq!(image.grain_state(6), None);

        let descriptor = image.descriptor.as_ref().expect("an embedded descriptor");
        assert_eq!(descriptor.create_type, VmdkCreateType::MonolithicSparse);
        assert_eq!(image.extents()[0].kind, VmdkExtentKind::Sparse);
    }

    #[test]
    fn a_range_reads_across_grains_and_holes() {
        let bytes = sparse(&[Some(7), None, Some(1), Some(8)], FLAGS, NO_PARENT);
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");

        let read = image
            .read_bytes(Cursor::new(&bytes), GRAIN as u64 - 2, 2 * GRAIN as u64 + 4)
            .expect("a read");
        let mut expected = vec![7u8; 2];
        expected.extend(vec![0u8; 2 * GRAIN]);
        expected.extend(vec![8u8; 2]);
        assert_eq!(read, expected);
    }

    #[test]
    fn an_extent_without_its_descriptor_cannot_say_what_an_unwritten_grain_is() {
        let mut bytes = sparse(&[Some(7), None], FLAGS, NO_PARENT);
        // One file of a split disk: no descriptor sectors, so the parent is named elsewhere.
        bytes[28..44].fill(0);
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");

        assert!(image.descriptor.is_none());
        assert_eq!(image.grain_state(1), Some(VmdkGrainState::Undetermined));
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 0, 4),
            Ok(vec![7u8; 4])
        );
        assert!(matches!(
            image.read_bytes(Cursor::new(&bytes), GRAIN as u64, 4),
            Err(DiskError::Missing { .. })
        ));
    }

    #[test]
    fn a_child_disks_unwritten_grains_are_its_parents() {
        let bytes = sparse(&[Some(7), None, Some(1), None], FLAGS, "0000beef");
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");

        assert_eq!(
            image.grain_state(1),
            Some(VmdkGrainState::Parent { level: 1 })
        );
        // A zero grain is zeros even over a parent.
        assert_eq!(
            image.read_bytes(Cursor::new(&bytes), 2 * GRAIN as u64, 4),
            Ok(vec![0u8; 4])
        );
        assert!(matches!(
            image.read_bytes(Cursor::new(&bytes), GRAIN as u64, 4),
            Err(DiskError::Unsupported { .. })
        ));
    }

    #[test]
    fn redundant_tables_that_disagree_are_kept_with_their_verdict() {
        let mut bytes = sparse(&[Some(7), None, None, None], FLAGS, NO_PARENT);
        // The redundant copy of table 0 is at sector TABLES_AT + 1; claim grain 1 is zero.
        let at = (TABLES_AT as usize + 1) * 512 + 4;
        bytes[at..at + 4].copy_from_slice(&1u32.to_le_bytes());

        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.redundant_ok, Some(false));
    }

    #[test]
    fn without_the_zero_grain_flag_a_one_is_an_address() {
        // Sector 1 is the descriptor, so a grain there is in the file and not zero.
        let mut bytes = sparse(
            &[Some(1), None],
            1 | VmdkHeader::REDUNDANT_TABLES,
            NO_PARENT,
        );
        bytes.resize(bytes.len().max(512 + GRAIN), 0);
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.grain_state(0), Some(VmdkGrainState::Present));
    }

    #[test]
    fn a_grain_past_the_end_of_the_file_is_refused() {
        let mut bytes = sparse(&[Some(7), None], FLAGS, NO_PARENT);
        let at = TABLES_AT as usize * 512 + 4;
        bytes[at..at + 4].copy_from_slice(&0xFFFFu32.to_le_bytes());

        assert!(matches!(
            VmdkImage::read(Cursor::new(&bytes)),
            Err(DiskError::OutOfBounds { what: "grain", .. })
        ));
    }

    #[test]
    fn a_compressed_grain_names_where_its_stream_is() {
        let flags = 1 | VmdkHeader::COMPRESSED | VmdkHeader::MARKERS;
        let mut bytes = sparse(&[None, None], flags, NO_PARENT);
        bytes[77..79].copy_from_slice(&1u16.to_le_bytes());
        // A marker for grain 1: its first sector, a stream of 20 bytes, then the stream.
        let at = bytes.len();
        bytes.extend_from_slice(&GRAIN_SECTORS.to_le_bytes());
        bytes.extend_from_slice(&20u32.to_le_bytes());
        bytes.extend(vec![0xAAu8; 20]);
        bytes.resize(at + 512, 0);
        let entry = TABLES_AT as usize * 512 + 4;
        bytes[entry..entry + 4].copy_from_slice(&((at / 512) as u32).to_le_bytes());

        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");
        let grain = image.grain_tables[0].grains[0];
        assert_eq!(grain.state, VmdkGrainState::Compressed);
        assert_eq!(grain.range(), Some((at as u64 + 12, at as u64 + 32)));
        assert!(matches!(
            image.read_bytes(Cursor::new(&bytes), GRAIN as u64, 4),
            Err(DiskError::Unsupported {
                what: "compressed grain"
            })
        ));

        // A marker that names another grain's sector is not this grain.
        bytes[at..at + 8].copy_from_slice(&0u64.to_le_bytes());
        assert!(matches!(
            VmdkImage::read(Cursor::new(&bytes)),
            Err(DiskError::Disagreement { .. })
        ));
    }

    #[test]
    fn a_stream_whose_directory_is_at_the_end_is_read_through_its_footer() {
        let mut bytes = sparse(&[Some(7), None], 1, NO_PARENT);
        // The footer is a copy of the header, one sector before the end-of-stream marker.
        let mut footer = bytes[..512].to_vec();
        bytes[56..64].copy_from_slice(&u64::MAX.to_le_bytes());
        footer[56..64].copy_from_slice(&DIRECTORY_AT.to_le_bytes());
        bytes.extend_from_slice(&footer);
        bytes.extend_from_slice(&[0u8; 512]);

        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");
        assert_eq!(image.grain_state(0), Some(VmdkGrainState::Present));
        assert_eq!(image.redundant_ok, None);
    }

    #[test]
    fn a_descriptor_file_is_read_as_the_disk_it_names() {
        let text = "# Disk DescriptorFile\nversion=1\nCID=2defd5ea\nparentCID=ffffffff\n\
                    createType=\"monolithicFlat\"\nRW 16384 FLAT \"f-flat.vmdk\" 0\n";
        let image = VmdkImage::read(Cursor::new(text.as_bytes())).expect("an image");

        assert!(image.header.is_none());
        assert_eq!(image.virtual_bytes(), 8 << 20);
        assert_eq!(image.extents()[0].file.as_deref(), Some("f-flat.vmdk"));
        assert!(matches!(
            image.read_bytes(Cursor::new(text.as_bytes()), 0, 4),
            Err(DiskError::Unsupported { .. })
        ));
        assert!(matches!(
            VmdkImage::read(Cursor::new(b"not a disk at all".as_slice())),
            Err(DiskError::BadMagic { .. })
        ));
    }

    #[test]
    fn the_image_becomes_a_tree_that_keeps_the_mapping() {
        let bytes = sparse(&[Some(7), None, Some(1), None], FLAGS, NO_PARENT);
        let image = VmdkImage::read(Cursor::new(&bytes)).expect("an image");
        let Uast::Tree(tree) = image.to_uast().expect("a tree") else {
            panic!("expected a spine tree");
        };

        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, VmdkNode::Image.node_type());
        assert_eq!(tree.node(body).node_type.dialect, DialectId::VMDK);
        assert_eq!(
            tree.node(body).attribute("create_type"),
            Some(&AttributeValue::Text("monolithicSparse".to_string()))
        );
        assert_eq!(
            tree.node(body).attribute("redundant_ok"),
            Some(&AttributeValue::Flag(true))
        );

        // A header, a descriptor with its one extent, and a grain table with two grains.
        let children = &tree.node(body).children;
        assert_eq!(children.len(), 3);
        assert_eq!(
            tree.node(children[0]).node_type,
            VmdkNode::Header.node_type()
        );
        let descriptor = children[1];
        assert_eq!(
            tree.node(descriptor).attribute("ddb.adapterType"),
            Some(&AttributeValue::Text("ide".to_string()))
        );
        assert_eq!(tree.node(descriptor).children.len(), 1);
        let table = children[2];
        assert_eq!(
            tree.node(table).attribute("unwritten"),
            Some(&AttributeValue::Integer(2))
        );
        let zero = tree.node(table).children[1];
        assert_eq!(
            tree.node(zero).attribute("state"),
            Some(&AttributeValue::Text("zero".to_string()))
        );
        assert_eq!(tree.node(zero).attribute("begin"), None);
    }

    /// VMDK files made by `qemu-img`, which has to be on the machine.
    #[test]
    #[ignore = "runs qemu-img"]
    fn generated_images_are_read() {
        if std::process::Command::new("qemu-img")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let directory = std::env::temp_dir().join("uast-vmdk");
        std::fs::create_dir_all(&directory).expect("a directory");
        let path = |name: &str| {
            directory
                .join(name)
                .to_str()
                .unwrap_or_default()
                .to_string()
        };

        // Two mebibytes of a pattern, then two of zeros.
        let pattern: Vec<u8> = (0..=250u8).collect();
        let mut content = Vec::with_capacity(4 << 20);
        while content.len() < 2 << 20 {
            content.extend_from_slice(&pattern);
        }
        content.truncate(2 << 20);
        content.resize(4 << 20, 0);
        std::fs::write(path("raw"), &content).expect("the raw disk");

        let run = |arguments: &[&str]| {
            let status = std::process::Command::new("qemu-img")
                .args(arguments)
                .status()
                .expect("qemu-img to run");
            assert!(status.success(), "qemu-img {arguments:?}");
        };
        run(&["create", "-q", "-f", "vmdk", &path("empty.vmdk"), "64M"]);
        run(&[
            "convert",
            "-f",
            "raw",
            "-O",
            "vmdk",
            &path("raw"),
            &path("sparse.vmdk"),
        ]);
        run(&[
            "convert",
            "-f",
            "raw",
            "-O",
            "vmdk",
            "-o",
            "subformat=streamOptimized",
            &path("raw"),
            &path("stream.vmdk"),
        ]);
        run(&[
            "create",
            "-q",
            "-f",
            "vmdk",
            "-o",
            "subformat=monolithicFlat",
            &path("flat.vmdk"),
            "8M",
        ]);
        let open = |name: &str| std::fs::File::open(path(name)).expect("an image");

        // An empty monolithic sparse disk: its descriptor, its two tables, no grains.
        let image = VmdkImage::read(open("empty.vmdk")).expect("read");
        assert_eq!(image.virtual_bytes(), 64 << 20);
        assert_eq!(image.grain_bytes(), Some(64 << 10));
        assert_eq!(image.grain_tables.len(), 2);
        assert_eq!(image.present(), 0);
        assert_eq!(image.redundant_ok, Some(true));
        assert_eq!(image.capacity_ok(), Some(true));
        let header = image.header.as_ref().expect("a header");
        assert!(header.newlines_ok);
        assert_eq!(
            image.descriptor.as_ref().map(|d| d.create_type.clone()),
            Some(VmdkCreateType::MonolithicSparse)
        );

        // A converted disk stores the grains that hold data, and they read back as the disk.
        let image = VmdkImage::read(open("sparse.vmdk")).expect("read");
        assert_eq!(image.present(), 32, "two mebibytes in 64 KiB grains");
        assert_eq!(image.redundant_ok, Some(true));
        let read = image
            .read_bytes(open("sparse.vmdk"), (1 << 20) - 8, 16)
            .expect("a read");
        assert_eq!(read, content[(1 << 20) - 8..(1 << 20) + 8]);
        assert_eq!(
            image.read_bytes(open("sparse.vmdk"), 3 << 20, 8),
            Ok(vec![0u8; 8])
        );
        assert!(image.to_uast().is_ok());

        // A stream-optimized disk: the same grains, each a compressed stream.
        let image = VmdkImage::read(open("stream.vmdk")).expect("read");
        assert!(
            image
                .header
                .as_ref()
                .expect("a header")
                .has(VmdkHeader::COMPRESSED)
        );
        assert_eq!(image.present(), 32);
        assert!(
            image
                .grain_tables
                .iter()
                .flat_map(|table| &table.grains)
                .all(|grain| grain.state == VmdkGrainState::Compressed)
        );
        assert!(image.to_uast().is_ok());

        // A flat disk's descriptor names the file its bytes are in.
        let image = VmdkImage::read(open("flat.vmdk")).expect("read");
        assert!(image.header.is_none());
        assert_eq!(image.virtual_bytes(), 8 << 20);
        assert_eq!(image.extents()[0].kind, VmdkExtentKind::Flat);
        assert_eq!(image.extents()[0].file.as_deref(), Some("flat-flat.vmdk"));

        std::fs::remove_dir_all(&directory).ok();
    }
}
