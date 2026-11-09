//! The node vocabulary of the math dialect: a formula's layout.

use crate::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a formula's layout.
///
/// The kinds follow Presentation MathML, which every common notation already
/// maps onto: `\frac{a}{b}` in LaTeX, `a/b` in UnicodeMath, `frac(a)(b)` in
/// AsciiMath and `<mfrac>` in MathML are four spellings of one `Fraction`. A
/// tree's root names the notation in its `language`; the kinds never do, so a
/// consumer that walks them needs no notation-specific code.
///
/// The syntax that builds a node (`\frac`, `{`, `^`, a tag) is `Token` children
/// of that node, so the layout is lossless. The leaves carry the symbol meant
/// in `value` — `\alpha`, `α` and `&alpha;` are all `α` — and the span says how
/// it was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MathNode {
    /// One formula. Attribute `display` ([`MathDisplay`](crate::MathDisplay)).
    Formula,
    /// A horizontal group (`mrow`): braces in LaTeX, an invisible group elsewhere.
    Row,
    /// A variable, constant or function name (`mi`). Attributes `value`, and
    /// `variant` ([`MathVariant`](crate::MathVariant)) when it is styled.
    Identifier,
    /// A numeral (`mn`). Attribute `value`, in ASCII digits with `.` as the
    /// decimal separator.
    Number,
    /// An operator, fence, separator or relation (`mo`). Attributes `value`,
    /// `class` ([`OperatorClass`](crate::OperatorClass)) and, when the reader
    /// knows it, `form` ([`OperatorForm`](crate::OperatorForm)).
    Operator,
    /// Prose inside a formula (`mtext`): `\text{if }`. Attribute `value`.
    Text,
    /// Explicit space (`mspace`): `\quad`, `\,`. Attribute `width` in eighteenths
    /// of an em (TeX's `mu`); it has no `value`.
    Space,
    /// A numerator over a denominator (`mfrac`): exactly two children.
    /// Attribute `line` is `false` for a fraction drawn without a bar (`\binom`).
    Fraction,
    /// A root (`msqrt`, `mroot`): the radicand and, when one is written, an
    /// index. Children are in source order, and notations disagree on it
    /// (`\sqrt[3]{x}` writes the index first, `<mroot>` last), so an indexed
    /// radical carries attribute `index`: the position of the index among its
    /// structural children.
    Radical,
    /// A base with scripts after it (`msub`, `msup`, `msubsup`). Attribute
    /// `position` ([`ScriptPosition`](crate::ScriptPosition)) says which.
    Script,
    /// A base with limits or accents under and over it (`munder`, `mover`,
    /// `munderover`). Attributes `position` ([`LimitPosition`](crate::LimitPosition))
    /// and `accent` (whether the script is an accent rather than a limit).
    /// The base is the first structural child unless attribute `base` gives its
    /// position: `\hat{x}` writes the accent before the base.
    UnderOver,
    /// A base with scripts both before and after it (`mmultiscripts`): the base,
    /// then pairs of subscript and superscript, the pre-scripts last, as MathML
    /// writes them. Attribute `prescripts`: how many trailing pairs are set
    /// before the base. Only a notation that writes this order produces one; a
    /// notation that writes pre-scripts first (LaTeX's `{}^{14}_{6}C`) is read as
    /// a `Script` on an empty base followed by its base, so no reader reorders
    /// source to build one.
    Prescript,
    /// A matched pair of fences around content: an opening `Operator`, a `Row`,
    /// and a closing `Operator`. An invisible fence (`\left.`) is an `Operator`
    /// whose `value` is empty.
    Fenced,
    /// A table (`mtable`): matrices, `cases`, aligned equations. Attribute
    /// `kind` ([`TableKind`](crate::TableKind)).
    Table,
    /// One row of a table (`mtr`).
    TableRow,
    /// One cell of a table row (`mtd`).
    TableCell,
    /// A style applied to its one child (`mstyle`, `\mathbf{…}`). Attribute
    /// `variant` ([`MathVariant`](crate::MathVariant)).
    Styled,
}

