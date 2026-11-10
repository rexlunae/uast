use uast_core::{AttributeValue, MachineNode, NodeId, Tree};

use crate::{MachineCodeError, MetallibReader};

fn fixture() -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/bitcode/sdl-fullscreen-vert.metallib",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn kind(tree: &Tree, id: NodeId) -> MachineNode {
    MachineNode::ALL
        .into_iter()
        .find(|kind| kind.node_type() == tree.node(id).node_type)
        .unwrap()
}

fn label(tree: &Tree, id: NodeId) -> String {
    let name = tree
        .node(id)
        .attributes
        .iter()
        .find(|(key, _)| key == "name")
        .map(|(_, value)| value);
    match name {
        Some(AttributeValue::Text(name)) => format!("{}:{name}", &kind(tree, id).name()[..3]),
        _ => kind(tree, id).name()[..3].to_string(),
    }
}

/// Each node's kind and name, with its span.
fn parts(tree: &Tree, ids: &[NodeId]) -> Vec<(String, u64, u64)> {
    ids.iter()
        .map(|&id| {
            let span = tree.node(id).span;
            (label(tree, id), span.start, span.end)
        })
        .collect()
}

fn find(bytes: &[u8], tag: &[u8]) -> usize {
    bytes
        .windows(tag.len())
        .position(|window| window == tag)
        .unwrap()
}

#[test]
fn a_library_reads_into_its_regions_and_modules() {
    let bytes = fixture();
    assert!(MetallibReader::recognizes(&bytes));
    let tree = MetallibReader::new().read(&bytes).unwrap();
    let program = tree.body().unwrap();
    assert_eq!(label(&tree, program), "Pro");
    let isa = tree
        .node(program)
        .attributes
        .iter()
        .find(|(key, _)| key == "isa");
    assert_eq!(
        isa.map(|(_, value)| value),
        Some(&AttributeValue::Text("air".into()))
    );
    let members = &tree.node(program).children;
    let owned = |items: &[(&str, u64, u64)]| -> Vec<(String, u64, u64)> {
        items
            .iter()
            .map(|&(name, start, end)| (name.to_string(), start, end))
            .collect()
    };
    assert_eq!(
        parts(&tree, members),
        owned(&[
            ("Dat", 0, 0x58),
            ("Sec:functions", 0x58, 0xe0),
            ("Sec:public_metadata", 0xe0, 0xe8),
            ("Sec:private_metadata", 0xe8, 0xf0),
            ("Sec:bitcode", 0xf0, 0xb80),
        ])
    );
    let bitcode = &tree.node(members[4]).children;
    assert_eq!(
        parts(&tree, &bitcode[..5]),
        owned(&[
            ("Lab:FullscreenVert", 0xf0, 0xf0),
            ("Dat", 0xf0, 0x104),
            ("Dat", 0x104, 0x108),
            ("Sec:IDENTIFICATION_BLOCK_ID", 264, 284),
            ("Sec:MODULE_BLOCK", 284, 2932),
        ])
    );
    // The padding after the module is `Data` too.
    let last = *bitcode.last().unwrap();
    assert_eq!(parts(&tree, &[last]), owned(&[("Dat", 2932, 2944)]));
    // Bytes in the bitcode region that no module holds are `Data`.
    let mut longer = bytes.clone();
    longer.extend([0; 16]);
    longer[0x50..0x58].copy_from_slice(&(0xa90u64 + 16).to_le_bytes());
    let tree_longer = MetallibReader::new().read(&longer).unwrap();
    let region = *tree_longer
        .node(tree_longer.body().unwrap())
        .children
        .last()
        .unwrap();
    let last = *tree_longer.node(region).children.last().unwrap();
    assert_eq!(parts(&tree_longer, &[last]), owned(&[("Dat", 2944, 2960)]));
    let instructions = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == MachineNode::Instruction.node_type())
        .count();
    assert!(instructions > 10, "{instructions}");
}

#[test]
fn a_damaged_library_is_an_error() {
    let bytes = fixture();
    let read = |bytes: &[u8]| {
        matches!(
            MetallibReader::new().read(bytes),
            Err(MachineCodeError::Decoder(_))
        )
    };
    let damage = |at: usize, value: &[u8]| {
        let mut wrong = bytes.clone();
        wrong[at..at + value.len()].copy_from_slice(value);
        read(&wrong)
    };
    assert!(damage(0, b"MTLX"));
    assert!(read(&bytes[..0x40]));
    // A region past the end, or over the header.
    assert!(damage(0x50, &0x1000u64.to_le_bytes()));
    assert!(damage(0x28, &0x10u64.to_le_bytes()));
    // An entry count, size or field past the list.
    assert!(damage(0x58, &2u32.to_le_bytes()));
    assert!(damage(0x5c, &0x1000u32.to_le_bytes()));
    let mdsz = find(&bytes, b"MDSZ");
    assert!(damage(mdsz + 4, &0x100u16.to_le_bytes()));
    // A module past the bitcode, or one that is not bitcode.
    assert!(damage(mdsz + 6, &0x1000u64.to_le_bytes()));
    let offt = find(&bytes, b"OFFT");
    assert!(damage(offt + 6 + 16, &4u64.to_le_bytes()));
    // An entry with no name.
    assert!(damage(find(&bytes, b"NAME"), b"NAMX"));
    // An entry with no end.
    let endt = find(&bytes, b"ENDT");
    assert!(damage(endt, b"ENDX"));
}
