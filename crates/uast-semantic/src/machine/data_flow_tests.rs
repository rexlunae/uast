use super::{
    Abi, ControlFlowGraph, DataFlow, DefinitionSite, MachineLifter, SlotKind, Storage, UseKind,
};
use uast_asm::AssemblyReader;
use uast_core::AssemblySyntax;

/// The data flow of every function in `source`.
fn flows(isa: &str, source: &str) -> Vec<DataFlow> {
    let tree = AssemblyReader::new(isa.parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let program = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &program);
    DataFlow::program(&program, &graph, Abi::of(program.isa).unwrap())
}

fn names(storages: &[Storage]) -> Vec<String> {
    storages.iter().map(|storage| storage.to_string()).collect()
}

/// Each use as `instruction storage <- site`, where a site is `entry`, `@n` for an
/// instruction, `call@n`, or `phi(b, operands)`.
fn uses(flow: &DataFlow) -> Vec<String> {
    let site = |id| match &flow.definition(id).site {
        DefinitionSite::Entry => "entry".to_string(),
        DefinitionSite::Instruction(index) => format!("@{index}"),
        DefinitionSite::Call(index) => format!("call@{index}"),
        DefinitionSite::Phi { block, operands } => format!("phi({block}, {})", operands.len()),
    };
    flow.uses
        .iter()
        .filter(|use_site| use_site.kind == UseKind::Read)
        .map(|use_site| {
            format!(
                "{} {} <- {}",
                use_site.instruction,
                use_site.storage,
                site(use_site.definition)
            )
        })
        .collect()
}

#[test]
fn loops_meet_at_phis() {
    let flow = flows(
        "x86-64",
        "\t.globl f\nf:\n\txorl %eax, %eax\n.L1:\n\taddl %edi, %eax\n\tdecl %edi\n\tjne .L1\n\tretq\n",
    )
    .remove(0);
    assert_eq!(
        uses(&flow),
        [
            "1 rax <- phi(b1, 2)",
            "1 rdi <- phi(b1, 2)",
            "2 rdi <- phi(b1, 2)",
            "3 zero <- @2",
            "4 rsp <- entry",
            "4 stack[0] <- entry",
        ]
    );
    assert_eq!(names(&flow.parameters), ["rdi"]);
    assert_eq!(flow.result, Some(Storage::Register("rax".into())));
}

#[test]
fn frame_pointers_reach_the_same_slots() {
    let flow = flows(
        "x86-64",
        "\t.globl f\nf:\n\tpushq %rbp\n\tmovq %rsp, %rbp\n\tmovl %edi, -4(%rbp)\n\
         \tmovl -4(%rbp), %eax\n\tpopq %rbp\n\tretq\n",
    )
    .remove(0);
    let slots: Vec<(i64, u16, SlotKind)> = flow
        .slots
        .iter()
        .map(|slot| (slot.offset, slot.bytes, slot.kind.clone()))
        .collect();
    assert_eq!(
        slots,
        [
            (-12, 4, SlotKind::Local),
            (-8, 8, SlotKind::SavedRegister("rbp".into())),
            (0, 8, SlotKind::ReturnAddress),
        ]
    );
    assert!(uses(&flow).iter().any(|use_| use_ == "3 stack[-12] <- @2"));
    assert!(uses(&flow).iter().any(|use_| use_ == "4 stack[-8] <- @0"));
    assert_eq!(names(&flow.parameters), ["rdi"]);
    assert!(flow.result.is_some());
}

#[test]
fn cdecl_arguments_are_stack_slots() {
    let flow = flows(
        "x86",
        "\t.globl f\nf:\n\tmovl 4(%esp), %eax\n\taddl 12(%esp), %eax\n\tretl\n",
    )
    .remove(0);
    // The argument at 8 is not read, so only the slots read count.
    assert_eq!(names(&flow.parameters), ["stack[4]", "stack[12]"]);
    assert_eq!(flow.result, Some(Storage::Register("eax".into())));
}

