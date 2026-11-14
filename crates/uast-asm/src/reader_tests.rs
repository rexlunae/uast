// The assembly reader against real compiler output for sixteen instruction sets, and
// against hand-written statements for the shapes each syntax is known for.

use uast_core::{
    AssemblySyntax, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, NodeType, Tree,
};

use crate::AssemblyReader;

/// `clang -O2 -S` output for one small C function, per instruction set.
const FIXTURES: &[(&str, AssemblySyntax, &str)] = &[
    (
        "x86-64",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/x86-64.s"),
    ),
    (
        "x86-64",
        AssemblySyntax::Intel,
        include_str!("../tests/fixtures/x86-64-intel.s"),
    ),
    (
        "aarch64",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/aarch64.s"),
    ),
    (
        "arm",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/arm.s"),
    ),
    (
        "thumb",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/thumb.s"),
    ),
    (
        "riscv64",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/riscv64.s"),
    ),
    (
        "mips",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/mips.s"),
    ),
    (
        "powerpc64",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/powerpc64.s"),
    ),
    (
        "s390x",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/s390x.s"),
    ),
    (
        "sparcv9",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/sparcv9.s"),
    ),
    (
        "loongarch64",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/loongarch64.s"),
    ),
    (
        "m68k",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/m68k.s"),
    ),
    (
        "avr",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/avr.s"),
    ),
    (
        "msp430",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/msp430.s"),
    ),
    (
        "hexagon",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/hexagon.s"),
    ),
    (
        "ebpf",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/ebpf.s"),
    ),
    (
        "ptx",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/ptx.s"),
    ),
    (
        "sass",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/sass.s"),
    ),
    (
        "amdgcn",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/amdgcn.s"),
    ),
    (
        "amdgcn",
        AssemblySyntax::Gnu,
        include_str!("../tests/fixtures/amdgcn-objdump.s"),
    ),
];

/// Instruction sets whose compilers print an algebraic syntax (`r0 = add(r1, r2)`,
/// Hexagon's `{ … }` packets) rather than mnemonic-and-operands; they are read
/// losslessly but not yet into instruction structure.
const ALGEBRAIC: &[&str] = &["hexagon", "ebpf"];

fn read(isa: &str, syntax: AssemblySyntax, source: &str) -> Tree {
    AssemblyReader::new(isa.parse().unwrap(), syntax)
        .read(source)
        .unwrap_or_else(|error| panic!("{isa}: {error}"))
}

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

fn text<'s>(tree: &Tree, source: &'s str, id: NodeId) -> &'s str {
    let span = tree.node(id).span;
    &source[span.start as usize..span.end as usize]
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id).attribute(key)
}

/// The statements and comments of a program, sections flattened.
fn statements(tree: &Tree) -> Vec<NodeId> {
    let program = tree.body().unwrap();
    let mut out = Vec::new();
    for &child in &tree.node(program).children {
        if kind(tree, child) == Some(MachineNode::Section) {
            out.extend(tree.node(child).children.iter().copied());
        } else {
            out.push(child);
        }
    }
    out
}

/// Every instruction, as a compact line: the mnemonic, its modifiers, then each operand
/// as the kinds and texts of its parts.
fn instructions(tree: &Tree, source: &str) -> Vec<String> {
    statements(tree)
        .into_iter()
        .filter(|&id| kind(tree, id) == Some(MachineNode::Instruction))
        .map(|id| render(tree, source, id))
        .collect()
}

fn render(tree: &Tree, source: &str, id: NodeId) -> String {
    let node = tree.node(id);
    match kind(tree, id) {
        Some(MachineNode::Instruction) => node
            .children
            .iter()
            .map(|&child| render(tree, source, child))
            .collect::<Vec<_>>()
            .join(" "),
        Some(MachineNode::Operand) | Some(MachineNode::Memory) => {
            let open = if kind(tree, id) == Some(MachineNode::Memory) {
                "M["
            } else {
                "("
            };
            let parts: Vec<String> = node
                .children
                .iter()
                .map(|&child| render(tree, source, child))
                .collect();
            let close = if open == "M[" { "]" } else { ")" };
            format!("{open}{}{close}", parts.join(" "))
        }
        Some(kind) => format!("{}:{}", &kind.name()[..3], text(tree, source, id)),
        None => format!("?:{}", text(tree, source, id)),
    }
}

#[test]
fn every_fixture_is_read_losslessly() {
    for &(isa, syntax, source) in FIXTURES {
        let tree = read(isa, syntax, source);
        let program = tree.body().unwrap();
        assert_eq!(kind(&tree, program), Some(MachineNode::Program), "{isa}");
        assert_eq!(
            attribute(&tree, program, "isa"),
            Some(&AttributeValue::Text(isa.to_string()))
        );
        assert_eq!(
            attribute(&tree, program, "syntax"),
            Some(&AttributeValue::Text(syntax.name().to_string()))
        );

        // Every byte that is not whitespace or a statement separator (PTX ends each
        // statement with one) lies inside a statement or a comment.
        let separator = crate::Lexicon::of(isa.parse().unwrap(), syntax).separator;
        let mut covered = vec![false; source.len()];
        for id in statements(&tree) {
            let span = tree.node(id).span;
            covered[span.start as usize..span.end as usize].fill(true);
        }
        for (index, byte) in source.bytes().enumerate() {
            assert!(
                covered[index] || byte.is_ascii_whitespace() || separator == Some(byte as char),
                "{isa}: byte {index} ({:?}) is in no statement",
                byte as char
            );
        }

        let errors = statements(&tree)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::ERROR)
            .count();
        if !ALGEBRAIC.contains(&isa) {
            assert_eq!(errors, 0, "{isa}");
            assert!(instructions(&tree, source).len() > 5, "{isa}");
        }
    }
}

#[test]
fn compiler_output_has_the_shapes_of_its_instruction_set() {
    let expect = |isa: &str, syntax, line: &str| {
        let source = FIXTURES
            .iter()
            .find(|(name, s, _)| *name == isa && *s == syntax)
            .unwrap()
            .2;
        let tree = read(isa, syntax, source);
        let lines = instructions(&tree, source);
        assert!(
            lines.iter().any(|l| l == line),
            "{isa}: no {line:?} in {lines:#?}"
        );
    };
    use AssemblySyntax::{Gnu, Intel};
    expect("x86-64", Gnu, "Mne:leaq (M[Imm:-5 Reg:%rcx]) (Reg:%rax)");
    expect("x86-64", Gnu, "Mne:cmpq (Imm:$-4) (Reg:%rax)");
    expect("x86-64", Intel, "Mne:lea (Reg:r8) (M[Reg:rip Add:g])");
    expect("aarch64", Gnu, "Mne:b Mod:.lt (Add:.LBB0_4)");
    expect(
        "aarch64",
        Gnu,
        "Mne:ldr (Reg:w12) (M[Reg:x0 Reg:x10 Mod:lsl Imm:#2])",
    );
    expect("arm", Gnu, "Mne:push (Reg:r4 Reg:lr)");
    expect("riscv64", Gnu, "Mne:lw (Reg:a4) (M[Imm:0 Reg:a0])");
    expect("riscv64", Gnu, "Mne:auipc (Reg:a4) (Add:%pcrel_hi(g))");
    expect("mips", Gnu, "Mne:addiu (Reg:$3) (Reg:$zero) (Imm:0)");
    expect("s390x", Gnu, "Mne:cijle (Reg:%r3) (Imm:0) (Add:.LBB0_9)");
    expect("sparcv9", Gnu, "Mne:save (Reg:%sp) (Imm:-128) (Reg:%sp)");
    expect(
        "loongarch64",
        Gnu,
        "Mne:add Mod:.d (Reg:$a4) (Reg:$a4) (Reg:$a5)",
    );
    expect("m68k", Gnu, "Mne:move Mod:.l (M[Imm:12 Reg:%a6]) (Reg:%d1)");
    expect("avr", Gnu, "Mne:ldd (Reg:r25) (M[Reg:Z Imm:1])");
    expect("msp430", Gnu, "Mne:mov (M[Reg:r9]) (Reg:r12)");
}

