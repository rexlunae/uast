//! The AMDGPU tables against LLVM: random instructions LLVM decoded
//! (`tests/fixtures/amdgpu-<processor>.corpus`, written by `amdgpu.py`) and the
//! `llvm-objdump` listing of compiled kernels.

use uast_core::{AttributeValue, MachineNode, NodeId, Tree};

use super::AmdgpuReader;
use crate::AmdgpuGeneration;

/// Each corpus line's dwords, the dwords LLVM read, and the mnemonic it printed.
fn corpus(text: &str) -> Vec<(Vec<u32>, usize, &str)> {
    text.lines()
        .map(|line| {
            let mut parts = line.split(" | ");
            let words = parts
                .next()
                .unwrap()
                .split(' ')
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let length = parts.next().unwrap().parse().unwrap();
            (words, length, parts.next().unwrap())
        })
        .collect()
}

fn agrees(generation: AmdgpuGeneration, text: &str) {
    let lines = corpus(text);
    assert!(lines.len() > 2000);
    let mut wrong = Vec::new();
    for (words, length, mnemonic) in &lines {
        let decoded = generation.decode(words);
        let ours = decoded.map(|instruction| (instruction.dwords, instruction.mnemonic));
        if ours != Some((*length, *mnemonic)) {
            wrong.push(format!(
                "{words:08x?}: LLVM {length} {mnemonic}, ours {ours:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        lines.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_gfx9_tables_agree_with_llvm_on_random_instructions() {
    agrees(
        AmdgpuGeneration::Gfx9,
        include_str!("../tests/fixtures/amdgpu-gfx90a.corpus"),
    );
}

#[test]
fn the_gfx11_tables_agree_with_llvm_on_random_instructions() {
    agrees(
        AmdgpuGeneration::Gfx11,
        include_str!("../tests/fixtures/amdgpu-gfx1100.corpus"),
    );
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    match tree.node(id).attribute(key) {
        Some(AttributeValue::Text(text)) => Some(text),
        _ => None,
    }
}

fn of_kind(tree: &Tree, kind: MachineNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| MachineNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

#[test]
fn compiled_gfx11_kernels_read_as_llvm_objdump_lists_them() {
    // Each listed instruction: its mnemonic, address and dwords.
    let listing = include_str!("../../uast-asm/tests/fixtures/amdgcn-objdump.s");
    let mut expected = Vec::new();
    let mut bytes = Vec::new();
    for line in listing.lines() {
        let Some((code, comment)) = line.split_once("// ") else {
            continue;
        };
        let Some((address, words)) = comment.split_once(": ") else {
            continue;
        };
        let address = i64::from_str_radix(address, 16).unwrap();
        let words: Vec<u32> = words
            .split_whitespace()
            .take_while(|word| !word.starts_with('<'))
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(address as usize, bytes.len());
        for word in &words {
            bytes.extend(word.to_le_bytes());
        }
        let encoding = words
            .iter()
            .map(|word| format!("{word:#010x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let mnemonic = code.split_whitespace().next().unwrap().to_string();
        expected.push((address, encoding, mnemonic));
    }
    assert!(expected.len() > 100);

    let tree = AmdgpuReader::new(AmdgpuGeneration::Gfx11)
        .read(&bytes)
        .unwrap();
    assert!(of_kind(&tree, MachineNode::Data).is_empty());
    let read: Vec<(i64, String, String)> = of_kind(&tree, MachineNode::Instruction)
        .into_iter()
        .map(|id| {
            let Some(&AttributeValue::Integer(address)) = tree.node(id).attribute("address") else {
                panic!("no address")
            };
            let mnemonic = tree
                .node(id)
                .children
                .iter()
                .find(|&&child| {
                    MachineNode::from_type(tree.node(child).node_type)
                        == Some(MachineNode::Mnemonic)
                })
                .and_then(|&child| text(&tree, child, "text"))
                .unwrap()
                .to_string();
            (
                address,
                text(&tree, id, "encoding").unwrap().to_string(),
                mnemonic,
            )
        })
        .collect();
    assert_eq!(read, expected);
}

#[test]
fn a_dual_issue_instruction_has_both_mnemonics_and_unknown_dwords_are_data() {
    // v_dual_mov_b32 v0, 0 :: v_dual_mov_b32 v1, s4, a dword no family holds,
    // s_endpgm, and two stray bytes.
    let mut bytes = Vec::new();
    for word in [0xca10_0080_u32, 0x0000_0004, 0xffff_ffff, 0xbfb0_0000] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend([1, 2]);
    let tree = AmdgpuReader::new(AmdgpuGeneration::Gfx11)
        .at(0x1000)
        .read(&bytes)
        .unwrap();
    let program = tree.body().unwrap();
    let kinds: Vec<_> = tree
        .node(program)
        .children
        .iter()
        .map(|&id| MachineNode::from_type(tree.node(id).node_type).unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            MachineNode::Instruction,
            MachineNode::Data,
            MachineNode::Instruction,
            MachineNode::Data
        ]
    );
    let dual = tree.node(program).children[0];
    let mnemonics: Vec<&str> = tree
        .node(dual)
        .children
        .iter()
        .filter(|&&id| {
            MachineNode::from_type(tree.node(id).node_type) == Some(MachineNode::Mnemonic)
        })
        .map(|&id| text(&tree, id, "text").unwrap())
        .collect();
    assert_eq!(mnemonics, ["v_dual_mov_b32", "v_dual_mov_b32"]);
    assert_eq!(text(&tree, dual, "family"), Some("vopd"));
    let data = tree.node(program).children[1];
    assert_eq!(
        tree.node(data).attribute("address"),
        Some(&AttributeValue::Integer(0x1008))
    );
    let end = tree.node(program).children[3];
    assert_eq!(tree.node(end).span.start, 16);
    assert_eq!(tree.node(end).span.end, 18);
}

#[test]
fn an_opcode_with_no_source_reads_no_extension() {
    // v_nop with the DPP (GFX11) or SDWA (GFX9) value in its unused source field is
    // one dword, as LLVM reads it.
    for (generation, word) in [
        (AmdgpuGeneration::Gfx11, 0x7e00_00fa_u32),
        (AmdgpuGeneration::Gfx9, 0x7e00_00f9),
    ] {
        let decoded = generation.decode(&[word, 0]).unwrap();
        assert_eq!((decoded.dwords, decoded.mnemonic), (1, "v_nop"));
    }
}
