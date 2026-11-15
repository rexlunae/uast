use uast_eval::Value;

/// What pickling a value calls back into the program for.
pub(crate) struct DumpHooks {
    /// The pickler's own `persistent_id`, when it has one.
    pub(crate) persistent_id: Option<Value>,
    /// The pickler's own `reducer_override`, when it has one.
    pub(crate) reducer_override: Option<Value>,
    /// The reduction functions registered by type: the pickler's own
    /// `dispatch_table`, or `copyreg.dispatch_table`.
    pub(crate) dispatch_table: Option<Value>,
    /// `pickle._extension_code(module, name)`: the extension code
    /// registered for a global, when any is registered at all.
    pub(crate) extension_code: Option<Value>,
    /// `pickle._reduction(obj, protocol)`: how an object no opcode holds
    /// is made again, as `__reduce_ex__` says it (lib/pickle.py).
    pub(crate) reduction: Value,
    /// `pickle._module_of(obj)`: the module a global is found in.
    pub(crate) module_of: Value,
    /// The built-in `type`, the type of a class without a metaclass.
    pub(crate) kind: Value,
    /// The built-in `bytearray`.
    pub(crate) bytearray: Value,
    /// The built-in `iter`.
    pub(crate) iter: Value,
    /// `pickle._batch(iterator)`: its next items, as many as one batch of
    /// `APPENDS` or `SETITEMS` holds.
    pub(crate) batch: Value,
}