#[test]
fn guarded_writes_merge_the_old_value() {
    let flow = flows(
        "arm",
        "\t.globl f\n\t.type f,%function\nf:\n\tcmp r0, r1\n\tmovlt r0, r1\n\tbx lr\n",
    )
    .remove(0);
    let r0 = flow
        .definitions
        .iter()
        .find(|d| {
            d.site == DefinitionSite::Instruction(1) && d.storage == Storage::Register("r0".into())
        })
        .expect("movlt defines r0");
    let merged = r0.merges.expect("a guarded write keeps the old value");
    assert_eq!(flow.definition(merged).site, DefinitionSite::Entry);
    assert_eq!(names(&flow.parameters), ["r0", "r1"]);
    assert!(flow.result.is_some());
}

#[test]
fn delay_slots_set_the_result() {
    let flow = flows("mips", "\t.ent f\nf:\n\tjr $ra\n\taddiu $2, $zero, 7\n").remove(0);
    let returned = flow
        .uses
        .iter()
        .find(|use_site| use_site.kind == UseKind::ReturnValue)
        .unwrap();
    assert_eq!(
        flow.definition(returned.definition).site,
        DefinitionSite::Instruction(1)
    );
    assert_eq!(flow.result, Some(Storage::Register("r2".into())));
}

#[test]
fn callers_settle_results() {
    let flows = flows(
        "riscv64",
        "\t.globl scratch\nscratch:\n\tlw a0, 0(a1)\n\tsw a0, 0(a2)\n\tret\n\
         \t.globl value\nvalue:\n\tlw a0, 0(a1)\n\tret\n\
         \t.globl ignores\nignores:\n\tcall scratch\n\tli a0, 0\n\tret\n\
         \t.globl forwards\nforwards:\n\tcall value\n\tret\n",
    );
    let results: Vec<bool> = flows.iter().map(|flow| flow.result.is_some()).collect();
    // `scratch` leaves a loaded value in a0, but its one caller ignores it; `value`'s
    // caller hands it back, so both `value` and `forwards` return a value.
    assert_eq!(results, [false, true, true, true]);
}

#[test]
fn a_result_passed_to_another_call_is_used() {
    let flows = flows(
        "aarch64",
        "\t.globl produce\nproduce:\n\tldr x0, [x1]\n\tret\n\
         \t.globl consume\nconsume:\n\tstr x0, [x1]\n\tret\n\
         \t.globl caller\ncaller:\n\tstp x29, x30, [sp, #-16]!\n\tbl produce\n\tbl consume\n\
         \tmov x0, #0\n\tldp x29, x30, [sp], #16\n\tret\n",
    );
    assert!(
        flows[0].result.is_some(),
        "produce's result goes to consume"
    );
    // The paired store saves each register in its own slot.
    let slots: Vec<(i64, SlotKind)> = flows[2]
        .slots
        .iter()
        .map(|slot| (slot.offset, slot.kind.clone()))
        .collect();
    assert_eq!(
        slots,
        [
            (-16, SlotKind::SavedRegister("x29".into())),
            (-8, SlotKind::SavedRegister("x30".into())),
        ]
    );
}

#[test]
fn a_guarded_call_may_leave_registers_alone() {
    let flow = flows(
        "arm",
        "\t.globl f\n\t.type f,%function\nf:\n\tmov r0, #7\n\tcmp r1, #0\n\tbleq g\n\
         \tadd r2, r0, #1\n\tbx lr\n\t.globl g\n\t.type g,%function\ng:\n\tbx lr\n",
    )
    .remove(0);
    let read = flow
        .uses
        .iter()
        .find(|u| u.instruction == 3 && u.storage == Storage::Register("r0".into()))
        .unwrap();
    let clobber = flow.definition(read.definition);
    assert_eq!(clobber.site, DefinitionSite::Call(2));
    let kept = clobber.merges.expect("the call may not happen");
    assert_eq!(flow.definition(kept).site, DefinitionSite::Instruction(0));
}

#[test]
fn wrappers_of_wrappers_return_values() {
    let flows = flows(
        "x86-64",
        "\t.globl outer\nouter:\n\tcallq inner\n\tretq\n\t.globl inner\ninner:\n\tcallq leaf\n\
         \tretq\n\t.globl leaf\nleaf:\n\tmovl $1, %eax\n\tretq\n",
    );
    let results: Vec<bool> = flows.iter().map(|flow| flow.result.is_some()).collect();
    assert_eq!(results, [true, true, true]);
}

