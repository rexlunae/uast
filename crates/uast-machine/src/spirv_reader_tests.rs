use rspirv::binary::{Assemble, Disassemble};
use rspirv::dr::{Builder, Module, Operand};
use rspirv::spirv;
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, Tree,
};

use crate::{MachineCodeError, SpirvReader};

/// A fragment shader: an imported extended set, a float and a double constant, a
/// function with a load, a store with a memory-access mask, and an extended
/// instruction.
fn module() -> Module {
    let mut b = Builder::new();
    b.set_version(1, 3);
    b.capability(spirv::Capability::Shader);
    b.capability(spirv::Capability::Float64);
    let glsl = b.ext_inst_import("GLSL.std.450");
    b.memory_model(spirv::AddressingModel::Logical, spirv::MemoryModel::GLSL450);
    let void = b.type_void();
    let float = b.type_float(32, None);
    let double = b.type_float(64, None);
    let half = b.constant_bit32(float, 1.5f32.to_bits());
    let _quarter = b.constant_bit64(double, 0.25f64.to_bits());
    let pointer = b.type_pointer(None, spirv::StorageClass::Function, float);
    let signature = b.type_function(void, vec![]);
    let main = b
        .begin_function(
            void,
            None,
            spirv::FunctionControl::INLINE | spirv::FunctionControl::PURE,
            signature,
        )
        .unwrap();
    b.name(main, "main");
    b.begin_block(None).unwrap();
    let variable = b.variable(pointer, None, spirv::StorageClass::Function, None);
    b.store(
        variable,
        half,
        Some(spirv::MemoryAccess::ALIGNED),
        vec![Operand::LiteralBit32(4)],
    )
    .unwrap();
    let loaded = b.load(float, None, variable, None, vec![]).unwrap();
    b.ext_inst(
        float,
        None,
        glsl,
        31, // Sqrt
        vec![rspirv::dr::Operand::IdRef(loaded)],
    )
    .unwrap();
    b.ret().unwrap();
    b.end_function().unwrap();
    b.entry_point(spirv::ExecutionModel::Fragment, main, "main", vec![]);
    b.module()
}

fn bytes(module: &Module) -> Vec<u8> {
    module
        .assemble()
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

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
            let mark = if attribute(tree, id, "result").is_some() {
                "="
            } else {
                ""
            };
            format!("({}){mark}", parts.join(" "))
        }
        Some(kind) => format!("{}:{}", &kind.name()[..3], text(id)),
        None => format!("?:{}", text(id)),
    }
}

fn rendered(tree: &Tree) -> Vec<String> {
    let text = |id: NodeId| match attribute(tree, id, "text") {
        Some(AttributeValue::Text(text)) => text.clone(),
        _ => String::new(),
    };
    of_kind(tree, MachineNode::Instruction)
        .into_iter()
        .map(|id| render(tree, id, &text))
        .collect()
}

#[test]
fn a_module_reads_into_instructions_with_their_results() {
    let tree = SpirvReader::new().read(&bytes(&module())).unwrap();
    let program = tree.body().unwrap();
    for (key, value) in [
        ("isa", AttributeValue::Text("spirv".into())),
        ("syntax", AttributeValue::Text("spirv".into())),
        ("version", AttributeValue::Text("1.3".into())),
        ("bound", AttributeValue::Integer(14)),
    ] {
        assert_eq!(attribute(&tree, program, key), Some(&value), "{key}");
    }
    assert_eq!(tree.byte_order_of(program).unwrap(), None);
    assert_eq!(
        rendered(&tree),
        [
            "Mne:OpCapability (Mod:Shader)",
            "Mne:OpCapability (Mod:Float64)",
            "(Add:%1)= Mne:OpExtInstImport (Imm:\"GLSL.std.450\")",
            "Mne:OpMemoryModel (Mod:Logical) (Mod:GLSL450)",
            "Mne:OpEntryPoint (Mod:Fragment) (Add:%9) (Imm:\"main\")",
            "Mne:OpName (Add:%9) (Imm:\"main\")",
            "(Add:%2)= Mne:OpTypeVoid",
            "(Add:%3)= Mne:OpTypeFloat (Imm:32)",
            "(Add:%4)= Mne:OpTypeFloat (Imm:64)",
            "(Add:%5)= Mne:OpConstant (Add:%3) (Imm:1.5)",
            "(Add:%6)= Mne:OpConstant (Add:%4) (Imm:0.25)",
            "(Add:%7)= Mne:OpTypePointer (Mod:Function) (Add:%3)",
            "(Add:%8)= Mne:OpTypeFunction (Add:%2)",
            "(Add:%9)= Mne:OpFunction (Add:%2) (Mod:Inline|Pure) (Add:%8)",
            "(Add:%10)= Mne:OpLabel",
            "(Add:%11)= Mne:OpVariable (Add:%7) (Mod:Function)",
            "Mne:OpStore (Add:%11) (Add:%5) (Mod:Aligned) (Imm:4)",
            "(Add:%12)= Mne:OpLoad (Add:%3) (Add:%11)",
            "(Add:%13)= Mne:OpExtInst (Add:%3) (Add:%1) (Mod:Sqrt) (Add:%12)",
            "Mne:OpReturn",
            "Mne:OpFunctionEnd",
        ]
    );
}

