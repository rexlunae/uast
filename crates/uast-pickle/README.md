# uast-pickle

Python's pickle format, read into a tree and written back. `PickleParser`
runs a pickle's opcodes the way the unpickler does, but builds no Python
object: each value it pushes is a vertex of the object graph the opcodes
describe, and the tree it returns is that graph, in the `pickle` dialect of
[uast-core](https://crates.io/crates/uast-core). `PickleWriter` writes such a
tree back as opcodes, choosing them as CPython's `_pickle` does, so a pickle
CPython wrote is written again byte for byte. Nothing is imported, called or
evaluated: a class or function the pickle names is a `Global` node.

The tree is the graph, not the opcode stream. A container holds its elements
as children, an object is the `Call`, `New` or `Instance` that makes it
followed by its fills, and a second use of a shared or recursive object is a
`Ref` whose `target` attribute names the node that defines it. The memo,
marks and frames say how the graph was spelled; they are read and not kept,
except for the batching of appends where it differs from CPython's (see
below). A pickle is binary, so nodes carry empty spans and their values as
attributes.

This crate is part of the [uast](https://github.com/rexlunae/uast) workspace,
which reads many languages and formats into one lossless tree model. Model
checkpoints saved with `torch.save` are pickles inside a zip; this crate reads
the pickle, not the archive or the tensor storage.

## Coverage

- Protocols 0 to 5, including protocol 4 frames and protocol 5 out-of-band
  buffers (`Buffer` nodes with their `index` and `readonly`).
- Values: `None`, booleans, integers of any size (`value` when it fits 64
  bits, otherwise `digits`), floats kept as their IEEE 754 `bits` so NaN
  payloads and negative zero survive, text, bytes, bytearrays, tuples, lists,
  dicts, sets and frozensets.
- Objects: `REDUCE` as `Call`, `NEWOBJ`/`NEWOBJ_EX` as `New` (with
  `Keywords`), `INST`/`OBJ` as `Instance`, and the fills `Extend`, `Update`,
  `Build` and `Effect` (a reduce's state setter). Persistent ids
  (`Persistent`) and `copyreg` extension codes (`Extension`) are kept for the
  caller to resolve.
- By default a Python 2 global is mapped to its Python 3 name
  (`python3_global`), and the calls older protocols use to spell a plain value
  (`set([...])`, `_codecs.encode(text, 'latin1')`, `bytearray(...)`, a nested
  global through `getattr`) are read as that value.
  `PickleParser::read_as_written` keeps them as written instead.
- A `List`, `Dict`, `Extend` or `Update` whose items were added otherwise than
  CPython adds them (one at a time in protocol 0, a thousand at a time from
  protocol 1) carries a `batches` attribute, so those bytes are written back
  too.

## What it checks

Reading refuses a protocol past 5 and, with the byte offset, a truncated
pickle, an unknown opcode, a stack underflow, a missing mark, a memo key read
before it was stored, a malformed operand, and an opcode applied to a value it
cannot apply to (`BUILD` on a list). `PickleParser::parse` also refuses
bytes after `STOP`; `PickleParser::read` returns where the pickle ended
(`ParsedPickle::end`) so a caller can read on. Writing refuses a tree that is
not a pickle tree, a node the requested protocol cannot express, and a cycle
through values that only exist once their parts do (a tuple holding itself).
Deep nesting grows the stack instead of overflowing it.

## Usage

```toml
[dependencies]
uast-pickle = "0.1"
uast-core = "0.1"
```

Read what `pickle.dumps([1, 2], protocol=2)` gives, and write it back in that
protocol and in protocol 0:

```rust
use uast_core::{PickleNode, Uast};
use uast_pickle::{PickleParser, PickleWriter, Protocol};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let data = b"\x80\x02]q\x00(K\x01K\x02e.";
let Uast::Tree(tree) = PickleParser::parse(data)? else {
    unreachable!("a pickle reads to a tree")
};
let pickle = tree.body().unwrap();
let list = tree.node(pickle).children[0];
assert_eq!(PickleNode::from_type(tree.node(list).node_type), Some(PickleNode::List));
assert_eq!(tree.node(list).children.len(), 2);

assert_eq!(PickleWriter::write(&tree, None)?, data);
let protocol_0 = PickleWriter::write(&tree, Some(Protocol::new(0)?))?;
assert_eq!(protocol_0, b"(lp0\nI1\naI2\na.");
# Ok(())
# }
```

A frontend that holds objects builds the tree through `PickleGraph`, adding a
shared object once. Here `l = [1]` and the value is `(l, l)`; the bytes are
what CPython writes for it in protocol 4:

```rust
use uast_core::PickleNode;
use uast_pickle::{PickleGraph, PickleWriter, Protocol};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut graph = PickleGraph::new();
let one = graph.int(1);
let list = graph.holding(PickleNode::List, vec![one]);
let pair = graph.holding(PickleNode::Tuple, vec![list, list]);
let tree = graph.into_tree(pair, Protocol::DEFAULT)?;

let bytes = PickleWriter::write(&tree, None)?;
assert_eq!(bytes, b"\x80\x04\x95\n\0\0\0\0\0\0\0]\x94K\x01ah\0\x86\x94.");
# Ok(())
# }
```

The `repickle` example reads a pickle file and writes it to stdout, in its
own protocol or another:

```sh
cargo run -p uast-pickle --example repickle -- data.pkl 2 > data.p2.pkl
```

## Testing against CPython

`tests/fixtures/` holds pickles CPython wrote of a set of values in every
protocol, and `tests/fixtures/make_fixtures.py` regenerates them. The tests
read each one, require the tree to write the same bytes, and require the tree
written in each protocol from 2 to 5 that can express it to read back to the
same tree.

## Through `uast-grammar`

The `pickle` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports `ParsedPickle`, `PickleError`, `PickleGraph`,
`PickleParser` and `PickleWriter` at the crate root
(`uast_grammar::PickleParser`). `Protocol`, `Vertex`, `VertexId`, `Batch`,
`Opcode`, `python3_global`, `latin1_text` and `latin1_bytes` are not
re-exported; use this crate for them. `PickleNode` is re-exported from
`uast-core` as `uast_grammar::PickleNode`.

## License

MIT. See [LICENSE](LICENSE).
