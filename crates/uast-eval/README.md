# uast-eval

A generic evaluator for `uast-semantic` programs.

In the uast workspace a language is read into a lossless syntax tree, a
frontend lowers that tree into a [uast-semantic](https://crates.io/crates/uast-semantic)
`Program`, and that program is either run here or compiled to Rust by
[uast-rustgen](https://crates.io/crates/uast-rustgen):

```text
source -> lossless tree -> uast-semantic Program -+-> uast-eval: run it
                                                  +-> uast-rustgen: Rust source
```

Any frontend that lowers its language into the semantic IR can run here,
including the IR's dynamic layer: maps, tuples, closures, classes and their
objects, keyword and spread arguments, `try`/`raise`, `for each`, modules and
namespaces. The evaluator knows only the IR. It does not know which
language a program came from. [uast-python](https://crates.io/crates/uast-python)
is the full language built on it: Python lowered into the dynamic layer and run
here with a host that supplies Python's built-ins and standard library.

## Usage

```toml
[dependencies]
uast-eval = "0.1"
uast-semantic = "0.1"
uast-core = "0.1"
```

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use uast_core::Span;
use uast_eval::{ErrorKind, Host, Interpreter, Value};
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Literal, Program, Statement};

/// A language whose only built-in is `answer`.
struct Answer;
impl Host for Answer {
    fn global(&mut self, name: &str) -> Option<Value> {
        (name == "answer").then_some(Value::Int(42))
    }
}

let e = |kind| Expression::new(kind, Span::EMPTY);
let int = |n: i64| e(K::Literal(Literal::Integer(n.to_string())));
let floor = |left, right| {
    e(K::Binary { op: BinaryOp::FloorDivide, left: Box::new(left), right: Box::new(right) })
};
let bind = |name: &str, value| {
    Statement::Let { name: name.into(), value_type: None, value, span: Span::EMPTY }
};

// half = answer // 2; down = -7 // 2
let program = Program {
    body: vec![
        bind("half", floor(e(K::Name("answer".into())), int(2))),
        bind("down", floor(int(-7), int(2))),
    ],
    ..Program::default()
};
// A module runs to the map of what it binds.
let Value::Map(module) = Interpreter::new(Answer).run(program)? else { unreachable!() };
assert!(matches!(module.borrow().get_str("half"), Some(Value::Int(21))));
assert!(matches!(module.borrow().get_str("down"), Some(Value::Int(-4))));

// An error is an exception, raised where a program's handler could catch it.
let program = Program { body: vec![bind("z", floor(int(1), int(0)))], ..Program::default() };
let error = Interpreter::new(Answer).run(program).unwrap_err();
assert_eq!(error.kind, Some(ErrorKind::ZeroDivision));
# Ok(())
# }
```

## The host

What differs between languages, and everything outside the program, comes
from a `Host`:

- `global`: names the language binds (built-in functions).
- `import`: modules, either a value the host builds natively (a library
  written in Rust) or a semantic `Program` to run once.
- `member`: the members a language gives its values (`append` of a list,
  `split` of a string), usually native functions.
- `binary`: operators the evaluator gives no meaning to (string formatting,
  list difference).
- `iterate`, `display`, `print`: iteration of host values, how values show,
  and where `Print` goes.
- `exception` and `matches`: the value each evaluator error raises, so a
  program's handlers can catch it, and how handler classes match host
  exception values.
- `operator_method`, `unary_method` and `declined`: the members through which
  a class defines operators, when the language has them (Python's `__add__`,
  `__radd__`, `__eq__`, `__lt__`, `__contains__`, `__neg__`), and the result
  by which such a member declines (Python's `NotImplemented`). The left
  operand is asked first, then the right one's reflected member; `!=` falls
  back on `==`.
- `truth_method` and `length_method`: the members by which an object says
  whether it is true (Python's `__bool__`, then `__len__`), used wherever the
  evaluator tests a value: conditions, loops, `and`, `or`, `not`, asserts
  and conversion to a boolean. `Interpreter::truth` gives the same answer to
  a host.
- `descriptors`: the file descriptors a program on machine memory reads and
  writes through its C library (`open`, `read`, `write`, `close`,
  `printf`); with none, those calls fail with `ENOSYS`.

`BareHost` supplies nothing.

A variable can be left without a value (`Statement::Unbind`): reading it is
then an error, and it hides any variable of the same name outside its scope,
except in a namespace, whose code reads the enclosing scope's until the
member is bound. Assigning it binds it in its own scope again.

## Compiled programs

A program can also run as Rust that was compiled from it: functions that do,
statement by statement, what the evaluator does with the program's top level
and with each function's body, by calling the same operations (`lookup`,
`binary`, `call`, `member`, `steps`, `raise`, and so on) on the same scopes
and values. `Code::compiled` takes the top level and `with_function` each
function, with its name, where it is, its parameters and their defaults, and
its docstring; `Interpreter::run_code` runs one, and a host gives one for an
import as `ModuleSource::Compiled`. A compiled block returns the `Flow` the
evaluator's would: whether it ran to its end, returned, or left a loop
outside it. `Traced::at` notes where an error came up through, as the
evaluator does for each expression, and `attempt`, `run_handler` and
`namespace` take the blocks of a try statement, a handler and a class body.
Compiled and evaluated code call each other freely, since both are closures
over scopes. uast-rustgen's `dynamic` module renders a program as such Rust.

A long body is compiled as more than one function, so that none needs a
large stack frame. One part calls the next through `block_part`,
`expression_part` or `handlers_part`, which run it on more stack when little
is left, as the evaluator does for the statements and expressions it goes
into: a program nests as deeply as it likes either way.

## Values

Integers are 128-bit; arithmetic past that raises an overflow error rather
than wrapping. Lists and maps are shared and mutable. Maps keep insertion
order. Closures share the variables they close over. Objects find members on
their class and then its bases in Python's method resolution order (C3
linearization); a class whose bases have no consistent order is refused when
it is made. A member function of the program read through an object is bound
to it, as is a host function made with `Native::method`; a host function made
with `Native::value` is not (Python's built-in functions stored in a class are
called as they are). One made with `Native::class_method` is bound to the class
it is read through, or the object's class.

A namespace's bindings (a class body's) are its members. Code in a function
does not see them as variables, even a function defined in the namespace:
it reads them through the class or its objects.

`Interpreter::generator` makes a generator of a function, for a host whose
language has them: its body runs as a coroutine on a stack of its own, so
`Interpreter::suspend` gives a value back to whoever asked for it from however
deep in the evaluator, and `Interpreter::resume` goes on from there.
`Interpreter::collect` collects reference cycles among the values a program
made.

## Machine programs

A program with machine types (`Fixed` integers, `Float32`, `Pointer`s,
records, arrays and globals, and `Load`, `Store` and `Address`), as C, C++
and other compiled languages lower to, is rewritten before it runs: every
record, array and global, and every scalar whose address is taken, lives in a
block of memory the interpreter keeps, reached by its address; loads, stores
and copies go through the `$machine.` operations, and `Fixed` arithmetic is
kept to its width. Reading outside that memory is an error, not a value. A
program with none of these runs as it is.

## What it refuses

`Goto` raises an `Unsupported` error: the evaluator has no jumps. A frontend
that has them structures them first with `uast_semantic::structure_jumps`. A
memory load, store or address that reaches the evaluator's own operations,
rather than being rewritten as above, is `Unsupported` too.

## Through `uast-grammar`

Enable the `eval` feature of
[uast-grammar](https://crates.io/crates/uast-grammar) (off by default; it
turns on `semantic` as well) and use the crate as `uast_grammar::eval`, or
depend on this crate directly.

## License

MIT. See [LICENSE](LICENSE).
