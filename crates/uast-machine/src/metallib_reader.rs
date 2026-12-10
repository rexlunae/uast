use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, MachineNode, NodeId, NodeType, Span, Tree, TreeBuilder, Uast,
};

use crate::MachineCodeError;
use crate::bitcode_walk::BitcodeWalk;
use crate::metal_region::MetalRegion;

/// A reader for Metal libraries (`.metallib`): the functions they list and the AIR,
/// LLVM bitcode, each is compiled to, read into the `machine` dialect (plan step M9b).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: air }
///    ├─ Data                                              (the header)
///    ├─ Section { name: functions } └─ Data
///    ├─ Section { name: public_metadata } └─ Data
///    ├─ Section { name: private_metadata } └─ Data
///    └─ Section { name: bitcode }
///       ├─ Label { name } …                               (the functions a module holds)
///       ├─ Data, Section …                                (the module, as bitcode reads)
///       └─ Data?                                          (bytes no module holds)
/// ```
///
/// The header opens with `MTLB` and places four regions, each by a 64-bit offset and
/// size: the function list (whose size leaves out the count it opens with), public
/// and private metadata, and the bitcode. Each region
/// is a `Section` in file order. The function list names each function and says where
/// its module is in the bitcode region; each module is read as
/// [`BitcodeReader`](crate::BitcodeReader) reads bitcode (its wrapper and magic as
/// `Data`, its blocks as `Section`s), after a `Label` for each function it holds,
/// empty at the module's start. A library whose header, function list or modules run
/// past its bytes is an error, as is a module that does not parse.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetallibReader;

/// The header's size, and where it places each region (offset, then size).
const HEADER: usize = 0x58;

fn decoder(error: impl std::fmt::Display) -> MachineCodeError {
    MachineCodeError::Decoder(error.to_string())
}

fn text(value: impl Into<String>) -> AttributeValue {
    AttributeValue::Text(value.into())
}

fn span(start: usize, end: usize, offset: usize) -> Span {
    Span {
        start: (offset + start) as u64,
        end: (offset + end) as u64,
    }
}

fn number(bytes: &[u8], at: usize, width: usize) -> Option<usize> {
    let slice = bytes.get(at..at.checked_add(width)?)?;
    let mut value = 0u64;
    for (index, &byte) in slice.iter().enumerate() {
        value |= u64::from(byte) << (8 * index);
    }
    usize::try_from(value).ok()
}

/// The range `start..start + size`, if it lies within `limit`.
fn within(start: usize, size: usize, limit: usize) -> Option<(usize, usize)> {
    let end = start.checked_add(size)?;
    (end <= limit).then_some((start, end))
}

impl MetallibReader {
    /// A reader for Metal libraries.
    pub const fn new() -> Self {
        Self
    }

    /// Whether `bytes` open as a Metal library does.
    pub fn recognizes(bytes: &[u8]) -> bool {
        bytes.starts_with(b"MTLB")
    }

