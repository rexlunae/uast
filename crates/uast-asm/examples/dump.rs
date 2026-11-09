//! Prints the tree an assembly file reads into: `dump <isa> <syntax> <file>`.

use uast_asm::AssemblyReader;
use uast_core::{MachineNode, NodeId, Tree};

fn print(tree: &Tree, source: &str, id: NodeId, depth: usize) {
    let node = tree.node(id);
    let kind = MachineNode::from_type(node.node_type)
        .map(MachineNode::name)
        .or(node.node_type.name())
        .unwrap_or("?");
    let text = &source[node.span.start as usize..node.span.end as usize];
    let text = if node.children.is_empty() {
        text.replace('\n', "⏎")
    } else {
        String::new()
    };
    let attributes: Vec<String> = node
        .attributes
        .iter()
        .map(|(key, value)| format!("{key}={value:?}"))
        .collect();
    println!(
        "{}{kind} {} {}",
        "  ".repeat(depth),
        text,
        attributes.join(" ")
    );
    for &child in &node.children {
        print(tree, source, child, depth + 1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let reader = AssemblyReader::new(args[1].parse().unwrap(), args[2].parse().unwrap());
    let source = std::fs::read_to_string(&args[3]).unwrap();
    let tree = reader.read(&source).unwrap();
    print(&tree, &source, tree.root(), 0);
}
