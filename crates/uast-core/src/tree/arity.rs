use super::{Node, NodeType};
use crate::math::{LimitPosition, MathNode, ScriptPosition};

/// How many children a node type's production rule admits (spec 0001 §5.2).
///
/// Counts structural children only: `Token` children are trivia or syntax
/// and any interior node may interleave them (§5.4), so they never count
/// against an arity. A rule that also constrains child *types* cannot be
/// expressed here; [`Tree::check`](super::Tree::check) still enforces those.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arity {
    least: u32,
    most: Option<u32>,
}

impl Arity {
    /// Between `least` and `most` children; `None` leaves the upper bound
    /// open.
    pub const fn new(least: u32, most: Option<u32>) -> Self {
        Self { least, most }
    }

    /// Exactly `count` children.
    pub const fn exactly(count: u32) -> Self {
        Self {
            least: count,
            most: Some(count),
        }
    }

    /// Between `least` and `most` inclusive.
    pub const fn between(least: u32, most: u32) -> Self {
        Self {
            least,
            most: Some(most),
        }
    }

    /// At least `least` children.
    pub const fn at_least(least: u32) -> Self {
        Self { least, most: None }
    }

    /// The rule for `node`'s type and attributes, or `None` when the type
    /// has no arity rule (or its rule depends on an attribute it lacks).
    pub fn of(node: &Node) -> Option<Self> {
        if let Some(kind) = MathNode::from_type(node.node_type) {
            return Self::of_math(kind, node);
        }
        Self::of_core(node.node_type)
    }

    /// The core vocabulary's fixed-arity families (§5.2).
    fn of_core(node_type: NodeType) -> Option<Self> {
        if node_type == NodeType::ROOT {
            return Some(Self::exactly(1));
        }
        if node_type == NodeType::MEMBER {
            // A key and its value.
            return Some(Self::exactly(2));
        }
        if node_type == NodeType::LIST_ITEM
            || node_type == NodeType::DECORATOR
            || node_type == NodeType::ARGUMENT
        {
            return Some(Self::exactly(1));
        }
        if node_type == NodeType::RETURN {
            return Some(Self::between(0, 1));
        }
        if node_type == NodeType::IF {
            // Condition, block, and an optional `else`.
            return Some(Self::between(2, 3));
        }
        if node_type == NodeType::FUNCTION_DEF || node_type == NodeType::CLASS_DEF {
            // The last child is a `Block`; the types before it are unconstrained.
            return Some(Self::at_least(1));
        }
        // `Object` and `List` constrain their children's types but not how
        // many there are, so they have no arity rule.
        None
    }

    /// The math dialect's rules: a symbol's spelling is its span rather than
    /// tokens below it, and a structure gets the children its kind requires.
    ///
    /// `None` means the kind's `position` attribute is absent, so the count
    /// is not known yet. A `position` that is present but names another
    /// family's position (a limit's on a script, or the reverse) is a
    /// malformed node: it also yields `None` here, and `check` rejects it
    /// because no count it could carry satisfies the rule.
    fn of_math(kind: MathNode, node: &Node) -> Option<Self> {
        let (least, most) = kind.arity();
        match kind {
            MathNode::Script | MathNode::UnderOver => {
                let position = node
                    .attribute("position")
                    .and_then(crate::AttributeValue::as_text)?;
                let operands = if kind == MathNode::Script {
                    let script = ScriptPosition::from_name(position)?;
                    match script {
                        ScriptPosition::Sub | ScriptPosition::Sup => 1,
                        ScriptPosition::SubSup | ScriptPosition::SupSub => 2,
                    }
                } else {
                    let limit = LimitPosition::from_name(position)?;
                    match limit {
                        LimitPosition::Under | LimitPosition::Over => 1,
                        LimitPosition::UnderOver | LimitPosition::OverUnder => 2,
                    }
                };
                Some(Arity::exactly(operands + 1))
            }
            _ => Some(Self::new(least, most)),
        }
    }

    /// The fewest children the rule admits.
    pub const fn least(&self) -> u32 {
        self.least
    }

    /// The most children the rule admits, when it has a bound.
    pub const fn most(&self) -> Option<u32> {
        self.most
    }

    /// Whether `count` children satisfy the rule.
    pub fn admits(&self, count: u32) -> bool {
        count >= self.least && self.most.is_none_or(|most| count <= most)
    }

    /// Whether another child may still be added at `count` children.
    pub fn admits_more(&self, count: u32) -> bool {
        self.most.is_none_or(|most| count < most)
    }

    /// Whether the node may close at `count` children.
    pub fn may_close(&self, count: u32) -> bool {
        self.admits(count)
    }

    /// The rule in words, for a diagnostic that has to say what was wanted.
    pub fn describe(&self) -> String {
        match self.most {
            Some(0) => "a leaf".to_string(),
            Some(most) if most == self.least => format!("exactly {most} children"),
            Some(most) => format!("{} to {most} children", self.least),
            None => format!("at least {} children", self.least),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{AttributeValue, Span};

    fn node(node_type: NodeType, attributes: Vec<(String, AttributeValue)>) -> Node {
        Node::leaf(node_type, Span::EMPTY, attributes)
    }

    #[test]
    fn core_families_carry_their_counts() {
        let rule = |node_type| Arity::of(&node(node_type, Vec::new()));
        assert_eq!(rule(NodeType::ROOT), Some(Arity::exactly(1)));
        assert_eq!(rule(NodeType::IF), Some(Arity::between(2, 3)));
        assert_eq!(rule(NodeType::RETURN), Some(Arity::between(0, 1)));
        assert_eq!(rule(NodeType::FUNCTION_DEF), Some(Arity::at_least(1)));
        // Constrained by child type, not by count.
        assert_eq!(rule(NodeType::OBJECT), None);
        assert_eq!(rule(NodeType::LIST), None);
        assert_eq!(rule(NodeType::BLOCK), None);
    }

    #[test]
    fn a_script_needs_its_position_before_it_has_a_count() {
        let script = |position: Option<&str>| {
            let attributes = position.map_or_else(Vec::new, |p| {
                vec![("position".into(), AttributeValue::Text(p.into()))]
            });
            Arity::of(&node(MathNode::Script.node_type(), attributes))
        };
        assert_eq!(script(Some("sub")), Some(Arity::exactly(2)));
        assert_eq!(script(Some("subsup")), Some(Arity::exactly(3)));
        assert_eq!(
            script(Some("under")),
            None,
            "a script position, not a limit"
        );
        assert_eq!(script(None), None, "no position attribute means no count");
    }

    #[test]
    fn a_bounded_rule_opens_and_closes_at_its_ends() {
        let rule = Arity::between(2, 3);
        assert!(!rule.admits_more(3));
        assert!(!rule.may_close(1));
        assert!(rule.may_close(2));
        assert!(rule.admits_more(2));
        assert!(!rule.may_close(4));
        let open = Arity::at_least(1);
        assert!(open.admits_more(u32::MAX - 1));
        assert!(open.may_close(7));
    }
}
