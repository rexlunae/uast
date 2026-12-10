use crate::{ErrorKind, Inherited, ModuleSource, Protocol, SearchStep, Value};
use std::any::Any;
use uast_semantic::{BinaryOp, UnaryOp};

/// What a language and the outside world supply to a running program.
///
/// The evaluator itself knows only the semantic IR. Everything that differs
/// between languages (built-in functions, the methods of strings and lists,
/// operators beyond arithmetic, how values print, what exceptions are) and
/// everything outside the program (files, the environment, modules) comes
/// from the host.
pub trait Host: Any {
    /// Called after an object's constructor succeeds, for hosts that
    /// retain wrappers whose external resources need cleanup.
    fn constructed(&mut self, value: &Value) {
        let _ = value;
    }
    /// What a call of `class` runs in place of making an object of it, if
    /// anything: a Python metaclass's own `__call__`, given the class and
    /// the call's arguments.
    fn class_call(&mut self, class: &std::rc::Rc<crate::Class>) -> Option<Value> {
        let _ = class;
        None
    }
    /// A name bound by the language rather than the program (a built-in
    /// function such as `len`).
    fn global(&mut self, name: &str) -> Option<Value> {
        let _ = name;
        None
    }

    /// The module that defines `name`, a name bound by the language that
    /// the host makes only when a program first reads it (one written in
    /// the language itself). The interpreter imports the module, reads the
    /// name from it and binds it with [`Host::bind_global`].
    fn global_module(&mut self, name: &str) -> Option<String> {
        let _ = name;
        None
    }

    /// Binds `name` among the names bound by the language.
    fn bind_global(&mut self, name: &str, value: Value) {
        let _ = (name, value);
    }

