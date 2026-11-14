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
    /// C's `malloc`: a block no frame ends, or null.
    Malloc,
    /// C's `calloc`: a zeroed block of a count of elements, or null.
    Calloc,
    /// C's `realloc`: a block of a new size holding what fits of the old
    /// one, which ends.
    Realloc,
    /// C's `free`: ends a block `malloc` made; null is nothing.
    Release,
    /// C's `memset`: bytes set to one value.
    Memset,
    /// C's `memcmp`: the order of two runs of bytes.
    Memcmp,
    /// C's `strlen`: the bytes before a string's terminating zero.
    Strlen,
    /// C's `strcmp`: the order of two zero-terminated strings.
    Strcmp,
    /// C's `abort`: the program ends abnormally.
    Abort,
}

impl Operation {
    const ALL: [Self; 37] = [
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
        Self::Malloc,
        Self::Calloc,
        Self::Realloc,
        Self::Release,
        Self::Memset,
        Self::Memcmp,
        Self::Strlen,
        Self::Strcmp,
        Self::Abort,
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
            Self::Malloc => "malloc",
            Self::Calloc => "calloc",
            Self::Realloc => "realloc",
            Self::Release => "release",
            Self::Memset => "memset",
            Self::Memcmp => "memcmp",
            Self::Strlen => "strlen",
            Self::Strcmp => "strcmp",
            Self::Abort => "abort",
        }
    }

    /// The operation a call of the C library function `name`, declared
    /// and not defined by the program, runs: the host's hooks at libc.
    pub(crate) fn of_libc(name: &str) -> Option<Self> {
        Some(match name {
            "malloc" => Self::Malloc,
            "calloc" => Self::Calloc,
            "realloc" => Self::Realloc,
            "free" => Self::Release,
            "memcpy" | "memmove" => Self::Copy,
            "memset" => Self::Memset,
            "memcmp" => Self::Memcmp,
            "strlen" => Self::Strlen,
            "strcmp" => Self::Strcmp,
            "abort" => Self::Abort,
            _ => return None,
        })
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
