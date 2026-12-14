# UAST Specification 0006 — The C++ Standard Library as Rust's

| | |
|---|---|
| **Number** | 0006 |
| **Title** | The C++ standard library as Rust's |
| **Status** | Draft — tranche 1 implemented (`Config::cxx_library`, `CxxLibraryHeader`); the rest proposed |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0005](0005-references-text-and-types-with-methods.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

A C++ program reaches its standard library through headers (`<vector>`,
`<string>`, `<memory>`, `<iostream>`) that a toolchain supplies. Chromium
supplies its own copy of LLVM's libc++ (`third_party/libc++/src`), and
that copy assumes a C library under it (glibc or musl headers, locale
tables, `features.h`). Translating it means translating a C library the
tree does not hold, and its output would be a hand-built vector inside
every translated crate, where Rust already has `Vec`.

Decision (Erica, 2026-12-14, on a card): **map `std::` to Rust's std**.
A translated program's `std::vector<T>` is a Rust `Vec<T>`, its
`std::unique_ptr<T>` a `Box<T>`, its `std::map<K, V>` a `BTreeMap<K, V>`.
libc++'s own sources are not translated.

The rules of [0005 §0](0005-references-text-and-types-with-methods.md)
hold throughout: the meaning is in the semantic layer, as intents any
frontend can lower to; nothing is decided by guessing; behavior is kept,
not calls; and what cannot be kept is refused loudly.

## 1. Headers: uast's models come first

`uast-preprocessor` already models the C headers and their `<c...>`
forms (`StandardHeader`, `Config::standard_headers`), read only where no
searched directory holds the header.

For C++ library headers that order is reversed. A new setting,
`Config::cxx_library: CxxLibrary`, says where they come from:

- `CxxLibrary::Directories` (the default): as today, searched like any
  header.
- `CxxLibrary::Models`: every header the C++ standard names (`<vector>`,
  `<string>`, `<utility>`, `<memory>`, `<map>`, `<iostream>` and the rest;
  `StandardHeader::from_name` knows the list) is uast's model, before any
  directory is searched. A directory's copy (Chromium's libc++) is never
  read, nor its `__config_site` or `__assertion_handler`. A header the
  model set does not have yet is refused by name ("<regex> has no model
  yet"), never read from the tree.

translate sets `Models`. The C headers and their models are unchanged.

## 2. Intents

Each library type becomes a semantic intent, so rustgen, the evaluator
and the analyses see what it means and not a class with pointers in it.

| C++ | Intent | Rust |
|---|---|---|
| `std::vector<T>` | a reference to an owned `Access` of a `Run` of `T` (0005, exists) | `Vec<T>` |
| `std::string`, `std::basic_string<char>` | the same, of 8-bit `Fixed` elements | `Vec<u8>`; `String` where UTF-8 is proven (0005 §1.4) |
| `std::string_view`, `std::span<T>` | `Access` of a `Run` (0005, exists) | `&[T]`, `&[u8]`, `&str` |
| `std::array<T, N>` | `Array` (exists) | `[T; N]` |
| `std::unique_ptr<T>` | `Access { hold: Owned, nullable: true }` (exists) | `Option<Box<T>>` |
| `std::shared_ptr<T>`, `weak_ptr` | `Access { hold: Shared }` (0005 tranche 6) | `Rc`/`Arc`, `Weak` |
| `std::optional<T>` | `TypeDefinition::Optional { value }` | `Option<T>` |
| `std::pair`, `std::tuple` | `Record` (exists) | tuple struct |
| `std::map`, `std::set` | `TypeDefinition::Mapping { key, value, ordered: true }` | `BTreeMap`, `BTreeSet` |
| `std::unordered_map`, `unordered_set` | `Mapping { ordered: false }` | `HashMap`, `HashSet` |
| `std::function<R(A...)>` | `Access` of a callable (0005 tranche 6) | `Box<dyn Fn>` |
| `std::cout`, `std::cerr`, `std::ostream` | an output stream (§5, tranche 5) | `std::io::Write` |

A vector needs no new type. 0005 already has an owned run: the
`Access { target: Run { element }, hold: Owned }` that a `new T[n]` held
until its `delete[]` becomes, made by `Repeat`, grown and shrunk by
`Resize`, its elements reached by `Projection::Index` (which stops the
program outside the run, as `at` does and as `operator[]` may), borrowed
whole by `Borrow`, and released by `Move`. rustgen already writes it as
a `Vec<T>`. A vector is that owner, stated by the frontend rather than
inferred. Two operations are added:

- `Length` also measures the run an owned or borrowed reference reaches
  (`size()`, `Vec::len`, `slice::len`).
- `Duplicate { place }`: a new owner of a copy of every element of the
  run `place` holds (a copy constructor, `Vec::clone`). A vector is
  copied only where C++ copies it, and that is where its copy
  constructor runs.

Push, pop, insert and erase are `Resize` and element moves, which
rustgen recognizes as `push`, `pop`, `insert` and `remove`. `capacity`
and `reserve` keep only what the standard promises: a capacity is at
least the length, and `reserve` never changes what a program reads.

An iterator is an index into its sequence, or a position in a mapping.
An iterator that is only compared, advanced and read through (the forms
loops and `<algorithm>` use) stays an index. One that the analyses cannot
follow (stored in a field, kept past a push that may move the elements)
is refused by name, never turned into an address.

## 3. How the models carry the intents

The models are C++ headers in `uast-preprocessor/src/standard/`, small
enough to read. Each library class is declared with its members, and each
member is defined through a builtin that `uast-cxx` lowers to the intent:

```cpp
namespace std {
template <class T, class Allocator = allocator<T>>
class [[uast::sequence]] vector {
public:
    using size_type = size_t;
    size_type size() const noexcept { return __uast_sequence_length(*this); }
    void push_back(const T& value) { __uast_sequence_push(*this, value); }
    T& operator[](size_type i) { return __uast_sequence_element(*this, i); }
    ...
};
}
```

`[[uast::sequence]]` tells `uast-cxx` that the class is the owned run
of its first template argument. `uast-cxx` lowers C++ to memory at
offsets, and the evaluator already keeps an owner in memory as the
address of its block (which knows its own size), so the class keeps one
pointer-sized slot. What changes is its type: the slot is the semantic
owner (`Reference` to the owned `Access`), not a `Pointer`. Its builtins
lower to `Length`, `Resize`, `Duplicate`, `Borrow` and indexed places
through `Projection::Target`, and the class itself is written by rustgen
as the `Vec<T>` it holds, not as a struct around one.

The owner is stated, not inferred. Inference (0005) finds owned runs
in local variables, parameters and returns, but not in a field of a
record: a plain C++ class over `T*` and `realloc` stays a raw pointer
with `sys::realloc` (checked 2026-12-14). Stating it in the model is what
makes every vector a `Vec`. The
builtins are spelled with a reserved prefix, so no program can collide
with them. The models compile only under `uast-cxx`.

## 4. Evaluation

`uast-eval` runs each intent directly, as it runs the owned runs that
0005's inference finds, so host tools that use `std::vector` or `std::cerr` run
without libc++, and the comparison tests (g++ against the evaluator
against the compiled Rust) cover every operation.

## 5. Tranches

1. This spec, `Config::cxx_library`, the list of C++ header names, and a
   refusal for every header without a model.
2. `Length` of runs and `Duplicate` in the semantic layer, the evaluator
   and rustgen; `uast-cxx` lowering `[[uast::sequence]]` classes; the
   `<vector>` model (with `<initializer_list>`, `<utility>`, `<cstddef>`
   parts it needs). Range-for and index iterators.
3. Text: `std::string`, `std::string_view`, `<cstring>` interplay
   (`c_str` as a terminated borrow), `std::to_string`, comparisons.
4. Ownership: `unique_ptr`, `make_unique`, `optional`, `pair`, `tuple`;
   then `shared_ptr` with 0005 tranche 6.
5. Streams: `<iostream>`, `<ostream>`, `<sstream>` output of numbers and
   text as Rust `std::io::Write` and `format!`. This unblocks the
   protobuf-javascript host tool (`std::cerr`).
6. Mappings: `map`, `set`, `unordered_map`, `unordered_set`.
7. `<algorithm>` and `<numeric>` over index iterators (`sort`, `find`,
   `copy`, `fill`, `accumulate`), as slice methods.

Each tranche is its own PR, with fixtures checked against g++.

## 6. What stays refused

- Custom allocators: a `vector` with an allocator other than
  `std::allocator` is refused.
- Addresses of elements kept across an operation that may reallocate.
- `std::locale`, `<regex>`, `<thread>`, `<filesystem>` until each has a
  model; each refusal names the header.
- Exceptions: Chromium builds with `-fno-exceptions`, so a library call
  that would throw (`at` out of range, `bad_alloc`) stops the program, as
  Chromium's libc++ does in that mode.