    /// The module named `module`, or `None` when there is none of that name.
    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        let _ = module;
        Ok(None)
    }

    /// The class whose constructor runs on `made`: what a call of `class`
    /// got from the class's own maker ([`Protocol::New`]) when that is no
    /// object of `class`. `None`, the default, when it is nothing of the
    /// class's: the call gives it as it is. A Python class that a call of
    /// its metaclass made is the metaclass's own.
    fn made_by(
        &mut self,
        made: &Value,
        class: &std::rc::Rc<crate::Class>,
    ) -> Option<std::rc::Rc<crate::Class>> {
        let _ = (made, class);
        None
    }

    /// What is asked for the module `name` at place `at` (from 0) of the
    /// ordered search for it, or `None` past its end. The default is one
    /// place, where the host looks itself ([`import`](Self::import)). A
    /// language whose programs supply finders of their own (Python's
    /// `sys.meta_path`) gives each its place: the interpreter asks the
    /// places in order until one has the module.
    fn search_step(&mut self, name: &str, at: usize) -> Option<SearchStep> {
        let _ = name;
        (at == 0).then_some(SearchStep::Host)
    }

    /// The value the module whose namespace is `namespace` is to the
    /// program: by default the map itself, or a value of the language's
    /// own that keeps its members in that map (Python's module, whose
    /// `__dict__` is the map). The interpreter keeps and binds this value
    /// as the module, and runs the module's code in the map.
    fn module_value(&mut self, namespace: std::rc::Rc<std::cell::RefCell<crate::Map>>) -> Value {
        Value::Map(namespace)
    }

    /// What the language's own table of modules (Python's `sys.modules`)
    /// has under `name` now: `Some(None)` when the program took it out,
    /// so that the module is looked for anew, and `Some` of a value when
    /// one is there, which is the module whatever the interpreter
    /// remembers. `None`, the default, when the language keeps no table a
    /// program can change.
    fn bound_module(&mut self, name: &str) -> Option<Option<Value>> {
        let _ = name;
        None
    }

    /// Told when module `name` is bound (`Some`, before its code runs) or,
    /// after it failed to load, unbound (`None`), so that the language can
    /// list its modules (Python's `sys.modules`).
    fn module_bound(&mut self, name: &str, module: Option<&Value>) {
        let _ = (name, module);
    }

    /// A member of a value that the language gives it (`append` of a list,
    /// `split` of a string), usually a native function bound to the value.
    /// Members of objects, classes and maps' keys are found first.
    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        let _ = (value, name);
        None
    }

    /// Sets the member `name` of a value the language gives members of its
    /// own (an `argparse` subparsers action's `required`): `Some` when the
    /// host handled it, with the error message of a value it refuses;
    /// `None` when the value takes no members.
    fn set_member(&mut self, value: &Value, name: &str, new: &Value) -> Option<Result<(), String>> {
        let _ = (value, name, new);
        None
    }

    /// What is wrong with what an object's constructor returned, in the
    /// words of an error the evaluator raises: Python's `__init__` must
    /// return None. None when the host takes it.
    fn constructor_returned(&mut self, returned: &Value) -> Option<String> {
        let _ = returned;
        None
    }

    /// Told that the program set the member `name` of the host function
    /// `native` to `value`, once it is set, so that what the host made
    /// from the function keeps in step with it (the class a Python named
    /// tuple type stands for as a base).
    fn native_member_set(
        &mut self,
        native: &std::rc::Rc<crate::Native>,
        name: &str,
        value: &Value,
    ) {
        let _ = (native, name, value);
    }

    /// The object a host proxy reads descriptors through (Python's
    /// `super` proxy), or a host value itself when the member `name` it
    /// gave is one its type has rather than one it holds (a Python named
    /// tuple's). Without one, host members are already values.
    fn member_receiver(&mut self, value: &Value, name: &str) -> Option<Value> {
        let _ = (value, name);
        None
    }

    /// The type a descriptor's `__get__` is told it is read through, for
    /// a receiver that is no object (a Python named tuple's type, or a
    /// Python class's metaclass).
    fn receiver_type(&mut self, receiver: &Value) -> Option<Value> {
        let _ = receiver;
        None
    }

    /// `op` on values the evaluator has no meaning for (formatting a string
    /// with `%`, removing a list's elements with `-`), or `None` to report a
    /// type error.
    fn binary(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Option<Result<Value, (ErrorKind, String)>> {
        let _ = (op, left, right);
        None
    }

    /// The member an object's class defines `op` with, when the language
    /// lets classes define operators: for `reflected`, the one the right
    /// operand answers with when the left one has none or declines.
    /// Between two objects the right one is asked first when its class
    /// derives from the left one's and says that member anew, and not at
    /// all when both are of one class, except for a comparison. For `In`
    /// it is the container's member, given the element.
    fn operator_method(&mut self, op: BinaryOp, reflected: bool) -> Option<&'static str> {
        let _ = (op, reflected);
        None
    }

    /// How the host value `own` answers its side of `op` through its own
    /// type's operator, `other` being the other operand (the host value it
    /// extends, when it is an object extending one) and `right` saying
    /// that `own` is the right operand. `own` is an operand itself, or the
    /// value an object extends whose class says nothing itself of that
    /// side. By default it takes anything, once the operands' classes have
    /// declined.
    fn inherited_operator(
        &mut self,
        op: BinaryOp,
        own: &Value,
        other: &Value,
        right: bool,
    ) -> Inherited {
        let _ = (op, own, other, right);
        Inherited::Last
    }

    /// The member an object's class says what whole number it stands for
    /// with as an index (Python's `__index__`): a list's subscript, a slice
    /// bound or a repetition count.
    fn index_method(&mut self) -> Option<&'static str> {
        None
    }

    /// The member an object's class defines `left op= right` with, when
    /// the language lets a class say how its objects change where they are
    /// (Python's `__iadd__`): what it gives is what the target is then.
    fn in_place_method(&mut self, op: BinaryOp) -> Option<&'static str> {
        let _ = op;
        None
    }

    /// A function the object `value` holds itself that stands for
    /// `protocol` when its class defines none, called with the protocol's
    /// arguments alone: Python's module-level `__getattr__`, which a
    /// module's namespace holds. `None`, the default, for none.
    fn own_protocol(&mut self, value: &Value, protocol: Protocol) -> Option<Value> {
        let _ = (value, protocol);
        None
    }

    /// The member an object's class defines `protocol` with, when the
    /// language lets classes define it.
    fn protocol_method(&mut self, protocol: Protocol) -> Option<&'static str> {
        let _ = protocol;
        None
    }

    /// The host value an object extends, when its class derives from one of
    /// the host's own types (a Python class deriving from `str`): what its
    /// elements, length, truth and operators are when the class does not
    /// define them.
    fn unwrap(&mut self, value: &Value) -> Option<Value> {
        let _ = value;
        None
    }

    /// Whether `value`, one the host keeps, is gone through a step at a
    /// time by the member the host gives it for [`Protocol::Next`]: one
    /// whose next element is not settled when a loop over it begins
    /// (Python's open file, whose next line is read when it is asked for,
    /// and which says then that it cannot be read).
    fn steps_itself(&mut self, value: &Value) -> bool {
        let _ = value;
        false
    }

    /// Whether a call through a member (`object.name(...)`) calls the
    /// method of the object's class even when the object has a field of
    /// that name, as in Rust, where `record.level()` is the method and
    /// `(record.level)()` the field. By default (as in Python) the field
    /// is what is called.
    fn methods_before_fields(&mut self) -> bool {
        false
    }

    /// Whether `exception`, raised for the next element of an iterator,
    /// means it has no more.
    fn exhausted(&mut self, exception: &Value) -> bool {
        let _ = exception;
        false
    }

    /// What is wrong with raising `value`, when the language raises only
    /// some values (Python: classes deriving from `BaseException` and
    /// their objects): the error raised in its place. A class is asked
    /// about before an object of it is made to be raised, and that object
    /// after.
    fn unraisable(&mut self, value: &Value) -> Option<(ErrorKind, String)> {
        let _ = value;
        None
    }

    /// Whether the exception `value` is of the kind `kind`: for Python, an
    /// object of the built-in class for it or one derived from it.
    fn is_kind(&mut self, value: &Value, kind: ErrorKind) -> bool {
        let _ = (value, kind);
        false
    }

    /// The member an object's class defines a unary `op` with.
    fn unary_method(&mut self, op: UnaryOp) -> Option<&'static str> {
        let _ = op;
        None
    }

    /// The member an object's class defines its truth with (Python's
    /// `__bool__`), whose result is taken as true or false.
    fn truth_method(&mut self) -> Option<&'static str> {
        None
    }

    /// The member an object's class gives its length with (Python's
    /// `__len__`), which makes it false when zero and there is no
    /// [`truth_method`](Host::truth_method).
    fn length_method(&mut self) -> Option<&'static str> {
        None
    }

    /// Whether an operator member's result means it does not apply to its
    /// operands, so the other operand, or the evaluator, is asked instead.
    fn declined(&mut self, result: &Value) -> bool {
        let _ = result;
        false
    }

    /// The map a host container keeps its elements in as keys (a Python
    /// set's), which an element looked up in it is compared against.
    fn key_map(&mut self, value: &Value) -> Option<std::rc::Rc<std::cell::RefCell<crate::Map>>> {
        let _ = value;
        None
    }

    /// Whether `element`, a host value that an object extends whose class
    /// says it has no hash, is looked for in the host container
    /// `container` as that value, which the container's own membership
    /// then answers, rather than refused as no key: Python's set and
    /// frozenset look a set up as the frozenset it equals, an object of a
    /// set subclass included. No, by default.
    fn looked_up_as_value(&mut self, container: &Value, element: &Value) -> bool {
        let _ = (container, element);
        false
    }

    /// Whether `op` with the host value on one side takes any iterable on
    /// the other (a Python dict's keys view does): `Some(true)` when the
    /// right operand should be given as a list of its elements,
    /// `Some(false)` for the left one.
    fn iterable_operand(&mut self, op: BinaryOp, left: &Value, right: &Value) -> Option<bool> {
        let _ = (op, left, right);
        None
    }

    /// The program's values a host value holds (a Python set's elements,
    /// a keys view's dict), for the cycle collector to follow; `None` when
    /// it holds none. A cycle through a host value also runs through a
    /// value the collector can empty, which frees it.
    fn held(&mut self, value: &Value) -> Option<Vec<Value>> {
        let _ = value;
        None
    }

    /// Lets go of what the host keeps for values that are no longer
    /// alive (a table it finds them in by address), asked before the
    /// collector looks at every value: a reference the host keeps for a
    /// value that is gone is one nothing accounts for, and whatever it is
    /// to would be taken for held from outside.
    fn forget_dead(&mut self) {}

    /// Told, all at once, of the host functions the collector found
    /// nothing reaches and is about to empty, so that the host lets go of
    /// what it keeps for them and they are freed with what was emptied.
    fn emptied(&mut self, functions: &[std::rc::Rc<crate::Native>]) {
        let _ = functions;
    }

    /// What the host keeps beside `tuple` for as long as the tuple lives
    /// (a Python named tuple's type), for the cycle collector to follow
    /// as a reference of the tuple's own: the host holds exactly one
    /// reference to it on the tuple's behalf.
    fn kept_with(&mut self, tuple: &std::rc::Rc<[Value]>) -> Option<Value> {
        let _ = tuple;
        None
    }

    /// Whether [`held`](Host::held) gives `value` anything to follow,
    /// asked whenever the program stores a host value.
    fn holds(&mut self, value: &Value) -> bool {
        let _ = value;
        false
    }

    /// The elements of a value the evaluator cannot iterate itself.
    fn iterate(&mut self, value: &Value) -> Option<Vec<Value>> {
        let _ = value;
        None
    }

    /// The text of a value as the language shows it, or `None` for the
    /// evaluator's own rendering.
    fn display(&mut self, value: &Value) -> Option<String> {
        let _ = value;
        None
    }

    /// Writes one `Print` statement's line.
    fn print(&mut self, line: &str) {
        println!("{line}");
    }

    /// The value an evaluator error raises, which handlers match against:
    /// for Python, an object of the built-in exception class.
    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        Value::str(format!("{kind}: {message}"))
    }

    /// How the host's language words a [`Fault`](crate::Fault) of the
    /// evaluator and what it raises for one, or `None` for the evaluator's
    /// own words, raised as [`exception`](Self::exception) raises them.
    fn faults(&mut self) -> Option<crate::Wording> {
        None
    }

    /// The exception for a key that is not there: for Python, a `KeyError`
    /// whose argument is the key itself.
    fn missing_key(&mut self, key: &Value) -> Value {
        self.exception(ErrorKind::Key, &format!("{key:?}"))
    }

    /// Whether the exception `value` is one the handler class `class` takes,
    /// when it is not an object of that class (a host's own exception values).
    fn matches(&mut self, value: &Value, class: &Value) -> bool {
        let _ = (value, class);
        false
    }

    /// Told that the program is discarded ([`Interpreter::discard`]): the
    /// host may empty what it holds of the program (its modules), to break
    /// cycles the collector does not see, as nothing of it is used after.
    /// An interpreter that is only dropped does not call it, so values a
    /// caller keeps stay as they are.
    ///
    /// [`Interpreter::discard`]: crate::Interpreter::discard
    fn discard(&mut self) {}

    /// The file descriptors a program running on machine memory reads
    /// and writes through its C library (`open`, `read`, `write`,
    /// `close`, `printf`), or `None` when the host gives it none: those
    /// calls then fail with `ENOSYS`.
    fn descriptors(&mut self) -> Option<&mut crate::Descriptors> {
        None
    }
}

impl dyn Host {
    /// The host as its concrete type, for native functions that need its
    /// state.
    pub fn downcast_mut<T: Host>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut()
    }
}
