//! What a lexeme of a linear notation is.

use uast_core::{LimitPosition, MathNode, MathVariant, OperatorClass, TableKind};

/// What a lexeme of a linear notation is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LexemeKind {
    /// White space.
    Space,
    /// Explicit space, `width` eighteenths of an em wide (`quad`).
    Spacing { width: i64 },
    /// An identifier, numeral or text: a leaf as it stands.
    Leaf {
        kind: MathNode,
        value: String,
        variant: Option<MathVariant>,
    },
    /// A function name; `limits` when scripts on it go under and over (`lim`).
    Function { name: String, limits: bool },
    /// An operator, relation, separator or ordinary symbol.
    Operator { value: String, class: OperatorClass },
    /// An opening bracket. An invisible one (`(:` in AsciiMath, `〖`) only groups.
    Open { value: String, visible: bool },
    /// A closing bracket.
    Close { value: String, visible: bool },
    /// A bracket that opens or closes by position (`|`, `‖`).
    Fence { value: String },
    /// The fraction operator `/`.
    Over,
    /// `^`.
    Sup,
    /// `_`.
    Sub,
    /// A superscript character (`²`), with the character it raises.
    Superscript { value: String },
    /// A subscript character (`₀`), with the character it lowers.
    Subscript { value: String },
    /// A prime (`'`, `′`, `″`), as the prime character.
    Prime { value: String },
    /// A root of its one operand: `√`, or `∛` and `∜` with their index.
    Root { index: Option<String> },
    /// A root taking its index and then its radicand (`root(3)(x)`).
    IndexedRoot,
    /// A fraction taking a numerator and then a denominator (`frac(a)(b)`).
    Fraction,
    /// A style applied to its one operand (`bb`, `bbb`).
    Style { variant: MathVariant },
    /// An accent over or under its one operand; `limits` when it then takes a
    /// label as a limit (`ubrace`).
    Accent {
        value: String,
        position: LimitPosition,
        limits: bool,
    },
    /// A script stacked over or under a base, taking the script first
    /// (`overset(a)(b)`).
    Stack { position: LimitPosition },
    /// A function that fences its bracketed operand (`abs(x)` is `|x|`).
    FenceFunction { open: String, close: String },
    /// A matrix or equation array whose bracketed operand holds rows (`■(…)`).
    Table { kind: TableKind },
    /// The row separator inside a table (`@`).
    RowSeparator,
    /// The cell separator inside a table (`&`).
    CellSeparator,
    /// Input the notation does not define.
    Unknown,
}
