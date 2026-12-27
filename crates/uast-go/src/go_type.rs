/// A Go type before it is mapped onto `ValueType` and `TypeDefinition`s.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GoType {
    Bool,
    String,
    Int8,
    Int16,
    Int32,
    Int64,
    Uint8,
    Uint16,
    Uint32,
    Uint64,
    Uintptr,
    Float32,
    Float64,
    /// The predeclared `error` interface, modelled as its message text:
    /// the empty string is `nil`.
    Error,
    /// A named type declared in the package.
    Named(String),
    Slice(Box<GoType>),
    Map(Box<GoType>, Box<GoType>),
    Array(Box<GoType>, u64),
    Chan(Box<GoType>),
    Pointer(Box<GoType>),
    Func {
        parameters: Vec<GoType>,
        results: Vec<GoType>,
    },
    /// Several results of a call, before they are packed into a `Tuple`.
    Tuple(Vec<GoType>),
    /// The type of `nil` before context gives it one.
    Nil,
    Void,
    /// A type the lowering has not resolved; operations on it are errors.
    Unknown,
}

impl GoType {
    /// Whether this is an integer type.
    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Self::Int8
                | Self::Int16
                | Self::Int32
                | Self::Int64
                | Self::Uint8
                | Self::Uint16
                | Self::Uint32
                | Self::Uint64
                | Self::Uintptr
        )
    }

    /// Whether this is a floating-point type.
    pub fn is_float(&self) -> bool {
        matches!(self, Self::Float32 | Self::Float64)
    }
}
