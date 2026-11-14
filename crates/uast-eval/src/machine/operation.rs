use std::fmt;

/// An operation the machine lowering calls, as `$machine.` and its
/// [name](Operation::name): what a program with machine types does with
/// memory and with `Fixed` integers, which the evaluator's own values do
/// not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Operation {
    /// A new block of zero bytes: its size and alignment.
    Alloc,
    /// Ends the block an address starts.
    Free,
    /// A scalar read from memory, little-endian.
    Load,
    /// A scalar read from memory, big-endian.
    LoadBig,
    /// A scalar written to memory, little-endian; gives the value.
    Store,
    /// A scalar written to memory, big-endian; gives the value.
    StoreBig,
    /// A new block holding one scalar.
    Cell,
    /// A new block holding a copy of another's bytes.
    Clone,
    /// A new block, zero but for the parts given.
    Build,
    /// Bytes copied from one address to another.
    Copy,
    /// Bytes set to zero.
    Zero,
    /// An integer or float kept to a width, as a `Fixed` source converts.
    Wrap,
    /// A mathematical integer converted to a width it must fit.
    Narrow,
    /// `Fixed` addition, wrapping.
    Add,
    /// `Fixed` subtraction, wrapping.
    Subtract,
    /// `Fixed` multiplication, wrapping.
    Multiply,
    /// `Fixed` negation, wrapping.
    Negate,
    /// A `Fixed` shift left.
    ShiftLeft,
    /// A `Fixed` shift right: arithmetic when signed, logical when not.
    ShiftRight,
    /// `Fixed` division, truncating toward zero.
    Divide,
    /// `Fixed` remainder, with the dividend's sign.
    Remainder,
    /// A `Fixed` comparison: the operands' order, as -1, 0 or 1.
    Compare,
    /// An index checked against an array's length.
    Index,
    /// Opens a frame for the blocks a function or a loop's iteration
    /// makes; gives the depth below it.
    Enter,
    /// The depth of the open frames.
    Depth,
    /// Ends the frames from a depth up, freeing their blocks but one kept,
    /// which moves to the frame below.
    Leave,
    /// Moves a block to the outermost frame, which never ends: a value
    /// stored where the frames do not reach.
    Persist,
    /// Raises an unsupported-construct error naming the construct.
    Unsupported,
}

impl Operation {
    const ALL: [Self; 28] = [
        Self::Alloc,
        Self::Free,
        Self::Load,
        Self::LoadBig,
        Self::Store,
        Self::StoreBig,
        Self::Cell,
        Self::Clone,
        Self::Build,
        Self::Copy,
        Self::Zero,
        Self::Wrap,
        Self::Narrow,
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Negate,
        Self::ShiftLeft,
        Self::ShiftRight,
        Self::Divide,
        Self::Remainder,
        Self::Compare,
        Self::Index,
        Self::Enter,
        Self::Depth,
        Self::Leave,
        Self::Persist,
        Self::Unsupported,
    ];

    /// Its name after `$machine.`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Alloc => "alloc",
            Self::Free => "free",
            Self::Load => "load",
            Self::LoadBig => "load_big",
            Self::Store => "store",
            Self::StoreBig => "store_big",
            Self::Cell => "cell",
            Self::Clone => "clone",
            Self::Build => "build",
            Self::Copy => "copy",
            Self::Zero => "zero",
            Self::Wrap => "wrap",
            Self::Narrow => "narrow",
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::Negate => "negate",
            Self::ShiftLeft => "shift_left",
            Self::ShiftRight => "shift_right",
            Self::Divide => "divide",
            Self::Remainder => "remainder",
            Self::Compare => "compare",
            Self::Index => "index",
            Self::Enter => "enter",
            Self::Depth => "depth",
            Self::Leave => "leave",
            Self::Persist => "persist",
            Self::Unsupported => "unsupported",
        }
    }

    /// The operation a name after `$machine.` names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.name() == name)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", super::PREFIX, self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for o in Operation::ALL {
            assert_eq!(Operation::from_name(o.name()), Some(o));
        }
        assert_eq!(Operation::from_name("nothing"), None);
    }
}
