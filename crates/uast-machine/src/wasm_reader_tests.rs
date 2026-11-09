use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, InstructionSet, MachineNode, NodeId, Tree};

use crate::{MachineCodeError, WasmReader};

/// A module with an import (so local functions are numbered after it), a named and an
/// unnamed function, locals, a block, a memory access and a data segment.
const MODULE: &str = r#"(module
  (import "env" "log" (func $log (param i32)))
  (memory 1)
  (func $add (export "add") (param $a i32) (param $b i32) (result i32) (local $t i64)
    local.get $a
    local.get $b
    i32.add
    block (result i32)
      i32.const 4
      i32.load offset=8 align=2
      br_if 0
      drop
      i32.const -1
    end
    drop
    f32.const 1.5
    drop
    v128.const i32x4 1 2 3 4
    drop
    i32.const 7
    call $log
    br_table 0 0 0)
  (func (result i64) i64.const 0xffffffffffffffff)
  (data (i32.const 16) "hello"))"#;

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

fn of_kind(tree: &Tree, wanted: MachineNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| kind(tree, id) == Some(wanted))
        .collect()
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id).attribute(key)
}

fn name(tree: &Tree, id: NodeId) -> String {
    match attribute(tree, id, "name") {
        Some(AttributeValue::Text(name)) => name.clone(),
        other => panic!("a name, not {other:?}"),
    }
}

/// An instruction as its parts' kinds and texts, each part's text read by `text`.
fn render(tree: &Tree, id: NodeId, text: &dyn Fn(NodeId) -> String) -> String {
    let node = tree.node(id);
    match kind(tree, id) {
        Some(MachineNode::Instruction) => node
            .children
            .iter()
            .map(|&child| render(tree, child, text))
            .collect::<Vec<_>>()
            .join(" "),
        Some(MachineNode::Operand) => {
            let parts: Vec<String> = node
                .children
                .iter()
                .map(|&child| render(tree, child, text))
                .collect();
            format!("({})", parts.join(" "))
        }
        Some(kind) => format!("{}:{}", &kind.name()[..3], text(id)),
        None => format!("?:{}", text(id)),
    }
}

