use uast_eval::Value;

/// What loading a pickle calls back into the program for.
pub(crate) struct LoadHooks {
    /// The unpickler's `find_class(module, name)`.
    pub(crate) find_class: Value,
    /// The unpickler's `persistent_load(pid)`, when it has one.
    pub(crate) persistent_load: Option<Value>,
    /// `pickle._build(obj, state)`: `BUILD`.
    pub(crate) build: Value,
    /// `pickle._instantiate(cls, args)`: `INST` and `OBJ`.
    pub(crate) instantiate: Value,
    /// `pickle._extension(code, find_class)`: `EXT1`, `EXT2`, `EXT4`.
    pub(crate) extension: Value,
    /// The built-in `set`, `frozenset` and `bytearray`.
    pub(crate) set: Value,
    pub(crate) frozenset: Value,
    pub(crate) bytearray: Value,
}
