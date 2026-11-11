use uast_core::{AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, Processor, Tree};

use crate::{CrateTarget, MachineCodeError, MachineReader};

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

/// The `value` of every immediate under `id`, in order.
fn immediates(tree: &Tree, id: NodeId, values: &mut Vec<i64>) {
    let node = tree.node(id);
    if node.node_type == MachineNode::Immediate.node_type()
        && let Some(AttributeValue::Integer(value)) = attribute(tree, id, "value")
    {
        values.push(*value);
    }
    for &child in &node.children {
        immediates(tree, child, values);
    }
}

/// Each instruction's span length and address, and the `value` of every immediate in
/// it, in order.
fn decoded(tree: &Tree) -> Vec<(u64, i64, Vec<i64>)> {
    of_kind(tree, MachineNode::Instruction)
        .into_iter()
        .map(|id| {
            let node = tree.node(id);
            let address = match attribute(tree, id, "address") {
                Some(AttributeValue::Integer(address)) => *address,
                _ => -1,
            };
            let mut values = Vec::new();
            immediates(tree, id, &mut values);
            (node.span.end - node.span.start, address, values)
        })
        .collect()
}

#[test]
fn vax_code_is_decoded_and_printed_as_gnu_writes_it() {
    let bytes = [
        0xbb, 0x3f, // pushr $0x3f
        0x7b, 0x43, 0xa2, 0xfc, 0x50, 0xae, 0x10, 0xae,
        0x14, // ediv -4(r2)[r3],r0,16(sp),20(sp)
        0xd0, 0xef, 0x10, 0x00, 0x00, 0x00, 0x52, // movl 0x1021,r2: PC-relative
        0xd0, 0x9f, 0x34, 0x12, 0x00, 0x00, 0x51, // movl *$0x1234,r1: absolute
        0x11, 0xfe, // brb to itself
        0xff, // an escape with nothing after it
    ];
    let tree = MachineReader::new("vax".parse().unwrap())
        .at(0x1000)
        .read(&bytes)
        .unwrap();
    assert_eq!(mnemonics(&tree), ["pushr", "ediv", "movl", "movl", "brb"]);
    let found = decoded(&tree);
    assert_eq!(found[0], (2, 0x1000, vec![0x3f]));
    assert_eq!(found[1], (9, 0x1002, vec![-4, 16, 20]));
    // The displacement counts from the end of the operand's own bytes, 0x1011.
    assert_eq!(found[2], (7, 0x100b, vec![0x1021]));
    assert_eq!(found[3], (7, 0x1012, vec![0x1234]));
    assert_eq!(found[4], (2, 0x1019, vec![0x1019]));
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1);
    assert_eq!(tree.node(data[0]).span.start, 27);
}

