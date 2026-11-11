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

`BareHost` supplies nothing.

## Values

Integers are 128-bit; arithmetic past that raises an overflow error rather
than wrapping. Lists and maps are shared and mutable. Maps keep insertion
order. Closures share the variables they close over. Objects find members on
their class and its bases, depth first. A member function of the program read
through an object is bound to it, as is a host function made with
`Native::method`; a host function made with `Native::value` is not (Python's
built-in functions stored in a class are called as they are).

## What it refuses

Memory loads, stores and addresses, and `goto`, raise an `Unsupported` error.
The machine layer of the IR is for `uast-rustgen`, not for this evaluator.
