use super::{ControlFlowGraph, Destination, MachineLifter, Region, Structure};
use uast_asm::AssemblyReader;
use uast_core::AssemblySyntax;

/// The structure of each function of RISC-V `source`, one line each.
fn structure(source: &str) -> Vec<String> {
    let tree = AssemblyReader::new("riscv64".parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let program = MachineLifter::lift(&tree, source.as_bytes())
        .unwrap()
        .remove(0);
    let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &program);
    Structure::program(&graph)
        .iter()
        .map(|structure| {
            let mut blocks = structure.blocks();
            let count = blocks.len();
            blocks.sort();
            blocks.dedup();
            assert_eq!(blocks.len(), count, "a block placed twice");
            let function = graph
                .functions
                .iter()
                .find(|function| function.entry == structure.function)
                .unwrap();
            assert_eq!(blocks, function.blocks, "every block placed");
            let mut line = render(&structure.body);
            if !structure.labels.is_empty() {
                let labels: Vec<String> = structure.labels.iter().map(|b| b.to_string()).collect();
                line = format!("{line} | labels {}", labels.join(" "));
            }
            line
        })
        .collect()
}

fn render(regions: &[Region]) -> String {
    let parts: Vec<String> = regions
        .iter()
        .map(|region| match region {
            Region::Block(block) => block.to_string(),
            Region::If {
                block,
                taken,
                not_taken,
            } => format!(
                "if {block} {{{}}} else {{{}}}",
                render(taken),
                render(not_taken)
            ),
            Region::Loop { header, body } => format!("loop {header} {{{}}}", render(body)),
            Region::Break(header) => format!("break {header}"),
            Region::Continue(header) => format!("continue {header}"),
            Region::Goto(block) => format!("goto {block}"),
            Region::Halt(_) => "halt".to_string(),
            Region::Leave {
                destination: Destination::Return,
                ..
            } => "return".to_string(),
            Region::Leave { .. } => "leave".to_string(),
        })
        .collect();
    parts.join("; ")
}

#[test]
fn a_while_loop_tests_at_its_head() {
    // while (x) { n += x & 1; x >>= 1; } return n;
    let lines = structure(
        "\t.globl count\ncount:\n\tli a1, 0\n.Lhead:\n\tbeqz a0, .Ldone\n\tandi a2, a0, 1\n\
         \tadd a1, a1, a2\n\tsrli a0, a0, 1\n\tj .Lhead\n.Ldone:\n\tmv a0, a1\n\tret\n",
    );
    assert_eq!(
        lines,
        ["b0; loop b1 {b1; if b1 {break b1} else {b2; continue b1}}; b3; return"]
    );
}

#[test]
fn a_do_while_loop_tests_at_its_end() {
    let lines = structure("\t.globl f\nf:\n.Lbody:\n\taddi a0, a0, -1\n\tbnez a0, .Lbody\n\tret\n");
    assert_eq!(
        lines,
        ["loop b0 {b0; if b0 {continue b0} else {break b0}}; b1; return"]
    );
}

#[test]
fn if_else_arms_meet_again() {
    // if (a < b) x = 1; else x = 2; return x + 1;
    let lines = structure(
        "\t.globl f\nf:\n\tblt a0, a1, .Lthen\n\tli a0, 2\n\tj .Ljoin\n.Lthen:\n\tli a0, 1\n\
         .Ljoin:\n\taddi a0, a0, 1\n\tret\n",
    );
    assert_eq!(lines, ["b0; if b0 {b2} else {b1}; b3; return"]);
}

#[test]
fn guarded_returns_nest() {
    // clamp: if (x < low) return low; if (x > high) return high; return x;
    let lines = structure(
        "\t.globl clamp\nclamp:\n\tbge a0, a1, .L1\n\tmv a0, a1\n\tret\n.L1:\n\
         \tble a0, a2, .L2\n\tmv a0, a2\n\tret\n.L2:\n\tret\n",
    );
    assert_eq!(
        lines,
        ["b0; if b0 {b2; if b2 {b4; return} else {b3; return}} else {b1; return}"]
    );
}

#[test]
fn a_short_circuit_condition_shares_an_arm() {
    // if (a && b) x = 1; else x = 2; return x;
    let lines = structure(
        "\t.globl f\nf:\n\tbeqz a0, .Lelse\n\tbeqz a1, .Lelse\n\tli a0, 1\n\tret\n\
         .Lelse:\n\tli a0, 2\n\tret\n",
    );
    assert_eq!(
        lines,
        ["b0; if b0 {b3; return} else {b1; if b1 {goto b3} else {b2; return}} | labels b3"]
    );
}

#[test]
fn an_irreducible_cycle_keeps_a_goto() {
    // Two ways into one cycle: neither block dominates the other.
    let lines = structure(
        "\t.globl f\nf:\n\tbeqz a0, .Lb\n.La:\n\taddi a1, a1, 1\n\tbeqz a1, .Lout\n\
         .Lb:\n\taddi a2, a2, 1\n\tbnez a2, .La\n.Lout:\n\tret\n",
    );
    assert_eq!(
        lines,
        [
            "b0; if b0 {b2; if b2 {goto b1} else {}} else {b1; if b1 {} else {goto b2}}; b3; return \
          | labels b1 b2"
        ]
    );
}

#[test]
fn a_break_leaves_two_loops() {
    // for (;;) { for (;;) { if (a0) goto out; if (a1) break; } a2--; } out: return;
    let lines = structure(
        "\t.globl f\nf:\n.Louter:\n\taddi a3, a3, 1\n.Linner:\n\tbnez a0, .Lout\n\tbnez a1, .Lnext\n\
         \tj .Linner\n.Lnext:\n\taddi a2, a2, -1\n\tj .Louter\n.Lout:\n\tret\n",
    );
    assert_eq!(
        lines,
        [
            "loop b0 {b0; loop b1 {b1; if b1 {break b0} else {b2; if b2 {break b1} else \
             {b3; continue b1}}}; b4; continue b0}; b5; return"
        ]
    );
}

#[test]
fn a_block_only_gotos_reach_comes_last() {
    // Both arms end in a test whose taken branch goes to one shared block, which no
    // single arm dominates.
    let lines = structure(
        "\t.globl f\nf:\n\tbeqz a0, .Lc\n\tbeqz a1, .Lx\n\tret\n.Lc:\n\tbeqz a2, .Lx\n\tret\n\
         .Lx:\n\tli a0, 9\n\tret\n",
    );
    assert_eq!(
        lines,
        [
            "b0; if b0 {b3; if b3 {goto b5} else {b4; return}} else {b1; if b1 {goto b5} else \
          {b2; return}}; b5; return | labels b5"
        ]
    );
}

#[test]
fn a_halt_ends_its_arm() {
    let lines = structure("\t.globl f\nf:\n\tbeqz a0, .Ltrap\n\tret\n.Ltrap:\n\tunimp\n");
    assert_eq!(lines, ["b0; if b0 {b2; halt} else {b1; return}"]);
}