#[test]
fn overlapping_stack_accesses_share_definitions() {
    let flow = flows(
        "x86-64",
        "\t.globl f\nf:\n\tmovq %rax, -16(%rsp)\n\tmovb $1, -15(%rsp)\n\
         \tmovq -16(%rsp), %rcx\n\tmovb -15(%rsp), %dl\n\tretq\n",
    )
    .remove(0);
    let read = |instruction: usize, offset: i64| {
        let use_site = flow
            .uses
            .iter()
            .find(|u| u.instruction == instruction && u.storage == Storage::Stack(offset))
            .unwrap();
        flow.definition(use_site.definition)
    };
    // The quad load sees the byte store, which keeps the rest of the quad store.
    let quad = read(2, -16);
    assert_eq!(quad.site, DefinitionSite::Instruction(1));
    assert_eq!(
        flow.definition(quad.merges.unwrap()).site,
        DefinitionSite::Instruction(0)
    );
    assert_eq!(read(2, -15).site, DefinitionSite::Instruction(1));
    assert_eq!(read(3, -15).site, DefinitionSite::Instruction(1));
}

#[test]
fn an_incremented_argument_is_a_result() {
    let flow = flows("aarch64", "\t.globl f\nf:\n\tadd x0, x0, #1\n\tret\n").remove(0);
    assert_eq!(flow.result, Some(Storage::Register("x0".into())));
}

#[test]
fn a_covering_store_replaces_a_slot() {
    let flow = flows(
        "x86-64",
        "\t.globl f\nf:\n\tmovb -15(%rsp), %al\n\tmovq %rax, -16(%rsp)\n\
         \tmovb -15(%rsp), %dl\n\tretq\n",
    )
    .remove(0);
    let byte = flow
        .uses
        .iter()
        .find(|u| u.instruction == 2 && u.storage == Storage::Stack(-15))
        .unwrap();
    let definition = flow.definition(byte.definition);
    assert_eq!(definition.site, DefinitionSite::Instruction(1));
    assert_eq!(definition.merges, None, "the quad store covers the byte");
}

#[test]
fn an_ignored_wrapper_stays_without_a_result() {
    let flows = flows(
        "x86-64",
        "\t.globl outer\nouter:\n\tcallq middle\n\tretq\n\t.globl middle\nmiddle:\n\tcallq leaf\n\
         \tretq\n\t.globl leaf\nleaf:\n\tmovl $1, %eax\n\tretq\n\t.globl user\nuser:\n\
         \tcallq outer\n\tmovl $0, %eax\n\tretq\n",
    );
    let results: Vec<bool> = flows.iter().map(|flow| flow.result.is_some()).collect();
    assert_eq!(results, [false, true, true, true]);
}

#[test]
fn a_call_without_arguments_takes_no_result() {
    let flows = flows(
        "aarch64",
        "\t.globl produce\nproduce:\n\tldr x0, [x1]\n\tret\n\t.globl noop\nnoop:\n\tmov x0, #1\n\tret\n\
         \t.globl caller\ncaller:\n\tstp x29, x30, [sp, #-16]!\n\tbl produce\n\tbl noop\n\
         \tmov x0, #0\n\tldp x29, x30, [sp], #16\n\tret\n",
    );
    assert!(flows[1].parameters.is_empty());
    assert_eq!(flows[0].result, None, "noop takes no x0");
}

#[test]
fn a_value_passed_through_is_used() {
    let flows = flows(
        "aarch64",
        "\t.globl produce\nproduce:\n\tldr x0, [x1]\n\tret\n\t.globl identity\nidentity:\n\tret\n\
         \t.globl caller\ncaller:\n\tstp x29, x30, [sp, #-16]!\n\tbl produce\n\tbl identity\n\
         \tstr x0, [x2]\n\tldp x29, x30, [sp], #16\n\tret\n",
    );
    assert!(
        flows[0].result.is_some(),
        "identity hands x0 back to the caller"
    );
}

#[test]
fn a_value_passed_through_and_dropped_is_unused() {
    let flows = flows(
        "aarch64",
        "\t.globl produce\nproduce:\n\tldr x0, [x1]\n\tret\n\t.globl noop\nnoop:\n\tret\n\
         \t.globl caller\ncaller:\n\tstp x29, x30, [sp, #-16]!\n\tbl produce\n\tbl noop\n\
         \tmov x0, #0\n\tldp x29, x30, [sp], #16\n\tret\n",
    );
    assert_eq!(flows[0].result, None, "noop's x0 is dropped");
}
