use uast_core::{AttributeValue, MachineNode, NodeId, NodeType, Span, Tree, TreeBuilder};

use crate::SassReader;

/// Volta words as `nvdisasm` prints them: `MOV R1, c[0x0][0x28]`, `EXIT`, a `BRA` to
/// itself and a `NOP`.
const VOLTA: [(u64, u64); 4] = [
    (0x0000_0a00_0001_7a02, 0x000f_c400_0000_0f00),
    (0x0000_0000_0000_794d, 0x000f_ea00_0380_0000),
    (0xffff_fff0_0000_7947, 0x000f_c000_0383_ffff),
    (0x0000_0000_0000_7918, 0x000f_c000_0000_0000),
];

fn volta() -> Vec<u8> {
    VOLTA
        .iter()
        .flat_map(|&(low, high)| [low.to_le_bytes(), high.to_le_bytes()])
        .flatten()
        .collect()
}

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id).attribute(key)
}

/// The program's items as `kind@address` with the label's name or the word's encoding.
fn items(tree: &Tree) -> Vec<String> {
    let program = tree.body().unwrap();
    tree.node(program)
        .children
        .iter()
        .map(|&id| {
            let text = |key| match attribute(tree, id, key) {
                Some(AttributeValue::Text(text)) => text.clone(),
                Some(AttributeValue::Integer(number)) => format!("{number:#x}"),
                Some(AttributeValue::Flag(flag)) => flag.to_string(),
                _ => String::new(),
            };
            match kind(tree, id).unwrap() {
                MachineNode::Label => format!("Label {}", text("name")),
                MachineNode::Instruction => {
                    format!("Instruction@{} {}", text("address"), text("encoding"))
                }
                MachineNode::Data => format!("Data@{} {}", text("address"), text("control")),
                other => panic!("{other:?} among the words"),
            }
        })
        .collect()
}

#[test]
fn volta_code_is_one_instruction_per_sixteen_bytes() {
    let bytes = volta();
    let tree = SassReader::new(70).read(&bytes).unwrap();
    let program = tree.body().unwrap();
    assert_eq!(
        attribute(&tree, program, "isa"),
        Some(&AttributeValue::Text("sass".into()))
    );
    assert_eq!(
        attribute(&tree, program, "processor"),
        Some(&AttributeValue::Text("sm_70".into()))
    );
    assert_eq!(
        items(&tree),
        [
            "Instruction@0x0 0x00000a0000017a02 0x000fc40000000f00",
            "Instruction@0x10 0x000000000000794d 0x000fea0003800000",
            "Instruction@0x20 0xfffffff000007947 0x000fc0000383ffff",
            "Instruction@0x30 0x0000000000007918 0x000fc00000000000",
        ]
    );
    for (index, &id) in tree.node(program).children.iter().enumerate() {
        let span = tree.node(id).span;
        assert_eq!(
            (span.start, span.end),
            (index as u64 * 16, index as u64 * 16 + 16)
        );
    }
}