impl MathNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 17] = [
        Self::Formula,
        Self::Row,
        Self::Identifier,
        Self::Number,
        Self::Operator,
        Self::Text,
        Self::Space,
        Self::Fraction,
        Self::Radical,
        Self::Script,
        Self::UnderOver,
        Self::Prescript,
        Self::Fenced,
        Self::Table,
        Self::TableRow,
        Self::TableCell,
        Self::Styled,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Formula => "Formula",
            Self::Row => "Row",
            Self::Identifier => "Identifier",
            Self::Number => "Number",
            Self::Operator => "Operator",
            Self::Text => "Text",
            Self::Space => "Space",
            Self::Fraction => "Fraction",
            Self::Radical => "Radical",
            Self::Script => "Script",
            Self::UnderOver => "UnderOver",
            Self::Prescript => "Prescript",
            Self::Fenced => "Fenced",
            Self::Table => "Table",
            Self::TableRow => "TableRow",
            Self::TableCell => "TableCell",
            Self::Styled => "Styled",
        }
    }

    /// The kind a spec name names, the inverse of [`MathNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        NodeType::dialect(DialectId::MATH, self as u8 + 1)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::MATH {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }

    /// Whether this kind is a leaf: its span is the symbol's spelling, and it
    /// has no children.
    pub const fn is_leaf(self) -> bool {
        matches!(
            self,
            Self::Identifier | Self::Number | Self::Operator | Self::Text | Self::Space
        )
    }

    /// How many structural (non-`Token`) children this kind takes, as an
    /// inclusive range; `None` for no upper bound.
    pub const fn arity(self) -> (u32, Option<u32>) {
        match self {
            Self::Identifier | Self::Number | Self::Operator | Self::Text | Self::Space => {
                (0, Some(0))
            }
            Self::Formula | Self::Row | Self::Table | Self::TableRow | Self::TableCell => (0, None),
            Self::Fraction => (2, Some(2)),
            Self::Radical => (1, Some(2)),
            Self::Script | Self::UnderOver => (2, Some(3)),
            Self::Prescript => (3, None),
            Self::Fenced => (3, Some(3)),
            Self::Styled => (1, Some(1)),
        }
    }

    /// Whether `count` structural children suit this kind beyond its arity: a
    /// `Prescript` is a base and whole pairs of scripts.
    pub const fn accepts_count(self, count: u32) -> bool {
        match self {
            Self::Prescript => count % 2 == 1,
            _ => true,
        }
    }

    /// The kind every structural child must have, where this kind fixes one.
    pub const fn child_kind(self) -> Option<Self> {
        match self {
            Self::Table => Some(Self::TableRow),
            Self::TableRow => Some(Self::TableCell),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MathNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        for kind in MathNode::ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::MATH);
            assert_eq!(MathNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(MathNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(MathNode::Formula.node_type().type_id, 0x01);
        assert_eq!(MathNode::Styled.node_type().type_id, 0x11);
    }

    #[test]
    fn foreign_types_are_refused() {
        assert_eq!(
            MathNode::from_type(NodeType::dialect(DialectId::MATH, 0x7F)),
            None
        );
        assert_eq!(MathNode::from_type(NodeType::ROOT), None);
        assert_eq!(MathNode::from_name("mfrac"), None);
    }

    #[test]
    fn leaves_take_no_children() {
        for kind in MathNode::ALL {
            assert_eq!(kind.is_leaf(), kind.arity() == (0, Some(0)), "{kind:?}");
        }
    }

    use crate::{AttributeValue, NodeId, Span, TreeBuilder, TreeError};

    fn leaf(builder: &mut TreeBuilder, kind: MathNode, start: u64, value: &str) -> NodeId {
        builder
            .push_leaf(
                kind.node_type(),
                Span::new(start, start + value.len() as u64).expect("span"),
                vec![("value".into(), AttributeValue::Text(value.into()))],
            )
            .expect("leaf")
    }

    fn finish(mut builder: TreeBuilder, body: NodeId, len: u64) -> Result<(), TreeError> {
        let root = builder
            .push(
                NodeType::ROOT,
                Span::new(0, len).expect("span"),
                vec![(
                    "language".into(),
                    AttributeValue::Text("code:unicodemath".into()),
                )],
                &[body],
            )
            .expect("root");
        builder.finish(root).map(|_| ())
    }

    #[test]
    fn a_fraction_takes_two_operands() {
        // "a/b": the slash is syntax, so it is a token of the fraction.
        let mut builder = TreeBuilder::new();
        let a = leaf(&mut builder, MathNode::Identifier, 0, "a");
        let slash = builder
            .push_leaf(
                NodeType::TOKEN,
                Span::new(1, 2).expect("span"),
                vec![("kind".into(), AttributeValue::Text("symbol".into()))],
            )
            .expect("slash");
        let b = leaf(&mut builder, MathNode::Identifier, 2, "b");
        let span = Span::new(0, 3).expect("span");
        let fraction = builder
            .push(
                MathNode::Fraction.node_type(),
                span,
                Vec::new(),
                &[a, slash, b],
            )
            .expect("fraction");
        let formula = builder
            .push(MathNode::Formula.node_type(), span, Vec::new(), &[fraction])
            .expect("formula");
        finish(builder, formula, 3).expect("well formed");

        let mut builder = TreeBuilder::new();
        let a = leaf(&mut builder, MathNode::Identifier, 0, "a");
        let span = Span::new(0, 1).expect("span");
        let fraction = builder
            .push(MathNode::Fraction.node_type(), span, Vec::new(), &[a])
            .expect("fraction");
        let error = finish(builder, fraction, 1).expect_err("one operand");
        assert!(matches!(error, TreeError::UnexpectedArity { found: 1, .. }));
    }

    #[test]
    fn a_leaf_has_no_children_and_fences_surround_a_row() {
        let mut builder = TreeBuilder::new();
        let x = leaf(&mut builder, MathNode::Identifier, 0, "x");
        let identifier = builder
            .push(
                MathNode::Identifier.node_type(),
                Span::new(0, 1).expect("span"),
                Vec::new(),
                &[x],
            )
            .expect("identifier");
        assert!(finish(builder, identifier, 1).is_err());

        // "(x)" in the wrong order: the row first.
        let mut builder = TreeBuilder::new();
        let open = leaf(&mut builder, MathNode::Operator, 0, "(");
        let x = leaf(&mut builder, MathNode::Identifier, 1, "x");
        let row = builder
            .push(
                MathNode::Row.node_type(),
                Span::new(1, 2).expect("span"),
                Vec::new(),
                &[x],
            )
            .expect("row");
        let close = leaf(&mut builder, MathNode::Operator, 2, ")");
        let fenced = builder
            .push(
                MathNode::Fenced.node_type(),
                Span::new(0, 3).expect("span"),
                Vec::new(),
                &[open, row, close],
            )
            .expect("fenced");
        finish(builder, fenced, 3).expect("well formed");

        let mut builder = TreeBuilder::new();
        let open = leaf(&mut builder, MathNode::Operator, 0, "(");
        let x = leaf(&mut builder, MathNode::Identifier, 1, "x");
        let close = leaf(&mut builder, MathNode::Operator, 2, ")");
        let fenced = builder
            .push(
                MathNode::Fenced.node_type(),
                Span::new(0, 3).expect("span"),
                Vec::new(),
                &[open, x, close],
            )
            .expect("fenced");
        assert!(finish(builder, fenced, 3).is_err());
    }

    fn scripted(kind: MathNode, position: Option<&str>, operands: usize) -> Result<(), TreeError> {
        let mut builder = TreeBuilder::new();
        let children: Vec<NodeId> = (0..operands)
            .map(|index| leaf(&mut builder, MathNode::Identifier, index as u64, "x"))
            .collect();
        let attributes = position
            .map(|position| vec![("position".into(), AttributeValue::Text(position.into()))])
            .unwrap_or_default();
        let span = Span::new(0, operands as u64).expect("span");
        let node = builder
            .push(kind.node_type(), span, attributes, &children)
            .expect("node");
        finish(builder, node, operands as u64)
    }

    #[test]
    fn scripts_have_the_operands_their_position_names() {
        assert!(scripted(MathNode::Script, Some("sub"), 2).is_ok());
        assert!(scripted(MathNode::Script, Some("subsup"), 3).is_ok());
        assert!(scripted(MathNode::Script, Some("subsup"), 2).is_err());
        assert!(scripted(MathNode::Script, Some("sup"), 3).is_err());
        assert!(scripted(MathNode::Script, Some("under"), 2).is_err());
        assert!(scripted(MathNode::Script, None, 2).is_err());
        assert!(scripted(MathNode::UnderOver, Some("over"), 2).is_ok());
        assert!(scripted(MathNode::UnderOver, Some("overunder"), 3).is_ok());
        assert!(scripted(MathNode::UnderOver, Some("underover"), 2).is_err());
        assert!(scripted(MathNode::UnderOver, Some("sub"), 2).is_err());
    }

    #[test]
    fn a_prescript_is_a_base_and_whole_pairs() {
        assert!(scripted(MathNode::Prescript, None, 3).is_ok());
        assert!(scripted(MathNode::Prescript, None, 5).is_ok());
        assert!(scripted(MathNode::Prescript, None, 4).is_err());
    }

    #[test]
    fn a_table_holds_only_rows() {
        let mut builder = TreeBuilder::new();
        let x = leaf(&mut builder, MathNode::Identifier, 0, "x");
        let table = builder
            .push(
                MathNode::Table.node_type(),
                Span::new(0, 1).expect("span"),
                Vec::new(),
                &[x],
            )
            .expect("table");
        assert!(finish(builder, table, 1).is_err());
    }
}