#[test]
fn each_instruction_spans_its_words_at_its_offset() {
    let bytes = bytes(&module());
    let tree = SpirvReader::new().read(&bytes).unwrap();
    let mut next = 20;
    for id in of_kind(&tree, MachineNode::Instruction) {
        let span = tree.node(id).span;
        assert_eq!(
            span.start, next,
            "instructions follow the header and each other"
        );
        assert_eq!(
            attribute(&tree, id, "address"),
            Some(&AttributeValue::Integer(span.start as i64))
        );
        let first = u32::from_le_bytes(bytes[span.start as usize..][..4].try_into().unwrap());
        assert_eq!(span.end - span.start, u64::from(first >> 16) * 4);
        next = span.end;
    }
    assert_eq!(next, bytes.len() as u64);
}

#[test]
fn the_binary_and_its_disassembly_read_alike() {
    let module = module();
    let binary = SpirvReader::new().read(&bytes(&module)).unwrap();
    // rspirv's whole-module disassembly names constants and extended instructions
    // with trackers of its own, so it is an independent printing of the same module.
    let source = module.disassemble();
    let text = AssemblyReader::new(InstructionSet::SPIRV, AssemblySyntax::Spirv)
        .read(&source)
        .unwrap();
    let spanned = |id: NodeId| {
        let span = text.node(id).span;
        source[span.start as usize..span.end as usize].to_string()
    };
    let from_text: Vec<String> = of_kind(&text, MachineNode::Instruction)
        .into_iter()
        .map(|id| render(&text, id, &spanned))
        .collect();
    let from_binary = rendered(&binary);
    assert_eq!(from_binary, from_text);
}

#[test]
fn a_big_endian_module_reads_alike_and_says_so() {
    let little = bytes(&module());
    let big: Vec<u8> = little
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|word| [word[3], word[2], word[1], word[0]])
        .collect();
    let from_little = SpirvReader::new().read(&little).unwrap();
    let from_big = SpirvReader::new().read(&big).unwrap();
    assert_eq!(rendered(&from_little), rendered(&from_big));
    assert_eq!(
        from_big.byte_order_of(from_big.body().unwrap()).unwrap(),
        Some(ByteOrder::Big)
    );
}

#[test]
fn what_is_not_a_module_is_an_error() {
    let whole = bytes(&module());
    let mut overrun = whole.clone();
    // The last instruction claims a word more than there is.
    let last = overrun.len() - 4;
    overrun[last + 2] = 2;
    for bytes in [
        &b"not spirv at all, no"[..],
        &whole[..whole.len() - 1],
        &whole[..12],
        &overrun,
    ] {
        assert!(
            matches!(
                SpirvReader::new().read(bytes),
                Err(MachineCodeError::Decoder(_))
            ),
            "{} bytes",
            bytes.len()
        );
    }
}

#[test]
fn an_infinite_or_nan_constant_is_a_float() {
    let mut b = Builder::new();
    let float = b.type_float(32, None);
    let double = b.type_float(64, None);
    for bits in [0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0xffc0_0001] {
        b.constant_bit32(float, bits);
    }
    for bits in [0x7ff0_0000_0000_0000, 0x7ff8_0000_0000_0000] {
        b.constant_bit64(double, bits);
    }
    let tree = SpirvReader::new().read(&bytes(&b.module())).unwrap();
    let constants: Vec<String> = rendered(&tree)
        .into_iter()
        .filter(|line| line.contains("OpConstant"))
        .map(|line| line.rsplit(' ').next().unwrap().to_string())
        .collect();
    assert_eq!(
        constants,
        [
            "(Imm:0x1p+128)",
            "(Imm:-0x1p+128)",
            "(Imm:0x1.8p+128)",
            "(Imm:-0x1.800002p+128)",
            "(Imm:0x1p+1024)",
            "(Imm:0x1.8p+1024)",
        ]
    );
    // None carries an integer value: they are floats, not bit patterns.
    for id in of_kind(&tree, MachineNode::Instruction).into_iter().skip(2) {
        let last = *tree.node(id).children.last().unwrap();
        let immediate = tree.node(last).children[0];
        assert_eq!(attribute(&tree, immediate, "value"), None);
    }
}
