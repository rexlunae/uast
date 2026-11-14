use super::{Behaviour, ControlEffect, InstructionSemantics, LiftedProgram, MachineLifter, Target};
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet, Tree};
use uast_machine::MachineReader;

/// `source` read as `isa` assembly in `syntax` and lifted.
fn lift_text(isa: &str, syntax: AssemblySyntax, source: &str) -> (Tree, LiftedProgram) {
    lift_with(AssemblyReader::new(isa.parse().unwrap(), syntax), source)
}

fn lift_with(reader: AssemblyReader, source: &str) -> (Tree, LiftedProgram) {
    let tree = reader.read(source).unwrap();
    let mut programs = MachineLifter::lift(&tree, source.as_bytes()).unwrap();
    assert_eq!(programs.len(), 1);
    (tree, programs.remove(0))
}

/// One instruction's meaning, as one line: its guard, transfers and control effect.
fn describe(tree: &Tree, source: &[u8], semantics: &InstructionSemantics) -> String {
    let target = |target: &Target| match target {
        Target::Address(address) => format!("{address:#x}"),
        Target::Symbol(node) => {
            let span = tree.node(*node).span;
            String::from_utf8_lossy(&source[span.start as usize..span.end as usize]).into_owned()
        }
        Target::Computed(value) => format!("*{value}"),
    };
    let effect = match &semantics.behaviour {
        Behaviour::Known(effect) => effect,
        Behaviour::Opaque(opaque) => {
            let registers: Vec<String> = opaque.registers.iter().map(|r| r.to_string()).collect();
            let memory = if opaque.accesses_memory {
                " memory"
            } else {
                ""
            };
            return format!("opaque [{}]{memory}", registers.join(", "));
        }
    };
    let mut parts: Vec<String> = effect.transfers.iter().map(|t| t.to_string()).collect();
    match &effect.control {
        ControlEffect::FallThrough => {}
        ControlEffect::Jump(to) => parts.push(format!("jump {}", target(to))),
        ControlEffect::Call(to) => parts.push(format!("call {}", target(to))),
        ControlEffect::Return(to) => parts.push(format!("return {to}")),
        ControlEffect::SystemCall => parts.push("system call".into()),
        ControlEffect::Breakpoint => parts.push("breakpoint".into()),
        ControlEffect::Halt => parts.push("halt".into()),
    }
    let mut line = parts.join("; ");
    if let Some(guard) = &effect.guard {
        line = format!("if {guard}: {line}");
    }
    if effect.delay_slot {
        line.push_str(" (delay slot)");
    }
    line
}

/// Each instruction of `source`, lifted and described.
fn lines(isa: &str, syntax: AssemblySyntax, source: &str) -> Vec<String> {
    let (tree, program) = lift_text(isa, syntax, source);
    program
        .instructions
        .iter()
        .map(|semantics| describe(&tree, source.as_bytes(), semantics))
        .collect()
}

fn one(isa: &str, syntax: AssemblySyntax, source: &str) -> String {
    let mut lines = lines(isa, syntax, source);
    assert_eq!(lines.len(), 1, "{source}");
    lines.remove(0)
}

const GNU: AssemblySyntax = AssemblySyntax::Gnu;
const INTEL: AssemblySyntax = AssemblySyntax::Intel;

#[test]
fn x86_arithmetic_writes_the_destination_and_the_flags() {
    assert_eq!(
        one("x86-64", GNU, "addq $8, %rsp"),
        "rsp:64 := (rsp:64 + 8); zero := ((rsp:64 + 8) == 0); \
         sign := ((rsp:64 + 8) <s 0); carry := ((rsp:64 + 8) <u rsp:64); \
         overflow := (((rsp:64 ^ (rsp:64 + 8)) & (8 ^ (rsp:64 + 8))) <s 0)"
    );
    // A compare sets the flags only; x86's carry is the borrow.
    assert_eq!(
        one("x86-64", INTEL, "cmp eax, 5"),
        "zero := ((rax:32 - 5) == 0); sign := ((rax:32 - 5) <s 0); \
         carry := (rax:32 <u 5); overflow := (((rax:32 ^ 5) & (rax:32 ^ (rax:32 - 5))) <s 0)"
    );
}

