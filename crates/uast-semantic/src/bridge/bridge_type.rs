use serde::{Deserialize, Serialize};

/// A type that crosses a bridge: the vocabulary both sides agree on.
///
/// Each kind names what the value is, not how either language spells it:
/// the declaring side's own containers and the foreign side's are
/// different kinds, since a value keeps the layout of the side that made
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BridgeType {
    Boolean,
    /// An integer of `bits` (8 to 64).
    Integer {
        bits: u16,
        signed: bool,
    },
    /// An integer as wide as an address (`usize`, `isize`).
    Size {
        signed: bool,
    },
    /// An IEEE-754 number of `bits` (32 or 64).
    Float {
        bits: u16,
    },
    /// The foreign side's character (`c_char`).
    CChar,
    /// Text of the declaring side: owned (`String`) or borrowed (`&str`).
    Text {
        owned: bool,
    },
    /// The foreign side's string (`CxxString`, C++'s `std::string`).
    ForeignText,
    /// A record, enumeration or opaque type, by its name on the
    /// declaring side; the bridge's item of that name says which.
    Named(String),
    /// A borrowed value (`&T`, `&mut T`, `Pin<&mut T>`).
    Reference {
        to: Box<BridgeType>,
        mutable: bool,
        pinned: bool,
    },
    /// An address (`*const T`, `*mut T`).
    Pointer {
        to: Box<BridgeType>,
        mutable: bool,
    },
    /// A borrowed run of values (`&[T]`, `&mut [T]`).
    Slice {
        of: Box<BridgeType>,
        mutable: bool,
    },
    /// A value the declaring side owns on its heap (`Box<T>`).
    Owned(Box<BridgeType>),
    /// A value the foreign side owns on its heap (`UniquePtr<T>`, C++'s
    /// `std::unique_ptr`).
    ForeignOwned(Box<BridgeType>),
    /// A value the foreign side shares by count (`SharedPtr<T>`).
    Shared(Box<BridgeType>),
    /// A reference to a shared value that does not keep it (`WeakPtr<T>`).
    Weak(Box<BridgeType>),
    /// The declaring side's growable list (`Vec<T>`).
    List(Box<BridgeType>),
    /// The foreign side's growable list (`CxxVector<T>`, `std::vector`).
    ForeignList(Box<BridgeType>),
    /// `length` values side by side (`[T; N]`).
    Array {
        of: Box<BridgeType>,
        length: u64,
    },
    /// A function of the declaring side passed to the foreign one
    /// (`fn(T) -> U`).
    Function {
        parameters: Vec<BridgeType>,
        returns: Option<Box<BridgeType>>,
        is_unsafe: bool,
    },
}
