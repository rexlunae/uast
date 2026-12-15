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
a `Vec<T>`. A vector is that owner, claimed by the frontend and checked
by inference (§3). Two operations are added:

- `Count { place }`: how many elements the run an owner or borrow in
  `place` reaches holds (`size()`, `Vec::len`, `slice::len`).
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
enough to read. Each library class is declared with its members, written
over one owned run and a few builtins whose meaning the frontend states:

```cpp
namespace std {
template <class T, class Allocator = allocator<T>>
class [[uast::sequence]] vector {
    T* __run = nullptr;
public:
    using size_type = size_t;
    size_type size() const noexcept { return __uast_run_count(__run, sizeof(T)); }
    void push_back(const T& value) {
        size_type n = size();
        __run = static_cast<T*>(__uast_run_resize(__run, (n + 1) * sizeof(T)));
        __run[n] = value;
    }
    T& operator[](size_type i) { return __run[i]; }
    ~vector() { __uast_run_release(__run); }
    ...
};
}
```

The class is a C++ class like any other, over one pointer field, so
it lowers as every class does. `uast-cxx` lowers C++ to memory at
offsets: before inference, `this` is a `Pointer` and a member is a
`Load` or `Store` at an offset, so no frontend can name a vector's
owner as a place inside a method. The owner is therefore **stated as a
claim and found by inference**, as 0005 does for every other owner:

- `[[uast::sequence]]` on the class, and the model's one field
  `T* __run`, become `Claims::fields` (the field points at `T`s) and a
  claim that the field owns a run.
- The model's builtins are functions the program calls and does not
  define, each with a `MemoryRole`: `__uast_run_resize` resizes
  (`Resizes`), `__uast_run_release` releases (`Releases`), and
  `__uast_run_count` gives how many elements of a size the memory a
  pointer reaches holds, 0 for null (a new role, `Counts`).