#[test]
fn an_itanium_bundle_is_three_instructions_in_its_slots() {
    // From yaxpeax-ia64's tests: [MMB] cmp.eq p6,p7=0x0,r32; adds r36=0x1,r32;
    // (p06) br.cond.dpnt.few $+0x5d0;; then [MLX] alloc r34=ar.pfs,5,5,0;
    // movl r32=0xfffffffffffff5f8;; and sixteen bytes with an invalid template.
    let mut bytes = vec![
        0x19, 0x30, 0x00, 0x40, 0x07, 0x39, 0x40, 0x0a, 0x80, 0x00, 0x42, 0x03, 0xd0, 0x05, 0x00,
        0x43, 0x05, 0x10, 0x15, 0x0a, 0x80, 0xc5, 0xff, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x84, 0xf7,
        0xaf, 0x6f,
    ];
    bytes.extend([0x1e; 16]);
    let tree = MachineReader::new("ia64".parse().unwrap())
        .at(0x4000)
        .read(&bytes)
        .unwrap();
    assert_eq!(mnemonics(&tree), ["cmp", "adds", "br", "alloc", "movl"]);
    let instructions = of_kind(&tree, MachineNode::Instruction);
    let facts: Vec<(i64, String, bool, i64)> = instructions
        .iter()
        .map(|&id| {
            let slot = match attribute(&tree, id, "slot") {
                Some(AttributeValue::Integer(slot)) => *slot,
                _ => -1,
            };
            let unit = match attribute(&tree, id, "unit") {
                Some(AttributeValue::Text(unit)) => unit.clone(),
                _ => String::new(),
            };
            let address = match attribute(&tree, id, "address") {
                Some(AttributeValue::Integer(address)) => *address,
                _ => -1,
            };
            (slot, unit, attribute(&tree, id, "stop").is_some(), address)
        })
        .collect();
    assert_eq!(
        facts,
        [
            (0, "M".to_string(), false, 0x4000),
            (1, "M".to_string(), false, 0x4000),
            (2, "B".to_string(), true, 0x4000),
            (0, "M".to_string(), false, 0x4010),
            (1, "L".to_string(), true, 0x4010),
        ]
    );
    // Every slot spans its whole bundle; the branch reaches 0x4000 + 0x5d0, under the
    // predicate p6.
    for &id in &instructions[..3] {
        assert_eq!((tree.node(id).span.start, tree.node(id).span.end), (0, 16));
    }
    assert_eq!(decoded(&tree)[2].2, vec![0x45d0]);
    let predicate = of_kind(&tree, MachineNode::Predicate);
    assert_eq!(predicate.len(), 1);
    let guard = tree.node(predicate[0]).children[0];
    assert_eq!(
        attribute(&tree, guard, "name"),
        Some(&AttributeValue::Text("p6".into()))
    );
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1);
    assert_eq!(
        (tree.node(data[0]).span.start, tree.node(data[0]).span.end),
        (32, 48)
    );
}

#[test]
fn z80_and_8051_code_is_decoded_with_absolute_targets() {
    let bytes = [
        0x3e, 0x01, // ld a, 0x1
        0xdd, 0x7e, 0xfb, // ld a, (ix-5)
        0xfd, 0xcb, 0x05, 0x46, // bit 0, (iy+5)
        0x08, // ex af, af'
        0x18, 0xfe, // jr to itself
        0xed, 0x00, // undefined
        0xc9, // ret
        0xc3, 0x50, // jp, cut short, whose second byte is `ld d, b`
    ];
    let tree = MachineReader::new("z80".parse().unwrap())
        .at(0x100)
        .read(&bytes)
        .unwrap();
    assert_eq!(
        mnemonics(&tree),
        ["ld", "ld", "bit", "ex", "jr", "nop", "ret", "ld"]
    );
    let found = decoded(&tree);
    assert_eq!(found[1], (3, 0x102, vec![-5]));
    assert_eq!(found[4], (2, 0x10a, vec![0x10a]));
    let data: Vec<(u64, u64)> = of_kind(&tree, MachineNode::Data)
        .into_iter()
        .map(|id| (tree.node(id).span.start, tree.node(id).span.end))
        .collect();
    // The undefined `ed 00` is one byte of data, and its `00` a nop.
    assert_eq!(data, [(12, 13), (15, 16)]);

    let bytes = [
        0x74, 0x0a, // mov a, #0x0a
        0x80, 0xfe, // sjmp to itself
        0x30, 0x20, 0x03, // jnb 0x20, three bytes on
        0xa5, // reserved
        0x73, // jmp @a+dptr
        0xa0, 0x21, // orl c, /0x21
    ];
    let tree = MachineReader::new("8051".parse().unwrap())
        .at(0x200)
        .read(&bytes)
        .unwrap();
    assert_eq!(mnemonics(&tree), ["mov", "sjmp", "jnb", "jmp", "orl"]);
    let found = decoded(&tree);
    assert_eq!(found[1], (2, 0x202, vec![0x202]));
    assert_eq!(found[2], (3, 0x204, vec![0x20, 0x20a]));
    assert_eq!(of_kind(&tree, MachineNode::Data).len(), 1);
    assert_eq!(of_kind(&tree, MachineNode::Memory).len(), 1);
}

