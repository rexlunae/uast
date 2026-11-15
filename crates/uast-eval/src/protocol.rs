/// What a value does that an object's class can define with a member, when
/// the language lets it ([`Host::protocol_method`](crate::Host::protocol_method)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// Reading an element: `object[index]`.
    Index,
    /// Writing an element: `object[index] = value`.
    SetIndex,
    /// Removing an element: `del object[index]`.
    RemoveIndex,
    /// Making an object of the class, given the class and the arguments
    /// of the call, before its constructor runs (Python's `__new__`).
    New,
    /// Calling the object: `object(arguments)`.
    Call,
    /// Indexing the class itself: `Class[index]` (Python's
    /// `__class_getitem__`), given the class.
    ClassIndex,
    /// Iterating over the object: its iterator, whose elements are its own.
    Iterate,
    /// The next element of an iterator object, which raises what
    /// [`Host::exhausted`](crate::Host::exhausted) recognizes when there
    /// is none.
    Next,
    /// Reading a member through a value of its class's that defines how
    /// (Python's descriptors, `__get__`), given the object (or nothing,
    /// read through the class) and the class.
    Get,
    /// Setting a member through such a value (`__set__`), given the object
    /// and the value; one that defines this is read before the object's
    /// own fields.
    Set,
    /// Reading a member the object and its class do not have (Python's
    /// `__getattr__`), given the member's name.
    MissingMember,
    /// Reading any member of the object (Python's `__getattribute__`),
    /// given the member's name: a program function of the class that
    /// defines it takes over every read.
    Member,
    /// The object's hash (Python's `__hash__`): an object whose class's
    /// program defines it is a key by what it gives.
    Hash,
    /// The keys of a mapping object (Python's `keys()`), each of whose
    /// values is read by indexing: what spreading it as keyword arguments
    /// (`f(**mapping)`) reads.
    Keys,
}
