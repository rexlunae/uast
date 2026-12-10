use super::{MathRule, Node, NodeType};
use crate::math::{LimitPosition, MathNode, ScriptPosition};

/// How many children a node type's production rule admits (spec 0001 §5.2).
///
/// Counts structural children only: `Token` children are trivia or syntax
/// and any interior node may interleave them (§5.4), so they never count
/// against an arity. A rule that also constrains child *types* cannot be
/// expressed here; [`Tree::check`](super::Tree::check) still enforces those.
///
/// A rule may also admit a *stride*: a `Prescript` is a base and whole pairs
/// of scripts, so it takes 3, 5, 7, … children and never an even count.
/// Modelling that here rather than leaving it to `check` is what keeps AG-1
/// true for every rule, not only the contiguous ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arity {
    least: u32,
    most: Option<u32>,
    stride: u32,
}

impl Arity {
    /// Between `least` and `most` children; `None` leaves the upper bound
    /// open.
    pub const fn new(least: u32, most: Option<u32>) -> Self {
        Self {
            least,
            most,
            stride: 1,
        }
    }

    /// Exactly `count` children.
    pub const fn exactly(count: u32) -> Self {
        Self::new(count, Some(count))
    }

    /// Between `least` and `most` inclusive.
    pub const fn between(least: u32, most: u32) -> Self {
        Self::new(least, Some(most))
    }

    /// At least `least` children.
    pub const fn at_least(least: u32) -> Self {
        Self::new(least, None)
    }

    /// At least `least` children, and then every `stride`th count from there:
    /// a `Prescript` is `at_least_every(3, 2)`, three or five or seven.
    pub const fn at_least_every(least: u32, stride: u32) -> Self {
        Self {
            least,
            most: None,
            stride: if stride == 0 { 1 } else { stride },
        }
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
    fn of_math(kind: MathNode, node: &Node) -> Option<Self> {
        match Self::classify_math(kind, node) {
            MathRule::Known(arity) => Some(arity),
            MathRule::Unknown => None,
            // A node whose attributes name a rule it cannot have is not
            // "unknown": it can satisfy no count. `Arity` cannot say that, so
            // `check` rejects it; `production` reports the same node as an
            // error (spec 0001 §6.1).
            MathRule::Invalid => None,
        }
    }

    /// Which of the three cases a math node's rule falls into: a rule, no
    /// rule *yet* (its `position` is absent), or a rule it cannot have (its
    /// `position` names the other family's positions).
    pub(super) fn classify_math(kind: MathNode, node: &Node) -> MathRule {
        let (least, most) = kind.arity();
        match kind {
            MathNode::Script | MathNode::UnderOver => {
                let Some(position) = node
                    .attribute(super::AttributeKey::Position)
                    .and_then(crate::AttributeValue::as_text)
                else {
                    return MathRule::Unknown;
                };
                let operands = if kind == MathNode::Script {
                    match ScriptPosition::from_name(position) {
                        Some(ScriptPosition::Sub | ScriptPosition::Sup) => 1,
                        Some(ScriptPosition::SubSup | ScriptPosition::SupSub) => 2,
                        None => return MathRule::Invalid,
                    }
                } else {
                    match LimitPosition::from_name(position) {
                        Some(LimitPosition::Under | LimitPosition::Over) => 1,
                        Some(LimitPosition::UnderOver | LimitPosition::OverUnder) => 2,
                        None => return MathRule::Invalid,
                    }
                };
                MathRule::Known(Arity::exactly(operands + 1))
            }
            // A prescript is its base and whole pairs of scripts: 3, 5, 7, …
            // `MathNode::arity` says `(3, None)`, which would admit 4.
            MathNode::Prescript => MathRule::Known(Arity::at_least_every(3, 2)),
            _ => MathRule::Known(Self::new(least, most)),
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

    /// The count's offset from the least the rule admits.
    const fn offset(&self, count: u32) -> u32 {
        count.saturating_sub(self.least)
    }

    /// Whether `count` children satisfy the rule.
    pub fn admits(&self, count: u32) -> bool {
        count >= self.least
            && self.most.is_none_or(|most| count <= most)
            && self.offset(count).is_multiple_of(self.stride)
    }

    /// Whether another child may still be added at `count` children.
    ///
    /// A stride decides when a node may *close*, not when it may grow: a
    /// `Prescript` at 3 must accept a fourth child on its way to a legal 5,
    /// so only the upper bound stops growth.
    pub fn admits_more(&self, count: u32) -> bool {
        self.most.is_none_or(|most| count < most)
    }

    /// Whether the node may close at `count` children.
    pub fn may_close(&self, count: u32) -> bool {
        self.admits(count)
    }

    /// The rule in words, for a diagnostic that has to say what was wanted.
    pub fn describe(&self) -> String {
        let base = match self.most {
            Some(0) => "a leaf".to_string(),
            Some(1) if self.least == 1 => "exactly 1 child".to_string(),
            Some(most) if most == self.least => format!("exactly {most} children"),
            Some(most) => format!("{} to {most} children", self.least),
            None => format!("at least {} children", self.least),
        };
        if self.stride == 1 {
            return base;
        }
        format!("{base}, in steps of {} from {}", self.stride, self.least)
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
