use uast_core::{AttributeValue, MachineNode, NodeId, Tree};

use crate::{BitcodeReader, MachineCodeError};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/bitcode/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// The bitcode in a DXBC container's `DXIL` chunk.
fn dxil(container: &[u8]) -> &[u8] {
    let chunk = (0..word(container, 0x1c))
        .map(|index| word(container, 0x20 + 4 * index))
        .find(|&at| &container[at..at + 4] == b"DXIL")
        .unwrap();
    // The program header (version, size), then `DXIL`, its version, offset and size.
    let header = chunk + 8 + 8;
    let start = header + word(container, header + 8);
    &container[start..start + word(container, header + 12)]
}

/// The wrapped bitcode in a Metal library's bitcode section.
fn air(library: &[u8]) -> &[u8] {
    let start = u64::from_le_bytes(library[0x48..0x50].try_into().unwrap()) as usize;
    let size = u64::from_le_bytes(library[0x50..0x58].try_into().unwrap()) as usize;
    &library[start..start + size]
}

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::ALL
        .into_iter()
        .find(|kind| kind.node_type() == tree.node(id).node_type)
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id)
        .attributes
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn integer(tree: &Tree, id: NodeId, key: &str) -> Option<i64> {
    match attribute(tree, id, key) {
        Some(AttributeValue::Integer(value)) => Some(*value),
        _ => None,
    }
}

/// A block's or record's name as `llvm-bcanalyzer` prints it.
fn name(tree: &Tree, id: NodeId) -> String {
    let named = if kind(tree, id) == Some(MachineNode::Instruction) {
        tree.node(id).children[0]
    } else {
        id
    };
    match attribute(tree, named, "name") {
        Some(AttributeValue::Text(name)) => name.clone(),
        _ => match (
            integer(tree, named, "block_id"),
            integer(tree, named, "code"),
        ) {
            (Some(block), _) => format!("UnknownBlock{block}"),
            (_, Some(code)) => format!("UnknownCode{code}"),
            _ => "?".to_string(),
        },
    }
}

