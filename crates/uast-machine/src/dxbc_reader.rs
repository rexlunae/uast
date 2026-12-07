use serde::{Deserialize, Serialize};
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, InstructionSet, MachineNode, NodeId, NodeType,
    Span, Tree, TreeBuilder, Uast,
};

use crate::MachineCodeError;
use crate::bitcode_walk::BitcodeWalk;

/// A reader for Direct3D shader containers (DXBC): their chunks, the Shader Model
/// 4 and 5 bytecode in them and the DXIL of Shader Model 6, read into the `machine`
/// dialect (plan step M9).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: dxbc | dxil, syntax: fxc?, hash }
///    └─ Section { name } …
///       ├─ Directive { name: ps_4_0 }, Instruction { address } …   (SHDR, SHEX)
///       ├─ Directive { name: ps_6_0 }, Data, Section …             (DXIL, ILDB)
///       └─ Data …                                                  (any other)
/// ```
///
/// The container opens with `DXBC`, a 16-byte `hash` of its contents (kept as
/// hexadecimal on the program) and a table of chunks, each a FourCC and a size. Every
/// chunk is a `Section` named by its FourCC and spanning its eight-byte header and its
/// payload. The program chunk (`SHDR` for Shader Model 4, `SHEX` for 5) opens with a
/// `Directive` over its version and length tokens, named as `fxc` names the stage and
/// model (`ps_4_0`); then each instruction spans its tokens, its `address` its offset
/// in the container, and its parts are its text as the `dxbc` crate prints it, read by
/// the assembly reader in [`AssemblySyntax::Fxc`]. Declarations are instructions, as
/// they are in the bytecode and in `fxc`'s listing.
///
/// A Shader Model 6 container holds its program as DXIL, LLVM bitcode, in a `DXIL`
/// chunk (and in `ILDB` with its debug information); its program is then of isa `dxil`
/// and states no syntax. The chunk opens with a `Directive` named by its stage and
/// model (`ps_6_0`) over its two headers, the program's and the bitcode's, and the
/// bitcode follows as [`BitcodeReader`](crate::BitcodeReader) reads it: its magic as
/// `Data`, then its blocks as `Section`s. Other chunks (signatures, resource
/// definitions, statistics, the Direct3D 9 `Aon9` program) are `Data` for now.
///
/// The printed text differs from `fxc`'s in its component selections, which the crate
/// writes only as wide as the destination uses (`r0.xyz` where `fxc` writes
/// `r0.xyzx`); registers and mnemonics agree. A container whose header or chunk table
/// runs past its bytes is an error, as is a program chunk the crate cannot decode or
/// DXIL whose headers or bitcode do not parse.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DxbcReader;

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

/// The little-endian word at `at`, if the bytes hold one.
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

impl DxbcReader {
    /// A reader for DXBC containers.
    pub const fn new() -> Self {
        Self
    }

    /// Whether `bytes` open as a DXBC container does.
    pub fn recognizes(bytes: &[u8]) -> bool {
        bytes.starts_with(b"DXBC")
    }

    /// Reads the container `bytes` into a tree.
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

