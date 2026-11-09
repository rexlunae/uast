use uast_core::{AttributeValue, MachineNode, NodeId, Tree};

/// What one instruction says, independent of how either tool spells it: its mnemonic
/// and its registers in operand order, so swapped operands do not agree.
#[derive(Debug, PartialEq, Eq)]
pub struct Gist {
    pub mnemonic: String,
    pub registers: Vec<String>,
}

impl Gist {
    /// The gist of `instruction` in `tree`, whose unattributed parts are spelled in
    /// `source` when the tree was read from text.
    pub fn of(tree: &Tree, source: Option<&str>, instruction: NodeId) -> Self {
        let mut mnemonic = String::new();
        let mut registers = Vec::new();
        for id in tree.subtree_ids(instruction) {
            match MachineNode::from_type(tree.node(id).node_type) {
                Some(MachineNode::Mnemonic) if mnemonic.is_empty() => {
                    mnemonic = text_of(tree, source, id).to_ascii_lowercase();
                }
                Some(MachineNode::Register) => {
                    // The reader names each register canonically; a range names its
                    // ends. A size or arrangement suffix (m68k `d3.l`) is a spelling of
                    // the operand, not a different register.
                    for (key, value) in &tree.node(id).attributes {
                        if let ("name" | "through", AttributeValue::Text(name)) =
                            (key.as_str(), value)
                        {
                            let base = name.split('.').next().unwrap_or(name);
                            registers.push(base.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        Self {
            mnemonic,
            registers,
        }
    }
}

fn text_of(tree: &Tree, source: Option<&str>, id: NodeId) -> String {
    let node = tree.node(id);
    if let Some((_, AttributeValue::Text(text))) =
        node.attributes.iter().find(|(key, _)| key == "text")
    {
        return text.clone();
    }
    let source = source.expect("a spanned node in a text tree");
    source[node.span.start as usize..node.span.end as usize].to_string()
}