fn one(isa: InstructionSet, syntax: AssemblySyntax, source: &str) -> String {
    let tree = AssemblyReader::new(isa, syntax).read(source).unwrap();
    let lines = instructions(&tree, source);
    assert_eq!(lines.len(), 1, "{lines:?}");
    lines.into_iter().next().unwrap()
}

#[test]
fn x86_syntaxes_read_their_own_spellings() {
    let x86 = InstructionSet::X86_64;
    assert_eq!(
        one(
            x86,
            AssemblySyntax::Intel,
            "mov eax, dword ptr fs:[rbx + 4*rcx - 8]"
        ),
        "Mne:mov (Reg:eax) (Mod:dword Mod:ptr Reg:fs M[Reg:rbx Imm:4 Reg:rcx Imm:- 8])"
    );
    assert_eq!(
        one(
            x86,
            AssemblySyntax::Gnu,
            "lock cmpxchgq %rcx, 8(%rdi,%rsi,8)"
        ),
        "Pre:lock Mne:cmpxchgq (Reg:%rcx) (M[Imm:8 Reg:%rdi Reg:%rsi Imm:8])"
    );
    assert_eq!(
        one(
            x86,
            AssemblySyntax::Intel,
            "vaddps zmm0 {k1}{z}, zmm1, zmm2"
        ),
        "Mne:vaddps (Reg:zmm0 Reg:k1 Mod:{z}) (Reg:zmm1) (Reg:zmm2)"
    );
}

#[test]
fn review_cases_read_into_their_shapes() {
    let x86 = InstructionSet::X86_64;
    // A mask and zeroing written against the register.
    assert_eq!(
        one(x86, AssemblySyntax::Intel, "vaddps zmm0{k1}{z}, zmm1, zmm2"),
        "Mne:vaddps (Reg:zmm0 Reg:k1 Mod:{z}) (Reg:zmm1) (Reg:zmm2)"
    );
    // Arm post-indexed addressing is one memory operand.
    assert_eq!(
        one(
            InstructionSet::AARCH64,
            AssemblySyntax::Gnu,
            "ldr x0, [x1], #8"
        ),
        "Mne:ldr (Reg:x0) (M[Reg:x1 Imm:#8])"
    );
    // Quoted punctuation is a constant, not structure.
    assert_eq!(
        one(InstructionSet::X86, AssemblySyntax::Nasm, "mov al, '('"),
        "Mne:mov (Reg:al) (Imm:'(')"
    );
    assert_eq!(
        one(x86, AssemblySyntax::Gnu, "movb $',', %al"),
        "Mne:movb (Imm:$',') (Reg:%al)"
    );
    // The 8051 accumulator is a register; x86 has no `r0`.
    assert_eq!(
        one("8051".parse().unwrap(), AssemblySyntax::Gnu, "mov a, #1"),
        "Mne:mov (Reg:a) (Imm:#1)"
    );
    assert_eq!(
        one(x86, AssemblySyntax::Intel, "mov r0, eax"),
        "Mne:mov (Add:r0) (Reg:eax)"
    );

    // A label needs no space before its instruction.
    let source = "foo:nop";
    let tree = AssemblyReader::new(x86, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let kinds: Vec<_> = statements(&tree)
        .into_iter()
        .map(|id| (kind(&tree, id), text(&tree, source, id)))
        .collect();
    assert_eq!(
        kinds,
        [
            (Some(MachineNode::Label), "foo:"),
            (Some(MachineNode::Instruction), "nop")
        ]
    );
}

#[test]
fn a_masm_segment_runs_from_its_name_to_its_ends() {
    let source = "CODE SEGMENT\nmov eax, 1\nCODE ENDS\nret\n";
    let tree = AssemblyReader::new(InstructionSet::X86, AssemblySyntax::Masm)
        .read(source)
        .unwrap();
    let program = tree.body().unwrap();
    let children = tree.node(program).children.clone();
    assert_eq!(children.len(), 2, "the segment, then `ret` outside it");
    assert_eq!(kind(&tree, children[0]), Some(MachineNode::Section));
    assert_eq!(
        attribute(&tree, children[0], "name"),
        Some(&AttributeValue::Text("CODE".into()))
    );
    assert_eq!(
        text(&tree, source, children[0]),
        "CODE SEGMENT\nmov eax, 1\nCODE ENDS"
    );
    assert_eq!(kind(&tree, children[1]), Some(MachineNode::Instruction));
}

#[test]
fn nasm_and_masm_name_what_their_directives_define() {
    let source = "section .data\nmsg db \"hi\", 10 ; greeting\nsection .text\nglobal _start\n_start: mov eax, 1\n";
    let tree = AssemblyReader::new(InstructionSet::X86, AssemblySyntax::Nasm)
        .read(source)
        .unwrap();
    let program = tree.body().unwrap();
    let sections: Vec<_> = tree.node(program).children.clone();
    assert_eq!(sections.len(), 2);
    assert_eq!(
        attribute(&tree, sections[0], "name"),
        Some(&AttributeValue::Text(".data".into()))
    );
    let data = &tree.node(sections[0]).children;
    let kinds: Vec<_> = data.iter().map(|&id| kind(&tree, id).unwrap()).collect();
    assert_eq!(
        kinds,
        [
            MachineNode::Directive,
            MachineNode::Label,
            MachineNode::Directive,
            MachineNode::Comment
        ]
    );
    assert_eq!(text(&tree, source, data[1]), "msg");
    assert_eq!(instructions(&tree, source), ["Mne:mov (Reg:eax) (Imm:1)"]);

    let source = "main PROC\n  ret\nmain ENDP\n";
    let tree = AssemblyReader::new(InstructionSet::X86_64, AssemblySyntax::Masm)
        .read(source)
        .unwrap();
    let kinds: Vec<_> = statements(&tree)
        .into_iter()
        .map(|id| kind(&tree, id).unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            MachineNode::Label,
            MachineNode::Directive,
            MachineNode::Instruction,
            MachineNode::Label,
            MachineNode::Directive
        ]
    );
}

#[test]
fn arm_writeback_and_register_ranges_are_attributes() {
    let source = "ldr x0, [x1, #8]!";
    let tree = AssemblyReader::new(InstructionSet::AARCH64, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let memory = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Memory))
        .unwrap();
    assert_eq!(
        attribute(&tree, memory, "writeback"),
        Some(&AttributeValue::Flag(true))
    );

    let source = "movem.l %d2-%d4, -(%sp)";
    let tree = AssemblyReader::new("m68k".parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let ids = tree.pre_order_ids();
    let range = ids
        .iter()
        .copied()
        .find(|&id| attribute(&tree, id, "through").is_some())
        .unwrap();
    assert_eq!(
        attribute(&tree, range, "name"),
        Some(&AttributeValue::Text("d2".into()))
    );
    assert_eq!(
        attribute(&tree, range, "through"),
        Some(&AttributeValue::Text("d4".into()))
    );
    let memory = ids
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Memory))
        .unwrap();
    assert_eq!(
        attribute(&tree, memory, "pre_decrement"),
        Some(&AttributeValue::Flag(true))
    );
}

