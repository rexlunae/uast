use uast_core::{AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, Tree};

use crate::{MachineCodeError, MachineReader};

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

fn mnemonics(tree: &Tree) -> Vec<String> {
    of_kind(tree, MachineNode::Mnemonic)
        .into_iter()
        .map(|id| match attribute(tree, id, "name") {
            Some(AttributeValue::Text(name)) => name.clone(),
            other => panic!("a mnemonic name, not {other:?}"),
        })
        .collect()
}

#[test]
fn each_instruction_spans_its_bytes_at_its_address() {
    // mov eax, 1; nop; ret
    let bytes = [0xb8, 0x01, 0x00, 0x00, 0x00, 0x90, 0xc3];
    let tree = MachineReader::new(InstructionSet::X86_64)
        .at(0x1000)
        .read(&bytes)
        .unwrap();
    assert_eq!(mnemonics(&tree), ["mov", "nop", "ret"]);
    let instructions = of_kind(&tree, MachineNode::Instruction);
    let spans: Vec<(u64, u64)> = instructions
        .iter()
        .map(|&id| (tree.node(id).span.start, tree.node(id).span.end))
        .collect();
    assert_eq!(spans, [(0, 5), (5, 6), (6, 7)]);
    let addresses: Vec<_> = instructions
        .iter()
        .map(|&id| attribute(&tree, id, "address").cloned())
        .collect();
    assert_eq!(
        addresses,
        [0x1000, 0x1005, 0x1006].map(|a| Some(AttributeValue::Integer(a)))
    );
    // The operands are read by the assembly reader, so they are typed.
    assert_eq!(of_kind(&tree, MachineNode::Register).len(), 1);
    assert_eq!(of_kind(&tree, MachineNode::Immediate).len(), 1);
    let program = tree.body().unwrap();
    assert_eq!(
        attribute(&tree, program, "syntax"),
        Some(&AttributeValue::Text("intel".into()))
    );
    assert_eq!(
        tree.language_of(program).unwrap().to_string(),
        "code:machine"
    );
}

#[test]
fn bytes_that_do_not_decode_are_kept_as_data_and_the_read_resumes() {
    // An all-ones RISC-V word is reserved; `addi zero, zero, 0` follows, which
    // Capstone prints as its alias `nop`.
    let bytes = [0xff, 0xff, 0xff, 0xff, 0x13, 0x00, 0x00, 0x00];
    let tree = MachineReader::new(InstructionSet::RISCV32)
        .read(&bytes)
        .unwrap();
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1, "one run of data, not one node per step");
    assert_eq!(tree.node(data[0]).span.start, 0);
    assert_eq!(tree.node(data[0]).span.end, 4);
    assert_eq!(
        attribute(&tree, data[0], "address"),
        Some(&AttributeValue::Integer(0))
    );
    assert_eq!(mnemonics(&tree), ["nop"]);

    // A trailing fragment shorter than any instruction is data too.
    let tree = MachineReader::new(InstructionSet::AARCH64)
        .read(&[0x1f, 0x20, 0x03, 0xd5, 0x00])
        .unwrap();
    assert_eq!(mnemonics(&tree), ["nop"]);
    assert_eq!(of_kind(&tree, MachineNode::Data).len(), 1);
}

#[test]
fn byte_order_is_stated_only_where_it_changes_meaning() {
    // `addiu $v0, $zero, 1` in both byte orders.
    let big = [0x24, 0x02, 0x00, 0x01];
    let little = [0x01, 0x00, 0x02, 0x24];
    let reader = MachineReader::new(InstructionSet::MIPS);
    for (tree, order) in [
        (reader.read(&big).unwrap(), ByteOrder::Big),
        (
            reader
                .with_byte_order(ByteOrder::Little)
                .read(&little)
                .unwrap(),
            ByteOrder::Little,
        ),
    ] {
        assert_eq!(mnemonics(&tree), ["addiu"]);
        let program = tree.body().unwrap();
        assert_eq!(
            tree.byte_order_of(program).unwrap(),
            Some(order),
            "MIPS is bi-endian, so either order is stated"
        );
    }

    // x86 has one byte order, so it is never stated.
    let tree = MachineReader::new(InstructionSet::X86_64)
        .read(&[0x90])
        .unwrap();
    assert_eq!(tree.byte_order_of(tree.body().unwrap()).unwrap(), None);
}

#[test]
fn an_order_an_instruction_set_does_not_have_is_refused() {
    let error = MachineReader::new(InstructionSet::X86_64)
        .with_byte_order(ByteOrder::Big)
        .read(&[0x90])
        .unwrap_err();
    assert!(matches!(error, MachineCodeError::Unsupported(_)), "{error}");
}