#[test]
fn x86_32_bit_writes_clear_the_top_half_and_narrower_ones_do_not() {
    assert_eq!(
        one("x86-64", INTEL, "mov eax, ecx"),
        "rax:64 := zext64(rcx:32)"
    );
    assert_eq!(one("x86-64", INTEL, "mov al, 1"), "rax:8 := 1");
    assert_eq!(one("x86-64", INTEL, "mov ah, 1"), "rax[8..16] := 1");
    assert_eq!(one("x86", INTEL, "mov ax, 1"), "eax:16 := 1");
    assert_eq!(
        one("x86-64", INTEL, "xor eax, eax"),
        "rax:64 := zext64(0); zero := (0 == 0); sign := (0 <s 0); carry := 0; overflow := 0"
    );
}

#[test]
fn x86_memory_operands_scale_their_index_in_either_syntax() {
    let expected = "rax:64 := zext64(m32le[((rdi:64 + (rcx:64 * 8)) + 4)])";
    assert_eq!(
        one("x86-64", INTEL, "mov eax, dword ptr [rdi + 8*rcx + 4]"),
        expected
    );
    assert_eq!(one("x86-64", GNU, "movl 4(%rdi,%rcx,8), %eax"), expected);
    assert_eq!(
        one("x86-64", GNU, "movl (,%rcx,4), %eax"),
        "rax:64 := zext64(m32le[(rcx:64 * 4)])"
    );
    assert_eq!(
        one("x86-64", GNU, "leaq -8(%rbp), %rax"),
        "rax:64 := (rbp:64 + 0xfffffffffffffff8)"
    );
    assert_eq!(
        one("x86-64", GNU, "movzbl (%rdi), %eax"),
        "rax:64 := zext64(zext32(m8[rdi:64]))"
    );
    assert_eq!(
        one("x86-64", GNU, "movslq %edi, %rax"),
        "rax:64 := sext64(rdi:32)"
    );
    // `rip` reads as the next instruction's address.
    assert_eq!(
        one("x86-64", INTEL, "mov rax, qword ptr [rip + 0x10]"),
        "rax:64 := m64le[(next + 16)]"
    );
}

#[test]
fn x86_control_flow() {
    let lines = lines(
        "x86-64",
        GNU,
        "pushq %rbp\njne .L3\ncall foo\ncallq *%rax\nret\npopq %rbp\nsyscall\nud2",
    );
    assert_eq!(
        lines,
        [
            "rsp:64 := (rsp:64 - 8); m64le[(rsp:64 - 8)] := rbp:64",
            "if (zero == 0): jump .L3",
            "rsp:64 := (rsp:64 - 8); m64le[(rsp:64 - 8)] := next; call foo",
            "rsp:64 := (rsp:64 - 8); m64le[(rsp:64 - 8)] := next; call *rax:64",
            "rsp:64 := (rsp:64 + 8); return m64le[rsp:64]",
            "rsp:64 := (rsp:64 + 8); rbp:64 := m64le[rsp:64]",
            "system call",
            "halt",
        ]
    );
    assert_eq!(
        one("x86-64", INTEL, "jl .L1"),
        "if (sign != overflow): jump .L1"
    );
    assert_eq!(
        one("x86-64", INTEL, "cmovb eax, ecx"),
        "rax:64 := zext64((carry ? rcx:32 : rax:32))"
    );
    assert_eq!(one("x86-64", INTEL, "sete al"), "rax:8 := zext8(zero)");
    assert_eq!(
        one("x86-64", INTEL, "jmp qword ptr [8*rax + .Ltab]"),
        "jump *m64le[((rax:64 * 8) + &NodeId(_))]".replace(
            "NodeId(_)",
            &format!(
                "{:?}",
                symbol_node("x86-64", INTEL, "jmp qword ptr [8*rax + .Ltab]")
            )
        )
    );
}

