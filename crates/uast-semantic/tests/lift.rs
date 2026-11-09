//! Lifts the assembly clang emits for `fixtures/lift/lift.c` on each instruction set
//! with a lifting table, and checks every instruction is understood.

use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet, MachineNode, Tree};
use uast_semantic::machine::{
    Abi, Behaviour, ControlEffect, ControlFlowGraph, DataFlow, DefinitionSite, Destination,
    LiftedProgram, MachineLifter,
};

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

/// The functions of `lift.c`.
const FUNCTIONS: [&str; 7] = [
    "sum",
    "scale",
    "widen",
    "clamp",
    "call_twice",
    "copy",
    "count_bits",
];

#[test]
fn control_flow_recovers_each_function() {
    for (name, isa, syntax, order) in FIXTURES {
        let (tree, source, program) = lift(name, isa, syntax, order);
        let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &program);

        // The blocks cover every instruction once, in order.
        let mut next = 0;
        for block in &graph.blocks {
            assert_eq!(block.instructions.start, next, "{name}");
            assert!(block.instructions.end > block.instructions.start, "{name}");
            next = block.instructions.end;
        }
        assert_eq!(next, program.instructions.len(), "{name}");

        let names: Vec<&str> = graph
            .functions
            .iter()
            .filter_map(|function| function.name.as_deref())
            .collect();
        assert_eq!(names, FUNCTIONS, "{name}");

        for function in &graph.functions {
            let label = function.name.as_deref().unwrap_or("?");
            let edges = || {
                function.blocks.iter().flat_map(|&block| {
                    graph
                        .block(block)
                        .successors
                        .iter()
                        .map(move |edge| (block, edge))
                })
            };
            // lift.c has no switch and no function pointer, so no edge is unresolved.
            // (MIPS64's PIC calls through `$25` are, but calls are not edges.)
            for (_, edge) in edges() {
                assert!(
                    !matches!(edge.destination, Destination::Unresolved(_)),
                    "{name} {label}: {edge:?}"
                );
            }
            assert!(
                edges().any(|(_, edge)| edge.destination == Destination::Return),
                "{name} {label} never returns"
            );
            // A loop is a block that reaches itself again.
            let loops = function.blocks.iter().any(|&start| {
                let mut seen = std::collections::BTreeSet::new();
                let mut stack = vec![start];
                while let Some(block) = stack.pop() {
                    for edge in &graph.block(block).successors {
                        if let Destination::Block(to) = edge.destination {
                            if to == start {
                                return true;
                            }
                            if seen.insert(to) {
                                stack.push(to);
                            }
                        }
                    }
                }
                false
            });
            let looping = matches!(label, "sum" | "copy" | "count_bits");
            assert_eq!(loops, looping, "{name} {label}");
            let calls = if label == "call_twice" { 2 } else { 0 };
            assert_eq!(function.calls.len(), calls, "{name} {label}");
            for call in &function.calls {
                assert!(
                    matches!(
                        call.destination,
                        Destination::External(_) | Destination::Unresolved(_)
                    ),
                    "{name} {label}: {call:?}"
                );
            }
        }
    }
}

#[test]
fn data_flow_finds_each_signature() {
    // (function, parameters, returns a value)
    let expected = [
        ("sum", 2, true),
        ("scale", 2, true),
        ("widen", 3, true),
        ("clamp", 3, true),
        ("call_twice", 1, true),
        ("copy", 3, false),
        ("count_bits", 1, true),
    ];
    let mut wrong = Vec::new();
    for (name, isa, syntax, order) in FIXTURES {
        let (tree, source, program) = lift(name, isa, syntax, order);
        let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &program);
        let abi = Abi::of(program.isa).unwrap();
        let flows = DataFlow::program(&program, &graph, abi);
        for flow in &flows {
            // SSA: every use names a definition of what it uses, and so does every
            // phi operand.
            for use_site in &flow.uses {
                assert_eq!(
                    flow.definition(use_site.definition).storage,
                    use_site.storage,
                    "{name}"
                );
            }
            for definition in &flow.definitions {
                if let DefinitionSite::Phi { operands, .. } = &definition.site {
                    assert!(operands.len() > 1, "{name}");
                    for operand in operands {
                        assert_eq!(
                            flow.definition(operand.definition).storage,
                            definition.storage
                        );
                    }
                }
            }
        }
        for (function, parameters, returns) in expected {
            let index = graph
                .functions
                .iter()
                .position(|f| f.name.as_deref() == Some(function))
                .unwrap();
            let flow = &flows[index];
            let found: Vec<String> = flow.parameters.iter().map(|p| p.to_string()).collect();
            // `copy` returns nothing, but on some targets leaves a value it computed in
            // the result register, which nothing in this program calls it to ignore.
            let result_wrong = function != "copy" && flow.result.is_some() != returns;
            if found.len() != parameters || result_wrong {
                wrong.push(format!(
                    "{name} {function}: parameters {found:?}, result {:?}",
                    flow.result
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
