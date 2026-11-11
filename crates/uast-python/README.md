# uast-python

Python as a uast language. A file is read into a lossless tree
(tree-sitter-python, through `uast-treesitter`), lowered into the dynamic
layer of `uast-semantic`, and run by `uast-eval`. Nothing is handed to a
Python interpreter: the program runs on the same evaluator as every other
language that lowers into the semantic IR.

```rust
use uast_eval::Interpreter;
use uast_python::{PythonHost, RealEnvironment};

let mut host = PythonHost::new(RealEnvironment, vec!["script.py".into()], vec![".".into()]);
let program = host.load("script.py", "__main__", false)?;
Interpreter::new(host).run(program)?;
```

## Lowering

Python's scoping is made explicit for the evaluator. Every name a body
assigns is bound in that body's scope before it runs. Comprehensions,
lambdas and generators become functions of the program; a generator
collects what it yields into a list. Defaults are evaluated once where a
function is defined, and each function made keeps its own. `with` becomes
`__enter__`, then `try`/`finally` around `__exit__`. `%` goes through a
built-in, since on a string it formats.

## The library

`PythonHost` is the `uast-eval` host for Python. It supplies:

- the built-in functions and exceptions, and the methods of `str`, `list`,
  `tuple`, `dict`, `set` and files;
- operators defined by classes (`__add__`, `__eq__`, `__lt__`,
  `__contains__` and the rest), and `NotImplemented`;
- modules written natively: `sys`, `os`, `os.path`, `re`, `subprocess`,
  `shutil`, `argparse`, `json`, `time`, `multiprocessing`, `platform`,
  `errno`;
- modules written in Python, in `lib/`, run like any other module:
  `datetime`, `calendar`, `optparse`, `stat`, `doctest`;
- modules found as files on `sys.path`.

`re` compiles patterns and `json` encodes and decodes through rython's
[`stdpython`](https://github.com/rexlunae/rython).

Everything outside the program goes through an `Environment`: files,
directories, environment variables, the clock, the processor count, output,
and running other programs. `RealEnvironment` is the machine; tests use one
held in memory. Once `os` is imported, `os.environ` is what `os.getenv`,
`shutil.which` and the programs `subprocess` runs see, so a script's own
changes to it reach them.

`doctest.testmod` runs no examples: they are a script's self-test, not its
output.