#[test]
fn maxwell_and_kepler_groups_open_with_a_control_word() {
    let bytes: Vec<u8> = (0..16u64).flat_map(u64::to_le_bytes).collect();
    let maxwell = items(&SassReader::new(52).read(&bytes).unwrap());
    let controls: Vec<usize> = maxwell
        .iter()
        .enumerate()
        .filter(|(_, item)| item.ends_with("true"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(controls, [0, 4, 8, 12]);
    assert_eq!(maxwell[1], "Instruction@0x8 0x0000000000000001");

    let kepler = items(&SassReader::new(35).read(&bytes).unwrap());
    let controls: Vec<usize> = kepler
        .iter()
        .enumerate()
        .filter(|(_, item)| item.ends_with("true"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(controls, [0, 8]);

    let fermi = items(&SassReader::new(20).read(&bytes).unwrap());
    assert!(fermi.iter().all(|item| item.starts_with("Instruction")));
    assert_eq!(fermi.len(), 16);
}

#[test]
fn labels_go_before_their_word_and_a_partial_word_is_data() {
    let mut bytes = volta();
    bytes.extend([0xAA; 4]);
    let mut builder = TreeBuilder::new();
    let labels = [
        (0x1000, "kernel".to_string()),
        (0x1018, "inside".to_string()),
        (0x1020, "loop".to_string()),
    ];
    let program = SassReader::new(75)
        .at(0x1000)
        .program_into(&mut builder, &bytes, 7, &labels)
        .unwrap();
    let whole = Span {
        start: 0,
        end: 7 + bytes.len() as u64,
    };
    let root = builder
        .push(NodeType::ROOT, whole, Vec::new(), &[program])
        .unwrap();
    let tree = builder.finish(root).unwrap();
    let kinds: Vec<String> = tree
        .node(program)
        .children
        .iter()
        .map(|&id| match kind(&tree, id).unwrap() {
            MachineNode::Label => match attribute(&tree, id, "name") {
                Some(AttributeValue::Text(name)) => name.clone(),
                _ => panic!("a label without a name"),
            },
            other => other.name().to_string(),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "kernel",
            "Instruction",
            "Instruction",
            "loop",
            "Instruction",
            "Instruction",
            "Data"
        ]
    );
    let last = *tree.node(program).children.last().unwrap();
    assert_eq!(
        (tree.node(last).span.start, tree.node(last).span.end),
        (7 + 64, 7 + 68)
    );
    assert_eq!(
        attribute(&tree, last, "address"),
        Some(&AttributeValue::Integer(0x1040))
    );
    assert_eq!(attribute(&tree, last, "control"), None);
}

#[test]
fn a_cubin_names_its_generation_in_either_abi() {
    // ABI version 7: the low byte, and bit 11 for `sm_90a`. EF_CUDA_SM70 with
    // EF_CUDA_TEXMODE_UNIFIED, EF_CUDA_64BIT_ADDRESS and EF_CUDA_VIRTUAL_SM(SM70).
    let volta = SassReader::of_cubin(0x0046_0546, 7).unwrap();
    assert_eq!((volta.sm(), volta.processor().as_str()), (70, "sm_70"));
    let hopper = SassReader::of_cubin(0x005a_0d5a, 7).unwrap();
    assert_eq!(hopper.processor(), "sm_90a");
    // ABI version 8: the second byte, and bit 3 for `sm_100a`.
    let blackwell = SassReader::of_cubin(0x0000_6400, 8).unwrap();
    assert_eq!(blackwell.processor(), "sm_100");
    let variant = SassReader::of_cubin(0x0000_6408, 8).unwrap();
    assert_eq!(variant.processor(), "sm_100a");
    assert_eq!(SassReader::of_cubin(0x0000_0500, 7), None);
    assert_eq!(SassReader::new(90).accelerated().processor(), "sm_90a");
}

#[test]
fn an_nvdisasm_listing_and_the_code_it_lists_read_alike() {
    use uast_asm::AssemblyReader;
    use uast_core::{AssemblySyntax, InstructionSet};
    let source = include_str!("../../uast-asm/tests/fixtures/sass.s");
    let text = AssemblyReader::new(InstructionSet::SASS, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let noted = |tree: &Tree| -> Vec<(AttributeValue, AttributeValue)> {
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| kind(tree, id) == Some(MachineNode::Instruction))
            .map(|id| {
                (
                    attribute(tree, id, "address").cloned().unwrap(),
                    attribute(tree, id, "encoding").cloned().unwrap(),
                )
            })
            .collect()
    };
    let listed = noted(&text);
    // The code the listing prints, rebuilt from its encodings.
    let bytes: Vec<u8> = listed
        .iter()
        .flat_map(|(_, encoding)| {
            let AttributeValue::Text(encoding) = encoding else {
                panic!("an encoding")
            };
            encoding
                .split(' ')
                .flat_map(|word| u64::from_str_radix(&word[2..], 16).unwrap().to_le_bytes())
                .collect::<Vec<u8>>()
        })
        .collect();
    let binary = SassReader::new(70).read(&bytes).unwrap();
    assert_eq!(noted(&binary), listed);
}