/// The roles of a memory reference's terms, in order, as `text:role`.
fn memory_roles(isa: InstructionSet, syntax: AssemblySyntax, source: &str) -> Vec<String> {
    let tree = AssemblyReader::new(isa, syntax).read(source).unwrap();
    let ids = tree.pre_order_ids();
    let memory = ids
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Memory))
        .unwrap();
    tree.node(memory)
        .children
        .iter()
        .map(|&id| {
            let node = tree.node(id);
            let text = &source[node.span.start as usize..node.span.end as usize];
            let role = match attribute(&tree, id, "role") {
                Some(AttributeValue::Text(role)) => role.as_str(),
                _ => "-",
            };
            format!("{text}:{role}")
        })
        .collect()
}

#[test]
fn memory_terms_carry_their_roles() {
    let x86 = InstructionSet::X86_64;
    assert_eq!(
        memory_roles(x86, AssemblySyntax::Gnu, "movl 4(%rdi,%rcx,8), %eax"),
        ["4:displacement", "%rdi:base", "%rcx:index", "8:scale"]
    );
    assert_eq!(
        memory_roles(x86, AssemblySyntax::Gnu, "movl (,%rcx,4), %eax"),
        ["%rcx:index", "4:scale"]
    );
    assert_eq!(
        memory_roles(x86, AssemblySyntax::Intel, "mov eax, [rdi + 4*rcx - 8]"),
        ["rdi:base", "4:scale", "rcx:index", "- 8:displacement"]
    );
    assert_eq!(
        memory_roles(x86, AssemblySyntax::Intel, "jmp [rax*8 + .Ltab]"),
        ["rax:index", "8:scale", ".Ltab:displacement"]
    );
    assert_eq!(
        memory_roles(x86, AssemblySyntax::Intel, "mov eax, [rax + rbx]"),
        ["rax:base", "rbx:index"]
    );
    let a64 = InstructionSet::AARCH64;
    assert_eq!(
        memory_roles(a64, AssemblySyntax::Gnu, "ldr x0, [x1, x2, lsl #3]"),
        ["x1:base", "x2:index", "lsl:-", "#3:shift"]
    );
    assert_eq!(
        memory_roles(a64, AssemblySyntax::Gnu, "str x4, [sp, #-16]!"),
        ["sp:base", "#-16:displacement"]
    );
    assert_eq!(
        memory_roles(a64, AssemblySyntax::Gnu, "ldr x0, [x1], #8"),
        ["x1:base", "#8:displacement"]
    );
    assert_eq!(
        memory_roles(
            InstructionSet::ARM,
            AssemblySyntax::Gnu,
            "ldr r0, [r1, -r2]"
        ),
        ["r1:base", "-r2:index"]
    );
    assert_eq!(
        memory_roles(InstructionSet::MIPS, AssemblySyntax::Gnu, "lw $t0, -8($sp)"),
        ["-8:displacement", "$sp:base"]
    );
}

#[test]
fn immediates_carry_their_values_and_registers_their_names() {
    let source = "addi a0, a0, -0x10";
    let tree = AssemblyReader::new(InstructionSet::RISCV64, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let ids = tree.pre_order_ids();
    let immediate = ids
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Immediate))
        .unwrap();
    assert_eq!(
        attribute(&tree, immediate, "value"),
        Some(&AttributeValue::Integer(-16))
    );

    let source = "movl %EAX, %ebx";
    let tree = AssemblyReader::new(InstructionSet::X86, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let register = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Register))
        .unwrap();
    assert_eq!(
        attribute(&tree, register, "name"),
        Some(&AttributeValue::Text("eax".into()))
    );
}

#[test]
fn a_register_is_named_by_its_architectural_name_whatever_its_spelling() {
    for (isa, source, name) in [
        ("arm", "add ip, ip, #1", "r12"),
        ("mips", "addu $2, $2, $25", "v0"),
        ("riscv64", "add x10, x10, x11", "a0"),
    ] {
        let tree = AssemblyReader::new(isa.parse().unwrap(), AssemblySyntax::Gnu)
            .read(source)
            .unwrap();
        let register = tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| kind(&tree, id) == Some(MachineNode::Register))
            .unwrap();
        assert_eq!(
            attribute(&tree, register, "name"),
            Some(&AttributeValue::Text(name.into())),
            "{source}"
        );
    }
}

#[test]
fn a_compressed_risc_v_mnemonic_is_a_prefix_and_its_operation() {
    let source = "c.addi a0, 1";
    let tree = AssemblyReader::new(InstructionSet::RISCV64, AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let parts: Vec<(MachineNode, &str)> = tree
        .pre_order_ids()
        .into_iter()
        .filter_map(|id| {
            let kind = kind(&tree, id)?;
            matches!(kind, MachineNode::Prefix | MachineNode::Mnemonic).then(|| {
                let span = tree.node(id).span;
                (kind, &source[span.start as usize..span.end as usize])
            })
        })
        .collect();
    assert_eq!(
        parts,
        [(MachineNode::Prefix, "c"), (MachineNode::Mnemonic, "addi")]
    );
}

#[test]
fn byte_order_is_stated_only_where_it_changes_meaning() {
    let mips = AssemblyReader::new(InstructionSet::MIPS, AssemblySyntax::Gnu)
        .with_byte_order(ByteOrder::Little)
        .read("nop")
        .unwrap();
    let program = mips.body().unwrap();
    assert_eq!(
        mips.byte_order_of(program).unwrap(),
        Some(ByteOrder::Little)
    );

    let x86 = AssemblyReader::new(InstructionSet::X86_64, AssemblySyntax::Gnu)
        .with_byte_order(ByteOrder::Little)
        .read("nop")
        .unwrap();
    assert_eq!(x86.byte_order_of(x86.body().unwrap()).unwrap(), None);
}

#[test]
fn a_statement_that_does_not_balance_is_an_error_and_the_read_goes_on() {
    let source = "mov eax, [ebx\nret\n";
    let tree = AssemblyReader::new(InstructionSet::X86, AssemblySyntax::Intel)
        .read(source)
        .unwrap();
    let nodes = statements(&tree);
    assert_eq!(tree.node(nodes[0]).node_type, NodeType::ERROR);
    assert_eq!(kind(&tree, nodes[1]), Some(MachineNode::Instruction));
}

#[test]
fn an_empty_source_is_an_empty_program() {
    for source in ["", "\n\n  \t\n"] {
        let tree = AssemblyReader::new(InstructionSet::X86, AssemblySyntax::Gnu)
            .read(source)
            .unwrap();
        assert!(statements(&tree).is_empty());
    }
}

#[test]
fn a_disassembler_line_reads_into_a_detached_instruction() {
    use uast_core::{Span, TreeBuilder};
    let reader = AssemblyReader::new(InstructionSet::X86_64, AssemblySyntax::Intel);
    let mut builder = TreeBuilder::new();
    let span = Span { start: 0, end: 7 };
    let address = vec![("address".to_string(), AttributeValue::Integer(0x1001))];
    let instruction = reader
        .instruction_into(
            &mut builder,
            "mov rax, qword ptr [rip + 0x13b8]",
            span,
            address,
        )
        .unwrap();
    let broken = reader
        .instruction_into(
            &mut builder,
            "mov rax, [rip",
            Span { start: 7, end: 8 },
            Vec::new(),
        )
        .unwrap();
    let program = builder
        .push(
            MachineNode::Program.node_type(),
            Span { start: 0, end: 8 },
            Vec::new(),
            &[instruction, broken],
        )
        .unwrap();
    let root = builder
        .push(
            NodeType::ROOT,
            Span { start: 0, end: 8 },
            Vec::new(),
            &[program],
        )
        .unwrap();
    let tree = builder.finish(root).unwrap();

    assert_eq!(
        tree.node(instruction).span,
        span,
        "the instruction spans its bytes"
    );
    assert_eq!(
        attribute(&tree, instruction, "address"),
        Some(&AttributeValue::Integer(0x1001))
    );
    let mut texts = Vec::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if ![instruction, root, program, broken].contains(&id) {
            assert!(node.span.is_empty(), "a part has no bytes of its own");
        }
        if node.children.is_empty()
            && let Some(AttributeValue::Text(text)) = node.attribute("text")
        {
            texts.push(text.clone());
        }
    }
    assert_eq!(
        texts,
        [
            "mov",
            "rax",
            "qword",
            "ptr",
            "rip",
            "0x13b8",
            "mov rax, [rip"
        ]
    );
    assert_eq!(tree.node(broken).node_type, NodeType::ERROR);
}