/// The `Address` node of the only symbol in `source`.
fn symbol_node(isa: &str, syntax: AssemblySyntax, source: &str) -> uast_core::NodeId {
    let tree = AssemblyReader::new(isa.parse().unwrap(), syntax)
        .read(source)
        .unwrap();
    tree.pre_order_ids()
        .into_iter()
        .find(|&id| {
            uast_core::MachineNode::from_type(tree.node(id).node_type)
                == Some(uast_core::MachineNode::Address)
        })
        .unwrap()
}

#[test]
fn x86_byte_swaps_are_lifted() {
    assert_eq!(
        one("x86-64", INTEL, "bswap eax"),
        "rax:64 := zext64(bswap(rax:32))"
    );
    assert_eq!(
        one("x86-64", INTEL, "movbe eax, dword ptr [rdi]"),
        "rax:64 := zext64(bswap(m32le[rdi:64]))"
    );
}

#[test]
fn aarch64_loads_stores_and_writeback() {
    let lines = lines(
        "aarch64",
        GNU,
        "ldr w2, [x3, #8]\nstp x29, x30, [sp, #-16]!\nldr x0, [x1], #8\nldr x0, [x1, x2, lsl #3]\nldrsw x0, [x1, w2, sxtw #2]",
    );
    assert_eq!(
        lines,
        [
            "x2:64 := zext64(m32le[(x3:64 + 8)])",
            "sp:64 := (sp:64 + 0xfffffffffffffff0); \
             m64le[(sp:64 + 0xfffffffffffffff0)] := x29:64; \
             m64le[((sp:64 + 0xfffffffffffffff0) + 8)] := x30:64",
            "x1:64 := (x1:64 + 8); x0:64 := m64le[x1:64]",
            "x0:64 := m64le[(x1:64 + (x2:64 << 3))]",
            "x0:64 := sext64(m32le[(x1:64 + (sext64(x2:32) << 2))])",
        ]
    );
}

#[test]
fn aarch64_arithmetic_and_conditions() {
    let lines = lines(
        "aarch64",
        GNU,
        "add x0, x1, #4\nsub w0, w1, w2\nmov x0, #-1\nmovk x0, #0x1234, lsl #16\nmovk w0, #1\ncmp x0, x1\nb.ne .L2\ncsel x0, x1, x2, eq\ncset w0, lt\nbl foo\nret\ncbz x0, .L4\nrev w0, w1\nmov x0, xzr",
    );
    assert_eq!(
        lines,
        [
            "x0:64 := (x1:64 + 4)",
            "x0:64 := zext64((x1:32 - x2:32))",
            "x0:64 := 0xffffffffffffffff",
            "x0[16..32] := 0x1234",
            "x0:16 := 1; x0[32..64] := 0",
            // Arm's carry after a subtraction is "no borrow".
            "zero := ((x0:64 - x1:64) == 0); sign := ((x0:64 - x1:64) <s 0); \
             carry := (x1:64 <=u x0:64); \
             overflow := (((x0:64 ^ x1:64) & (x0:64 ^ (x0:64 - x1:64))) <s 0)",
            "if (zero == 0): jump .L2",
            "x0:64 := (zero ? x1:64 : x2:64)",
            "x0:64 := zext64(((sign != overflow) ? 1 : 0))",
            "x30:64 := next; call foo",
            "return x30:64",
            "if (x0:64 == 0): jump .L4",
            "x0:64 := zext64(bswap(x1:32))",
            "x0:64 := 0",
        ]
    );
}

