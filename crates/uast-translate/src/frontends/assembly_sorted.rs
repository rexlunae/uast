use crate::c_units::Units;
use anyhow::{Context, Result};
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, MachineNode, Tree};

/// What became of the assembly sources of a build.
#[derive(Default)]
pub(crate) struct Sorted {
    /// The paths of those that hold nothing for the build's processor: they
    /// are for another platform, whose build compiles them.
    pub(crate) other_platforms: Vec<String>,
    /// Those that hold code or data, by the instruction set they are for
    /// (`None` for one the build names no compiler for, or one this tool
    /// does not know), with their paths.
    pub(crate) code: Vec<(Option<&'static str>, String)>,
}

/// Sorts the assembly sources `paths` of the build `units` compiles.
pub(crate) fn sort(units: &mut Units, paths: &[&str]) -> Result<Sorted> {
    let mut sorted = Sorted::default();
    for &path in paths {
        let preprocessed = units.preprocess(path)?;
        let isa = units.instruction_set(path)?;
        let empty = match isa {
            Some(isa) => !holds_anything(isa, &preprocessed.text)
                .with_context(|| format!("read {path} as {isa} assembly"))?,
            None => preprocessed.text.trim().is_empty(),
        };
        if empty {
            sorted.other_platforms.push(path.to_string());
        } else {
            sorted.code.push((isa, path.to_string()));
        }
    }
    Ok(sorted)
}

/// Whether the GNU-syntax assembly `text` for `isa` may put anything in the
/// program.
fn holds_anything(isa: &str, text: &str) -> Result<bool> {
    let reader = AssemblyReader::new(
        isa.parse().map_err(|e| anyhow::anyhow!("{e}"))?,
        AssemblySyntax::Gnu,
    );
    let tree = reader.read(text).map_err(|e| anyhow::anyhow!("{e}"))?;
    let root = tree.root();
    Ok(tree.pre_order_ids().into_iter().any(|id| {
        match MachineNode::from_type(tree.node(id).node_type) {
            _ if id == root => false,
            Some(MachineNode::Directive) => !harmless(&tree, id),
            Some(
                MachineNode::Program
                | MachineNode::Section
                | MachineNode::Comment
                | MachineNode::Prefix
                | MachineNode::Mnemonic
                | MachineNode::Modifier
                | MachineNode::Predicate
                | MachineNode::Operand
                | MachineNode::Register
                | MachineNode::Immediate
                | MachineNode::Memory
                | MachineNode::Address,
            ) => false,
            Some(MachineNode::Instruction | MachineNode::Label | MachineNode::Data) | None => true,
        }
    }))
}

/// Directives that put no code, data or symbol in the program by themselves.
const HARMLESS: &[&str] = &[
    ".section",
    ".pushsection",
    ".popsection",
    ".previous",
    ".text",
    ".data",
    ".bss",
    ".globl",
    ".global",
    ".hidden",
    ".protected",
    ".internal",
    ".weak",
    ".type",
    ".size",
    ".align",
    ".p2align",
    ".balign",
    ".file",
    ".ident",
    ".att_syntax",
    ".intel_syntax",
];

/// Whether the directive `id` is one of [`HARMLESS`].
fn harmless(tree: &Tree, id: uast_core::NodeId) -> bool {
    let Some(AttributeValue::Text(name)) = tree.node(id).attribute("name") else {
        return false;
    };
    HARMLESS.contains(&name.to_ascii_lowercase().as_str())
}