    /// Reads the container `bytes` into a `Program` node inside `builder`. The bytes
    /// sit at `offset` in the builder's source, so every span is shifted by it;
    /// addresses are not, since they are offsets in the container.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
    ) -> Result<NodeId, MachineCodeError> {
        if !Self::recognizes(bytes) {
            return Err(decoder("not a DXBC container: no DXBC magic"));
        }
        let truncated = || decoder("the DXBC container's header runs past its bytes");
        let count = word(bytes, 0x1c).ok_or_else(truncated)? as usize;
        // Each chunk takes a word of the table, so a count the bytes cannot hold is
        // refused before anything is set aside for it.
        if count > bytes.len().saturating_sub(0x20) / 4 {
            return Err(truncated());
        }
        let hash: String = bytes[4..20].iter().map(|b| format!("{b:02x}")).collect();
        // A container whose program is DXIL, with no Shader Model 4 or 5 bytecode, is
        // a DXIL program.
        let fourccs: Vec<&[u8]> = (0..count)
            .filter_map(|index| {
                let at = word(bytes, 0x20 + 4 * index)? as usize;
                bytes.get(at..at.checked_add(4)?)
            })
            .collect();
        let bytecode = fourccs.iter().any(|&f| f == b"SHDR" || f == b"SHEX");
        let dxil = !bytecode && fourccs.iter().any(|&f| f == b"DXIL" || f == b"ILDB");
        let isa: InstructionSet = if dxil { "dxil" } else { "dxbc" }
            .parse()
            .map_err(decoder)?;
        let assembly = AssemblyReader::new(isa, AssemblySyntax::Fxc);

        let mut sections = Vec::with_capacity(count);
        for index in 0..count {
            let at = word(bytes, 0x20 + 4 * index).ok_or_else(truncated)? as usize;
            let fourcc = bytes
                .get(at..at + 4)
                .ok_or_else(|| decoder(format!("chunk {index} starts past the container")))?;
            let size = word(bytes, at + 4)
                .ok_or_else(|| decoder(format!("chunk {index} starts past the container")))?
                as usize;
            let start = at + 8;
            let end = start
                .checked_add(size)
                .filter(|&end| end <= bytes.len())
                .ok_or_else(|| decoder(format!("chunk {index} runs past the container")))?;
            let name = String::from_utf8_lossy(fourcc).into_owned();
            let members = match fourcc {
                b"SHDR" | b"SHEX" => Self::shader(builder, &assembly, bytes, start, end, offset)?,
                b"DXIL" | b"ILDB" => Self::dxil(builder, bytes, start, end, offset)?,
                _ => vec![builder.push_leaf(
                    MachineNode::Data.node_type(),
                    span(start, end, offset),
                    Vec::new(),
                )?],
            };
            let attributes = vec![("name".to_string(), text(name))];
            sections.push(builder.push(
                MachineNode::Section.node_type(),
                span(at, end, offset),
                attributes,
                &members,
            )?);
        }

        let mut attributes = vec![
            (AttributeKey::Language.into(), text("code:machine")),
            ("isa".to_string(), text(isa.as_str())),
        ];
        if !dxil {
            attributes.push(("syntax".to_string(), text(AssemblySyntax::Fxc.name())));
        }
        attributes.push(("hash".to_string(), text(hash)));
        Ok(builder.push(
            MachineNode::Program.node_type(),
            span(0, bytes.len(), offset),
            attributes,
            &sections,
        )?)
    }

    /// The program chunk at `start..end`: its version directive and an instruction per
    /// instruction token run.
    fn shader(
        builder: &mut TreeBuilder,
        assembly: &AssemblyReader,
        bytes: &[u8],
        start: usize,
        end: usize,
        offset: usize,
    ) -> Result<Vec<NodeId>, MachineCodeError> {
        let chunk = &bytes[start..end];
        let fourcc = [
            bytes[start - 8],
            bytes[start - 7],
            bytes[start - 6],
            bytes[start - 5],
        ];
        let program = dxbc::shex::decode_with_fourcc(chunk, fourcc)
            .map_err(|error| decoder(error.message))?;
        if let Some(warning) = program.warnings.first() {
            return Err(decoder(warning));
        }
        let model = format!(
            "{}_{}_{}",
            program.shader_type, program.major_version, program.minor_version
        );
        let header = start + 8;
        let attributes = vec![("name".to_string(), text(model))];
        let mut members = vec![builder.push_leaf(
            MachineNode::Directive.node_type(),
            span(start, header, offset),
            attributes,
        )?];

        // The crate decodes the instructions in order without their offsets, so they
        // are found again by the rule it follows: an instruction's length in tokens is
        // in bits 24-30 of its first, except custom data's, which is its second.
        let length = (word(chunk, 4).unwrap_or(0) as usize * 4).min(chunk.len());
        let mut at = 8;
        for instruction in &program.instructions {
            let token =
                word(chunk, at).ok_or_else(|| decoder("an instruction past the program"))?;
            let tokens = if token & 0x7ff == 0x35 {
                word(chunk, at + 4).unwrap_or(0) as usize
            } else {
                (((token >> 24) & 0x7f) as usize).max(1)
            };
            let next = at + tokens * 4;
            if next > length {
                return Err(decoder("an instruction runs past the program"));
            }
            let printed = fxc_text(&dxbc::shex::format_instruction(instruction));
            let attributes = vec![(
                "address".to_string(),
                AttributeValue::Integer((start + at) as i64),
            )];
            members.push(assembly.instruction_into(
                builder,
                &printed,
                span(start + at, start + next, offset),
                attributes,
            )?);
            at = next;
        }
        Ok(members)
    }

    /// The DXIL chunk at `start..end`: the program header (its version, then its size
    /// in words), the bitcode header (`DXIL`, its version, where the bitcode starts
    /// counted from that header, and its size), then the bitcode.
    fn dxil(
        builder: &mut TreeBuilder,
        bytes: &[u8],
        start: usize,
        end: usize,
        offset: usize,
    ) -> Result<Vec<NodeId>, MachineCodeError> {
        let chunk = &bytes[start..end];
        let truncated = || decoder("the DXIL chunk's header runs past it");
        let version = word(chunk, 0).ok_or_else(truncated)?;
        // The program's size, in words, is the whole chunk.
        let words = word(chunk, 4).ok_or_else(truncated)? as usize;
        if words.checked_mul(4) != Some(chunk.len()) {
            return Err(decoder("the DXIL program's size is not its chunk's"));
        }
        if chunk.get(8..12) != Some(b"DXIL".as_slice()) {
            return Err(decoder("the DXIL chunk has no DXIL magic"));
        }
        let at = word(chunk, 16).ok_or_else(truncated)? as usize;
        let size = word(chunk, 20).ok_or_else(truncated)? as usize;
        let bitcode = 8usize
            .checked_add(at)
            .filter(|&bitcode| bitcode >= 24)
            .and_then(|bitcode| Some((bitcode, bitcode.checked_add(size)?)))
            .filter(|&(_, end)| end <= chunk.len())
            .ok_or_else(|| decoder("the DXIL chunk's bitcode runs past it"))?;
        let stage = match version >> 16 {
            0 => "ps",
            1 => "vs",
            2 => "gs",
            3 => "hs",
            4 => "ds",
            5 => "cs",
            6 => "lib",
            7 => "raygeneration",
            8 => "intersection",
            9 => "anyhit",
            10 => "closesthit",
            11 => "miss",
            12 => "callable",
            13 => "ms",
            14 => "as",
            15 => "node",
            kind => return Err(decoder(format!("DXIL for an unknown stage {kind}"))),
        };
        let model = format!("{stage}_{}_{}", (version >> 4) & 0xf, version & 0xf);
        let attributes = vec![("name".to_string(), text(model))];
        let mut members = vec![builder.push_leaf(
            MachineNode::Directive.node_type(),
            span(start, start + 24, offset),
            attributes,
        )?];
        members.extend(BitcodeWalk::nodes(
            builder,
            &chunk[bitcode.0..bitcode.1],
            offset + start + bitcode.0,
        )?);
        Ok(members)
    }

    /// Reads the container `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }
}