#[test]
fn arm_conditions_flags_and_register_lists() {
    let lines = lines(
        "arm",
        GNU,
        "addeq r0, r1, r2, lsl #2\nsubs r0, r0, #1\npush {r4, lr}\npop {r4, pc}\nbx lr\nbne .L2\nldr r0, [pc, #8]\nmov pc, lr\nldr r0, [r1, #4]!",
    );
    assert_eq!(
        lines,
        [
            "if zero: r0:32 := (r1:32 + (r2:32 << 2))",
            "r0:32 := (r0:32 - 1); zero := ((r0:32 - 1) == 0); sign := ((r0:32 - 1) <s 0); \
             carry := (1 <=u r0:32); overflow := (((r0:32 ^ 1) & (r0:32 ^ (r0:32 - 1))) <s 0)",
            "m32le[(r13:32 - 8)] := r4:32; m32le[((r13:32 - 8) + 4)] := r14:32; \
             r13:32 := (r13:32 - 8)",
            "r4:32 := m32le[r13:32]; r13:32 := (r13:32 + 8); return m32le[(r13:32 + 4)]",
            "return r14:32",
            "if (zero == 0): jump .L2",
            "r0:32 := m32le[((pc + 8) + 8)]",
            "return r14:32",
            "r1:32 := (r1:32 + 4); r0:32 := m32le[(r1:32 + 4)]",
        ]
    );
    // Thumb reads `pc` four bytes ahead, not eight, and a literal load aligns it.
    assert_eq!(
        one("thumb", GNU, "ldr r0, [pc, #4]"),
        "r0:32 := m32le[(((pc + 4) & 0xfffffffc) + 4)]"
    );
    assert_eq!(
        one("thumb", GNU, "add r0, pc"),
        "r0:32 := (r0:32 + (pc + 4))"
    );
}

#[test]
fn riscv_operations_branches_and_calls() {
    let lines = lines(
        "riscv64",
        GNU,
        "addi a0, a1, 4\nlw a2, 8(a3)\nsd a4, -8(sp)\nbeq a0, a1, .L2\nbge a0, a1, .L3\njal ra, foo\ncall bar\nret\naddiw a0, a0, 1\nlui a0, 0x12345\nmv a1, a0\naddi zero, zero, 0\nj .L4\njr a5\necall",
    );
    assert_eq!(
        lines,
        [
            "x10:64 := (x11:64 + 4)",
            "x12:64 := sext64(m32le[(x13:64 + 8)])",
            "m64le[(x2:64 + 0xfffffffffffffff8)] := x14:64",
            "if (x10:64 == x11:64): jump .L2",
            "if (x11:64 <=s x10:64): jump .L3",
            "x1:64 := next; call foo",
            "x1:64 := next; call bar",
            "return (x1:64 & 0xfffffffffffffffe)",
            "x10:64 := sext64((trunc32(x10:64) + 1))",
            "x10:64 := sext64(0x12345000)",
            "x11:64 := x10:64",
            "",
            "jump .L4",
            "jump *(x15:64 & 0xfffffffffffffffe)",
            "system call",
        ]
    );
}

#[test]
fn mips_branches_have_delay_slots_and_big_endian_memory() {
    let reader = AssemblyReader::new(InstructionSet::MIPS, GNU).with_byte_order(ByteOrder::Big);
    let source = "addiu $v0, $a0, 4\nlw $t0, 8($sp)\nsb $t0, 0($a0)\nbeq $a0, $a1, .L2\njal foo\njr $ra\nmult $a0, $a1\nmflo $v0\nnop";
    let (tree, program) = lift_with(reader, source);
    assert_eq!(program.byte_order, Some(ByteOrder::Big));
    let lines: Vec<String> = program
        .instructions
        .iter()
        .map(|semantics| describe(&tree, source.as_bytes(), semantics))
        .collect();
    assert_eq!(
        lines,
        [
            "r2:32 := (r4:32 + 4)",
            // A word's byte order is stated; a byte's is not.
            "r8:32 := m32be[(r29:32 + 8)]",
            "m8[r4:32] := trunc8(r8:32)",
            "if (r4:32 == r5:32): jump .L2 (delay slot)",
            "r31:32 := (next + 4); call foo (delay slot)",
            "return r31:32 (delay slot)",
            "hi:32 := trunc32(((sext64(r4:32) * sext64(r5:32)) >>u 32)); \
             lo:32 := trunc32((sext64(r4:32) * sext64(r5:32)))",
            "r2:32 := lo:32",
            "",
        ]
    );
}

