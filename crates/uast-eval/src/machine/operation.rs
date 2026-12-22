use std::fmt;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind};

/// The prefix of the names the machine lowering calls its operations by,
/// which only [`Operation::call`] writes and [`Operation::of_call`] reads.
const PREFIX: &str = "$machine.";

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
    /// A `Fixed` integer as a float, read as its width and signedness
    /// say: an unsigned 128-bit one above the signed range is positive.
    ToFloat,
    /// A `Fixed` integer as a binary32 float, rounded once.
    ToFloat32,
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
    /// `Fixed` binary arithmetic with an explicit overflow mode.
    CheckedBinary,
    /// `Fixed` unary arithmetic with an explicit overflow mode.
    CheckedUnary,
    /// Raises a typed exception preserving its semantic [`uast_semantic::ValueType`].
    TypedRaise,
    /// An index checked against an array's length.
    Index,
    /// The address of the element of a run at an index, checked to lie
    /// in the block the run starts in.
    Element,
    /// A new block of a count of elements, each one value.
    Repeat,
    /// How many elements of a size, from an address, come before the
    /// first that is zero, within the block the address lies in and
    /// within a count of elements when one is given.
    Measure,
    /// How many elements of a size the block that starts at an address
    /// holds.
    Count,
    /// How many elements of a size the block an address starts holds, or
    /// 0 for the null address (`__uast_run_count`).
    RunCount,
    /// A new block holding a copy of the bytes of the block that starts
    /// at an address.
    Duplicate,
    /// Moves a run to a new block of a count of elements, held as the old
    /// one was, which ends: the elements both have are kept, and each new
    /// one is one value.
    Resize,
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
    /// Moves a block to the innermost frame, which then ends it: an owner
    /// passed to the function that now holds it.
    Adopt,
    /// Moves a block a deeper frame holds to the frame below the depth
    /// given (an owner's binding's frame, by the depth taken when it was
    /// bound); gives the address.
    Settle,
    /// Has the block an address lies in hold the blocks the owners at
    /// some offsets from it reach; gives the address.
    Hold,
    /// Writes an owner where one is: what the one before it reached ends,
    /// and the block written to holds what the new one reaches.
    Replace,
    /// Moves a value with owners at some offsets to where one is, as
    /// [`Replace`](Self::Replace) does for each.
    Give,
    /// Moves an owner out of where it is, which holds nothing after: its
    /// block is the innermost frame's.
    Take,
    /// An address with a number above it, or null where the address is
    /// null: what a reference that may reach nothing lends as one to an
    /// interface, which holds which implementation it is lent as above
    /// the address.
    Mark,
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
    /// C's `strncmp`: the order of up to `n` bytes of two strings.
    Strncmp,
    /// C's `strchr`: the first occurrence of a byte in a zero-terminated string.
    Strchr,
    /// C's `strrchr`: the last occurrence of a byte in a zero-terminated string.
    Strrchr,
    /// C's `memchr`: the first occurrence of a byte within `n` bytes.
    Memchr,
    /// C's `strstr`: the first occurrence of a substring.
    Strstr,
    /// C's `strpbrk`: the first byte in `s` that appears in `accept`.
    Strpbrk,
    /// C's `strcpy`: copies a zero-terminated string.
    Strcpy,
    /// C's `strncpy`: copies up to `n` bytes, zero-padding the remainder.
    Strncpy,
    /// C's `strcat`: appends a zero-terminated string.
    Strcat,
    /// C's `strncat`: appends up to `n` bytes and a terminating zero.
    Strncat,
    /// C's `strspn`: length of the initial prefix of bytes in `accept`.
    Strspn,
    /// C's `strcspn`: length of the initial prefix of bytes not in `reject`.
    Strcspn,
    /// C's `abort`: the program ends abnormally.
    Abort,
    /// C's `exit`: the program ends with a status.
    Exit,
    /// glibc's `__errno_location`: where `errno` is.
    Errno,
    /// POSIX `open`: a file descriptor for a path, or -1.
    Open,
    /// POSIX `read`: bytes from a descriptor into memory.
    Read,
    /// POSIX `write`: bytes from memory to a descriptor.
    Write,
    /// POSIX `close`.
    Close,
    /// C's `printf`: formatted text to standard output.
    Printf,
    /// C's `snprintf`: formatted text into a buffer of a size.
    Snprintf,
    /// C's `puts`: a string and a newline to standard output.
    Puts,
    /// How many arguments the program was run with, its name first: a C
    /// `main`'s `argc`.
    ArgumentCount,
    /// The program's arguments as an array of strings, ended by null: a C
    /// `main`'s `argv`.
    ArgumentVector,
}