#[test]
fn webassembly_text_reads_space_separated_immediates() {
    let source = "\
(param $a i32) (result i32)
(local $t i64) ;; scratch
local.get $a
block (result i32) ;; label = @1
  i32.load offset=8 align=2
  br_if 0 (;@1;)
  br_table 0 1 0
end
f32.const nan:0x200000
f64.const -0x1.8p+1
i64.const 1_000
v128.const i32x4 1 2 3 4
(func $f
";
    let tree = read("wasm32", AssemblySyntax::Wat, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:local.get (Add:$a)",
            "Mne:block (Mod:(result i32))",
            "Mne:i32.load (Mod:offset Imm:8) (Mod:align Imm:2)",
            "Mne:br_if (Imm:0)",
            "Mne:br_table (Imm:0) (Imm:1) (Imm:0)",
            "Mne:end",
            "Mne:f32.const (Imm:nan:0x200000)",
            "Mne:f64.const (Imm:-0x1.8p+1)",
            "Mne:i64.const (Imm:1_000)",
            "Mne:v128.const (Mod:i32x4) (Imm:1) (Imm:2) (Imm:3) (Imm:4)",
        ]
    );
    let nodes = statements(&tree);
    // Each parenthesised declaration is a directive named by its first word.
    let directives: Vec<_> = nodes
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Directive))
        .map(|&id| {
            let Some(AttributeValue::Text(name)) = attribute(&tree, id, "name") else {
                panic!("a named directive")
            };
            (name.clone(), text(&tree, source, id))
        })
        .collect();
    assert_eq!(
        directives,
        [
            ("param".to_string(), "(param $a i32)"),
            ("result".to_string(), "(result i32)"),
            ("local".to_string(), "(local $t i64)"),
        ]
    );
    let comments = nodes
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Comment))
        .count();
    assert_eq!(comments, 3);
    // A form left open (a module's `(func` line) is an error, and the read goes on.
    assert_eq!(tree.node(*nodes.last().unwrap()).node_type, NodeType::ERROR);
    let value = |id: NodeId| attribute(&tree, id, "value").cloned();
    let thousand = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| {
            kind(&tree, id) == Some(MachineNode::Immediate) && text(&tree, source, id) == "1_000"
        })
        .unwrap();
    assert_eq!(value(thousand), Some(AttributeValue::Integer(1000)));
}

#[test]
fn spirv_assembly_marks_result_ids_and_enumerants() {
    let source = "\
; SPIR-V
; Version: 1.0
OpCapability Shader
%1 = OpExtInstImport \"GLSL.std.450\"
%7 = OpFunction %2 Inline|Pure %6
%4 = OpConstant %3 1.5
OpStore %9 %4 Aligned 4
%11 = OpFAdd %3 %10 %4 ; sum
%12 = OpConstant %13 100000000000000000000000
";
    let tree = read("spirv", AssemblySyntax::Spirv, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:OpCapability (Mod:Shader)",
            "(Add:%1) Mne:OpExtInstImport (Imm:\"GLSL.std.450\")",
            "(Add:%7) Mne:OpFunction (Add:%2) (Mod:Inline|Pure) (Add:%6)",
            "(Add:%4) Mne:OpConstant (Add:%3) (Imm:1.5)",
            "Mne:OpStore (Add:%9) (Add:%4) (Mod:Aligned) (Imm:4)",
            "(Add:%11) Mne:OpFAdd (Add:%3) (Add:%10) (Add:%4)",
            "(Add:%12) Mne:OpConstant (Add:%13) (Imm:100000000000000000000000)",
        ]
    );
    let results = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| attribute(&tree, id, "result") == Some(&AttributeValue::Flag(true)))
        .count();
    assert_eq!(results, 5, "each defined id is marked as the result");
    let comments = statements(&tree)
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Comment))
        .count();
    assert_eq!(comments, 3);
}

#[test]
fn ptx_reads_predicates_registers_and_function_sections() {
    let source = include_str!("../tests/fixtures/ptx.s");
    let tree = read("ptx", AssemblySyntax::Gnu, source);
    let program = tree.body().unwrap();
    // Each function is a section from its declaration to the brace closing its body.
    let sections: Vec<(String, &str)> = tree
        .node(program)
        .children
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Section))
        .map(|&id| {
            let Some(AttributeValue::Text(name)) = attribute(&tree, id, "name") else {
                panic!("a named section")
            };
            let text = text(&tree, source, id);
            (name.clone(), &text[text.len() - 1..])
        })
        .collect();
    assert_eq!(
        sections,
        [("sum".to_string(), "}"), ("scale".to_string(), "}")]
    );
    let lines = instructions(&tree, source);
    for expected in [
        "Pre:@%p1 Mne:bra (Add:$L__BB0_7)",
        "Mne:ld Mod:.param Mod:.u64 (Reg:%rd7) (M[Add:sum_param_0])",
        "Mne:ld Mod:.u32 (Reg:%r20) (M[Reg:%rd10 Imm:-8])",
        "Mne:add Mod:.rn Mod:.f32 (Reg:%f4) (Reg:%f2) (Imm:0fBFC00000)",
        "Mne:selp Mod:.f32 (Reg:%f5) (Reg:%f3) (Reg:%f4) (Reg:%p1)",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}\n{lines:#?}"
        );
    }
}

#[test]
fn a_negated_ptx_predicate_and_a_prototype_read_apart() {
    let source = "\
.extern .func (.param .b32 r) ext(.param .b32 a);
.func (.param .b32 r) fwd(.param .b32 a)
;
.entry k(.param .u64 p)
{
\t@!%p2 bra L1;
\tmov.u32 %r1, %tid.x;
L1:
\tret;
}
";
    let tree = read("ptx", AssemblySyntax::Gnu, source);
    let program = tree.body().unwrap();
    let names: Vec<_> = tree
        .node(program)
        .children
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Section))
        .map(|&id| attribute(&tree, id, "name").cloned())
        .collect();
    assert_eq!(names, [Some(AttributeValue::Text("k".into()))]);
    let predicate = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Predicate))
        .unwrap();
    assert_eq!(
        attribute(&tree, predicate, "negated"),
        Some(&AttributeValue::Flag(true))
    );
    assert_eq!(
        instructions(&tree, source)[1],
        "Mne:mov Mod:.u32 (Reg:%r1) (Reg:%tid.x)"
    );
}

#[test]
fn a_comment_inside_a_ptx_declaration_is_not_read_as_syntax() {
    let source = ".entry k( // output) \"\n\t.param .u32 x /* ( */\n)\n{\n\tret;\n}\n";
    let tree = read("ptx", AssemblySyntax::Gnu, source);
    let program = tree.body().unwrap();
    let section = tree.node(program).children[0];
    assert_eq!(kind(&tree, section), Some(MachineNode::Section));
    assert_eq!(
        attribute(&tree, section, "name"),
        Some(&AttributeValue::Text("k".into()))
    );
    let nodes = statements(&tree);
    assert!(
        nodes
            .iter()
            .all(|&id| tree.node(id).node_type != NodeType::ERROR)
    );
    let comments: Vec<&str> = nodes
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Comment))
        .map(|&id| text(&tree, source, id))
        .collect();
    assert_eq!(comments, ["// output) \"", "/* ( */"]);
}

