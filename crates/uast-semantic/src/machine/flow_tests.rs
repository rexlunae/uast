use super::{ControlFlowGraph, Destination, EdgeKind, LiftedProgram, MachineLifter, Target};
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, Tree};
use uast_machine::MachineReader;

fn graph_of(tree: &Tree, source: &[u8]) -> (LiftedProgram, ControlFlowGraph) {
    let program = MachineLifter::lift(tree, source).unwrap().remove(0);
    let graph = ControlFlowGraph::build(tree, source, &program);
    (program, graph)
}

fn graph(isa: &str, source: &str) -> (Tree, ControlFlowGraph) {
    let tree = AssemblyReader::new(isa.parse().unwrap(), AssemblySyntax::Gnu)
        .read(source)
        .unwrap();
    let (_, graph) = graph_of(&tree, source.as_bytes());
    (tree, graph)
}

/// The graph as lines: `b0 0..2: branch b3, fall b1` for each block, then each
/// function as `name: b0 b1 | calls`.
fn render(tree: &Tree, source: &[u8], graph: &ControlFlowGraph) -> Vec<String> {
    let target = |target: &Target| match target {
        Target::Symbol(node) => {
            let span = tree.node(*node).span;
            String::from_utf8_lossy(&source[span.start as usize..span.end as usize]).into_owned()
        }
        Target::Address(address) => format!("{address:#x}"),
        Target::Computed(value) => format!("*{value}"),
    };
    let destination = |destination: &Destination| match destination {
        Destination::Block(block) => block.to_string(),
        Destination::Return => "return".to_string(),
        Destination::External(to) => format!("external {}", target(to)),
        Destination::Unresolved(value) => format!("unresolved {value}"),
    };
    let mut lines: Vec<String> = graph
        .blocks
        .iter()
        .map(|block| {
            let edges: Vec<String> = block
                .successors
                .iter()
                .map(|edge| {
                    let kind = match edge.kind {
                        EdgeKind::Branch => "branch",
                        EdgeKind::FallThrough => "fall",
                    };
                    format!("{kind} {}", destination(&edge.destination))
                })
                .collect();
            format!(
                "{} {}..{}: {}",
                block.id,
                block.instructions.start,
                block.instructions.end,
                edges.join(", ")
            )
        })
        .collect();
    for function in &graph.functions {
        let blocks: Vec<String> = function.blocks.iter().map(|b| b.to_string()).collect();
        let calls: Vec<String> = function
            .calls
            .iter()
            .map(|call| {
                let tail = if call.tail { "tail " } else { "" };
                format!(
                    "{tail}{}@{}",
                    destination(&call.destination),
                    call.instruction
                )
            })
            .collect();
        lines.push(format!(
            "{}: {} | {}",
            function.name.as_deref().unwrap_or("?"),
            blocks.join(" "),
            calls.join(", ")
        ));
    }
    lines
}

fn check(isa: &str, source: &str, expected: &[&str]) {
    let (tree, graph) = graph(isa, source);
    assert_eq!(render(&tree, source.as_bytes(), &graph), expected);
}

#[test]
fn loops_and_branches_split_blocks() {
    check(
        "x86-64",
        "\t.globl f\n\t.type f,@function\nf:\n\ttestl %edi, %edi\n\tjle .L1\n.L2:\n\
         \taddl %edi, %eax\n\tdecl %edi\n\tjne .L2\n\tretq\n.L1:\n\txorl %eax, %eax\n\tretq\n",
        &[
            "b0 0..2: branch b3, fall b1",
            "b1 2..5: branch b1, fall b2",
            "b2 5..6: branch return",
            "b3 6..8: branch return",
            "f: b0 b1 b2 b3 | ",
        ],
    );
}

#[test]
fn jump_tables_stay_unresolved() {
    // No directive names a function, so the first instruction is the entry.
    check(
        "x86-64",
        "f:\n\tcmpl $3, %edi\n\tja .Ldefault\n\tmovl %edi, %eax\n\tjmpq *.LJTI0_0(,%rax,8)\n\
         .Ldefault:\n\tretq\n",
        &[
            "b0 0..2: branch b2, fall b1",
            "b1 2..4: branch unresolved m64le[((rax:64 * 8) + &NodeId(18))]",
            "b2 4..5: branch return",
            "f: b0 b1 b2 | ",
        ],
    );
}

#[test]
fn calls_and_tail_calls_are_recorded() {
    check(
        "x86-64",
        "\t.globl g\n\t.type g,@function\ng:\n\tcallq external@PLT\n\tcallq k\n\tjmp h\n\
         \t.globl h\n\t.type h,@function\nh:\n\tjmp external@PLT\nk:\n\tretq\n",
        &[
            "b0 0..3: branch b1",
            "b1 3..4: branch external external@PLT",
            "b2 4..5: branch return",
            "g: b0 | external external@PLT@0, b2@1, tail b1@2",
            "h: b1 | tail external external@PLT@3",
            "k: b2 | ",
        ],
    );
}

#[test]
fn delay_slots_stay_with_their_branch() {
    check(
        "mips",
        "\t.ent f\nf:\n\tbeqz $4, $BB0_2\n\taddiu $2, $zero, 1\n\taddiu $2, $zero, 2\n\
         $BB0_2:\n\tjr $ra\n\tnop\n",
        &[
            "b0 0..2: branch b2, fall b1",
            "b1 2..3: fall b2",
            "b2 3..5: branch return",
            "f: b0 b1 b2 | ",
        ],
    );
}