#[test]
fn an_instruction_set_no_decoder_reads_is_refused() {
    assert!(!MachineReader::decodes(InstructionSet::AMDGCN));
    let error = MachineReader::new(InstructionSet::AMDGCN)
        .read(&[0])
        .unwrap_err();
    assert!(matches!(error, MachineCodeError::Unsupported(_)), "{error}");
}

#[test]
fn eight_bit_processors_decode_too() {
    // lda #$01; sta $0200; rts
    let mos6502: InstructionSet = "mos6502".parse().unwrap();
    assert!(MachineReader::decodes(mos6502));
    let tree = MachineReader::new(mos6502)
        .read(&[0xa9, 0x01, 0x8d, 0x00, 0x02, 0x60])
        .unwrap();
    assert_eq!(mnemonics(&tree), ["lda", "sta", "rts"]);
}

#[test]
fn every_instruction_set_capstone_reads_is_decodable() {
    for name in [
        "x86-16",
        "x86",
        "x86-64",
        "arm",
        "thumb",
        "aarch64",
        "mips",
        "mips64",
        "powerpc",
        "powerpc64",
        "sparc",
        "sparcv9",
        "s390x",
        "riscv32",
        "riscv64",
        "m68k",
        "sh",
        "ebpf",
        "xcore",
        "tricore",
        "mos6502",
        "wdc65816",
        "m6809",
        "m68hc05",
        "m68hc08",
        "m68hc11",
        "m68hc12",
        "tms320c6000",
        "evm",
        "iamcu",
    ] {
        let isa: InstructionSet = name.parse().unwrap();
        assert!(MachineReader::decodes(isa), "{name}");
        // Decodable means a decoder starts, not only that a mapping exists.
        let read = MachineReader::new(isa).read(&[]);
        assert!(read.is_ok(), "{name}: {read:?}");
    }
}

#[test]
fn the_wdc_65816_and_the_intel_mcu_read_in_their_usual_state() {
    // lda #$0201 (a 16-bit accumulator); nop
    let tree = MachineReader::new("wdc65816".parse().unwrap())
        .read(&[0xa9, 0x01, 0x02, 0xea])
        .unwrap();
    assert_eq!(mnemonics(&tree), ["lda", "nop"]);
    let tree = MachineReader::new("iamcu".parse().unwrap())
        .read(&[0x90])
        .unwrap();
    assert_eq!(mnemonics(&tree), ["nop"]);
}

#[test]
fn a_read_resumes_where_the_decoder_can_start_an_instruction() {
    // An invalid MIPS word, then addiu $v0, $zero, 1. MIPS words are aligned, so the
    // read must not resume halfway through the bad word and swallow the good one.
    let tree = MachineReader::new(InstructionSet::MIPS)
        .with_byte_order(ByteOrder::Big)
        .read(&[0xff, 0xff, 0x00, 0x00, 0x24, 0x02, 0x00, 0x01])
        .unwrap();
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1);
    assert_eq!(
        (tree.node(data[0]).span.start, tree.node(data[0]).span.end),
        (0, 4)
    );
    assert_eq!(mnemonics(&tree), ["addiu"]);
}

#[test]
fn a_high_half_address_keeps_all_its_bits() {
    let base = 0xffff_8000_0000_0000_u64;
    let tree = MachineReader::new(InstructionSet::X86_64)
        .at(base)
        .read(&[0x90, 0xff])
        .unwrap();
    let addresses: Vec<u64> = of_kind(&tree, MachineNode::Instruction)
        .into_iter()
        .chain(of_kind(&tree, MachineNode::Data))
        .map(|id| match attribute(&tree, id, "address") {
            Some(AttributeValue::Integer(bits)) => *bits as u64,
            other => panic!("an address, not {other:?}"),
        })
        .collect();
    assert_eq!(addresses, [base, base + 1]);
}

#[test]
fn an_empty_input_is_an_empty_program() {
    let tree = MachineReader::new(InstructionSet::AARCH64)
        .read(&[])
        .unwrap();
    let program = tree.body().unwrap();
    assert!(tree.node(program).children.is_empty());
}