#[test]
fn a_ptx_call_keeps_its_registers_and_debug_sections_open() {
    let source = "\
.entry k()
{
\tcall.uni (%r1), f, (%r2, %r3);
}
.section .debug_info
{
\t.b8 1
}
.const .align 4 .b8 table[4];
";
    let tree = read("ptx", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        ["Mne:call Mod:.uni (Reg:%r1) (Add:f) (Reg:%r2 Reg:%r3)"]
    );
    let sections: Vec<_> = tree
        .node(tree.body().unwrap())
        .children
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Section))
        .map(|&id| attribute(&tree, id, "name").cloned())
        .collect();
    assert_eq!(
        sections,
        ["k", ".debug_info"].map(|name| Some(AttributeValue::Text(name.into())))
    );
}

#[test]
fn sass_reads_an_nvdisasm_listing() {
    let source = include_str!("../tests/fixtures/sass.s");
    let tree = read("sass", AssemblySyntax::Gnu, source);
    let program = tree.body().unwrap();
    let sections: Vec<_> = tree
        .node(program)
        .children
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Section))
        .map(|&id| attribute(&tree, id, "name").cloned())
        .collect();
    assert_eq!(
        sections,
        [Some(AttributeValue::Text(".text._Z3sumPfS_S_i".into()))]
    );
    let lines = instructions(&tree, source);
    for expected in [
        "Mne:MOV (Reg:R1) (M[Imm:0x0 Imm:0x28])",
        "Mne:S2R (Reg:R6) (Reg:SR_CTAID.X)",
        "Mne:ISETP Mod:.GE Mod:.AND (Reg:P0) (Reg:PT) (Reg:R6) (M[Imm:0x0 Imm:0x178]) (Reg:PT)",
        "Pre:@P0 Mne:EXIT",
        "Mne:IMAD Mod:.WIDE (Reg:R2) (Reg:R6 Mod:.reuse) (Reg:R7 Mod:.reuse) (M[Imm:0x0 Imm:0x160])",
        "Mne:LDG Mod:.E Mod:.SYS (Reg:R5) (M[Reg:R4 Imm:0x4])",
        "Mne:FADD (Reg:R9) (Reg:R2) (Reg:R5)",
        "Mne:BRA (Add:.L_x_0)",
        "Pre:@!PT Mne:NOP",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}\n{lines:#?}"
        );
    }
    assert_eq!(lines.len(), 17, "the `//----` banner is a comment");

    let all = tree.pre_order_ids();
    // `-R2` and `|R5|` are the registers, marked.
    let flagged: Vec<(String, Vec<&str>)> = all
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Register))
        .filter_map(|&id| {
            let flags: Vec<&str> = ["negated", "complemented", "absolute"]
                .into_iter()
                .filter(|flag| attribute(&tree, id, flag).is_some())
                .collect();
            (!flags.is_empty()).then(|| (text(&tree, source, id).to_string(), flags))
        })
        .collect();
    assert_eq!(
        flagged,
        [
            ("R2".to_string(), vec!["negated"]),
            ("R5".to_string(), vec!["absolute"])
        ]
    );
    let constant = all
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Memory))
        .unwrap();
    assert_eq!(text(&tree, source, constant), "c[0x0][0x28]");
    assert_eq!(
        attribute(&tree, constant, "space"),
        Some(&AttributeValue::Text("constant".into()))
    );
    let predicate = all
        .iter()
        .copied()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Predicate))
        .nth(1)
        .unwrap();
    assert_eq!(
        attribute(&tree, predicate, "negated"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn an_nvdisasm_comment_gives_each_instruction_its_address_and_encoding() {
    let source = include_str!("../tests/fixtures/sass.s");
    let tree = read("sass", AssemblySyntax::Gnu, source);
    let notes: Vec<(Option<&AttributeValue>, Option<&AttributeValue>)> = statements(&tree)
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .map(|id| {
            (
                attribute(&tree, id, "address"),
                attribute(&tree, id, "encoding"),
            )
        })
        .collect();
    for (index, (address, encoding)) in notes.iter().enumerate() {
        assert_eq!(*address, Some(&AttributeValue::Integer(index as i64 * 16)));
        let Some(AttributeValue::Text(encoding)) = encoding else {
            panic!("no encoding at {index}")
        };
        assert_eq!(encoding.len(), 2 * 18 + 1, "two words: {encoding}");
    }
    assert_eq!(
        notes[7].1,
        Some(&AttributeValue::Text(
            "0x0000580006027625 0x0c0fc800078e0207".into()
        ))
    );

    // Before Volta an instruction is one word, and a word alone on its line schedules
    // the instructions after it.
    let maxwell = "\
\t.headerflags\t@\"EF_CUDA_SM52 EF_CUDA_VIRTUAL_SM(EF_CUDA_SM52)\"
                                                                     /* 0x001fc400fe2007f6 */
        /*0008*/                   MOV R1, c[0x0][0x20] ;            /* 0x4c98078000870001 */
        /*0010*/                   S2R R0, SR_CTAID.X ;              /* 0xf0c8000002570000 */
        /*0018*/                   S2R R2, SR_TID.X ;                /* 0xf0c8000002170002 */
                                                                     /* 0x001fd000fe2007f1 */
        /*0028*/                   EXIT ;                            /* 0xe30000000007000f */
";
    let tree = read("sass", AssemblySyntax::Gnu, maxwell);
    let notes: Vec<(Option<&AttributeValue>, Option<&AttributeValue>)> = statements(&tree)
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .map(|id| {
            (
                attribute(&tree, id, "address"),
                attribute(&tree, id, "encoding"),
            )
        })
        .collect();
    let expected = [
        (0x08, "0x4c98078000870001"),
        (0x10, "0xf0c8000002570000"),
        (0x18, "0xf0c8000002170002"),
        (0x28, "0xe30000000007000f"),
    ]
    .map(|(address, word)| {
        (
            AttributeValue::Integer(address),
            AttributeValue::Text(word.to_string()),
        )
    });
    let expected: Vec<_> = expected
        .iter()
        .map(|(address, word)| (Some(address), Some(word)))
        .collect();
    assert_eq!(notes, expected);
}

#[test]
fn a_sass_operand_of_any_text_is_read_without_panicking() {
    let source = "MOV R0, abéc ;\nMOV R1, é ;\n";
    let tree = read("sass", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        ["Mne:MOV (Reg:R0) (Add:abéc)", "Mne:MOV (Reg:R1) (Add:é)"]
    );
}

#[test]
fn amdgpu_assembly_keeps_its_metadata_document_whole() {
    let source = include_str!("../tests/fixtures/amdgcn.s");
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    let lines = instructions(&tree, source);
    for expected in [
        "Mne:s_load_dwordx2 (Reg:s[0:1]) (Reg:s[4:5]) (Imm:0x10)",
        "Mne:v_cmp_gt_i32_e32 (Reg:vcc) (Reg:s1) (Reg:v0)",
        "Mne:global_load_dword (Reg:v2) (Reg:v[2:3]) (Reg:off)",
        "Mne:s_xor_b32 (Reg:s13) (Reg:s16) (Imm:0x12345)",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "{expected}\n{lines:#?}"
        );
    }
    // The kernels' YAML metadata is one `Data` node, not statements.
    let documents: Vec<NodeId> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Data))
        .collect();
    assert_eq!(documents.len(), 1);
    let document = text(&tree, source, documents[0]);
    assert!(document.starts_with("---\namdhsa.kernels:"), "{document}");
    assert!(document.ends_with("..."), "{document}");
    assert_eq!(
        attribute(&tree, documents[0], "format"),
        Some(&AttributeValue::Text("yaml".into()))
    );
    assert!(lines.iter().all(|line| !line.starts_with("Mne:-")));

    // A document the source ends inside is still kept, to the end.
    let cut = "\t.amdgpu_metadata\n---\namdhsa.version:\n  - 1\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, cut);
    let data = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Data))
        .unwrap();
    assert_eq!(text(&tree, cut, data), "---\namdhsa.version:\n  - 1");
}