- Inference (0005's fields, extended from single values to runs) checks
  each claim against every use and rewrites the field into an owner of
  a run: element reads and writes at `__run + i * sizeof(T)` become
  indexed places, a resize becomes `Resize`, a count becomes `Count`, a
  release becomes `Move`.

An owner of a run that may not be null has a zero: the empty run (an
empty `Vec`). A field that owns a run, is never compared with null and
is never read through when it may be null, starts as the empty run and
is never null, so it is a `Vec<T>` and not an `Option<Vec<T>>`. In the
evaluator the empty run may be the null address: its count is 0, a
resize of it allocates, a release of it does nothing, and an index into
it stops the program, as one past the end of any run does.

The same inference serves C: a `struct` whose `int *items` is only
ever `realloc`ed, indexed within its count and `free`d becomes a
`Vec<i32>` field. Inference never found owned runs in fields before
(checked 2026-12-14: a plain class over `T*` and `realloc` stayed a raw
pointer with `sys::realloc`).

rustgen writes a record whose only field owns a run, and that is a
`[[uast::sequence]]`, as the `Vec<T>` itself rather than a struct around
one (a later step; a one-field struct is correct meanwhile).

## 4. Evaluation

`uast-eval` runs each intent directly, as it runs the owned runs that
0005's inference finds, so host tools that use `std::vector` or `std::cerr` run
without libc++, and the comparison tests (g++ against the evaluator
against the compiled Rust) cover every operation.

## 5. Tranches

1. This spec, `Config::cxx_library`, the list of C++ header names, and a
   refusal for every header without a model.
2. `Count` and `Duplicate` in the semantic layer, the evaluator and
   rustgen, and owners of runs held in fields (uast #495); the `Counts`
   role; inference of owned runs in fields, with the empty run as the
   zero of an owner that is never null; `uast-cxx` stating claims for
   its classes and for `[[uast::sequence]]`; the `<vector>` model (with `<initializer_list>`, `<utility>`, `<cstddef>`
   parts it needs); element references returned as borrows (0005
   §2.3f), so the model is a `Vec<T>` with no `unsafe`. Range-for and
   index iterators.
3. Text: `std::string`, `std::string_view`, `<cstring>` interplay
   (`c_str` as a terminated borrow), `std::to_string`, comparisons.
   Done first: the `<string>` model, `basic_string<CharT>` over one
   owned run of the characters and a zero after them, so a string is a
   `Vec<i8>` (constructors from text and from strings, assignment,
   `size`, `operator[]`, `at`, `push_back`, `append`, `+=`, `+`,
   `substr`, `find`, `compare` and its operators); a C++ string literal
   is constant text, so a `const char *` given only literals is `&str`;
   a function's `*this` that no call reads is not given (0005 §2.3g).
   Open: `c_str()` lends the whole run as an address, which the
   inference does not follow yet (the evaluator runs it; Rust
   generation refuses it by name); temporaries end where their full
   expression does, so a string's destructor stays a method there;
   `Vec<u8>` and UTF-8 text in place of `Vec<i8>`.
4. Ownership: `unique_ptr`, `make_unique`, `optional`, `pair`, `tuple`;
   then `shared_ptr` with 0005 tranche 6.
5. Streams: `<iostream>`, `<ostream>`, `<sstream>` output of numbers and
   text as Rust `std::io::Write` and `format!`. This unblocks the
   protobuf-javascript host tool (`std::cerr`).
   Done first, for the evaluator: one model, `<__uast_streams>`, that
   `<ios>`, `<iosfwd>`, `<streambuf>`, `<istream>`, `<ostream>`,
   `<iostream>`, `<sstream>` and `<fstream>` include. An `ostream`
   writes a descriptor through the C library's `write` (`cout` 1,
   `cerr` and `clog` 2) or keeps its text in a `string`
   (`ostringstream`, `stringstream`); numbers are formatted with
   `snprintf` as libc++ does (`%g` for a double). An `istream` holds its
   text and reads words, numbers, characters and lines (`getline`) from
   it; an `ifstream` reads its whole file at `open`, an `ofstream`
   writes through its descriptor (`app` appends, else it truncates).
   `<< rdbuf()` copies what an input stream has left. Each runs as g++'s
   build does, files and standard error included.
   Open: Rust generation. The stream classes stay addresses (an
   `ostringstream` is an `ostream` base whose `this` is not stated, `<<`
   gives back `*this` that the next `<<` reads, and a `string` field
   inside a record is reached by address), so Rust generation refuses
   them by the name of the model's storage builtin; `std::io::Write`
   and `format!` come with those.
   `<regex>` follows, for the same host tool: ECMAScript patterns (the
   default grammar) compiled to a small program that a backtracking
   machine runs in ECMAScript's order (alternatives left first, greedy
   and lazy repetition, `{n,m}`, groups and `(?:)`, classes and their
   ranges, `\d \w \s` and their complements, `\b`, back references,
   `^ $ .`, `icase`), with `regex_search`, `regex_match`, `smatch` and
   its groups. A repeated group's captures are cleared as each
   iteration starts, and an iteration that matches nothing ends the
   repetition, as ECMAScript and libc++ do (the GNU library does not).
   Lookahead, Unicode escapes, class names and the other grammars stop
   the program, as a `regex_error` does with exceptions off. Tested
   against g++ and, where the GNU library departs, against ECMAScript;
   `a_version_header_host_tool_runs_as_its_build_does` runs a tool
   shaped as protobuf-javascript's `generate-version-header` as its
   build does. Rust generation: as for streams.
6. Mappings: `map`, `set`, `unordered_map`, `unordered_set`.
7. `<algorithm>` and `<numeric>` over index iterators (`sort`, `find`,
   `copy`, `fill`, `accumulate`), as slice methods.

Each tranche is its own PR, with fixtures checked against g++.

## 6. What stays refused

- Custom allocators: a `vector` with an allocator other than
  `std::allocator` is refused.
- Addresses of elements kept across an operation that may reallocate.
- `std::locale`, `<thread>`, `<filesystem>` until each has a model;
  each refusal names the header.
- Exceptions: Chromium builds with `-fno-exceptions`, so a library call
  that would throw (`at` out of range, `bad_alloc`) stops the program, as
  Chromium's libc++ does in that mode.
