//! Recovers control flow from executables read from bytes, where functions come from
//! the symbol table and the image's entry point rather than from assembler directives.

use uast_core::{AttributeValue, Tree};
use uast_object::ObjectReader;
use uast_semantic::machine::{ControlFlowGraph, Destination, LiftedProgram, MachineLifter};

/// The entry point the image states.
fn image_entry(tree: &Tree) -> u64 {
    match tree.node(tree.body().unwrap()).attribute("entry") {
        Some(AttributeValue::Integer(entry)) => *entry as u64,
        other => panic!("no entry point: {other:?}"),
    }
}

fn read(name: &str) -> (Tree, Vec<u8>) {
    let path = format!(
        "{}/../uast-object/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(path).unwrap();
    let tree = ObjectReader::new().read(&bytes).unwrap();
    (tree, bytes)
}

/// The graph of every `Program` in the image, with its lifted program.
fn graphs(tree: &Tree, bytes: &[u8]) -> Vec<(LiftedProgram, ControlFlowGraph)> {
    MachineLifter::lift(tree, bytes)
        .unwrap()
        .into_iter()
        .map(|program| {
            let graph = ControlFlowGraph::build(tree, bytes, &program);
            (program, graph)
        })
        .collect()
}

/// Whether `sum`'s loop is there: a block that branches back to itself or before it.
fn has_loop(graph: &ControlFlowGraph, blocks: &[uast_semantic::machine::BlockId]) -> bool {
    blocks.iter().any(|&from| {
        graph.block(from).successors.iter().any(|edge| {
            matches!(edge.destination, Destination::Block(to) if to <= from && blocks.contains(&to))
        })
    })
}

#[test]
fn symbols_name_the_functions_of_an_executable() {
    let (tree, bytes) = read("x86_64-elf.exe");
    let programs = graphs(&tree, &bytes);
    assert!(!programs.is_empty());
    let (_, graph) = &programs[0];
    let sum = graph.function("sum").expect("sum, from the symbol table");
    assert!(has_loop(graph, &sum.blocks));
    assert!(sum.blocks.iter().any(|&block| {
        graph
            .block(block)
            .successors
            .iter()
            .any(|edge| edge.destination == Destination::Return)
    }));
    // Blocks read from bytes know their addresses; the image is linked with `sum` as
    // its entry point.
    assert_eq!(graph.block(sum.entry).address, Some(image_entry(&tree)));
}

#[test]
fn the_entry_point_starts_a_function_without_symbols() {
    // A PE image keeps no symbol table here; its entry point is `sum`.
    let (tree, bytes) = read("x86_64-pe.exe");
    let programs = graphs(&tree, &bytes);
    let entry = image_entry(&tree);
    let (graph, function) = programs
        .iter()
        .flat_map(|(_, graph)| {
            graph
                .functions
                .iter()
                .map(move |function| (graph, function))
        })
        .find(|(graph, function)| graph.block(function.entry).address == Some(entry))
        .expect("a function at the entry point");
    assert!(has_loop(graph, &function.blocks), "it holds sum's loop");
}