    /// Reads the library `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0)?;
        let language = vec![(AttributeKey::Language.into(), text("code:machine"))];
        let root = builder.push(
            NodeType::ROOT,
            span(0, bytes.len(), 0),
            language,
            &[program],
        )?;
        Ok(builder.finish(root)?)
    }

    /// Reads the library `bytes` into a `Program` node inside `builder`. The bytes sit
    /// at `offset` in the builder's source, so every span is shifted by it.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
    ) -> Result<NodeId, MachineCodeError> {
        if !Self::recognizes(bytes) {
            return Err(decoder("not a Metal library: no MTLB magic"));
        }
        if bytes.len() < HEADER {
            return Err(decoder("the Metal library's header runs past its bytes"));
        }
        let mut regions = Vec::new();
        for region in MetalRegion::ALL {
            let (name, at) = (region.name(), region.header_offset());
            // The function list's size counts its entries, not the count before them.
            let counted = if region == MetalRegion::Functions {
                4
            } else {
                0
            };
            let place = number(bytes, at, 8)
                .zip(number(bytes, at + 8, 8))
                .and_then(|(start, size)| within(start, size.checked_add(counted)?, bytes.len()))
                .filter(|&(start, _)| start >= HEADER)
                .ok_or_else(|| decoder(format!("the Metal library's {name} run past it")))?;
            regions.push((region, place));
        }
        let placed = |wanted: MetalRegion| {
            regions
                .iter()
                .find(|&&(region, _)| region == wanted)
                .map(|&(_, place)| place)
                .ok_or_else(|| {
                    decoder(format!("the Metal library has no {} region", wanted.name()))
                })
        };
        let (functions, bitcode) = (
            placed(MetalRegion::Functions)?,
            placed(MetalRegion::Bitcode)?,
        );
        let modules = Self::modules(bytes, functions, bitcode)?;

        let mut members = vec![builder.push_leaf(
            MachineNode::Data.node_type(),
            span(0, HEADER, offset),
            Vec::new(),
        )?];
        regions.sort_by_key(|&(_, (start, _))| start);
        for (region, (start, end)) in regions {
            let children = if region == MetalRegion::Bitcode {
                let mut children = Vec::new();
                // Bytes no module holds (padding between and after them) are `Data`.
                let mut covered = start;
                for (module, names) in &modules {
                    if covered < module.0 {
                        children.push(builder.push_leaf(
                            MachineNode::Data.node_type(),
                            span(covered, module.0, offset),
                            Vec::new(),
                        )?);
                    }
                    covered = covered.max(module.1);
                    for function in names {
                        let attributes = vec![("name".to_string(), text(function.clone()))];
                        children.push(builder.push_leaf(
                            MachineNode::Label.node_type(),
                            span(module.0, module.0, offset),
                            attributes,
                        )?);
                    }
                    children.extend(BitcodeWalk::nodes(
                        builder,
                        &bytes[module.0..module.1],
                        offset + module.0,
                    )?);
                }
                if covered < end {
                    children.push(builder.push_leaf(
                        MachineNode::Data.node_type(),
                        span(covered, end, offset),
                        Vec::new(),
                    )?);
                }
                children
            } else {
                vec![builder.push_leaf(
                    MachineNode::Data.node_type(),
                    span(start, end, offset),
                    Vec::new(),
                )?]
            };
            let attributes = vec![("name".to_string(), text(region.name()))];
            members.push(builder.push(
                MachineNode::Section.node_type(),
                span(start, end, offset),
                attributes,
                &children,
            )?);
        }

        let attributes = vec![
            (AttributeKey::Language.into(), text("code:machine")),
            ("isa".to_string(), text("air")),
        ];
        Ok(builder.push(
            MachineNode::Program.node_type(),
            span(0, bytes.len(), offset),
            attributes,
            &members,
        )?)
    }

    /// The modules in the bitcode region, in file order, each with the names of the
    /// functions the list places in it. The list is a count, then per function its
    /// size in bytes (counting the size) and tagged fields up to `ENDT`: `NAME`, a
    /// NUL-terminated name; `OFFT`, its offsets into the public and private metadata
    /// and the bitcode; `MDSZ`, the size of its module.
    #[allow(clippy::type_complexity)]
    fn modules(
        bytes: &[u8],
        functions: (usize, usize),
        bitcode: (usize, usize),
    ) -> Result<Vec<((usize, usize), Vec<String>)>, MachineCodeError> {
        let list = &bytes[functions.0..functions.1];
        let past = |what: &str| decoder(format!("the Metal library's function list: {what}"));
        let count = number(list, 0, 4).ok_or_else(|| past("no count"))?;
        let mut modules: Vec<((usize, usize), Vec<String>)> = Vec::new();
        let mut at = 4;
        for _ in 0..count {
            let size = number(list, at, 4).ok_or_else(|| past("an entry past its end"))?;
            let (entry, next) = within(at, size, list.len())
                .filter(|_| size >= 4)
                .ok_or_else(|| past("an entry past its end"))?;
            let mut field = entry + 4;
            let mut name = None;
            let mut module_at = None;
            let mut module_size = None;
            loop {
                let tag = list
                    .get(field..field + 4)
                    .filter(|_| field + 4 <= next)
                    .ok_or_else(|| past("an entry with no ENDT"))?;
                if tag == b"ENDT" {
                    break;
                }
                let length = number(list, field + 4, 2).ok_or_else(|| past("a field past it"))?;
                let (data, end) = within(field + 6, length, next)
                    .ok_or_else(|| past("a field past its entry"))?;
                let data = &list[data..end];
                match tag {
                    b"NAME" => {
                        let name_end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
                        name = Some(String::from_utf8_lossy(&data[..name_end]).into_owned());
                    }
                    b"OFFT" => module_at = number(data, 16, 8),
                    b"MDSZ" => module_size = number(data, 0, 8),
                    _ => {}
                }
                field = end;
            }
            let (Some(name), Some(module_at), Some(module_size)) = (name, module_at, module_size)
            else {
                return Err(past("an entry without its name, offsets or size"));
            };
            let module = module_at
                .checked_add(bitcode.0)
                .and_then(|start| within(start, module_size, bitcode.1))
                .ok_or_else(|| past("a module past the bitcode"))?;
            match modules.iter_mut().find(|(known, _)| *known == module) {
                Some((_, names)) => names.push(name),
                None => modules.push((module, vec![name])),
            }
            at = next;
        }
        modules.sort_by_key(|&((start, _), _)| start);
        Ok(modules)
    }

    /// Reads the library `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }
}

#[cfg(test)]
#[path = "metallib_reader_tests.rs"]
mod tests;
