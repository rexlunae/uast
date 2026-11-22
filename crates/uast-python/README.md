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

`ScriptRun` runs a script as `python3 script args...` would and gives its
status and what it wrote. `ScriptRun::with_compiled` takes a
`CompiledModules` as well: Rust rendered from some of the files
(`uast_rustgen::dynamic`), each registered under the file's path and the
name it was rendered as (`compile` lowers a source as that module; a script
is `__main__`), with the `SourceDigest` of what the file held. Those run in
place of their files while the files hold the same; the rest, and any file
that has changed since it was rendered, are read and evaluated as usual, and
the run says which were: each as an `EvaluatedModule`, with the path it was
loaded by (relative when a relative `sys.path` entry led to it), its name,
whether it was loaded as a package, and the file's absolute path at that
moment, which is what `compile` and a later run's `CompiledModules` need.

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
[`stdpython`](https://crates.io/crates/stdpython).

Except for explicitly allowed native libraries, everything outside the program goes through an `Environment`: files,
directories, environment variables, the clock, the processor count, output,
and running other programs. `RealEnvironment` is the machine; tests use one
held in memory. Once `os` is imported, `os.environ` is what `os.getenv`,
`shutil.which` and the programs `subprocess` runs see, so a script's own
changes to it reach them.

`ctypes` runs C calls through libffi, without CPython. The supported subset
includes scalar C types, arrays, ordinary structures, typed pointers,
`byref`, `cast`, `CDLL` function signatures and synchronous `CFUNCTYPE`
callbacks. It supports LLVM's `clang.cindex` bindings and V8 metagen.
Libraries remain the native binaries chosen by the script; their own file
accesses and system calls cannot be mapped or traced by `Environment`.
Only environments opting into `native_libraries` may load or call them;
mapped, traced and virtual environments refuse them. Raw address operations
in a confined environment are restricted to live
managed allocations and Python-object handles created by that interpreter;
a claimed owner cannot authorize arbitrary process memory. Managed layouts,
views, strings and Python-object values remain available.

Linux native directory isolation requires explicit
`ScriptEnvironment.native_directory_isolation = true` on a dedicated worker
thread. `unshare(CLONE_FS)` permanently separates that thread's filesystem
context; restoring cwd does not restore sharing. Ordinary callers default
to no opt-in, and a differing script/native directory is refused before
changing the calling thread. On an opted-in worker, relative native paths
work without changing other workers' directories. Failure to isolate it
is an error. On other platforms the two directories must already match.

Unions, bit fields, packing/alignment overrides, non-default calling
conventions, variadic signatures and errno overrides are not implemented.
Calls with arguments require explicit `argtypes`. Callbacks must run
synchronously on the interpreter's thread; callback exceptions fail the C
call. Native wrappers' destructors are deferred until a subsequent native
call or `ScriptRun` completion, before their libraries are unloaded.
Successful constructed CData wrappers participate in cleanup too. As in
CPython, borrowed views can have destructors; `_b_base_` and
`_b_needsfree_` expose their storage ownership so native-resource wrappers
can guard cleanup. Copying a structure or assigning a field preserves
storage dependencies without retaining an extra owning wrapper.

The optional `ffi::clang_bindings_smoke` and `metagen` integration tests
use a matching LLVM bindings/library pair supplied through
`UAST_TEST_CLANG_BINDINGS`, `UAST_TEST_LIBCLANG`,
`UAST_TEST_CLANG_RESOURCE_DIR` and `UAST_TEST_METAGEN_PARENT` (the directory
containing V8's `metagen` package). Run them with `--include-ignored`.
The metagen test runs CPython as a reference, then verifies that UAST
regenerates all three outputs byte for byte.

`doctest.testmod` runs no examples: they are a script's self-test, not its
output.
