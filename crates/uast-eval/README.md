# uast-eval

A generic evaluator for `uast-semantic` programs.

Any frontend that lowers its language into the semantic IR can run here,
including the IR's dynamic layer: maps, tuples, closures, classes and their
objects, keyword and spread arguments, `try`/`raise`, `for each`, modules and
namespaces. The evaluator knows only the IR. It does not know which language
a program came from.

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
over scopes.

A long body is compiled as more than one function, so that none needs a
large stack frame. One part calls the next through `block_part`,
`expression_part` or `handlers_part`, which run it on more stack when little
is left, as the evaluator does for the statements and expressions it goes
into: a program nests as deeply as it likes either way.

## Values

Integers are 128-bit; arithmetic past that raises an overflow error rather
than wrapping. Lists and maps are shared and mutable. Maps keep insertion
order. Closures share the variables they close over. Objects find members on
their class and its bases, depth first. A member function of the program read
through an object is bound to it, as is a host function made with
`Native::method`; a host function made with `Native::value` is not (Python's
built-in functions stored in a class are called as they are). One made with
`Native::class_method` is bound to the class it is read through, or the
object's class.

A namespace's bindings (a class body's) are its members. Code in a function
does not see them as variables, even a function defined in the namespace:
it reads them through the class or its objects.

## What it refuses

Memory loads, stores and addresses, and `goto`, raise an `Unsupported` error.
The machine layer of the IR is for `uast-rustgen`, not for this evaluator.