#[test]
fn an_llvm_objdump_listing_gives_labels_addresses_and_encodings() {
    let source = include_str!("../tests/fixtures/amdgcn-objdump.s");
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    let program = tree.body().unwrap();
    let section = tree
        .node(program)
        .children
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Section))
        .unwrap();
    assert_eq!(
        attribute(&tree, section, "name"),
        Some(&AttributeValue::Text(".text".into()))
    );
    let labels: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Label))
        .map(|id| {
            (
                attribute(&tree, id, "name").cloned(),
                attribute(&tree, id, "address").cloned(),
            )
        })
        .collect();
    assert_eq!(
        labels,
        [("scale", 0), ("sum", 0x100)].map(|(name, address)| (
            Some(AttributeValue::Text(name.into())),
            Some(AttributeValue::Integer(address))
        ))
    );
    // Every instruction is placed and encoded, and the next starts where it ends.
    let mut next = 0;
    let instructions: Vec<NodeId> = statements(&tree)
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .collect();
    assert!(instructions.len() > 100);
    for &id in &instructions {
        let Some(&AttributeValue::Integer(address)) = attribute(&tree, id, "address") else {
            panic!("no address: {}", render(&tree, source, id))
        };
        let Some(AttributeValue::Text(encoding)) = attribute(&tree, id, "encoding") else {
            panic!("no encoding at {address:#x}")
        };
        assert_eq!(address, next, "{}", render(&tree, source, id));
        next = address + 4 * encoding.split(' ').count() as i64;
    }
    let lines: Vec<(String, Option<&AttributeValue>)> = instructions
        .iter()
        .map(|&id| (render(&tree, source, id), attribute(&tree, id, "encoding")))
        .collect();
    for (line, encoding) in [
        (
            "Mne:s_xor_b32 (Reg:s6) (Reg:s6) (Imm:0x12345)",
            "0x8d06ff06 0x00012345",
        ),
        (
            "Mne:v_dual_mov_b32 (Reg:v0) (Imm:0) Mne:v_dual_mov_b32 (Reg:v1) (Reg:s4)",
            "0xca100080 0x00000004",
        ),
    ] {
        assert!(
            lines.contains(&(
                line.to_string(),
                Some(&AttributeValue::Text(encoding.into()))
            )),
            "{line}"
        );
    }
}

#[test]
fn a_comment_opener_inside_amdgpu_metadata_stays_in_the_document() {
    let source =
        "\t.amdgpu_metadata\n---\npattern: /tmp/*\n...\n\t.end_amdgpu_metadata\n\ts_endpgm\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    let data: Vec<NodeId> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Data))
        .collect();
    assert_eq!(data.len(), 1);
    assert_eq!(text(&tree, source, data[0]), "---\npattern: /tmp/*\n...");
    assert_eq!(instructions(&tree, source), ["Mne:s_endpgm"]);
}

#[test]
fn an_objdump_file_line_with_brackets_still_names_its_file() {
    let source = "\nkernel[old.o:\tfile format elf64-amdgpu\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    assert!(
        tree.pre_order_ids()
            .into_iter()
            .all(|id| tree.node(id).node_type != NodeType::ERROR)
    );
    let file = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| attribute(&tree, id, "file").is_some())
        .unwrap();
    assert_eq!(
        attribute(&tree, file, "file"),
        Some(&AttributeValue::Text("kernel[old.o".into()))
    );
}

#[test]
fn a_dual_issue_instruction_may_space_its_halves_with_tabs() {
    for source in [
        "v_dual_mov_b32 v0, 0\t::\tv_dual_mov_b32 v1, s4",
        "v_dual_mov_b32 v0, 0::v_dual_mov_b32 v1, s4",
    ] {
        let tree = read("amdgcn", AssemblySyntax::Gnu, source);
        assert_eq!(
            instructions(&tree, source),
            ["Mne:v_dual_mov_b32 (Reg:v0) (Imm:0) Mne:v_dual_mov_b32 (Reg:v1) (Reg:s4)"],
            "{source:?}"
        );
    }
    // A `::` with nothing on one side is not a split; it stays in the operands.
    let source = "s_nop 0 ::";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    assert_eq!(instructions(&tree, source), ["Mne:s_nop (Imm:0 Add:::)"]);
}

#[test]
fn amdgpu_metadata_markers_follow_the_scanner_through_comments() {
    // Comments on both boundary lines.
    let source = "\t.amdgpu_metadata // start\n---\nkey: 1\n...\n\t.end_amdgpu_metadata ; done\n\ts_endpgm\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    let data: Vec<NodeId> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Data))
        .collect();
    assert_eq!(data.len(), 1);
    assert_eq!(text(&tree, source, data[0]), "---\nkey: 1\n...");
    assert_eq!(instructions(&tree, source), ["Mne:s_endpgm"]);

    // A block comment before the closer.
    let source = ".amdgpu_metadata\na: 1\n/* note */ .end_amdgpu_metadata\ns_endpgm\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    assert_eq!(instructions(&tree, source), ["Mne:s_endpgm"]);

    // A marker inside a block comment opens nothing.
    let source = "/*\n.amdgpu_metadata\n*/\ns_endpgm\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    assert!(
        tree.pre_order_ids()
            .into_iter()
            .all(|id| kind(&tree, id) != Some(MachineNode::Data))
    );
    assert_eq!(instructions(&tree, source), ["Mne:s_endpgm"]);

    // Two documents, each kept.
    let source = ".amdgpu_metadata\na: 1\n.end_amdgpu_metadata\ns_nop 0\n.amdgpu_metadata\nb: 2\n.end_amdgpu_metadata\ns_endpgm\n";
    let tree = read("amdgcn", AssemblySyntax::Gnu, source);
    let documents: Vec<&str> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Data))
        .map(|id| text(&tree, source, id))
        .collect();
    assert_eq!(documents, ["a: 1", "b: 2"]);
    assert_eq!(
        instructions(&tree, source),
        ["Mne:s_nop (Imm:0)", "Mne:s_endpgm"]
    );
}

/// The flags set on the first memory reference in `source`, in name order.
fn memory_flags(isa: &str, source: &str) -> Vec<String> {
    let tree = read(isa, AssemblySyntax::Gnu, source);
    let memory = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Memory))
        .unwrap();
    let mut flags: Vec<String> = tree
        .node(memory)
        .attributes
        .iter()
        .filter(|(_, value)| *value == AttributeValue::Flag(true))
        .map(|(key, _)| key.to_string())
        .collect();
    flags.sort();
    flags
}