/// The blocks and records of `tree` in order, written as the dump below writes them:
/// `block NAME width`, `NAME [abbreviation] values…`, `end`. The contents of
/// `BLOCKINFO` and the abbreviation definitions are left out, as the dump leaves them.
fn events(tree: &Tree) -> Vec<String> {
    fn walk(tree: &Tree, id: NodeId, out: &mut Vec<String>) {
        match kind(tree, id) {
            Some(MachineNode::Section) => {
                let name = name(tree, id);
                if name == "BLOCKINFO_BLOCK" {
                    out.push("blockinfo".to_string());
                    return;
                }
                let width = integer(tree, id, "abbreviation_width").unwrap();
                out.push(format!("block {name} {width}"));
                for &child in &tree.node(id).children {
                    walk(tree, child, out);
                }
                out.push("end".to_string());
            }
            Some(MachineNode::Directive | MachineNode::Instruction) => {
                let name = name(tree, id);
                if name == "DEFINE_ABBREV" {
                    return;
                }
                let mut line = name;
                if let Some(abbreviation) = integer(tree, id, "abbreviation") {
                    line.push_str(&format!(" [{abbreviation}]"));
                }
                for &child in &tree.node(id).children {
                    if kind(tree, child) == Some(MachineNode::Immediate) {
                        let value = integer(tree, child, "value").unwrap() as u64;
                        line.push_str(&format!(" {value}"));
                    }
                }
                out.push(line);
            }
            _ => {
                for &child in &tree.node(id).children {
                    walk(tree, child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(tree, tree.body().unwrap(), &mut out);
    out
}

/// The same events read from `llvm-bcanalyzer -dump`'s listing.
fn dumped(dump: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in dump.lines() {
        let line = line.trim();
        if line.starts_with("Summary of") {
            break;
        }
        let Some(tag) = line.strip_prefix('<') else {
            continue;
        };
        let tag = &tag[..tag.find('>').unwrap()];
        if tag.starts_with('/') {
            out.push("end".to_string());
            continue;
        }
        let mut words = tag.trim_end_matches('/').split_whitespace();
        let name = words.next().unwrap();
        if name == "BITCODE_WRAPPER_HEADER" {
            continue;
        }
        if name == "BLOCKINFO_BLOCK" {
            out.push("blockinfo".to_string());
            continue;
        }
        let fields: Vec<(&str, &str)> = words.map(|word| word.split_once('=').unwrap()).collect();
        if !tag.ends_with('/') {
            let width = fields
                .iter()
                .find(|(key, _)| *key == "BlockCodeSize")
                .unwrap();
            out.push(format!("block {name} {}", width.1));
            continue;
        }
        let mut record = name.to_string();
        for (key, value) in fields {
            if key == "abbrevid" {
                record.push_str(&format!(" [{value}]"));
            } else if key.starts_with("op") {
                record.push_str(&format!(" {value}"));
            }
        }
        out.push(record);
    }
    out
}

#[test]
fn bitcode_reads_as_llvm_bcanalyzer_dumps_it() {
    let container = fixture("sdl-colors-ps.dxbc");
    let library = fixture("sdl-fullscreen-vert.metallib");
    for (isa, bitcode, dump) in [
        ("dxil", dxil(&container), "sdl-colors-ps.dump"),
        ("air", air(&library), "sdl-fullscreen-vert.dump"),
    ] {
        assert!(BitcodeReader::recognizes(bitcode), "{dump}");
        let tree = BitcodeReader::new(isa.parse().unwrap())
            .read(bitcode)
            .unwrap();
        let listing = String::from_utf8(fixture(dump)).unwrap();
        let expected = dumped(&listing);
        assert!(expected.len() > 150, "{dump}: {}", expected.len());
        assert_eq!(events(&tree), expected, "{dump}");
        let program = tree.body().unwrap();
        assert_eq!(
            attribute(&tree, program, "isa"),
            Some(&AttributeValue::Text(isa.to_string()))
        );
    }
}

#[test]
fn records_state_the_bits_they_take() {
    let container = fixture("sdl-colors-ps.dxbc");
    let bitcode = dxil(&container);
    let tree = BitcodeReader::new("dxil".parse().unwrap())
        .read(bitcode)
        .unwrap();
    let mut records = 0;
    let mut unaligned = 0;
    for id in tree.pre_order_ids() {
        if !matches!(
            kind(&tree, id),
            Some(MachineNode::Directive | MachineNode::Instruction)
        ) {
            continue;
        }
        records += 1;
        let offset = integer(&tree, id, "bit_offset").unwrap();
        let length = integer(&tree, id, "bit_length").unwrap();
        assert!((0..8).contains(&offset));
        unaligned += usize::from(offset != 0);
        let span = tree.node(id).span;
        assert_eq!(
            (span.end - span.start) as i64,
            (offset + length + 7) / 8,
            "{}",
            name(&tree, id)
        );
    }
    assert!(records > 150 && unaligned > 100, "{records} {unaligned}");
    // A block entered mid-byte says where in its first byte it starts.
    let offsets: Vec<i64> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Section))
        .filter_map(|id| integer(&tree, id, "bit_offset"))
        .collect();
    assert!(!offsets.is_empty() && offsets.iter().all(|offset| (1..8).contains(offset)));
    // The magic is `Data` over the first four bytes; the module block follows it.
    let program = tree.body().unwrap();
    let children = &tree.node(program).children;
    assert_eq!(kind(&tree, children[0]), Some(MachineNode::Data));
    assert_eq!(
        (
            tree.node(children[0]).span.start,
            tree.node(children[0]).span.end
        ),
        (0, 4)
    );
    let module = children[1];
    assert_eq!(name(&tree, module), "MODULE_BLOCK");
    assert_eq!(
        (tree.node(module).span.start, tree.node(module).span.end),
        (4, bitcode.len() as u64)
    );
    // A function's instructions name their operation on their mnemonic.
    let calls = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .filter(|&id| name(&tree, id) == "INST_CALL")
        .count();
    assert_eq!(calls, 10);
}

#[test]
fn a_wrapper_is_data_before_the_magic() {
    let library = fixture("sdl-fullscreen-vert.metallib");
    let bitcode = air(&library);
    let tree = BitcodeReader::new("air".parse().unwrap())
        .read(bitcode)
        .unwrap();
    let program = tree.body().unwrap();
    let spans: Vec<(MachineNode, u64, u64)> = tree.node(program).children[..2]
        .iter()
        .map(|&id| {
            let span = tree.node(id).span;
            (kind(&tree, id).unwrap(), span.start, span.end)
        })
        .collect();
    assert_eq!(
        spans,
        [(MachineNode::Data, 0, 20), (MachineNode::Data, 20, 24)]
    );
    // A blob is `Data` over its bytes: the metadata strings' characters.
    let blob = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| {
            kind(&tree, id) == Some(MachineNode::Data)
                && tree
                    .parent_of(id)
                    .is_some_and(|parent| name(&tree, parent) == "STRINGS")
        })
        .unwrap();
    let span = tree.node(blob).span;
    let text = String::from_utf8_lossy(&bitcode[span.start as usize..span.end as usize]);
    assert!(text.contains("wchar_size"), "{text}");
}

/// Packs `fields` (value, width) into bits as LLVM writes them; a width of zero pads
/// to the next 32-bit word.
fn pack(fields: &[(u64, u32)]) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    for &(value, width) in fields {
        if width == 0 {
            while !bits.len().is_multiple_of(32) {
                bits.push(false);
            }
            continue;
        }
        for bit in 0..width {
            bits.push(value >> bit & 1 == 1);
        }
    }
    while !bits.len().is_multiple_of(32) {
        bits.push(false);
    }
    bits.chunks(8)
        .map(|byte| {
            byte.iter()
                .enumerate()
                .map(|(index, &bit)| u8::from(bit) << index)
                .sum()
        })
        .collect()
}

/// A block entered from a block whose abbreviation ids are `outer` bits wide: its id,
/// its own width, its length in words, `body`, then `END_BLOCK`.
fn block(outer: u32, id: u64, width: u32, body: &[(u64, u32)]) -> Vec<(u64, u32)> {
    let mut inner = body.to_vec();
    inner.push((0, width)); // END_BLOCK
    inner.push((0, 0));
    let words = pack(&inner).len() / 4;
    let mut fields = vec![(1, outer)];
    fields.extend(vbr(id, 8));
    fields.extend(vbr(u64::from(width), 4));
    fields.extend([(0, 0), (words as u64, 32)]);
    fields.extend(inner);
    fields
}

/// A top-level block: its id, its width and its body.
type TopBlock = (u64, u32, Vec<(u64, u32)>);

/// `BC 0xC0DE`, then each top-level block.
fn stream(blocks: &[TopBlock]) -> Vec<u8> {
    let mut bytes = b"BC\xc0\xde".to_vec();
    for (id, width, body) in blocks {
        bytes.extend(pack(&block(2, *id, *width, body)));
    }
    bytes
}

/// `value` as a `width`-bit VBR: chunks of `width - 1` bits, each but the last with
/// its high bit set.
fn vbr(mut value: u64, width: u32) -> Vec<(u64, u32)> {
    let low = (1 << (width - 1)) - 1;
    let mut chunks = Vec::new();
    while value > low {
        chunks.push(((value & low) | (low + 1), width));
        value >>= width - 1;
    }
    chunks.push((value, width));
    chunks
}

/// The characters of `text` as unabbreviated operands.
fn chars(text: &str) -> Vec<(u64, u32)> {
    text.bytes()
        .flat_map(|byte| vbr(u64::from(byte), 6))
        .collect()
}

#[test]
fn blockinfo_names_and_abbreviations_apply_to_their_blocks() {
    // BLOCKINFO: SETBID 100; BLOCKNAME "HELLO"; SETRECORDNAME 5 "GREET";
    // DEFINE_ABBREV [literal 5, array of char6].
    let mut info = vec![(3, 2), (1, 6), (1, 6)];
    info.extend(vbr(100, 6));
    info.extend([(3, 2), (2, 6), (5, 6)]);
    info.extend(chars("HELLO"));
    info.extend([(3, 2), (3, 6), (6, 6), (5, 6)]);
    info.extend(chars("GREET"));
    info.extend([
        (2, 2),
        (3, 5),
        (1, 1),
        (5, 8),
        (0, 1),
        (3, 3),
        (0, 1),
        (4, 3),
    ]);
    // Block 100: the abbreviated record "hi" (h = 7, i = 8 in char6), then the
    // unabbreviated record 9 [7].
    let body = vec![
        (4, 3),
        (2, 6),
        (7, 6),
        (8, 6),
        (3, 3),
        (9, 6),
        (1, 6),
        (7, 6),
    ];
    let bytes = stream(&[(0, 2, info), (100, 3, body)]);
    let tree = BitcodeReader::new("air".parse().unwrap())
        .read(&bytes)
        .unwrap();
    assert_eq!(
        events(&tree),
        [
            "blockinfo",
            "block HELLO 3",
            "GREET [4] 104 105",
            "UnknownCode9 7",
            "end"
        ]
    );
}

#[test]
fn a_renamed_function_record_is_still_an_instruction() {
    // BLOCKINFO: SETBID 12 (the function block); SETRECORDNAME 34 (INST_CALL) "CALL".
    let mut info = vec![(3, 2), (1, 6), (1, 6), (12, 6)];
    info.extend([(3, 2), (3, 6), (5, 6)]);
    info.extend(vbr(34, 6));
    info.extend(chars("CALL"));
    // The function block: the unabbreviated record 34 [1].
    let body = vec![(3, 3), (34 & 0x1f | 0x20, 6), (1, 6), (1, 6), (1, 6)];
    let bytes = stream(&[(0, 2, info), (12, 3, body)]);
    let tree = BitcodeReader::new("dxil".parse().unwrap())
        .read(&bytes)
        .unwrap();
    assert_eq!(
        events(&tree),
        ["blockinfo", "block FUNCTION_BLOCK 3", "CALL 1", "end"]
    );
    let instructions = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .count();
    assert_eq!(instructions, 1);
}

#[test]
fn damaged_bitcode_is_an_error() {
    let container = fixture("sdl-colors-ps.dxbc");
    let bitcode = dxil(&container);
    let reader = BitcodeReader::new("dxil".parse().unwrap());
    let decoder = |bytes: &[u8]| matches!(reader.read(bytes), Err(MachineCodeError::Decoder(_)));
    // Cut short, or not bitcode at all.
    assert!(decoder(&bitcode[..bitcode.len() / 2]));
    assert!(decoder(&bitcode[..2]));
    assert!(decoder(b"XC\xc0\xde\0\0\0\0"));
    // A block whose stated length is longer than its contents.
    let mut long = bitcode.to_vec();
    let words = word(&long, 8) + 1;
    long[8..12].copy_from_slice(&(words as u32).to_le_bytes());
    long.extend([0; 4]);
    assert!(decoder(&long));
    // A record written by an abbreviation the block never defined.
    assert!(decoder(&stream(&[(8, 3, vec![(7, 3)])])));
    // A record claiming billions of operands, or an array of billions of elements.
    assert!(decoder(&stream(&[(
        8,
        3,
        vec![(3, 3), (1, 6), (0x3f, 6), (0x3f, 6), (0x3f, 6), (0x1f, 6)]
    )])));
    // A top-level entry that is not a block.
    assert!(decoder(&[b"BC\xc0\xde".as_slice(), &[3, 0, 0, 0]].concat()));
    // A wrapper that places the bitcode past its bytes.
    let mut wrapper = vec![0xde, 0xc0, 0x17, 0x0b, 0, 0, 0, 0, 20, 0, 0, 0];
    wrapper.extend(1000u32.to_le_bytes());
    wrapper.extend([0; 4]);
    wrapper.extend(bitcode);
    assert!(decoder(&wrapper));
    // Blocks nested past any real depth, each well formed.
    let nest = |depth: usize| {
        let mut body = Vec::new();
        for _ in 0..depth {
            body = block(3, 8, 3, &body);
        }
        stream(&[(8, 3, body)])
    };
    assert!(reader.read(&nest(10)).is_ok());
    let error = reader.read(&nest(80)).unwrap_err().to_string();
    assert!(error.contains("too deep"), "{error}");
    // An array of a million elements that take no bits (a zero-width field), in a
    // stream of a few bytes: [literal 5, array of fixed(0)], then the record.
    let mut body = vec![
        (2, 3),
        (3, 5),
        (1, 1),
        (5, 8),
        (0, 1),
        (3, 3),
        (0, 1),
        (1, 3),
        (0, 5),
    ];
    body.push((4, 3));
    body.extend(vbr(1_000_000, 6));
    let error = reader
        .read(&stream(&[(8, 3, body)]))
        .unwrap_err()
        .to_string();
    assert!(error.contains("a record runs past"), "{error}");
    // A wrapper whose bitcode starts inside its own header.
    let mut overlapping = vec![0xde, 0xc0, 0x17, 0x0b, 0, 0, 0, 0, 16, 0, 0, 0];
    overlapping.extend(((bitcode.len()) as u32).to_le_bytes());
    overlapping.extend(bitcode);
    assert!(decoder(&overlapping));
    // Zero padding after the last block is not an entry.
    let mut padded = bitcode.to_vec();
    padded.extend([0; 8]);
    let tree = reader.read(&padded).unwrap();
    let last = *tree.node(tree.body().unwrap()).children.last().unwrap();
    assert_eq!(kind(&tree, last), Some(MachineNode::Data));
    let span = tree.node(last).span;
    assert_eq!(
        (span.start, span.end),
        (bitcode.len() as u64, padded.len() as u64)
    );
}