#[test]
fn a_container_places_code_and_its_symbols_in_its_own_tree() {
    use uast_core::{NodeType, Span, TreeBuilder};
    // Eight bytes of header, then `nop; ret` loaded at 0x400.
    let mut builder = TreeBuilder::new();
    let header = builder
        .push_leaf(NodeType::TOKEN, Span { start: 0, end: 8 }, Vec::new())
        .unwrap();
    let labels = [
        (0x401, "finish".to_string()),
        (0x400, "start".to_string()),
        (0x402, "past_the_end".to_string()),
    ];
    let program = MachineReader::new(InstructionSet::X86_64)
        .at(0x400)
        .program_into(&mut builder, &[0x90, 0xc3], 8, &labels)
        .unwrap();
    let whole = Span { start: 0, end: 10 };
    let group = builder
        .push(NodeType::GROUP, whole, Vec::new(), &[header, program])
        .unwrap();
    let root = builder
        .push(NodeType::ROOT, whole, Vec::new(), &[group])
        .unwrap();
    let tree = builder.finish(root).unwrap();

    let program = tree.node(group).children[1];
    assert_eq!(tree.node(program).span, Span { start: 8, end: 10 });
    // The program opens the machine dialect inside its container.
    assert_eq!(
        attribute(&tree, program, "language"),
        Some(&AttributeValue::Text("code:machine".into()))
    );
    let items: Vec<String> = tree
        .node(program)
        .children
        .iter()
        .map(|&id| {
            let node = tree.node(id);
            match MachineNode::from_type(node.node_type) {
                Some(MachineNode::Label) => match attribute(&tree, id, "name") {
                    Some(AttributeValue::Text(name)) => format!("{name}:"),
                    other => panic!("{other:?}"),
                },
                Some(kind) => format!("{}@{}", kind.name(), node.span.start),
                None => "?".into(),
            }
        })
        .collect();
    assert_eq!(
        items,
        ["start:", "Instruction@8", "finish:", "Instruction@9"],
        "labels sit before their instructions; one past the code is left out"
    );
}

#[test]
fn embedded_instruction_sets_read_through_the_yaxpeax_decoders() {
    for (isa, bytes, expected, lengths) in [
        // ld a, $01; jp $0150; swap a; nop; ret
        (
            "sm83",
            &[0x3e, 0x01, 0xc3, 0x50, 0x01, 0xcb, 0x37, 0x00, 0xc9][..],
            &["ld", "jp", "swap", "nop", "ret"][..],
            &[2, 3, 2, 1, 1][..],
        ),
        // movlw 0x55; return; nop
        (
            "pic",
            &[0x55, 0x0e, 0x12, 0x00, 0x00, 0x00],
            &["movlw", "return", "nop"],
            &[2, 2, 2],
        ),
        ("m16c", &[0x04, 0xf3], &["nop", "rts"], &[1, 1]),
        ("rx", &[0x03, 0x02], &["nop", "rts"], &[1, 1]),
        // push r8; mov r12, r22; ret
        (
            "avr",
            &[0x8f, 0x92, 0xc6, 0x2e, 0x08, 0x95],
            &["push", "mov", "ret"],
            &[2, 2, 2],
        ),
        // push r8; mov #3, r13; ret, which is `mov @sp+, pc` and printed as such
        (
            "msp430",
            &[0x08, 0x12, 0x3d, 0x40, 0x03, 0x00, 0x30, 0x41],
            &["push", "mov", "mov"],
            &[2, 4, 2],
        ),
    ] {
        let isa: InstructionSet = isa.parse().unwrap();
        assert!(MachineReader::decodes(isa), "{isa}");
        let tree = MachineReader::new(isa).read(bytes).unwrap();
        assert_eq!(mnemonics(&tree), expected, "{isa}");
        let spans: Vec<u64> = of_kind(&tree, MachineNode::Instruction)
            .into_iter()
            .map(|id| tree.node(id).span.end - tree.node(id).span.start)
            .collect();
        assert_eq!(spans, lengths, "{isa}");
        assert!(of_kind(&tree, MachineNode::Data).is_empty(), "{isa}");
    }
}

#[test]
fn a_hexagon_packet_that_does_not_decode_is_data_to_its_end() {
    // { r0 += mpyi(r1, #3); nop } :endloop0, which yaxpeax-hexagon 0.1 does not
    // read, then { jumpr r31 }.
    let words: [u32; 3] = [0xe101_8060, 0x7f00_c000, 0x529f_c000];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let tree = MachineReader::new("hexagon".parse().unwrap())
        .read(&bytes)
        .unwrap();
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1);
    assert_eq!(
        (tree.node(data[0]).span.start, tree.node(data[0]).span.end),
        (0, 8)
    );
    let instructions = of_kind(&tree, MachineNode::Instruction);
    assert_eq!(instructions.len(), 1);
    assert_eq!(
        (
            tree.node(instructions[0]).span.start,
            tree.node(instructions[0]).span.end
        ),
        (8, 12)
    );
}

#[test]
fn an_embedded_set_in_a_byte_order_it_lacks_is_unsupported() {
    let avr: InstructionSet = "avr".parse().unwrap();
    let result = MachineReader::new(avr)
        .with_byte_order(ByteOrder::Big)
        .read(&[0x08, 0x95]);
    assert!(matches!(result, Err(MachineCodeError::Unsupported(isa)) if isa == avr));
}