#[test]
fn unknown_instructions_are_opaque_but_name_their_registers() {
    assert_eq!(
        one("x86-64", INTEL, "vaddps ymm0, ymm1, ymmword ptr [rdi]"),
        "opaque [zmm0:256, zmm1:256, rdi:64] memory"
    );
    // An instruction set without a table lifts every instruction as opaque.
    assert_eq!(
        one("sparcv9", GNU, "add %o0, %o1, %o2"),
        "opaque [o0:64, o1:64, o2:64]"
    );
}

#[test]
fn decoded_bytes_lift_like_assembly_text() {
    // add rsp, 8; call +0; ret
    let bytes = [0x48, 0x83, 0xc4, 0x08, 0xe8, 0x00, 0x00, 0x00, 0x00, 0xc3];
    let tree = MachineReader::new(InstructionSet::X86_64)
        .at(0x1000)
        .read(&bytes)
        .unwrap();
    let programs = MachineLifter::lift(&tree, &bytes).unwrap();
    let lines: Vec<String> = programs[0]
        .instructions
        .iter()
        .map(|semantics| describe(&tree, &bytes, semantics))
        .collect();
    assert_eq!(lines[0].split("; ").next(), Some("rsp:64 := (rsp:64 + 8)"));
    assert_eq!(
        lines[1],
        "rsp:64 := (rsp:64 - 8); m64le[(rsp:64 - 8)] := next; call 0x1009"
    );
    assert_eq!(lines[2], "rsp:64 := (rsp:64 + 8); return m64le[rsp:64]");

    // AArch64: add x0, x1, #4; ret
    let bytes = [0x20, 0x10, 0x00, 0x91, 0xc0, 0x03, 0x5f, 0xd6];
    let tree = MachineReader::new(InstructionSet::AARCH64)
        .read(&bytes)
        .unwrap();
    let programs = MachineLifter::lift(&tree, &bytes).unwrap();
    let lines: Vec<String> = programs[0]
        .instructions
        .iter()
        .map(|semantics| describe(&tree, &bytes, semantics))
        .collect();
    assert_eq!(lines, ["x0:64 := (x1:64 + 4)", "return x30:64"]);
}

#[test]
fn relocations_register_shifts_and_conditional_moves() {
    // A relocation operator is a link-time constant, not a symbol's address.
    let line = one("mips", GNU, "lui $1, %hi(sym)");
    // `lui` loads the high part in place.
    assert!(line.starts_with("r1:32 := reloc(NodeId("), "{line}");
    assert!(line.ends_with("))"), "{line}");
    let line = one("aarch64", GNU, "ldr x0, [x0, :lo12:sym]");
    assert!(line.starts_with("x0:64 := m64le[(x0:64 + reloc("), "{line}");
    // Arm shifts by a register's bottom byte.
    assert_eq!(
        one("arm", GNU, "eorhi r2, r3, r0, lsl r1"),
        "if (carry & (zero == 0)): r2:32 := (r3:32 ^ (r0:32 << (r1:32 & 255)))"
    );
    // AT&T's size suffix on a conditional move.
    assert_eq!(
        one("x86-64", GNU, "cmovll %edi, %eax"),
        "rax:64 := zext64(((sign != overflow) ? rdi:32 : rax:32))"
    );
    assert_eq!(
        one("mips", GNU, "movn $6, $4, $1"),
        "r6:32 := (((r1:32 == 0) == 0) ? r4:32 : r6:32)"
    );
    assert_eq!(
        one("mips64", GNU, "dext $3, $5, 0, 32"),
        "r3:64 := zext64(trunc32((r5:64 >>u 0)))"
    );
}