#[test]
fn guarded_returns_fall_through() {
    check(
        "arm",
        "\t.type f,%function\nf:\n\tcmp r0, #0\n\tbxeq lr\n\tmov r0, #1\n\tbx lr\n",
        &[
            "b0 0..2: branch return, fall b1",
            "b1 2..4: branch return",
            "f: b0 b1 | ",
        ],
    );
}

#[test]
fn decoded_branches_resolve_by_address() {
    // test edi, edi; je 0x1008; dec edi; jmp 0x1000; ret
    let bytes = [0x85, 0xff, 0x74, 0x04, 0xff, 0xcf, 0xeb, 0xf8, 0xc3];
    let tree = MachineReader::new("x86-64".parse().unwrap())
        .at(0x1000)
        .read(&bytes)
        .unwrap();
    let (_, graph) = graph_of(&tree, &bytes);
    let lines = render(&tree, &bytes, &graph);
    assert_eq!(
        lines,
        [
            "b0 0..2: branch b2, fall b1",
            "b1 2..4: branch b0",
            "b2 4..5: branch return",
            "?: b0 b1 b2 | ",
        ]
    );
    let addresses: Vec<Option<u64>> = graph.blocks.iter().map(|block| block.address).collect();
    assert_eq!(addresses, [Some(0x1000), Some(0x1004), Some(0x1008)]);
    assert_eq!(graph.block_of(3), Some(super::BlockId(1)));
    assert_eq!(graph.predecessors(super::BlockId(0)), [super::BlockId(1)]);
}

#[test]
fn an_image_entry_point_starts_a_function() {
    use uast_core::{AttributeValue, NodeType, Span, TreeBuilder};
    // ret at 0x1000; xor eax, eax; ret at 0x1001, the entry point.
    let bytes = [0xc3, 0x31, 0xc0, 0xc3];
    let mut builder = TreeBuilder::new();
    let program = MachineReader::new("x86-64".parse().unwrap())
        .at(0x1000)
        .program_into(&mut builder, &bytes, 0, &[])
        .unwrap();
    let entry = vec![("entry".to_string(), AttributeValue::Integer(0x1001))];
    let whole = Span { start: 0, end: 4 };
    let root = builder
        .push(NodeType::ROOT, whole, entry, &[program])
        .unwrap();
    let tree = builder.finish(root).unwrap();
    let (_, graph) = graph_of(&tree, &bytes);
    assert_eq!(
        render(&tree, &bytes, &graph),
        [
            "b0 0..1: branch return",
            "b1 1..3: branch return",
            "?: b1 | ",
        ]
    );
}

#[test]
fn masm_procedures_are_functions() {
    let source = "_TEXT SEGMENT\nf PROC\n  mov eax, 1\n  ret\nf ENDP\ng PROC\n  call f\n  ret\n\
                  g ENDP\n_TEXT ENDS\n";
    let tree = AssemblyReader::new("x86-64".parse().unwrap(), AssemblySyntax::Masm)
        .read(source)
        .unwrap();
    let (_, graph) = graph_of(&tree, source.as_bytes());
    assert_eq!(
        render(&tree, source.as_bytes(), &graph),
        [
            "b0 0..2: branch return",
            "b1 2..4: branch return",
            "f: b0 | ",
            "g: b1 | b0@2",
        ]
    );
}

#[test]
fn thumb_func_names_the_next_label() {
    check(
        "thumb",
        "\t.thumb_func\nf:\n\tbx lr\ng:\n\tbx lr\n",
        &[
            "b0 0..1: branch return",
            "b1 1..2: branch return",
            "f: b0 | ",
        ],
    );
}

#[test]
fn numeric_labels_resolve_by_direction() {
    check(
        "x86-64",
        "\t.globl f\nf:\n1:\n\tdecl %edi\n\tjne 1b\n\tje 1f\n\tnop\n1:\n\tretq\n",
        &[
            "b0 0..2: branch b0, fall b1",
            "b1 2..3: branch b3, fall b2",
            "b2 3..4: fall b3",
            "b3 4..5: branch return",
            "f: b0 b1 b2 b3 | ",
        ],
    );
}

#[test]
fn labels_before_data_name_no_code() {
    check(
        "x86-64",
        "\t.globl f\nf:\n\tjmp table\ntable:\n\t.uleb128 7\nnext:\n\tretq\n",
        &[
            "b0 0..1: branch external table",
            "b1 1..2: branch return",
            "f: b0 | tail external table@0",
        ],
    );
}

#[test]
fn a_named_thumb_func_names_its_symbol() {
    check(
        "thumb",
        "f:\n\tbx lr\n\t.thumb_func f\ng:\n\tbx lr\n",
        &[
            "b0 0..1: branch return",
            "b1 1..2: branch return",
            "f: b0 | ",
        ],
    );
}

#[test]
fn aliases_find_their_function() {
    let (_, graph) = graph("x86-64", "\t.globl f\n\t.globl alias\nf:\nalias:\n\tretq\n");
    let function = graph.function("alias").expect("found by its alias");
    assert_eq!(function.name.as_deref(), Some("f"));
    assert_eq!(function.aliases, ["alias"]);
}