/// An instruction as the `dxbc` crate prints it, put on one line and in `fxc`'s
/// spelling where the two part: the crate separates an input's interpolation mode
/// from its register with a comma (`dcl_input_ps linear, v1.xy`), and gives a
/// constant buffer's declaration a component selection (`cb0[1].xyzw`), which `fxc`
/// writes as `CB0[1]`.
fn fxc_text(printed: &str) -> String {
    let line = printed.split_whitespace().collect::<Vec<_>>().join(" ");
    let (mnemonic, operands) = line.split_once(' ').unwrap_or((&line, ""));
    if mnemonic.starts_with("dcl_input_ps")
        && let Some((mode, rest)) = operands.split_once(", ")
        && mode
            .split(' ')
            .all(|word| word.chars().all(|c| c.is_ascii_alphabetic() || c == '_'))
    {
        return format!("{mnemonic} {mode} {rest}");
    }
    if mnemonic == "dcl_constantbuffer"
        && let Some((buffer, rest)) = operands.split_once(", ")
        && let Some(buffer) = buffer.strip_suffix(".xyzw")
    {
        return format!("{mnemonic} {}, {rest}", buffer.to_ascii_uppercase());
    }
    line
}

#[cfg(test)]
#[path = "dxbc_reader_tests.rs"]
mod tests;
