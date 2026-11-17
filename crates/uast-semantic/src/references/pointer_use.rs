use crate::{TypeId, ValueType};

/// One use a function makes of a pointer, or of a pointer a constant
/// number of bytes on from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PointerUse {
    /// Loads a `value_type` from `offset` bytes on.
    Read { offset: u64, value_type: ValueType },
    /// Stores a value of `value_type`, when that is known, `offset` bytes on.
    Write {
        offset: u64,
        value_type: Option<ValueType>,
    },
    /// Passes the address `offset` bytes on as the argument at `index` of a
    /// call of `callee`, a function the program defines. `checked` when
    /// the call is made only where a comparison has found the pointer not
    /// null.
    Pass {
        callee: String,
        index: usize,
        offset: u64,
        checked: bool,
    },
    /// Loads a `value_type` from `offset` bytes into the element at an
    /// index that is not a constant, each step of which is `scale` bytes.
    ElementRead {
        scale: u64,
        offset: u64,
        value_type: ValueType,
    },
    /// Stores a value of `value_type`, when that is known, there.
    ElementWrite {
        scale: u64,
        offset: u64,
        value_type: Option<ValueType>,
    },
    /// Binds a variable to the address of such an element, `offset` bytes
    /// in, to load from and store to.
    Walked { scale: u64, offset: u64 },
    /// Loads or stores a value wider than a byte with its bytes in the
    /// order a variable does not hold them in.
    Reordered,
    /// Passes it to a function that ends the life of the memory it is the
    /// address of.
    Release,
    /// Returns it from its function.
    Returned,
    /// Stores it, whole, into the field `field` of the record `record`,
    /// which owns what it holds; `through` is the candidate the record
    /// is reached by, when it is reached by one.
    Kept {
        record: TypeId,
        field: String,
        through: Option<usize>,
    },
    /// Passes what a field of what it reaches owns as the argument at
    /// `index` of a call of `callee`.
    Lend { callee: String, index: usize },
    /// Passes it, whole, to a function that reads its elements up to
    /// the first zero and gives how many came before.
    Measure,
    /// Compares it with the null pointer.
    NullTest,
    /// Assigns the variable what a call of a function that resizes gives
    /// for the memory the variable was the address of.
    Resize,
    /// Assigns the variable anything else.
    Assigned,
    /// Anything else.
    Escape,
}
