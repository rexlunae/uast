//! Lifts the assembly clang emits for `fixtures/lift/lift.c` on each instruction set
//! with a lifting table, and checks every instruction is understood.

use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, ByteOrder, InstructionSet, MachineNode, Tree};
use uast_semantic::machine::{
    Abi, Behaviour, BlockId, ControlEffect, ControlFlowGraph, DataFlow, DefinitionSite,
    Destination, EdgeKind, LiftedProgram, MachineLifter, Region, Structure,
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

/// How a run of regions ended.
enum Flow {
    Next,
    Break(BlockId),
    Continue(BlockId),
    Goto(BlockId),
    Left,
}

/// Whether `block` is placed somewhere in `region`.
fn holds(region: &Region, block: BlockId) -> bool {
    match region {
        Region::Block(placed) => *placed == block,
        Region::If {
            taken, not_taken, ..
        } => taken
            .iter()
            .chain(not_taken)
            .any(|region| holds(region, block)),
        Region::Loop { body, .. } => body.iter().any(|region| holds(region, block)),
        _ => false,
    }
}

/// Runs structured regions, choosing each `If`'s arm by `choose`, and checks that each
/// step control takes is an edge of `graph`: the branch when the `If` took its arm,
/// the fall-through when not. `last` is the block run last and the edge kind its
/// conditional chose. `target` is the block a `goto` resumes at.
struct Runner<'a> {
    graph: &'a ControlFlowGraph,
    last: Option<(BlockId, Option<EdgeKind>)>,
    target: Option<BlockId>,
    seed: u64,
    budget: usize,
}

impl Runner<'_> {
    fn choose(&mut self) -> bool {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.seed >> 63 == 1
    }

    /// Checks that control may go from the last block to `to`.
    fn arrive(&mut self, to: &Destination) {
        if let Some((from, kind)) = self.last.take() {
            let ok =
                self.graph.block(from).successors.iter().any(|edge| {
                    &edge.destination == to && kind.is_none_or(|kind| edge.kind == kind)
                });
            assert!(ok, "{from} -> {to:?} ({kind:?}) is no edge");
        }
    }

    fn run(&mut self, regions: &[Region]) -> Flow {
        for region in regions {
            if let Some(target) = self.target
                && !holds(region, target)
            {
                continue;
            }
            if self.budget == 0 {
                return Flow::Left;
            }
            self.budget -= 1;
            let flow = match region {
                Region::Block(block) => {
                    self.target = None;
                    self.arrive(&Destination::Block(*block));
                    self.last = Some((*block, None));
                    Flow::Next
                }
                Region::If {
                    block,
                    taken,
                    not_taken,
                } => {
                    let take = match self.target {
                        Some(target) => taken.iter().any(|region| holds(region, target)),
                        None => self.choose(),
                    };
                    let kind = if take {
                        EdgeKind::Branch
                    } else {
                        EdgeKind::FallThrough
                    };
                    self.last = Some((*block, Some(kind)));
                    self.run(if take { taken } else { not_taken })
                }
                Region::Loop { header, body } => loop {
                    match self.run(body) {
                        Flow::Continue(to) if to == *header => {
                            if self.budget == 0 {
                                break Flow::Left;
                            }
                        }
                        Flow::Break(to) if to == *header => break Flow::Next,
                        Flow::Goto(to) if body.iter().any(|region| holds(region, to)) => {
                            self.target = Some(to);
                        }
                        Flow::Next => panic!("the body of loop {header} falls through"),
                        other => break other,
                    }
                },
                Region::Break(header) => Flow::Break(*header),
                Region::Continue(header) => {
                    self.arrive(&Destination::Block(*header));
                    Flow::Continue(*header)
                }
                Region::Goto(block) => Flow::Goto(*block),
                Region::Leave { destination, .. } => {
                    self.arrive(destination);
                    Flow::Left
                }
            };
            if !matches!(flow, Flow::Next) {
                return flow;
            }
        }
        Flow::Next
    }
}

#[test]
fn structure_recovers_loops_and_conditionals() {
    for (name, isa, syntax, order) in FIXTURES {
        let (tree, source, program) = lift(name, isa, syntax, order);
        let graph = ControlFlowGraph::build(&tree, source.as_bytes(), &program);
        for (function, structure) in graph.functions.iter().zip(Structure::program(&graph)) {
            let label = function.name.as_deref().unwrap_or("?");
            let mut placed = structure.blocks();
            placed.sort();
            assert_eq!(placed, function.blocks, "{name} {label}: each block once");
            let looping = matches!(label, "sum" | "copy" | "count_bits");
            assert_eq!(
                structure.loops.len(),
                usize::from(looping),
                "{name} {label}"
            );
            for seed in 0..32 {
                let mut runner = Runner {
                    graph: &graph,
                    last: None,
                    target: None,
                    seed,
                    budget: 200,
                };
                let flow = loop {
                    match runner.run(&structure.body) {
                        Flow::Goto(to) => {
                            assert!(structure.labels.contains(&to), "{name} {label}: {to}");
                            runner.target = Some(to);
                        }
                        flow => break flow,
                    }
                };
                assert!(
                    matches!(flow, Flow::Left),
                    "{name} {label}: the function body falls through"
                );
            }
        }
    }
}
