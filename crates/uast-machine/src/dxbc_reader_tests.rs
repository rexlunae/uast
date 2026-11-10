use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, MachineNode, NodeId, Tree};

use crate::{DxbcReader, MachineCodeError};

const FIXTURES: [&str; 3] = ["sdl-textures-ps", "sdl-colors-ps", "sdl-vs"];

fn fixture(name: &str, extension: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/dxbc/{name}.{extension}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn of_kind(tree: &Tree, kind: MachineNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .collect()
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id)
        .attributes
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn name(tree: &Tree, id: NodeId) -> String {
    match attribute(tree, id, "name") {
        Some(AttributeValue::Text(name)) => name.clone(),
        _ => String::new(),
    }
}

/// Each instruction's mnemonic and the names of the registers in it, each operand
/// in brackets with the kinds of its parts, which the decoded bytes and `fxc`'s
/// listing must agree on. (The text of a component selection may differ: the
/// decoder writes only the components the destination uses.)
fn shapes(tree: &Tree) -> Vec<String> {
    fn shape(tree: &Tree, id: NodeId, out: &mut String) {
        let node = tree.node(id);
        let kind = MachineNode::ALL
            .into_iter()
            .find(|kind| kind.node_type() == node.node_type);
        match kind {
            Some(MachineNode::Mnemonic) => {
                out.push_str(&name(tree, id));
                out.push(' ');
            }
            // An indexed register (`cb0[1]`) is its file, then its index's parts.
            Some(MachineNode::Register) => {
                out.push_str(&name(tree, id));
                if !node.children.is_empty() {
                    out.push('[');
                    for &child in &node.children {
                        shape(tree, child, out);
                    }
                    out.push(']');
                }
                out.push(' ');
            }
            Some(MachineNode::Operand) => {
                out.push('[');
                for &child in &node.children {
                    shape(tree, child, out);
                }
                out.push_str("] ");
            }
            Some(MachineNode::Instruction) => {
                for &child in &node.children {
                    shape(tree, child, out);
                }
            }
            Some(other) => {
                out.push_str(&other.name()[..3]);
                out.push(' ');
            }
            None => out.push_str("? "),
        }
    }
    of_kind(tree, MachineNode::Instruction)
        .into_iter()
        .map(|instruction| {
            let mut out = String::new();
            shape(tree, instruction, &mut out);
            out.trim_end().to_string()
        })
        .collect()
}

#[test]
fn a_container_reads_as_fxc_lists_it() {
    for name in FIXTURES {
        let decoded = DxbcReader::new().read(&fixture(name, "dxbc")).unwrap();
        let listing = String::from_utf8(fixture(name, "asm")).unwrap();
        let listed = AssemblyReader::new("dxbc".parse().unwrap(), AssemblySyntax::Fxc)
            .read(&listing)
            .unwrap();
        assert_eq!(shapes(&decoded), shapes(&listed), "{name}");
        assert!(!shapes(&decoded).is_empty());
        let model = |tree: &Tree| -> Vec<String> {
            of_kind(tree, MachineNode::Directive)
                .into_iter()
                .map(|id| self::name(tree, id))
                .collect()
        };
        assert_eq!(model(&decoded), model(&listed), "{name}");
    }
}

#[test]
fn every_chunk_is_a_section_over_its_bytes() {
    let bytes = fixture("sdl-textures-ps", "dxbc");
    let tree = DxbcReader::new().read(&bytes).unwrap();
    let program = of_kind(&tree, MachineNode::Program)[0];
    assert_eq!(
        attribute(&tree, program, "hash"),
        Some(&AttributeValue::Text(
            "ee43d13f1dd90f33a0265c5c17cc2bd4".into()
        ))
    );
    let sections: Vec<(String, u64, u64)> = of_kind(&tree, MachineNode::Section)
        .into_iter()
        .map(|id| {
            let node = tree.node(id);
            (name(&tree, id), node.span.start, node.span.end)
        })
        .collect();
    assert_eq!(
        sections,
        [
            ("Aon9".to_string(), 56, 220),
            ("SHDR".to_string(), 220, 424),
            ("STAT".to_string(), 424, 548),
            ("RDEF".to_string(), 548, 1268),
            ("ISGN".to_string(), 1268, 1384),
            ("OSGN".to_string(), 1384, 1436),
        ]
    );
    // The program's two header tokens, then eleven instructions over the rest of the
    // chunk, end to end.
    let directive = of_kind(&tree, MachineNode::Directive)[0];
    let node = tree.node(directive);
    assert_eq!((node.span.start, node.span.end), (228, 236));
    let instructions = of_kind(&tree, MachineNode::Instruction);
    assert_eq!(instructions.len(), 11);
    let mut at = 236;
    for &id in &instructions {
        let node = tree.node(id);
        assert_eq!(node.span.start, at);
        assert_eq!(
            attribute(&tree, id, "address"),
            Some(&AttributeValue::Integer(at as i64))
        );
        at = node.span.end;
    }
    assert_eq!(at, 424);
    assert_eq!(of_kind(&tree, MachineNode::Data).len(), 5);
}

#[test]
fn a_damaged_container_is_an_error() {
    let bytes = fixture("sdl-colors-ps", "dxbc");
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    assert!(matches!(
        DxbcReader::new().read(&wrong),
        Err(MachineCodeError::Decoder(_))
    ));
    // The header claims more chunks than its table holds.
    let mut table = bytes.clone();
    table[0x1c] = 0xff;
    assert!(DxbcReader::new().read(&table).is_err());
    // A bare header claiming billions of chunks is refused at once, not allocated for.
    let mut huge = b"DXBC".to_vec();
    huge.resize(0x20, 0);
    huge[0x1c..0x20].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = DxbcReader::new().read(&huge).unwrap_err().to_string();
    assert!(error.contains("header runs past"), "{error}");
    // A chunk whose size runs past the end.
    let mut chunk = bytes.clone();
    let first = u32::from_le_bytes(bytes[0x20..0x24].try_into().unwrap()) as usize;
    chunk[first + 4..first + 8].copy_from_slice(&0x10000u32.to_le_bytes());
    assert!(DxbcReader::new().read(&chunk).is_err());
    assert!(DxbcReader::new().read(&bytes[..0x10]).is_err());
    // A program whose length token claims more than its chunk holds.
    let mut program = bytes.clone();
    let shdr = (0..program.len() - 4)
        .find(|&at| &program[at..at + 4] == b"SHDR")
        .unwrap();
    program[shdr + 12..shdr + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    assert!(DxbcReader::new().read(&program).is_err());
}

fn dxil_fixture() -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/bitcode/sdl-colors-ps.dxbc",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

#[test]
fn a_dxil_container_holds_its_bitcode() {
    let bytes = dxil_fixture();
    let tree = DxbcReader::new().read(&bytes).unwrap();
    let program = of_kind(&tree, MachineNode::Program)[0];
    assert_eq!(
        attribute(&tree, program, "isa"),
        Some(&AttributeValue::Text("dxil".into()))
    );
    assert_eq!(attribute(&tree, program, "syntax"), None);
    let chunk = of_kind(&tree, MachineNode::Section)
        .into_iter()
        .find(|&id| name(&tree, id) == "DXIL")
        .unwrap();
    let parts: Vec<(String, u64, u64)> = tree.node(chunk).children[..3]
        .iter()
        .map(|&id| {
            let node = tree.node(id);
            let kind = MachineNode::ALL
                .into_iter()
                .find(|kind| kind.node_type() == node.node_type)
                .unwrap();
            let label = match kind {
                MachineNode::Data => "Data".to_string(),
                _ => name(&tree, id),
            };
            (label, node.span.start, node.span.end)
        })
        .collect();
    assert_eq!(
        parts,
        [
            ("ps_6_0".to_string(), 2524, 2548),
            ("Data".to_string(), 2548, 2552),
            ("MODULE_BLOCK".to_string(), 2552, 4072),
        ]
    );
    // The bitcode is read through: the function's instructions are there.
    assert_eq!(of_kind(&tree, MachineNode::Instruction).len(), 15);
}

#[test]
fn every_dxil_stage_names_its_model() {
    let bytes = dxil_fixture();
    for (version, model) in [
        (0x0000_0060u32, "ps_6_0"),
        (0x0005_0066, "cs_6_6"),
        (0x0007_0063, "raygeneration_6_3"),
        (0x000c_0065, "callable_6_5"),
        (0x000d_0065, "ms_6_5"),
        (0x000f_0068, "node_6_8"),
    ] {
        let mut changed = bytes.clone();
        changed[2524..2528].copy_from_slice(&version.to_le_bytes());
        let tree = DxbcReader::new().read(&changed).unwrap();
        let directive = of_kind(&tree, MachineNode::Directive)
            .into_iter()
            .find(|&id| tree.node(id).span.start == 2524)
            .unwrap();
        assert_eq!(name(&tree, directive), model);
    }
}

#[test]
fn damaged_dxil_is_an_error() {
    let bytes = dxil_fixture();
    let dxil = 2516 + 8;
    let damage = |at: usize, value: u32| {
        let mut wrong = bytes.clone();
        wrong[at..at + 4].copy_from_slice(&value.to_le_bytes());
        DxbcReader::new().read(&wrong)
    };
    // No `DXIL` magic, bitcode past the chunk, before the header's end, an unknown
    // stage, and bitcode that does not parse.
    assert!(damage(dxil + 8, u32::from_le_bytes(*b"DXIX")).is_err());
    assert!(damage(dxil + 20, 1525).is_err());
    assert!(damage(dxil + 16, 8).is_err());
    assert!(damage(dxil, 0x0010_0060).is_err());
    // A program size that is not the chunk's.
    assert!(damage(dxil + 4, 1).is_err());
    assert!(damage(dxil + 24, 0).is_err());
    // The headers themselves cut short.
    let mut short = bytes.clone();
    short[2516 + 4..2516 + 8].copy_from_slice(&12u32.to_le_bytes());
    assert!(DxbcReader::new().read(&short).is_err());
}