impl Operation {
    const ALL: [Self; 79] = [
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
        Self::ToFloat,
        Self::ToFloat32,
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Negate,
        Self::ShiftLeft,
        Self::ShiftRight,
        Self::Divide,
        Self::Remainder,
        Self::Compare,
        Self::CheckedBinary,
        Self::CheckedUnary,
        Self::TypedRaise,
        Self::Index,
        Self::Element,
        Self::Repeat,
        Self::Measure,
        Self::Count,
        Self::RunCount,
        Self::Duplicate,
        Self::Resize,
        Self::Enter,
        Self::Depth,
        Self::Leave,
        Self::Persist,
        Self::Adopt,
        Self::Settle,
        Self::Hold,
        Self::Replace,
        Self::Give,
        Self::Take,
        Self::Mark,
        Self::Unsupported,
        Self::Malloc,
        Self::Calloc,
        Self::Realloc,
        Self::Release,
        Self::Memset,
        Self::Memcmp,
        Self::Strlen,
        Self::Strcmp,
        Self::Strncmp,
        Self::Strchr,
        Self::Strrchr,
        Self::Memchr,
        Self::Strstr,
        Self::Strpbrk,
        Self::Strcpy,
        Self::Strncpy,
        Self::Strcat,
        Self::Strncat,
        Self::Strspn,
        Self::Strcspn,
        Self::Abort,
        Self::Exit,
        Self::Errno,
        Self::Open,
        Self::Read,
        Self::Write,
        Self::Close,
        Self::Printf,
        Self::Snprintf,
        Self::Puts,
        Self::ArgumentCount,
        Self::ArgumentVector,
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
            Self::ToFloat => "to_float",
            Self::ToFloat32 => "to_float32",
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::Negate => "negate",
            Self::ShiftLeft => "shift_left",
            Self::ShiftRight => "shift_right",
            Self::Divide => "divide",
            Self::Remainder => "remainder",
            Self::Compare => "compare",
            Self::CheckedBinary => "checked_binary",
            Self::CheckedUnary => "checked_unary",
            Self::TypedRaise => "typed_raise",
            Self::Index => "index",
            Self::Element => "element",
            Self::Repeat => "repeat",
            Self::Measure => "measure",
            Self::Count => "count",
            Self::RunCount => "run_count",
            Self::Duplicate => "duplicate",
            Self::Resize => "resize",
            Self::Enter => "enter",
            Self::Depth => "depth",
            Self::Leave => "leave",
            Self::Persist => "persist",
            Self::Adopt => "adopt",
            Self::Settle => "settle",
            Self::Hold => "hold",
            Self::Replace => "replace",
            Self::Give => "give",
            Self::Take => "take",
            Self::Mark => "mark",
            Self::Unsupported => "unsupported",
            Self::Malloc => "malloc",
            Self::Calloc => "calloc",
            Self::Realloc => "realloc",
            Self::Release => "release",
            Self::Memset => "memset",
            Self::Memcmp => "memcmp",
            Self::Strlen => "strlen",
            Self::Strcmp => "strcmp",
            Self::Strncmp => "strncmp",
            Self::Strchr => "strchr",
            Self::Strrchr => "strrchr",
            Self::Memchr => "memchr",
            Self::Strstr => "strstr",
            Self::Strpbrk => "strpbrk",
            Self::Strcpy => "strcpy",
            Self::Strncpy => "strncpy",
            Self::Strcat => "strcat",
            Self::Strncat => "strncat",
            Self::Strspn => "strspn",
            Self::Strcspn => "strcspn",
            Self::Abort => "abort",
            Self::Exit => "exit",
            Self::Errno => "errno",
            Self::Open => "open",
            Self::Read => "read",
            Self::Write => "write",
            Self::Close => "close",
            Self::Printf => "printf",
            Self::Snprintf => "snprintf",
            Self::Puts => "puts",
            Self::ArgumentCount => "argument_count",
            Self::ArgumentVector => "argument_vector",
        }
    }

    /// The operation a call of the C library function `name`, declared
    /// and not defined by the program, runs: the host's hooks at libc.
    pub(crate) fn of_libc(name: &str) -> Option<Self> {
        Some(match name {
            "malloc" => Self::Malloc,
            "calloc" => Self::Calloc,
            "realloc" => Self::Realloc,
            "free" | "__uast_run_release" => Self::Release,
            "__uast_run_resize" => Self::Realloc,
            "__uast_run_count" => Self::RunCount,
            "memcpy" | "memmove" => Self::Copy,
            "memset" => Self::Memset,
            "memcmp" => Self::Memcmp,
            "strlen" => Self::Strlen,
            "strcmp" => Self::Strcmp,
            "strncmp" => Self::Strncmp,
            "strchr" => Self::Strchr,
            "strrchr" => Self::Strrchr,
            "memchr" => Self::Memchr,
            "strstr" => Self::Strstr,
            "strpbrk" => Self::Strpbrk,
            "strcpy" => Self::Strcpy,
            "strncpy" => Self::Strncpy,
            "strcat" => Self::Strcat,
            "strncat" => Self::Strncat,
            "strspn" => Self::Strspn,
            "strcspn" => Self::Strcspn,
            "abort" => Self::Abort,
            "exit" | "_exit" | "_Exit" => Self::Exit,
            "__errno_location" => Self::Errno,
            "open" | "open64" => Self::Open,
            "read" => Self::Read,
            "write" => Self::Write,
            "close" => Self::Close,
            "printf" => Self::Printf,
            "snprintf" => Self::Snprintf,
            "puts" => Self::Puts,
            _ => return None,
        })
    }

    /// The operation a name after `$machine.` names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.name() == name)
    }

    /// A call of this operation on `arguments`, as the lowering hands it to
    /// the interpreter in the semantic program, whose calls name what they
    /// call.
    pub(crate) fn call(self, arguments: Vec<Expression>, span: Span) -> Expression {
        Expression::new(
            ExpressionKind::Call {
                function: self.to_string(),
                arguments,
            },
            span,
        )
    }

    /// What a call of `function` runs, read where the interpreter meets the
    /// call: `None` when it is not a machine operation's name, and
    /// `Some(None)` when it starts as one but names no operation (a program
    /// the lowering did not write).
    pub(crate) fn of_call(function: &str) -> Option<Option<Self>> {
        function.strip_prefix(PREFIX).map(Self::from_name)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{PREFIX}{}", self.name())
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

    #[test]
    fn calls_are_read_back_as_their_operation() {
        for o in Operation::ALL {
            let call = o.call(vec![], Span::EMPTY);
            let ExpressionKind::Call { function, .. } = &call.kind else {
                panic!("{call:?} is not a call");
            };
            assert_eq!(Operation::of_call(function), Some(Some(o)));
        }
        assert_eq!(Operation::of_call("$machine.nothing"), Some(None));
        assert_eq!(Operation::of_call("load"), None);
    }
}