#[test]
fn decoders_print_the_text_gnu_reads() {
    let text = |target: CrateTarget, bytes: &[u8], address: u64| {
        let (_, slots) = target.decode(bytes, address).unwrap();
        slots
            .into_iter()
            .map(|slot| slot.text)
            .collect::<Vec<_>>()
            .join("; ")
    };
    let vax = [0x7b, 0x43, 0xa2, 0xfc, 0x50, 0xae, 0x10, 0xae, 0x14];
    assert_eq!(
        text(CrateTarget::Vax, &vax, 0),
        "ediv -4(r2)[r3],r0,16(sp),20(sp)"
    );
    assert_eq!(
        text(CrateTarget::Vax, &[0xd0, 0x9f, 0x34, 0x12, 0, 0, 0x51], 0),
        "movl *$0x1234,r1"
    );
    // jmp through the longword at 0x2000, PC-relative and deferred.
    assert_eq!(
        text(CrateTarget::Vax, &[0x17, 0xff, 0xfa, 0x0f, 0, 0], 0x1000),
        "jmp *0x2000"
    );
    assert_eq!(text(CrateTarget::Z80, &[0x18, 0xfe], 0x10a), "JR 0x10a");
    assert_eq!(
        text(CrateTarget::I8051, &[0x80, 0xfe], 0x202),
        "SJMP 0x0202"
    );
    assert_eq!(
        text(CrateTarget::I8051, &[0x74, 0x0a], 0x200),
        "MOV A,#0x0A",
        "an immediate keeps its mark"
    );
    let bundle = [
        0x11, 0x10, 0x0c, 0x00, 0x80, 0x05, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x68, 0xfd, 0xff,
        0x48,
    ];
    assert_eq!(
        text(CrateTarget::Ia64, &bundle, 0x1000),
        "alloc r2=ar.pfs,3,0,0; nop.i 0x0; br.many 0xd60"
    );
}

#[test]
fn a_reader_on_a_processor_refuses_what_it_lacks() {
    let x86_64: InstructionSet = "x86-64".parse().unwrap();
    // popcnt eax, ebx; vpaddd ymm0, ymm1, ymm2; vpaddd zmm0, zmm1, zmm2; nop
    let bytes = [
        0xf3, 0x0f, 0xb8, 0xc3, 0xc5, 0xf5, 0xfe, 0xc2, 0x62, 0xf1, 0x75, 0x48, 0xfe, 0xc2, 0x90,
    ];
    let on = |name: &str| {
        let processor: Processor = name.parse().unwrap();
        MachineReader::new(x86_64)
            .on(processor)
            .at(0x1000)
            .read(&bytes)
            .unwrap()
    };
    let tree = on("x86-64-v2");
    let program = tree.body().unwrap();
    assert_eq!(
        attribute(&tree, program, "processor"),
        Some(&AttributeValue::Text("x86-64-v2".to_string()))
    );
    assert_eq!(mnemonics(&tree), ["popcnt", "nop"]);
    let refused: Vec<_> = of_kind(&tree, MachineNode::Data)
        .into_iter()
        .map(|id| {
            let span = tree.node(id).span;
            let needs = attribute(&tree, id, "needs").and_then(AttributeValue::as_text);
            let address = attribute(&tree, id, "address");
            (
                span.start,
                span.end,
                needs.map(str::to_string),
                address.cloned(),
            )
        })
        .collect();
    assert_eq!(
        refused,
        [
            (
                4,
                8,
                Some("avx2".to_string()),
                Some(AttributeValue::Integer(0x1004))
            ),
            (
                8,
                14,
                Some("avx512f".to_string()),
                Some(AttributeValue::Integer(0x1008))
            ),
        ]
    );
    // The nop after them is read at its own address.
    let nop = of_kind(&tree, MachineNode::Instruction)[1];
    assert_eq!(
        attribute(&tree, nop, "address"),
        Some(&AttributeValue::Integer(0x100e))
    );
    // x86-64-v3 has AVX2 but not AVX-512; Zen 4 has both.
    assert_eq!(mnemonics(&on("x86-64-v3")), ["popcnt", "vpaddd", "nop"]);
    assert_eq!(
        mnemonics(&on("znver4")),
        ["popcnt", "vpaddd", "vpaddd", "nop"]
    );
    // Without a processor nothing is refused, and none is stated.
    let tree = MachineReader::new(x86_64).read(&bytes).unwrap();
    assert_eq!(mnemonics(&tree).len(), 4);
    assert_eq!(attribute(&tree, tree.body().unwrap(), "processor"), None);
}