#[test]
fn review_regressions() {
    // MIPS64's logical operations work on the whole register.
    assert_eq!(
        one("mips64", GNU, "or $2, $4, $5"),
        "r2:64 := (r4:64 | r5:64)"
    );
    // The word forms of MIPS64 arithmetic still cut and sign-extend.
    assert_eq!(
        one("mips64", GNU, "addu $2, $4, $5"),
        "r2:64 := sext64((trunc32(r4:64) + trunc32(r5:64)))"
    );
    // RV64's immediate word forms are word operations.
    assert_eq!(
        one("riscv64", GNU, "slliw a0, a1, 3"),
        "x10:64 := sext64((trunc32(x11:64) << (3 & 31)))"
    );
    // `jalr` clears bit zero of its target.
    assert_eq!(
        one("riscv64", GNU, "jalr zero, 1(ra)"),
        "return ((x1:64 + 1) & 0xfffffffffffffffe)"
    );
    // A memory term the lifter cannot evaluate makes the instruction opaque.
    assert_eq!(
        one("arm", GNU, "ldr r0, [r1, #offset]"),
        "opaque [r0:32, r1:32] memory"
    );
    // A subtracted index register is read and subtracted.
    assert_eq!(
        one("arm", GNU, "ldr r0, [r1, -r2]"),
        "r0:32 := m32le[(r1:32 + -r2:32)]"
    );
}
#[test]
fn a_bare_x86_symbol_is_memory_and_a_dollar_symbol_its_address() {
    assert_eq!(
        one("x86", GNU, "movl counter, %eax"),
        "eax:32 := m32le[&NodeId(1)]"
    );
    assert_eq!(
        one("x86", GNU, "movl %eax, counter"),
        "m32le[&NodeId(3)] := eax:32"
    );
    assert_eq!(
        one("x86", GNU, "movl $counter, %eax"),
        "eax:32 := &NodeId(1)"
    );
    assert_eq!(
        one("x86", GNU, "leal counter, %eax"),
        "eax:32 := &NodeId(1)"
    );
    assert_eq!(
        one("x86", AssemblySyntax::Intel, "mov eax, counter"),
        "eax:32 := m32le[&NodeId(3)]"
    );
}

#[test]
fn x86_multiword_instructions_read_their_operands_in_either_syntax() {
    for (syntax, source) in [(INTEL, "mulx r9, r8, rcx"), (GNU, "mulxq %rcx, %r8, %r9")] {
        assert_eq!(
            one("x86-64", syntax, source),
            "r8:64 := trunc64((zext128(rdx:64) * zext128(rcx:64))); \
             r9:64 := trunc64(((zext128(rdx:64) * zext128(rcx:64)) >>u 64))",
            "{source}"
        );
    }
}

#[test]
fn constant_expressions_and_syntax_switches_lift() {
    assert_eq!(
        one("x86-64", GNU, "leaq -128+32(%rsp), %rsi"),
        "rsi:64 := (rsp:64 + 0xffffffffffffffa0)"
    );
    assert_eq!(
        one("x86-64", GNU, "movq $288 + 0 + 32, %rax"),
        "rax:64 := 320"
    );
    // After `.intel_syntax noprefix` the destination is written first, and after
    // `.att_syntax` last again.
    assert_eq!(
        lines(
            "x86-64",
            GNU,
            "movq %rcx, %rax\n.intel_syntax noprefix\nmov rax, rcx\n.att_syntax prefix\nmovq %rcx, %rax"
        ),
        ["rax:64 := rcx:64", "rax:64 := rcx:64", "rax:64 := rcx:64"]
    );
}

#[test]
fn a_bare_att_constant_is_read_from_memory() {
    assert_eq!(
        one("x86-64", GNU, "movl 4096+4, %eax"),
        "rax:64 := zext64(m32le[0x1004])"
    );
    assert_eq!(
        one("x86-64", GNU, "movl $4096+4, %eax"),
        "rax:64 := zext64(0x1004)"
    );
}