#[test]
fn vax_operands_read_in_gnu_syntax() {
    let source = "pushr $0x3f\n\
                  ediv -4(r2)[r3],r0,16(sp),20(sp)\n\
                  movq (sp)+,r0\n\
                  movl *$0x1234,r1\n\
                  jmp *0x8fd01048\n\
                  movl *4(r1)[r2],-(sp)\n\
                  addl2 $0x10,sp # a comment\n";
    let tree = read("vax", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:pushr (Imm:$0x3f)",
            "Mne:ediv (M[Imm:-4 Reg:r2 Reg:r3]) (Reg:r0) (M[Imm:16 Reg:sp]) (M[Imm:20 Reg:sp])",
            "Mne:movq (M[Reg:sp]) (Reg:r0)",
            "Mne:movl (M[Imm:0x1234]) (Reg:r1)",
            "Mne:jmp (M[Imm:0x8fd01048])",
            "Mne:movl (M[Imm:4 Reg:r1 Reg:r2]) (M[Reg:sp])",
            "Mne:addl2 (Imm:$0x10) (Reg:sp)",
        ]
    );
    let vax: InstructionSet = "vax".parse().unwrap();
    assert_eq!(
        memory_roles(vax, AssemblySyntax::Gnu, "ediv -4(r2)[r3],r0,16(sp),20(sp)"),
        ["-4:displacement", "r2:base", "r3:index"]
    );
    assert_eq!(memory_flags("vax", "movl *4(r1)[r2],r0"), ["deferred"]);
    assert_eq!(memory_flags("vax", "jmp *0x8fd01048"), ["deferred"]);
    assert!(
        memory_flags("vax", "movl *$0x1234,r1").is_empty(),
        "absolute"
    );
    assert_eq!(
        memory_flags("vax", "movl *(r3)+,r0"),
        ["deferred", "post_increment"]
    );
    assert_eq!(memory_flags("vax", "movl -(sp),r0"), ["pre_decrement"]);
}

#[test]
fn itanium_predicates_and_results_are_read() {
    let source = "(p6) br.cond.sptk.few 0x30\n\
                  cmp.eq p6,p7=r0,r1\n\
                  ld8 r3=[r2],8\n\
                  alloc r34=ar.pfs,5,5,0\n\
                  mov pkr[r0]=r0;;\n\
                  // a comment\n";
    let tree = read("ia64", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Pre:(p6) Mne:br Mod:.cond Mod:.sptk Mod:.few (Imm:0x30)",
            "Mne:cmp Mod:.eq (Reg:p6) (Reg:p7) (Reg:r0) (Reg:r1)",
            "Mne:ld8 (Reg:r3) (M[Reg:r2]) (Imm:8)",
            "Mne:alloc (Reg:r34) (Reg:ar.pfs) (Imm:5) (Imm:5) (Imm:0)",
            "Mne:mov (Reg:pkr[r0]) (Reg:r0)",
        ]
    );
    let ids = tree.pre_order_ids();
    let predicate = ids
        .iter()
        .copied()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Predicate))
        .unwrap();
    let guard = tree.node(predicate).children[0];
    assert_eq!(
        attribute(&tree, guard, "name"),
        Some(&AttributeValue::Text("p6".into()))
    );
    // `p6, p7 = r0, r1`: the two predicates are set, the registers read.
    let compare = statements(&tree)[1];
    let results: Vec<bool> = tree
        .node(compare)
        .children
        .iter()
        .filter(|&&id| kind(&tree, id) == Some(MachineNode::Operand))
        .map(|&id| attribute(&tree, id, "result").is_some())
        .collect();
    assert_eq!(results, [true, true, false, false]);
}

#[test]
fn z80_and_8051_operands_read_as_memory_where_they_are() {
    let source = "LD A, (IX-5)\nBIT 0, (IY+5)\nLD (0x1234), A\nEX AF, AF'\nRST 38h\n";
    let tree = read("z80", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:LD (Reg:A) (M[Reg:IX Imm:-5])",
            "Mne:BIT (Imm:0) (M[Reg:IY Imm:5])",
            "Mne:LD (M[Imm:0x1234]) (Reg:A)",
            "Mne:EX (Reg:AF) (Reg:AF')",
            "Mne:RST (Imm:38h)",
        ]
    );

    let source = "MOVX @DPTR,A\nJMP @A+DPTR\nMOV A,@R1\nORL C,/0x21\nMOV A,#0x0A\n";
    let tree = read("8051", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:MOVX (M[Reg:DPTR]) (Reg:A)",
            "Mne:JMP (M[Reg:DPTR Reg:A])",
            "Mne:MOV (Reg:A) (M[Reg:R1])",
            "Mne:ORL (Reg:C) (Imm:0x21)",
            "Mne:MOV (Reg:A) (Imm:#0x0A)",
        ]
    );
    // `jp (hl)` jumps to the address in hl; `in a, (c)` reads a port.
    let jumps = "JP (HL)\nJP (IX)\nIN A, (C)\nOUT (0x10), A\n";
    let jump_tree = read("z80", AssemblySyntax::Gnu, jumps);
    assert_eq!(
        instructions(&jump_tree, jumps),
        [
            "Mne:JP (Reg:HL)",
            "Mne:JP (Reg:IX)",
            "Mne:IN (Reg:A) (M[Reg:C])",
            "Mne:OUT (M[Imm:0x10]) (Reg:A)",
        ]
    );
    assert_eq!(memory_flags("z80", "IN A, (C)"), ["port"]);
    // A directive after them reads its operands as it would alone.
    let after = "JP (HL)\n.word (HL)\nIN A, (C)\n.byte (C)\n";
    let after_tree = read("z80", AssemblySyntax::Gnu, after);
    let memories: Vec<bool> = after_tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind(&after_tree, id) == Some(MachineNode::Memory))
        .map(|id| attribute(&after_tree, id, "port").is_some())
        .collect();
    assert_eq!(
        memories,
        [false, true, false],
        "(HL) and (C) in the directives"
    );
    assert!(memory_flags("z80", "LD A, (HL)").is_empty());
    // The SM83 steps hl after `[hl+]` and `[hl-]`, in either bracket.
    assert_eq!(memory_flags("sm83", "ld [hl+], a"), ["post_increment"]);
    assert_eq!(memory_flags("sm83", "ld a, (hl-)"), ["post_decrement"]);
    let sm83: InstructionSet = "sm83".parse().unwrap();
    assert_eq!(
        memory_roles(sm83, AssemblySyntax::Gnu, "ld [hl+], a"),
        ["hl:base"]
    );

    let i8051: InstructionSet = "8051".parse().unwrap();
    assert_eq!(
        memory_roles(i8051, AssemblySyntax::Gnu, "JMP @A+DPTR"),
        ["DPTR:base", "A:index"]
    );
    let bit = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| attribute(&tree, id, "negated").is_some())
        .unwrap();
    assert_eq!(text(&tree, source, bit), "0x21");
}