#[test]
fn an_aarch64_reader_refuses_by_profile() {
    let aarch64: InstructionSet = "aarch64".parse().unwrap();
    // ldadd w0, w1, [x2]; add z0.s, z0.s, z1.s; paciasp; ret
    let bytes = [
        0x41, 0x00, 0x20, 0xb8, 0x20, 0x00, 0xa1, 0x04, 0x3f, 0x23, 0x03, 0xd5, 0xc0, 0x03, 0x5f,
        0xd6,
    ];
    let on = |name: &str| {
        let processor: Processor = name.parse().unwrap();
        MachineReader::new(aarch64)
            .on(processor)
            .read(&bytes)
            .unwrap()
    };
    let tree = on("armv8-a");
    assert_eq!(mnemonics(&tree), ["paciasp", "ret"]);
    let needs: Vec<_> = of_kind(&tree, MachineNode::Data)
        .into_iter()
        .filter_map(|id| attribute(&tree, id, "needs").and_then(AttributeValue::as_text))
        .collect();
    assert_eq!(needs, ["lse", "sve"]);
    assert_eq!(mnemonics(&on("armv8.1-a")), ["ldadd", "paciasp", "ret"]);
    assert_eq!(
        mnemonics(&on("armv9-a")),
        ["ldadd", "add", "paciasp", "ret"]
    );
}

#[test]
fn a_processor_of_another_instruction_set_is_refused() {
    let x86_64: InstructionSet = "x86-64".parse().unwrap();
    let arm: Processor = "armv8-a".parse().unwrap();
    assert_eq!(
        MachineReader::new(x86_64).on(arm).read(&[0x90]),
        Err(MachineCodeError::ForeignProcessor(arm, x86_64))
    );
    assert_eq!(
        MachineCodeError::ForeignProcessor(arm, x86_64).to_string(),
        "armv8-a does not execute x86-64 machine code"
    );
}

/// What a reader on `processor` refuses in `bytes` of `isa`: each refusal's `needs`.
fn refusals(isa: &str, processor: &str, bytes: &[u8]) -> Vec<String> {
    let reader = MachineReader::new(isa.parse().unwrap()).on(processor.parse().unwrap());
    let tree = reader.read(bytes).unwrap();
    of_kind(&tree, MachineNode::Data)
        .into_iter()
        .map(|id| {
            let needs = attribute(&tree, id, "needs").and_then(AttributeValue::as_text);
            needs.unwrap_or("").to_string()
        })
        .collect()
}

#[test]
fn refusal_reads_the_encoding_and_the_whole_mnemonic() {
    // vpdpbusd ymm0, ymm1, ymm2 in EVEX prints as its VEX form does.
    let vnni = [0x62, 0xf2, 0x75, 0x28, 0x50, 0xc2];
    assert!(refusals("x86-64", "icelake-server", &vnni).is_empty());
    assert_eq!(refusals("x86-64", "haswell", &vnni), ["avx512f,avx512vnni"]);
    // vpmadd52luq ymm0, ymm1, ymm2 in EVEX.
    let ifma = [0x62, 0xf2, 0xf5, 0x28, 0xb4, 0xc2];
    assert!(refusals("x86-64", "znver4", &ifma).is_empty());
    assert_eq!(refusals("x86-64", "haswell", &ifma), ["avx512f,avx512ifma"]);
    // lock cmpxchg16b xmmword ptr [rax]
    let locked = [0xf0, 0x48, 0x0f, 0xc7, 0x08];
    assert_eq!(refusals("x86-64", "x86-64", &locked), ["cx16"]);
    assert!(refusals("x86-64", "x86-64-v2", &locked).is_empty());
    // bfmmla z0.s, z1.h, z2.h needs BF16, which Armv9.0 lacks.
    let bfmmla = [0x20, 0xe4, 0x62, 0x64];
    assert_eq!(refusals("aarch64", "armv9-a", &bfmmla), ["bf16"]);
    assert!(refusals("aarch64", "armv9.1-a", &bfmmla).is_empty());
}