fn detached(tree: &Tree) -> impl Fn(NodeId) -> String + '_ {
    |id| match attribute(tree, id, "text") {
        Some(AttributeValue::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

#[test]
fn a_module_reads_into_sections_functions_and_instructions() {
    let bytes = wat::parse_str(MODULE).unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    let program = tree.body().unwrap();
    assert_eq!(
        attribute(&tree, program, "isa"),
        Some(&AttributeValue::Text("wasm32".into()))
    );
    assert_eq!(
        attribute(&tree, program, "syntax"),
        Some(&AttributeValue::Text("wat".into()))
    );
    let sections: Vec<String> = tree
        .node(program)
        .children
        .iter()
        .map(|&id| name(&tree, id))
        .collect();
    assert_eq!(
        sections,
        [
            "type", "import", "function", "memory", "export", "code", "data", "custom"
        ]
    );
    let custom = *tree.node(program).children.last().unwrap();
    assert_eq!(
        attribute(&tree, custom, "custom"),
        Some(&AttributeValue::Text("name".into()))
    );

    // Functions are numbered after the imported one, and named by the name section.
    let labels: Vec<(String, Option<AttributeValue>)> = of_kind(&tree, MachineNode::Label)
        .into_iter()
        .map(|id| (name(&tree, id), attribute(&tree, id, "index").cloned()))
        .collect();
    assert_eq!(
        labels,
        [
            ("add".to_string(), Some(AttributeValue::Integer(1))),
            ("func2".to_string(), Some(AttributeValue::Integer(2))),
        ]
    );

    let text = detached(&tree);
    let instructions: Vec<String> = of_kind(&tree, MachineNode::Instruction)
        .into_iter()
        .map(|id| render(&tree, id, &text))
        .collect();
    assert_eq!(
        instructions,
        [
            "Mne:local.get (Add:$a)",
            "Mne:local.get (Add:$b)",
            "Mne:i32.add",
            "Mne:block (Mod:(result i32))",
            "Mne:i32.const (Imm:4)",
            "Mne:i32.load (Mod:offset Imm:8) (Mod:align Imm:2)",
            "Mne:br_if (Imm:0)",
            "Mne:drop",
            "Mne:i32.const (Imm:-1)",
            "Mne:end",
            "Mne:drop",
            "Mne:f32.const (Imm:0x1.8p+0)",
            "Mne:drop",
            "Mne:v128.const (Mod:i32x4) (Imm:0x00000001) (Imm:0x00000002) (Imm:0x00000003) \
             (Imm:0x00000004)",
            "Mne:drop",
            "Mne:i32.const (Imm:7)",
            "Mne:call (Add:$log)",
            "Mne:br_table (Imm:0) (Imm:0) (Imm:0)",
            "Mne:end",
            "Mne:i64.const (Imm:-1)",
            "Mne:end",
        ]
    );
}

#[test]
fn each_instruction_spans_its_operator_and_the_body_is_covered() {
    let bytes = wat::parse_str(MODULE).unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    let code = tree
        .node(tree.body().unwrap())
        .children
        .iter()
        .copied()
        .find(|&id| name(&tree, id) == "code")
        .unwrap();
    let mut previous_end = None;
    for &id in &tree.node(code).children {
        let node = tree.node(id);
        match kind(&tree, id) {
            Some(MachineNode::Label) => {
                assert!(node.span.is_empty());
                previous_end = None;
            }
            Some(MachineNode::Directive) => {
                assert_eq!(name(&tree, id), "local");
                assert_eq!(
                    attribute(&tree, id, "text"),
                    Some(&AttributeValue::Text("(local $t i64)".into()))
                );
                previous_end = Some(node.span.end);
            }
            Some(MachineNode::Instruction) => {
                assert_eq!(
                    attribute(&tree, id, "address"),
                    Some(&AttributeValue::Integer(node.span.start as i64)),
                    "the address is the offset in the module"
                );
                assert!(node.span.end > node.span.start);
                if let Some(end) = previous_end {
                    assert_eq!(node.span.start, end, "operators are contiguous");
                }
                previous_end = Some(node.span.end);
            }
            other => panic!("{other:?} in the code section"),
        }
    }
    // `i32.load offset=8 align=2` is the opcode, the alignment's logarithm and the
    // offset.
    let load = of_kind(&tree, MachineNode::Instruction)[5];
    let span = tree.node(load).span;
    assert_eq!(
        &bytes[span.start as usize..span.end as usize],
        &[0x28, 0x01, 0x08]
    );
}

#[test]
fn the_binary_and_the_text_of_a_body_read_alike() {
    let body = "\
local.get 0
local.get 1
i32.add
block (result i32) ;; label = @1
  i32.const 4
  i32.load offset=8 align=2
  br_if 0 (;@1;)
  drop
  i32.const -1
end
br_table 0 0 0
";
    let module = format!("(module (memory 1) (func (param i32 i32) (result i32)\n{body}))");
    let bytes = wat::parse_str(&module).unwrap();
    let binary = WasmReader::new().read(&bytes).unwrap();
    let text = AssemblyReader::new(InstructionSet::WASM32, AssemblySyntax::Wat)
        .read(body)
        .unwrap();
    let from_binary: Vec<String> = of_kind(&binary, MachineNode::Instruction)
        .into_iter()
        .map(|id| render(&binary, id, &detached(&binary)))
        .collect();
    let spanned = |id: NodeId| {
        let span = text.node(id).span;
        body[span.start as usize..span.end as usize].to_string()
    };
    let mut from_text: Vec<String> = of_kind(&text, MachineNode::Instruction)
        .into_iter()
        .map(|id| render(&text, id, &spanned))
        .collect();
    // The text leaves the body's closing `end` to the function's parenthesis.
    from_text.push("Mne:end".to_string());
    assert_eq!(from_binary, from_text);
}

#[test]
fn a_data_segment_is_data_at_its_memory_address() {
    let bytes = wat::parse_str(MODULE).unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(data.len(), 1);
    let span = tree.node(data[0]).span;
    assert_eq!(&bytes[span.start as usize..span.end as usize], b"hello");
    assert_eq!(
        attribute(&tree, data[0], "address"),
        Some(&AttributeValue::Integer(16))
    );
    assert_eq!(
        attribute(&tree, data[0], "memory"),
        Some(&AttributeValue::Integer(0))
    );
    // With two memories, segments at one offset are told apart by their memory.
    let bytes = wat::parse_str(
        r#"(module (memory 1) (memory 1) (data (i32.const 0) "a") (data (memory 1) (i32.const 0) "b"))"#,
    )
    .unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    let places: Vec<_> = of_kind(&tree, MachineNode::Data)
        .into_iter()
        .map(|id| {
            (
                attribute(&tree, id, "memory").cloned(),
                attribute(&tree, id, "address").cloned(),
            )
        })
        .collect();
    assert_eq!(
        places,
        [0, 1].map(|memory| (
            Some(AttributeValue::Integer(memory)),
            Some(AttributeValue::Integer(0))
        ))
    );
    // A passive segment is placed by `memory.init`, so it has no memory or address.
    let bytes = wat::parse_str(r#"(module (memory 1) (data "x"))"#).unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    let data = of_kind(&tree, MachineNode::Data);
    assert_eq!(attribute(&tree, data[0], "address"), None);
    assert_eq!(attribute(&tree, data[0], "memory"), None);
}

#[test]
fn a_64_bit_memory_makes_the_module_wasm64() {
    let bytes = wat::parse_str("(module (memory i64 1))").unwrap();
    let tree = WasmReader::new().read(&bytes).unwrap();
    assert_eq!(
        attribute(&tree, tree.body().unwrap(), "isa"),
        Some(&AttributeValue::Text("wasm64".into()))
    );
}

#[test]
fn a_module_read_inside_a_container_is_shifted_but_keeps_its_offsets() {
    use uast_core::{NodeType, Span, TreeBuilder};
    let bytes = wat::parse_str("(module (func nop))").unwrap();
    let mut builder = TreeBuilder::new();
    let program = WasmReader::new()
        .program_into(&mut builder, &bytes, 100)
        .unwrap();
    let whole = Span {
        start: 0,
        end: 100 + bytes.len() as u64,
    };
    let root = builder
        .push(NodeType::ROOT, whole, Vec::new(), &[program])
        .unwrap();
    let tree = builder.finish(root).unwrap();
    let nop = of_kind(&tree, MachineNode::Instruction)[0];
    let Some(AttributeValue::Integer(address)) = attribute(&tree, nop, "address") else {
        panic!("an address")
    };
    assert_eq!(tree.node(nop).span.start, 100 + *address as u64);
}

#[test]
fn what_is_not_a_module_is_an_error() {
    for bytes in [&b"\0asm\x01\0\0\0\x0a\x05"[..], b"not wasm"] {
        assert!(matches!(
            WasmReader::new().read(bytes),
            Err(MachineCodeError::Decoder(_))
        ));
    }
    let component = wat::parse_str("(component)").unwrap();
    assert!(matches!(
        WasmReader::new().read(&component),
        Err(MachineCodeError::Decoder(_))
    ));
}
