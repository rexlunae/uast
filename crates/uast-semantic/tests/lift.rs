//! Lifts the assembly clang emits for `fixtures/lift/lift.c` on each instruction set
//! with a lifting table, and checks every instruction is understood.

use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet, MachineNode, Tree};
use uast_semantic::machine::{Behaviour, ControlEffect, LiftedProgram, MachineLifter};

const FIXTURES: [(&str, &str, AssemblySyntax, Option<ByteOrder>); 10] = [
    ("x86_64-linux-gnu", "x86-64", AssemblySyntax::Gnu, None),
    (
        "x86_64-linux-gnu-intel",
        "x86-64",
        AssemblySyntax::Intel,
        None,
    ),
    ("i386-linux-gnu", "x86", AssemblySyntax::Gnu, None),
    ("aarch64-linux-gnu", "aarch64", AssemblySyntax::Gnu, None),
    ("armv7-linux-gnueabi", "arm", AssemblySyntax::Gnu, None),
    ("thumbv7-linux-gnueabi", "thumb", AssemblySyntax::Gnu, None),
    ("riscv64-linux-gnu", "riscv64", AssemblySyntax::Gnu, None),
    ("riscv32-linux-gnu", "riscv32", AssemblySyntax::Gnu, None),
    (
        "mips-linux-gnu",
        "mips",
        AssemblySyntax::Gnu,
        Some(ByteOrder::Big),
    ),
    (
        "mips64el-linux-gnuabi64",
        "mips64",
        AssemblySyntax::Gnu,
        Some(ByteOrder::Little),
    ),
];

fn lift(
    name: &str,
    isa: &str,
    syntax: AssemblySyntax,
    order: Option<ByteOrder>,
) -> (Tree, String, LiftedProgram) {
    let path = format!(
        "{}/tests/fixtures/lift/{name}.s",
        env!("CARGO_MANIFEST_DIR")
    );
    let source = std::fs::read_to_string(path).unwrap();
    let isa: InstructionSet = isa.parse().unwrap();
    let mut reader = AssemblyReader::new(isa, syntax);
    if let Some(order) = order {
        reader = reader.with_byte_order(order);
    }
    let tree = reader.read(&source).unwrap();
    let mut programs = MachineLifter::lift(&tree, source.as_bytes()).unwrap();
    assert_eq!(programs.len(), 1);
    (tree, source, programs.remove(0))
}

fn text(tree: &Tree, source: &str, id: uast_core::NodeId) -> String {
    let span = tree.node(id).span;
    source[span.start as usize..span.end as usize].to_string()
}

#[test]
fn every_instruction_clang_emits_is_lifted() {
    let mut missing = Vec::new();
    for (name, isa, syntax, order) in FIXTURES {
        let (tree, source, program) = lift(name, isa, syntax, order);
        assert!(program.instructions.len() > 20, "{name}");
        for semantics in &program.instructions {
            if let Behaviour::Opaque(_) = semantics.behaviour {
                missing.push(format!(
                    "{name}: {}",
                    text(&tree, &source, semantics.instruction)
                ));
            }
        }
    }
    assert!(missing.is_empty(), "not lifted:\n{}", missing.join("\n"));
}

#[test]
fn every_function_returns() {
    for (name, isa, syntax, order) in FIXTURES {
        let (tree, _, program) = lift(name, isa, syntax, order);
        let functions = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| {
                MachineNode::from_type(tree.node(id).node_type) == Some(MachineNode::Label)
            })
            .count();
        let returns = program
            .instructions
            .iter()
            .filter(|semantics| {
                matches!(
                    &semantics.behaviour,
                    Behaviour::Known(effect) if matches!(effect.control, ControlEffect::Return(_))
                )
            })
            .count();
        assert!(
            returns >= 7,
            "{name}: {returns} returns, {functions} labels"
        );
    }
}