#[test]
fn fxc_listings_read_into_their_parts() {
    let source = "ps_5_0\n\
                  dcl_input_ps linear v1.xy\n\
                  mad_sat r0.xyzw, -|v0.xxxx|, cb0[r1.x + 2].xyzw, l(1.000000, 0, 0, 0)\n\
                  sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v1.xy, t0.xyzw, s0\n\
                  mov r0.w, l(7)\n\
                  add r0.x, -l(1), |l(2)|\n\
                  call l0\n\
                  label l0\n\
                  ret // done\n";
    let tree = read("dxbc", AssemblySyntax::Fxc, source);
    let shapes: Vec<String> = statements(&tree)
        .into_iter()
        .map(|id| render(&tree, source, id))
        .collect();
    assert_eq!(
        shapes,
        [
            "Dir:ps_5_0",
            "Mne:dcl_input_ps (Mod:linear Reg:v1 Mod:.xy)",
            "Mne:mad Mod:_sat (Reg:r0 Mod:.xyzw) (Reg:v0 Mod:.xxxx) \
             (Reg:cb0[r1.x + 2] Mod:.xyzw) (Imm:l(1.000000, 0, 0, 0))",
            "Mne:sample_indexable Mod:(texture2d) Mod:(float,float,float,float) \
             (Reg:r0 Mod:.xyzw) (Reg:v1 Mod:.xy) (Reg:t0 Mod:.xyzw) (Reg:s0)",
            "Mne:mov (Reg:r0 Mod:.w) (Imm:l(7))",
            "Mne:add (Reg:r0 Mod:.x) (Imm:-l(1)) (Imm:|l(2)|)",
            "Mne:call (Add:l0)",
            "Mne:label (Add:l0)",
            "Mne:ret",
            "Com:// done",
        ]
    );
    let ids = tree.pre_order_ids();
    let v0 = ids
        .iter()
        .copied()
        .find(|&id| attribute(&tree, id, "name") == Some(&AttributeValue::Text("v0".into())))
        .unwrap();
    assert_eq!(
        attribute(&tree, v0, "negated"),
        Some(&AttributeValue::Flag(true))
    );
    assert_eq!(
        attribute(&tree, v0, "absolute"),
        Some(&AttributeValue::Flag(true))
    );
    let seven = ids
        .iter()
        .copied()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Immediate))
        .filter_map(|id| attribute(&tree, id, "value"))
        .collect::<Vec<_>>();
    // The index `2` of `cb0[r1.x + 2]`, then the literals.
    let two = AttributeValue::Integer(2);
    assert_eq!(
        seven,
        [
            &two,
            &AttributeValue::Integer(7),
            &AttributeValue::Integer(1),
            &two
        ]
    );
    // The literals' signs are kept as the registers' are.
    let literals: Vec<_> = ids
        .iter()
        .copied()
        .filter(|&id| {
            text(&tree, source, id).contains("l(") && !text(&tree, source, id).contains(',')
        })
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Immediate))
        .map(|id| {
            (
                attribute(&tree, id, "negated").is_some(),
                attribute(&tree, id, "absolute").is_some(),
            )
        })
        .collect();
    assert_eq!(literals, [(false, false), (true, false), (false, true)]);
    // The register that indexes the constant buffer is read, inside the buffer's.
    let buffer = ids
        .iter()
        .copied()
        .find(|&id| text(&tree, source, id) == "cb0[r1.x + 2]")
        .unwrap();
    let index: Vec<String> = tree
        .node(buffer)
        .children
        .iter()
        .map(|&child| render(&tree, source, child))
        .collect();
    assert_eq!(index, ["Reg:r1", "Mod:.x", "Imm:2"]);
    // It is named by its file alone; the index is only its children.
    assert_eq!(
        attribute(&tree, buffer, "name"),
        Some(&AttributeValue::Text("cb0".into()))
    );
    // Only a stage and a model on a line of their own open the program.
    for line in ["ps_4", "ps_4_0 r0", "xs_4_0", "ps_10_0"] {
        let tree = read("dxbc", AssemblySyntax::Fxc, line);
        assert_eq!(
            kind(&tree, statements(&tree)[0]),
            Some(MachineNode::Instruction),
            "{line}"
        );
    }
}

#[test]
fn constant_expressions_in_operands_carry_their_values() {
    let source = "subq $288 + 0 + 32,%rsp\nleaq -128+32(%rsp),%rsi\nandq $~15,%r9\nmovl $(1<<3)|1,%eax\nmovq foo+8(%rip),%rax";
    let tree = read("x86-64", AssemblySyntax::Gnu, source);
    let values: Vec<String> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| {
            matches!(
                kind(&tree, id),
                Some(MachineNode::Immediate | MachineNode::Address)
            )
        })
        .map(|id| match attribute(&tree, id, "value") {
            Some(AttributeValue::Integer(value)) => format!("{value}"),
            _ => format!("?{}", text(&tree, source, id)),
        })
        .collect();
    assert_eq!(values, ["320", "-96", "-16", "9", "?foo+8"]);
}

#[test]
fn intel_syntax_holds_for_the_statements_after_it() {
    let source = "movq $5, %rax\nmode: .intel_syntax noprefix\nmov rax, 8*4\nadd rax, [rsp + 16]\n.att_syntax prefix\nleaq 8(%rsp), %rsi";
    let tree = read("x86-64", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:movq (Imm:$5) (Reg:%rax)",
            "Mne:mov (Reg:rax) (Imm:8*4)",
            "Mne:add (Reg:rax) (M[Reg:rsp Imm:16])",
            "Mne:leaq (M[Imm:8 Reg:%rsp]) (Reg:%rsi)",
        ]
    );
    let syntaxes: Vec<Option<&AttributeValue>> = statements(&tree)
        .into_iter()
        .filter(|&id| kind(&tree, id) == Some(MachineNode::Instruction))
        .map(|id| attribute(&tree, id, "syntax"))
        .collect();
    let intel = AttributeValue::Text(AssemblySyntax::Intel.name().to_string());
    assert_eq!(syntaxes, [None, Some(&intel), Some(&intel), None]);
}

#[test]
fn a_bare_att_constant_addresses_memory_except_in_a_branch() {
    let source = "movl 4096+4, %eax\nmovl 4096, %eax\nmovl $4096+4, %eax\njmp 0x1000\ncallq 0x2000";
    let tree = read("x86-64", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:movl (M[Imm:4096+4]) (Reg:%eax)",
            "Mne:movl (M[Imm:4096]) (Reg:%eax)",
            "Mne:movl (Imm:$4096+4) (Reg:%eax)",
            "Mne:jmp (Imm:0x1000)",
            "Mne:callq (Imm:0x2000)",
        ]
    );
    let displacement = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| kind(&tree, id) == Some(MachineNode::Immediate))
        .unwrap();
    assert_eq!(
        attribute(&tree, displacement, "value"),
        Some(&AttributeValue::Integer(4100))
    );
}

#[test]
fn intel_syntax_with_prefixes_reads_its_registers() {
    let source = ".intel_syntax prefix\nmov %rax, [%rsp + 8]\n.intel_syntax\nmov rax, rcx";
    let tree = read("x86-64", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:mov (Reg:%rax) (M[Reg:%rsp Imm:8])",
            "Mne:mov (Reg:rax) (Reg:rcx)",
        ]
    );
}

#[test]
fn a_spaced_constant_keeps_the_shape_its_instruction_set_gives_it() {
    // A Z80 parenthesis is memory, spaced or not.
    let source = "ld a, (0x1000 + 2)\nld a, (0x1000+2)";
    let tree = read("z80", AssemblySyntax::Gnu, source);
    assert_eq!(
        instructions(&tree, source),
        [
            "Mne:ld (Reg:a) (M[Imm:0x1000 Imm:2])",
            "Mne:ld (Reg:a) (M[Imm:0x1000 Imm:2])"
        ]
    );
}

#[test]
fn nasm_and_masm_evaluate_constants_by_their_own_precedence() {
    let values = |syntax: AssemblySyntax, source: &str| -> Vec<Option<i64>> {
        let tree = read("x86", syntax, source);
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| {
                matches!(
                    kind(&tree, id),
                    Some(MachineNode::Immediate | MachineNode::Address)
                )
            })
            .map(|id| match attribute(&tree, id, "value") {
                Some(AttributeValue::Integer(value)) => Some(*value),
                _ => None,
            })
            .collect()
    };
    let source = "mov eax, 1<<2+1\nmov eax, 4+4&3\nmov eax, -8//2\n";
    assert_eq!(
        values(AssemblySyntax::Nasm, source),
        [Some(8), Some(0), Some(-4)]
    );
    // MASM binds `*` over `+` and leaves `/` and the symbolic bit operators as written.
    let source = "mov eax, 2+3*4\nmov eax, 8/2\nmov eax, 1|2\n";
    assert_eq!(values(AssemblySyntax::Masm, source), [Some(14), None, None]);
}
