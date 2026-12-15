# UAST Specification 0005 — References, Text and Types with Methods in the Semantic Layer

| | |
|---|---|
| **Number** | 0005 |
| **Title** | References, text and types with methods in the semantic layer |
| **Status** | Draft — tranches 1 to 4 implemented (chains of records excepted), tranche 5 as far as §2.4d says, and of tranche 6 borrowed references to interfaces (§2.4e); the rest proposed |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

The semantic layer (`uast-semantic`) can say that a value is an address
(`ValueType::Pointer`), read and written through `Load` and `Store`. That is
all a C pointer promises, and it is far less than most pointers mean. A
program that takes `struct point *p` and reads `p->x` does not mean "a
byte address"; it means "the point my caller has". A `char *` walked to a
NUL means "text". A `malloc` matched by a `free` means "a value I own".
A struct of function pointers, or a class with virtual functions, means "an
interface".

This specification adds those meanings to the semantic layer as
**intents**: constructs named for what the program means, not for the
language that wrote it. It also fixes the **analyses** that find an intent
in a program that only has addresses, the **evidence** each analysis
requires, and how `uast-rustgen` renders each intent as Rust.

Four rules govern all of it.

1. **The capability is in the semantic layer.** A frontend lowers source
   constructs to the neutral form: addresses where the source has addresses,
   stated intents where the source states them (`ref`, `inout`, `class`,
   `interface`). The analyses run on the semantic program, so every
   frontend gets them: C, C++, Pascal, Go, Zig, lifted machine code.
2. **No guessing.** An analysis is sound or it does not act. Each intent
   has evidence rules below; a pointer that does not meet them stays a
   `Pointer`, rendered as today, and is reported with the rule it missed
   (`Fallback`). Nothing is decided by a name's spelling, a comment, a
   frequency or a model.
3. **Meaning over layout, behavior preserved.** A reference need not be
   the bytes of an address, and a text value need not be NUL-terminated
   bytes, as long as every program that had defined behavior behaves the
   same. Where the source's behavior was undefined (a null dereference), the
   translation stops the program.
4. **Equivalent translation, not call-for-call shadowing.** What is kept
   is what the program does, not the source's calls, signatures or
   parameter lists. Two consequences are planned work of this
   specification (§4, tranches 3b and 3c). A parameter that an intent has
   made redundant is removed: the count beside a pointer, once the pointer
   is a view whose length is that count. A library call that copies,
   moves, fills or compares a counted amount of data becomes the
   language's own operation on runs and values (in Rust: assignment,
   `copy_from_slice`, `copy_within`, `fill`, `==`), which needs no foreign
   call and which the compiler may turn into vector instructions. Rule 2
   still holds for both: each acts only on evidence, and what does not
   meet it is left as stated with its reason.

## 1. Intents

Each intent below names the semantic construct, the Rust it renders as, and
the constructs of other languages that lower to it.

### 1.1 Access: a reference to one value held elsewhere

`TypeDefinition::Access { target, hold, nullable }`, reached through
`ValueType::Reference`. `ExpressionKind::Target` reads the value,
`Projection::Target` in a place writes it or a part of it,
`ExpressionKind::Borrow` makes a reference to a place, and the `Zero` of a
`nullable` access is the reference that reaches nothing. A reference is
compared only with that zero.

`hold` (`Hold`) says who else may reach the value and who ends its life:

| `Hold` | Meaning | Rust | Status |
|---|---|---|---|
| `Borrowed { mutable: false }` | lent for reading; nothing writes it meanwhile | `&T` | tranche 1 |
| `Borrowed { mutable: true }` | lent for writing; nothing else reaches it meanwhile | `&mut T` | tranche 1 |
| `Owned` | the reference is the value's only owner; the value ends with it | `Box<T>` | tranche 2a |
| `Shared { atomic }` | counted owners; the value ends with the last | `Rc<T>` / `Arc<T>` | tranche 6 |

`nullable` wraps the Rust type in `Option`.

What lowers to it directly, with no inference: C++ references (`T&`,
`const T&`); C# `ref`/`in`/`out`; Swift `inout`; Pascal and Ada `var` /
`in out` parameters; Fortran dummy arguments; Rust `&T`/`&mut T`/`Box<T>`;
C++ `unique_ptr` (`Owned`), `shared_ptr` and Chromium `scoped_refptr`
(`Shared`); Swift and Objective-C strong references under ARC (`Shared`);
Kotlin, Swift and C# nullable references (`nullable`).

What reaches it by inference (§2): pointers in C, C++, Pascal (`^T`), Go
(`*T`), Zig, D, and lifted machine code.

**Relation to `Object` and `List`.** `TypeDefinition::Object` and
`List`, built for Python, are already references of this family: an
`Object` is an access with `hold: Shared`, never null, to a record whose
fields are reached without an explicit `Target`; a `List` is a shared,
growable view. They are kept as they are (they are frozen in programs that
exist), and this spec does not add a second model beside them: when
`Hold::Shared` lands (tranche 6), `Object { name, fields }` is defined as
shorthand for `Access { target: Record { name, fields }, hold: Shared,
nullable: false }` and rendered by the same code. The one difference to
keep is that a field of an `Object` is read through the reference with
`Field` directly, while an `Access` is read with an explicit `Target`.

### 1.2 View: a run of elements held elsewhere (tranche 3)

`TypeDefinition::Run { element }`: values of one type one after another,
as many as the run has. No variable holds a run; it is the `target` of an
`Access`, whose reference reaches all of it and knows how many there are.
`Projection::Index` after `Projection::Target` reaches one element and
stops the program outside the run. Rust: `&[T]`, `&mut [T]`, and with
`hold: Owned`, `Vec<T>`. A `Borrow` of an array lends its elements as a
run, and one of a single value a run of one.

Direct lowering: Go slices; Zig and D slices; Rust slices; C++
`std::span` and `string_view`; Swift `UnsafeBufferPointer` and
`ArraySlice`; Fortran assumed-shape arrays; Pascal open array parameters.
By inference: a C pointer and a length that travel together.

`List` is the shared, growable member of this family, as `Object` is of
`Access`.

### 1.3 Text and bytes (tranche 4)

`ValueType::String` and `ValueType::Bytes` exist. What is missing is how a
pointer becomes one. Two view forms are added rather than new scalar
types: a `View` of 8-bit elements is bytes (`&[u8]`, `Vec<u8>`), and a
`View` whose definition is marked `terminated` ends at its first zero
element. Terminated text is UTF-8 text (`&str`) unless the program is
stated to hold bytes (`&CStr`), and it is called UTF-8 only where every
source of it is seen and is well-formed (§2.4c). Nothing is text
because its type is spelled `char`: what makes a run text is that it
ends at a zero and only what is seen to be text reaches it.

Direct lowering: Pascal and Fortran strings that carry their length; Go
`string` (bytes, by its definition) and `[]byte`; Swift, Kotlin, Java, C#
strings (text). By inference: C `char *`.

### 1.4 Type with methods (tranche 5)

A record gains **methods**: functions whose first parameter is an access
to the record, grouped with it. The semantic form is a table beside the
types (`Program::members`, §2.4d) naming existing `Function`s and their
roles (`Method`, `Associated`, `Constructor`, `Finalizer`), not a new
kind of function: a method is a function, callable as one. Rust: `impl T { fn m(&self) }`,
with the receiver `&self` or `&mut self` as §2 finds for that parameter,
a constructor as `fn new(..) -> T`, and a finalizer as `impl Drop`.

Direct lowering: classes and structs with member functions in C++, Java,
C#, Swift, Kotlin, Objective-C, Pascal/Delphi, Python (static subset), Go
(methods with receivers), Rust `impl` blocks. Constructors: C++
constructors, Java/C#/Kotlin constructors, Swift `init`, Python
`__init__`. Finalizers: C++ destructors, Swift `deinit`, C# `Dispose`.
By inference: none at first. A C function taking `struct T *` first is not
called a method on that evidence alone; see §5.

Base-class data is composition: a record whose first field is the base
record. A call of an inherited method passes a `Borrow` of that field,
which tranche 1 already renders.

**Relation to the dynamic `Class` expression.** `ExpressionKind::Class`
builds a class at run time whose members are a map; it is the right model
for dynamically typed programs and stays. A type with methods is the
static form of the same intent: a frontend that can prove the member set
of a Python class is fixed lowers it to the static form (as
`uast-to-rust`'s Python frontend already does for fields, with `Object`).

### 1.5 Interface (tranche 6)

`TypeDefinition::Interface { name, methods }` is a set of method
signatures, and `Program::implementations` says which records implement
it, naming a function of the program for each method. A reference to
"some value that implements I" is an access whose target is the
interface. Rust: `trait I`, `impl I for T`, and `&dyn I` where the
implementing type is not known where the call is made. §2.4e has the
statement, its rules and its rendering.

Direct lowering: C++ classes with virtual functions (the interface is the
set of virtuals; data stays in the record, by composition); Java, C#,
Kotlin and Go interfaces; Swift and Objective-C protocols; Rust traits;
Pascal/Delphi interfaces; abstract base classes in Python. By inference: a
C struct of function pointers every initializer of which is constant
(§2.5).

## 2. Analyses and their evidence

Every analysis is a method of `Program`, takes the program checked and
leaves it checked, and reports what it left alone. None reads source text.

### 2.1 What a frontend states: `Claims`

`Pointer` is untyped, so two facts a frontend knows are not in a program:
what each pointer parameter is declared to point at, and which functions
code outside the program may call. A frontend passes them as `Claims`.
Claims are **not trusted**: a target is only the type the analysis tries,
and every use must agree with it.

From tranche 2 `Claims` also says what each pointer variable of a function
is declared to point at (`locals`), checked the same way, and what the
functions the program calls and does not define do with memory (`roles`),
and what each pointer field of a record is declared to point at (`fields`).
A role is the one claim nothing in the program can confirm: it says what
code outside the program does. A frontend states one only of a function
its language defines the meaning of.

The claims are part of the program (`Program::claims`), so that a
program read back from its serialized form still says what its source
declared. A `Pointer` that names its target in `ValueType` itself would
be a breaking change to every match on it, and is not made; see §5.

### 2.2 Borrowed references (tranche 1, implemented)

`Program::infer_references() -> Vec<Fallback>`, which reads
`Program::claims`: what the source declares is kept with the program
(a field with a serde default, so programs written before it still read).

**Candidates.** A parameter of type `Pointer` with a claimed target that
has a layout; and a variable bound once to the `Address` of a variable of
the same function, or of a part of one at constant indices. Each constant
index must be of an element the array has: the address one past the end
is an address, not a reference (`OutsideTarget`). The part must not be a
field of a record whose fields overlap, which the record's other fields
reach too (`Overlapping`); the checker refuses a `Borrow` of such a part
for the same reason, so what the inference builds is always something the
Rust lowering accepts.

**A candidate is a reference when all of these hold.**

- *Bound once, never assigned.* Its name has one binding in its function.
  (`Rebound`, `Assigned`)
- *Every use is a reference's.* Each use is a `Load` or `Store` at a
  constant offset of bytes that are exactly one part of the target (a
  field of a record that is not a union, an element, or the whole, with
  the type loaded or stored); a comparison with null; or a pass of it (or
  of the address of such a part) to a parameter that is itself a
  reference. (`OutsideTarget`, `Escapes`)
- *Bytes in the order the variable holds them.* A `Load` or `Store` of a
  value wider than a byte states a byte order. A variable holds its bytes
  least significant first (in the evaluator's memory and in the Rust the
  program lowers to), so a load or store in the other order gives another
  value than the variable's and is not a read or write of it.
  (`ByteOrder`)
- *Every call is known.* The function's address is never taken, the
  top-level body does not call it, and each call passes the parameter a
  reference candidate that stands, or null. (`FunctionAddressed`,
  `CallerAddress`)
- *No aliasing at a call.* The variable a call passes is not passed a
  second time, nor named in another argument of the same call.
  (`Aliased`)
- *Unseen callers cannot alias a writer.* A function in
  `Claims::exported` is called from where the calls are not seen. If two
  of its pointer parameters may share bytes and either writes, both stay
  addresses: a caller may pass one value as both, which two references,
  one of them writing, cannot express. Two that only read may share a
  value. Two targets may share bytes when they are of one type, when one
  is a part of the other, or when one is a single byte or an integer as
  wide as the other; other pairs rest on the frontend's claim that a value
  is reached as its own type (C's rule on the type of an access). So too
  a parameter and what else the call reaches by an address such a caller
  may have pointed at the same value: a pointer parameter that stays an
  address (the values its uses read and write, and any value where a use
  is not followed), and what the function, or any function it calls,
  reads or writes by an address it did not get from its parameters or its
  own variables (one a global or any memory holds, one a call gives back),
  by the name of a global whose address is taken, or by handing such an
  address to a function the program does not define or to a call through
  an address. A Rust reference is the one way to its value for the whole
  call, so where either side may write it the parameter stays an address.
  A global never written, as C's string literals are, is reached by no
  reference that writes. The rule is applied after mutability is known,
  and what falls is solved again. What the calls reach so is found once
  for each function and carried to its callers, each call once for each
  type read or written so, and only where an exported function keeps a
  reference, the one thing that asks it (tested,
  `what_calls_reach_is_found_only_for_an_exported_function_with_a_reference`).
  (`CallersMayAlias`)
- *The variable is reached no other way.* For the address of a variable:
  no other `Address` of it exists, and every candidate to it stands.
  (`SharedVariable`)

These are solved as a greatest fixed point: all candidates stand, and one
falls when a rule fails, until none does.

**Lending an address.** A variable used in place may still be passed to a
parameter that stays an address, if that parameter *does not keep it*:
all its uses are loads, stores, null tests, and passes to parameters that
do not keep theirs. The call then takes the address for the call only
(`&raw mut x`). This is what stops one unprovable pointer from turning
every variable near it back into memory.

**Mutable.** A reference writes exactly when a `Store` goes through it or
it is passed to one that writes (least fixed point).

**Nullable.** A reference is nullable when it is compared with null, when
a call passes it null or a nullable reference outside a null check, or
when its function is in `Claims::exported` and does not *enter* it:
read or write through it on every path before anything a caller could
observe. A function enters a parameter when its body does so directly
before any jump, loop, or call that may not return, or when it first
passes it to a function that enters it. A call "may not return" unless the
callee is known to: a function with no loops or jumps that calls only such
functions. If a function enters its parameter, a call with null had no
defined behavior, so `&T` loses nothing. Otherwise null was a legal
argument and the parameter is `Option<&T>`.

**Rewrite.** Loads and stores through a reference become `Target` reads
and `Set`s; the variable a reference reaches is read and written in place
and the variables that held its address are removed; arguments become
`Borrow`s. The result is checked; if it fails with fields made owners,
it is made again with none, each field reported with its record
(`OwnerUnchecked`), and with interfaces made, again without those its
faults are found in, or without all (`InterfaceUnchecked`, §2.4e); if
it fails with neither, nothing is
changed (`Unchecked`, which names nothing). Each report says what was
given up and why.

### 2.3 Owned references (tranche 2)

A pointer is `Owned` when it holds what one allocation of exactly one
target returned and nothing else ever holds that address.

"Allocates" and "releases" are roles (`MemoryRole`) a frontend assigns in
`Claims::roles` to **names the program calls and does not define**: C's
`malloc`, `calloc` and `free`; C++'s `operator new` and `operator delete`;
Pascal's `GetMem` and `FreeMem`. The analysis matches no spelling itself
and reads no system header. `Claims::locals` says what each pointer
variable is declared to point at, as `Claims::targets` does for
parameters. The library catalog (`ExpressionKind::Library`) has **not
landed** in this checkout; the roles move there when it exists.

#### 2.3a An owner in one function (implemented)

**Candidate.** A variable bound once, never assigned, to a call of a
function with an allocating role whose size arguments are constants that
come to exactly the size of the variable's claimed target.

**It is an owner when every use is one of these:** a load or store of
exactly one part of the target, in the order a variable holds its bytes; a
comparison with null; a pass to a parameter that is a borrowed reference
(the alias rule of §2.2 applies); or a pass, as the sole argument, to a
function with the releasing role. Anything else — returned, stored,
passed to an address parameter or to a function that releases its
parameter, offset by an amount that is not constant — leaves it an address
(`Escapes`, `OutsideTarget`, `ByteOrder`).

**Rewrite.** The binding becomes `Own { Zero(target) }` of a `Reference`
to `Access { hold: Owned }`. Loads, stores and passes become `Target`
reads, `Set`s and `Borrow`s as for a borrowed reference. Two things are
decided by what an owner is:

- *A release is a move out of the owner.* The call that released the
  memory becomes `Move { place }` evaluated for nothing else: the owner's
  value ends there, where the source ended it, and the owner holds nothing
  after. Memory the source never released ends with the owner's scope.
  A candidate is an owner only when its release is seen to come at most
  once on every path with no use of the owner after it (`Life::after`):
  the walk follows `If` and `Return`, and gives up on a release inside a
  loop the owner was bound outside of or in a body with a `Goto` or
  `Label` (`Released`). The checker applies the same walk to every
  variable of an owned reference, so a program that moves an owner twice
  or reaches it after is refused before any Rust is written.
- *A test for null is settled.* An `Own` always makes its value, so
  `p == null` is `false` and `p != null` is `true`, and an `If` on a
  condition settled this way is replaced by the branch it takes (kept as
  an `If` only when that branch binds a name, whose scope would otherwise
  grow). The source's branch for a failed allocation is therefore gone:
  where C returned null, the Rust allocation aborts the program. This is
  the one behavior that differs, and only when memory runs out (decided:
  allocation failure follows Rust).

Memory the allocator leaves unspecified starts as zero, which is one of
the contents the source allowed for. In Rust the zero is written field by
field (`point { x: 0, y: 0 }`, `[0; N]`), with no `unsafe`: nothing
reaches an owner's value but through its parts, so the bytes between
fields are never read (nor would `core::mem::zeroed()` set them: see the
zero of a record that has members, §2.4d). Only a target that is or holds a record whose
fields overlap, or a vector, keeps `core::mem::zeroed()`: a union has no
one field whose initializer zeroes all of it.

The checker holds an owner to being the one holder: a name of an owned
reference is used only to reach its value (`Target`, the root of a place)
or to compare it with the zero of its type; it is never copied. An `Own`
is typed by an owned access and a `Borrow` by a borrowed one.

#### 2.3b Owners that are returned (implemented)

A function of the program **gives an owner** when it returns an address,
every `Return` in it names an owner of its own that stands (all of one
target), its address is not taken, it is not in `Claims::exported`, no call of it is unseen, and every
call of it is the whole value a variable is bound to, that variable being
an owner that stands with the same declared target. Such a variable is an
owner candidate like one bound to an allocation; "returned" is then one
more use an owner may have. Both sides are solved in the one fixed point:
a caller that keeps the address as an address makes the function no
giver, and then the owner it returned escapes (`Giver`, `Escapes`).

The function's return type becomes the owned reference; `Return` of the
owner becomes `Return { Move }`; the caller's binding keeps its call. A
`Return` of null beside one of an owner is allowed for: see §2.3d.

#### 2.3c Parameters that take an owner (implemented)

A parameter **takes** when its function releases what it is passed, or
passes it whole to a parameter that takes (least fixed point). It stands
as an owned reference when, besides the uses any reference may have,

- its function moves it out — by the release or by that pass — on
  **every** path before returning (`Life::always`), and at most once with
  no use after (`Life::after`): a function that releases on one path only
  leaves its caller holding the value on the others (`Released`);
- every call passes it a whole owner that stands, of the same target (an
  owned variable, or a parameter that takes), or null (§2.3d);
- its function is not in `Claims::exported`: what an unseen caller keeps
  of what it passed is not known.

For the caller the call is a move, checked by the same walk as a release.
The parameter's type becomes the owned reference and the argument a
`Move`; a test of the parameter for null is settled as an owner's is.

#### 2.3d Owners that may hold nothing (implemented)

What an allocation returned is there (allocation failure follows Rust),
so an owner bound to one is never null. An owner **may hold nothing**
only by what it is given, the least set closed under:

- a function that gives an owner gives one that may hold nothing when one
  of its `Return`s is of null, or of an owner that may hold nothing;
- a variable bound to a call of such a function may hold nothing;
- a parameter that takes may hold nothing when a call passes it null, or
  an owner that may.

Such an owner's type is the owned access with `nullable`. Where an owner
that is never null is returned from, or passed to, one that may be, it
is wrapped: `Convert` from the access to its nullable twin, the only
conversion between references. `Return` of null becomes the `Zero` of
the return type. A test of it for null stays a test (for an owner that
is never null it is settled). A parameter that takes is held to moving
its value out on every path *but those a test of it finds it holding
nothing on*, so `if (!p) return; free(p);` takes.

Lending: a pass of an owner that may hold nothing, where no test has
found it there, makes the parameter it is lent to nullable, and the
argument is a `Borrow` of the owner's target typed nullable, which is
null where the owner is. A test has found it there inside the branch
taken when it is not null, and after an `If` whose branch for null
always leaves the block (`Return`, `Break`, `Continue`) in a function
with no labels; this holds for borrowed parameters too.

#### 2.3e Owners in fields (implemented)

A field of a record that holds a pointer **owns what it holds, or
nothing** when every use of it in the program is one an owner allows.
The frontend states what the field is declared to point at
(`Claims::fields`, by record and field name); the rest is found.

The record must be one the program reaches only as a record:

- its fields do not overlap, and it is in no record whose fields do
  (`Overlapping`);
- no variable that lives for the whole run holds one, at any depth, and
  no function in `Claims::exported` takes, returns or reaches one
  (`Copied`);
- the program never reads a value that holds one whole: binding,
  assigning, passing or returning a copy of it would make a second holder
  of what the field owns. Nor does it take the address of a variable that
  holds one (`Copied`). The record keeps deriving `Copy` and its field
  stays an address when any of these is found, so no copy becomes a move
  or stops compiling.

Each use of the field must then be one of:

- **given nothing**: a store of null, or null in a new record;
- **given a new value**: a store of what a call with an allocating role
  returned, for exactly the bytes of one target, every argument a
  literal;
- **given an owner**: a store of a whole owner (an owned variable, or a
  parameter, which then takes), which is a move out of it, checked by
  the same walk as a release; the record must be reached as a record
  where it is stored;
- **reached through**: a load or store at a constant offset from the
  pointer it holds, which resolves to one part of the target;
- **tested** against null;
- **lent**: passed to a parameter that is a borrowed reference to the
  same target, which becomes nullable, since the field may hold nothing;
- **released**: passed to a call with a releasing role, which ends what
  it holds and leaves it holding nothing.

Any other use — bound to a variable, returned, stored elsewhere, passed
where an address is expected, a reference to the field itself — leaves
the field an address (`Escapes`, `OutsideTarget`). In particular a
pointer read out of a field to walk a chain of records is not followed:
linked structures stay addresses in this tranche.

After a release the field holds nothing, where the source's field held
the address of memory that had ended. The source may not read through
that address, and what a comparison of it gives is not defined by the
languages that have one, so no defined behavior changes. A store over a
field that holds something ends what it held, where the source left it
allocated and unreachable.

The parts are solved together: the fields that may own are assumed to,
the references are found with that assumption (an owner stored in such a
field is moved), the fields' uses are then held to the list above, and
any field a use refutes is dropped and the whole is found again without
it. A field nothing reaches as a field of a record is left as it was.
What only reaches the record through a reference that reads does not
write what the record owns: a write or release through the field makes
the reference to the record one that writes.

The field's type becomes the owned access that may be null. `Move` of
the field's place is the release; reads and writes go through
`Projection::Target` after the field. The checker holds any value with
an owner in it to being reached and never copied.

What is in the records whose fields overlap, in the globals and in what
the functions in `Claims::exported` take, return or reach is found once
for all the fields claimed, at any depth, where each field scanned every
type, every global and every function for its record, and looked no
deeper than sixty-four records; each field's type is found by its name,
and each target's layout, once for the reading. A value copied makes the
fields of the records in it fall once, and a record whose fields fell so
is not walked into again; a field that falls again keeps the reason it
first fell for, and a called function is found by its name in the names
read of the program once, where each call scanned the functions (tested,
`tests/references.rs`,
`a_field_of_a_record_held_deep_in_a_global_does_not_own`, a record a
hundred records down in a global, where the field owned;
`many_fields_claimed_to_own_are_weighed_in_time_near_linear_in_them`,
four times as many fields beside four times as many globals and
exported functions in less than eight times as long, where they took
eighteen;
`many_fields_claimed_to_own_copied_often_are_weighed_in_time_near_linear_in_them`,
four times as many fields in a record copied four times as often, in
less than eight times as long, where they took twenty-two).

#### 2.3f Borrows that are returned (implemented)

A function of the program **lends** when it binds the address of an
element of a run that a field owns (§2.3e), where it reaches the record
through one of its parameters, and returns that address and nothing
else (`operator[]` and `back()` of a `std::vector`, spec 0006). This is
found by the fields' walk, and the function is then taken to lend, and
everything is found again with that. A call of the function may then
give a borrow of the element, which the call's argument lends: the
argument is the call's one way to the record for as long as the result
is used, as it is for a Rust function that takes one reference and
returns one (the lifetime that Rust's elision rule gives).

The function lends where all of these hold, and otherwise the field
stays an address (`Escapes`):

- every call of the function binds a variable that is bound once, and
  that variable is used only as a reference to one value is (§2.2);
- the function's address is never taken, its calls are all seen, and it
  is not in `Claims::exported`;
- the parameter is a borrowed reference that stands, does not take, is
  of one value and is never null; it is the only parameter that is a
  reference;
- from the call to the last use of the variable, nothing names what the
  argument reaches (`Aliased`): two borrows of one record never overlap.
- the source declares the function's result a reference
  (`Claims::referring`, C++'s `T&`): a pointer it returns may be one
  past the end of the run, which a borrow of an element cannot be, and
  a borrow is made, and its index checked, where the call is.

The borrow is mutable when any call's variable is written through. The
parameter is then mutable too, so the two are one kind of borrow, and so
is each argument passed to it. The function's return type becomes the
borrowed access to the element that is never null. Its binding becomes
a `Borrow` of the element's place, and nothing follows its `Return`.

The C++ frontend reads the right side of an assignment before it finds
the left (C++17 [expr.ass]), so `v[0] = v[1]` reads `v[1]` before
`v[0]` is lent. GCC does not order compound assignments of scalars so;
the frontend follows the standard.

Tested in `uast-cxx/tests/classes.rs`:
`a_vector_runs_as_the_standard_library_does`, where `operator[]` gives
`&mut i32` and `back() const` gives `&i32`, and
`a_vector_element_is_assigned_another`.

#### 2.3g Addresses no call reads (implemented)

A C++ member function that gives back `*this` (`operator+=`,
`operator=`, `append`) gives the address of its object, which would
make the object an address that escapes. Before the references are
inferred, a function that gives an address is made to give nothing
when no call of it reads what it gives: every call is a statement, a
binding never read, or given back (directly or through bindings of one
name to another) by a function made so too, found as a greatest fixed
point; a function the program never calls is left as it is, since
what calls it from outside may read it. Each `Return` of such a
function then gives nothing, after
making the call it gave back, if it gave one. A function whose address
is taken, that is exported, or one of whose `Return`s gives anything
but a parameter (or a name bound to one), a literal, a zero, a
conversion of one, or what a call of another such function gave is
left as it is: what it made may own what it reaches.
Dropping a value no one reads changes nothing the program does.

A call that reads it, as a chain does (`s.append(a).append(b)`), keeps
the function as it is, and its object stays an address.

Tested in `uast-cxx/tests/classes.rs`:
`a_this_no_call_reads_is_not_given`, and the string model's
`operator+=` and `append` in `a_string_runs_as_the_standard_library_does`.

### 2.4 Views (tranche 3, implemented)

A pointer used to reach *several* values of one type, one after another,
is a reference to a **run**: `TypeDefinition::Run { element }`, as many
elements as the value has, the count being part of the value and not of
the type. A run is only ever the target of an `Access`:

| Access to a run | Meaning | Rust |
|---|---|---|
| `Borrowed { mutable: false }` | reads the elements another variable holds | `&[T]` |
| `Borrowed { mutable: true }` | reads and writes them | `&mut [T]` |
| `Owned` | the one holder of elements it allocated | `Vec<T>` |

`Projection::Index` after `Projection::Target` reaches one element.
An index outside the run stops the program, where the source read or
wrote outside the object and left the behavior undefined. That check
replaces any proof about indices: **no bound is inferred**, and a length
parameter beside the pointer (`n`, `len`, `count` mean nothing to the
analysis) is left as the integer it is. That is the state of this
tranche and not the aim: a count that only repeats the length of the
view beside it is to be detected and removed (§0 rule 4; §4, tranche
3b), by evidence and not by its name.

What has to be shown instead is that the run the reference is given is
the whole object the source's pointer pointed into, so that an index the
source could use with defined behavior is in the run:

- **A view parameter** is a pointer parameter with a declared element
  type whose every use is: a load or store of one part of an element at
  `p + i * size + c` (`size` the element's size, `c` a constant, `i` any
  integer expression); a pass, at no offset, to another view parameter of
  the same element; or a test against null. It is not assigned, released,
  stored or returned, and its function is not in `Claims::exported` (an
  unseen caller has no count to give).
- **Every call** passes it, at no offset: the address of a variable that
  is an array of the element (a run of the array's length), the address
  of a variable that is one element (a run of one), a view parameter of
  the caller, an owned run, or null (which makes it nullable). A pointer
  into the middle of an array is not passed as a view: the source could
  then use a negative index with defined behavior, which a run starting
  there has no element for. Such a parameter stays an address.
- The same alias rules as for references to one value hold: a variable
  lent as a run is named nowhere else in the call, and two views of one
  function of which one writes are not given overlapping runs.

A parameter that is only read and written at constant offsets within one
value stays the reference to one value of §2.2.

**An owned run** is a variable bound once to what a call with an
allocating role returned, whose declared target is the element. The
count is the bytes asked for divided by the element's size, computed as
the source computed the bytes (so a product that wraps gives the count
the source's allocation had room for); the size arguments are evaluated
where the call was, once. Its uses are those of an owner (§2.3): indexed
loads and stores, lending as a view, release, return, being passed to a
parameter that takes. The new elements are zero. A call with the
zeroing role is the same, the count being the product of its two
arguments over the element's size.

**Growth.** `MemoryRole::Resizes { pointer, size }` (C's `realloc`) is a
call that ends the run it is passed and returns one of `size` bytes whose
first elements are those of the old one. Where its result is assigned to
the variable it was passed (`p = resize(p, bytes)`), the owned run is
resized in place: the intent `ExpressionKind::Resize { place, count,
value }`, `Vec::resize` in Rust, new elements zero. Any other use of the result (bound to another
variable, tested before it replaces the first) is not followed, and the
variable stays an address.

Rendering: `Borrow` of an array's place typed as a run is `&a[..]` or
`&mut a[..]`; of one value, `core::slice::from_ref` / `from_mut`; of an
owned run's target, `&*v` / `&mut *v`. `Own` of `Repeat { value,
count }` is a `Vec` of `count` copies of `value`. An element is
`p[i as usize]`.

Order of work: (a) the run type and view parameters over arrays and
single values; (b) owned runs; (c) growth.

**As built (a).** `Program::infer_references` makes a pointer parameter
a reference to a run when its uses are those above, and uses a pointer
to an array of its own function, indexed, as the array in place. A
variable bound to the address of an element (`let q = p + i * size`, as
a compound assignment computes it once) holds the index instead. A
parameter that passes what it is given on to a view parameter is one
itself, so that the run it hands on is the one its own caller gave. What
is left an address, with its reason: a pointer that is assigned as it
goes (`*p++`, `Assigned`); one given the middle of an array, or an
address that is not followed (`CallerAddress`); one whose function is
exported (`Uncounted`); one stepped by other than its element's size
(`OutsideTarget`). The evaluator holds a reference to a run as the
address it starts at and checks each index against the block that
address lies in: exact for an array or a value that is a variable of its
own and for an owned run, wider than Rust's check for an array that is a
part of a record.

**As built (b).** A variable bound once to a call with an allocating
role, for any number of bytes that is not exactly one value's, owns a
run: `Own` of `ExpressionKind::Repeat { value, count, value_type }`, a
new run of `count` zero elements, the count being the bytes asked for
over the element's size (written out as the source computed the bytes,
`(n * 4) / 4`, and left undivided for elements of one byte). It is
indexed, lent to a view parameter, released, returned by a function
whose every `Return` gives such an owner, and moved into a parameter
that releases it (`Vec<T>` in both places). An owner of one value is
lent to a view parameter as a run of one. Rust has no macro here: the
run is made with `Vec::from_iter(core::iter::repeat_n(zero, count))`,
which is what `vec![zero; count]` does, since every file the crate
renders is parsed again and a macro's arguments do not parse as
expressions. Not followed, and left an address: a run stored into a
record's field, and one whose elements hold owners.

**As built (c).** An assignment `v = resize(v, bytes)`, where `resize`
has the role `MemoryRole::Resizes` and is given the variable itself, no
longer counts as an assignment of `v`: when `v` is an owner of a run
that stands (a variable, or a parameter that takes one), the statement
becomes `Resize` of `v` to the bytes asked for over the element's size,
each new element zero. The source left the new bytes unspecified and
reading them undefined, so zero is one of the values it allowed. A
resize that fails stops the program, as an allocation that fails does
(§2.3), where the source would have been given null; asking for no
bytes leaves an empty run. In the evaluator the block is replaced by
one of the new size that keeps its holder and what it held. What stays
an address: an owner of one value that is resized (`Assigned`), one that
may hold nothing (`Assigned`: the call would then allocate, which a
resize of a run that is not there does not say), one resized after its
release (`Released`), and any pointer whose resized memory goes to
another variable (`w = resize(v, n)`, where `v` `Escapes`), which
includes the common test of the result before it replaces the first.
A variable that is also assigned anything else is, as before, no
candidate at all. Addresses of elements taken before a resize are
indices after the rewrite, so they reach the resized run where the
source's would have dangled.

**Rules of the intents.** `Repeat` evaluates its value once and then
its count; `Resize` its count and then its value; both backends keep
that order. The one value is copied to each element, so where an
element holds an owner the value is the element's `Zero` (each element
holds nothing, and is given its owner after): the checker refuses any
other. `Resize` gives no value and is found only as what a statement
evaluates. The element of a run has a size: a run of elements that take
no room is refused, since its elements would not be told apart by where
they are. The evaluator still checks an index against the block a run
starts in, not against a count kept with the reference, so for an array
that is a part of a record it accepts indices Rust refuses; a count
kept with every reference to a run would close that, and is not built.

### 2.4b Terminated text (tranche 4, implemented)

Text reached through an address has no count beside it: it ends at its
first zero element. Nothing is text because its elements are spelled
`char`; what the analysis can show is where the elements come from and
that a zero ends them.

**Intents.**

- `TypeDefinition::Run { element, terminated }`. A run that is
  `terminated` has a zero for its last element and for no other. Its
  element is a fixed integer, it is the target only of a borrow that
  does not write, and its elements are read like any run's, the last
  zero among them. In Rust a terminated run of 8-bit elements is `CStr`.
- `ExpressionKind::Text { bytes, value_type }`: a reference, good for
  the whole run of the program, to a run that is never written and
  holds `bytes` as elements of 8 bits and then a zero. It is what a
  string literal is in C, and a string constant in Pascal or Go passed
  where its bytes are read. Its type is a borrow that does not write of
  a run of 8-bit elements; a terminated one only when no byte of it is
  zero.
- `ExpressionKind::Measure { place, value_type }`: how many elements of
  the run or array `place` come before its first zero, as a fixed
  integer. A run with no zero in it stops the program, where the source
  read past its object.
- `Claims::constants`: the globals the source language does not let the
  program write (a string literal's array in C; a constant's storage).
  Reading one through any address is reading its initial value.
- `MemoryRole::Measures { pointer }`: a function the program does not
  define that reads the 8-bit elements at `pointer` up to the first zero
  and returns how many came before it (`strlen` in C), and does nothing
  else.

**Evidence.** The rules of §2.4 decide, as before, which pointers are
references to runs. On top of them:

- **A constant passed as a run.** An argument that is the address of a
  global in `Claims::constants`, itself an array of 8-bit fixed integers
  whose value is an array of literals and which no statement of the
  program sets, is a source a view parameter of the same element may be
  given, when that parameter does not write. The argument becomes a
  `Text` of the global's elements before its last, which must be zero.
  A view parameter that writes is not given one (`CallerAddress`): the
  source would have written a constant, which it may not.
- **A terminated parameter.** A view parameter of 8-bit elements that
  does not write is terminated when every call gives it, at no offset, a
  `Text` none of whose bytes is zero or a terminated parameter of the
  caller, and every parameter it is itself passed on to is terminated.
  This is the greatest such set. A parameter outside it stays a plain
  run (`&[T]`), and is given a constant as a plain run of its bytes with
  the zero: bytes, unless more is shown.
- **Measuring.** A call of a function with the `Measures` role, given a
  reference to a run of 8-bit elements at no offset (a view parameter,
  an owner of a run, or the address of an array of the function's own),
  is a `Measure` of that run. Given the address of a constant, it is the
  count itself, a literal. The call is otherwise a use that leaves the
  pointer an address, as any call of a function the program does not
  define is.
- Nothing is inferred about elements wider than 8 bits, and no owner of
  a terminated run is made: memory a program allocates and fills is an
  owned run of bytes (`Vec<T>`, §2.4), whose zero, if it has one, is one
  of its elements.

**As built.** `Program::infer_references` finds the constants (the
globals of `Claims::constants` that are arrays of 8-bit literals ending
in zero, set by no statement), gives each one passed by its address to a
view parameter that only reads as a `Text`, and removes a constant that
nothing names any more. A parameter given a constant is a view even
when it reads only its first element. The terminated parameters are
found last, as the greatest set described above, so a parameter given
both a literal and an array of its caller's is `&[T]` and its literal
an array of the elements with the zero. A call of a function with the
`Measures` role is a `Measure` of a view parameter, of an owned run or
of an array of the function's own, and a literal count when given a
constant; a parameter that is measured is a view. The C frontend states
each string literal's array as a constant and gives `strlen` the role.
What stays an address, with its reason: a parameter that writes and is
given a literal (`CallerAddress`); one given a pointer held in a global
or returned by a call (`CallerAddress`); a function that returns a
pointer to text (`Escapes`), since no borrow is returned yet. Elements
are of the frontend's `char`, so a terminated run is read through
`to_bytes_with_nul()` and converted to that type. In the evaluator each
distinct `Text` is a block of its own, made once before anything runs
and there until the program ends, so a reference to it may be returned;
in Rust a borrow returned by a function that is lent nothing is
`&'static`. A measure stops where the block the run starts in ends.

**UTF-8.** See §2.4c: text is UTF-8 unless it is stated to be bytes.

Rendering: a borrow of a terminated run is `&core::ffi::CStr`; an
element of it is `s.to_bytes_with_nul()[i]`, converted to the element's
type; `Text` is `c"..."` for a terminated run and an array of the
elements, borrowed, for a plain one; `Measure` of a terminated run is
`s.to_bytes().len()`, and of a plain run or an array the position of
its first zero, with the place in the source named where there is none.

### 2.4c Text in an encoding (implemented)

Most text a program holds is meant to be read as text, and in Rust that
is `&str` and `String`, not `&CStr`. A terminated run (§2.4b) is
therefore text in UTF-8 unless the program is stated to hold bytes, and
`&CStr` is left for where the bytes form is asked for or UTF-8 is not
shown. Nothing is assumed: a run is UTF-8 only where every source of
its elements is seen and is well-formed UTF-8.

**Intents.**

- `TypeDefinition::Run { element, terminated, utf8 }`. A terminated run
  of 8-bit elements that is `utf8` holds, before its zero, well-formed
  UTF-8. Nothing else about it changes: its last element is the zero,
  its elements are read by index as before and are bytes of the
  encoding, not characters, and `Measure` counts the elements before
  the zero. A run that is `utf8` and not terminated, or not of 8-bit
  elements, does not check. A `Text` of such a run whose bytes are not
  well-formed UTF-8 does not check, so the property holds of every run
  of the type: a borrow of one comes only from a `Text`, from a
  parameter of the same type, or is null.
- `TextEncoding`: `Utf8` or `Bytes`. What text is meant to be.
- `Claims::text`, a `TextEncodings`: the encoding of the program's
  text, with one for a function by name that replaces it there, and one
  for a parameter of a function by name that replaces both. With
  nothing stated it is `Utf8` everywhere. It lives in `Claims` because
  it is the same kind of thing as the rest of `Claims`: a statement
  about the program that the analysis does not trust, kept with the
  program so that every path to `infer_references` (a frontend, a
  program read from JSON, a tool) carries it without a new argument,
  and checked against the program before anything is done with it.
  `Bytes` asks for less and is always granted. It is a choice, not a
  limit: nothing is refused because of it.

**Evidence.** The terminated parameters are found as in §2.4b. Among
them the UTF-8 ones are the greatest set such that, for each parameter
in it:

- its encoding in `Claims::text` is `Utf8`;
- every call gives it a `Text` whose bytes are well-formed UTF-8, a
  parameter of the caller that is in the set, or null;
- every parameter it is passed on to is in the set.

A terminated parameter that was asked to be UTF-8 and is outside the
set stays a terminated run of bytes, and is reported as a fallback with
the reason `Encoding`: one of its sources is not well-formed UTF-8, or
it shares text with a parameter that holds bytes. A source that is not
seen (a function code outside the program calls, an address held in a
global or returned by a call) already leaves the parameter an address
(§2.4, `Uncounted`, `CallerAddress`), so no run is called UTF-8 on the
word of a caller that is not seen, and no conversion that could fail is
needed where a run is made. A checked conversion at such a boundary,
failing with the place in the source, is what would let those
parameters be text; it is not built.

**Rendering.** A borrow of a UTF-8 run is `&str`, and `Option<&str>`
when it may be null. `Text` is a string literal, with every byte
outside printable ASCII written as an escape. `Measure` is `s.len()`,
which counts bytes as the source did. An element is read as the source
read it, a byte converted to the frontend's element type; since a
`&str` does not hold its zero, the element at the index equal to the
length is zero, and an index beyond that stops the program as it does
in a slice. That read is one function the crate holds once, where it is
used:

```rust
fn text_element(text: &str, index: usize) -> u8 {
    if index == text.len() { 0 } else { text.as_bytes()[index] }
}
```

This is chosen over leaving a parameter `&CStr` whenever its zero might
be read: the usual loop over text in C (`while (s[i])`) reads the zero,
no index is known in general not to reach it, and so nearly every
parameter that reads its text would otherwise stay `&CStr`. `&CStr`
remains for what is stated or found to be bytes. A UTF-8 run is not
passed to a function the program does not define: such a call leaves
the pointer an address, as before.

**Setting it.** A frontend or a tool writes `Program::claims.text`
before `infer_references`. For C, `uast-rustgen` takes a
`TextEncodings` in `compile_c_set_crate_encoded` and
`lower_c_set_encoded`; the entry points that take none ask for UTF-8
throughout. `COptions` is left as it is, since a field added to it
breaks every caller that writes it out in full. A command line would
state it as `--text-encoding utf8|bytes` for the program and
`--text-encoding-for FUNCTION[:PARAMETER]=utf8|bytes` for a function
or a parameter; `uast-to-rust` does not have these yet, and translates
text as UTF-8.

**Not built: an owner of text.** `String` needs an owner of a
terminated run, which §2.4b does not make: memory the program allocates
and fills is an owned run of bytes (`Vec<T>`). To make it `String` the
analysis must see the whole of how the run is filled: roles for the
functions that copy and join text (`strcpy`, `strcat`, `strdup`,
`snprintf` in C), each a source whose bytes are those of text already
shown to be UTF-8, and no element written singly unless the value
written is shown to keep the run well-formed. That is a tranche of its
own.

### 2.4d Types with methods (tranche 5; members, constructors, finalizers of variables and plain C++ classes implemented)

Nothing here is inferred: a frontend states which functions belong to
which type, and the checker holds it to what it states. A function that
is a member is still a function, called by its name as before, so the
table changes how a program is written out and nothing about what it
computes; only a finalizer adds behavior.

**Intent.** `Program::members` is a list of `Member { of, function,
name, role }`: the function named `function` belongs to the record
`of` under the name `name`. The table is beside the types and not in
them, with a serde default, so no program built without it changes and
no match on `TypeDefinition` breaks. The roles (`MemberRole`):

| Role | What the function is | Rust |
|---|---|---|
| `Method` | called on a value of the type: its first parameter is a borrow of `of`, or an address where no reference has been made of it yet | `impl T { fn name(&self, ..) }`, `&mut self` where the borrow writes |
| `Initializer` | a `Method` that gives a value of the type its first state: called on a value that holds the type's zero before anything else uses it, and gives nothing | a method; `Program::construct` makes a `Constructor` of it |
| `Destructor` | a `Method` the program itself calls on a value as the last thing done with it | a method; `Program::finalize` makes it the `Finalizer` where its calls are a finalizer's |
| `Associated` | belongs to the type and is called on no value | `impl T { fn name(..) }` |
| `Constructor` | an `Associated` function that gives a new `of`, or a new owner of one | `impl T { fn new(..) -> T }` |
| `Finalizer` | run on a value of the type when its life ends: one parameter, a borrow of `of` that always reaches one, and no result | `impl core::ops::Drop for T` |

The checker's rules: `of` is a record; `function` is a function of the
program and a member once; the names of one type's members differ; a
`Method`, an `Initializer` and a `Destructor` take first a borrow of
`of`, or an address; a `Constructor` gives `of` or a new owner of one;
a `Finalizer` is as the table says, its borrow one that reads or one
that writes (tested, `uast-rustgen`, `tests/borrows.rs`,
`a_finalizer_that_only_reads_its_record_checks`). What else the table says of an
`Initializer` and a `Destructor` (that it gives nothing, that it is
the last thing done with a value) the checker does not hold them to:
it is what `construct` and `finalize` ask of them, each leaving as it
is a member that does not have it, `construct` saying why (tested,
`uast-rustgen`, `tests/borrows.rs`,
`what_the_checker_holds_an_initializer_and_a_destructor_to_is_a_method_s_first_parameter`).

**Rendering.** Members are written in one `impl` block after their
type. A call of a member is `T::name(..)`; a call of a method whose
receiver argument is a borrow of a place, or a variable that already
holds such a borrow, is `place.name(..)`. The receiver is `&self` or
`&mut self` when it is a borrow that always reaches a value and the
function neither assigns nor binds its name again; otherwise it stays
an ordinary first parameter, and the function is still in the `impl`.
The zero of a record that has members is written out field by field
(`T { a: 0, b: 0 }`) where every part has a zero Rust can write, and not
as `core::mem::zeroed()`, so that it needs no `unsafe`; a program that
reads the record by its fields sees no difference. A known limit, of
every record with bytes between its fields, with members or not: Rust
guarantees those bytes in neither form, since they are no part of a
value, which a move or a copy of it at its type does not keep (the
standard library says so of `MaybeUninit::zeroed`, which
`core::mem::zeroed()` is made with), and where the record is written out
they are not zero in practice either. So a program that reads them
through an address, as a copy of a record byte by byte does, reads in
the evaluator the zeros its memory holds, and in Rust what Rust does not
define. The semantic `Zero` does not record whether the source language
zero-initialized the object (static storage, `= {}`, value-initialization)
or a lowering made it only to fill it at once, as it makes the object a
C++ constructor fills, whose bytes between fields C++ leaves
indeterminate; so whether those bytes are owed zero cannot be decided
from it yet. Where
such a value is an operand, as a field of it read in a condition, it is
in parentheses, since Rust reads no struct written out there (tested,
`uast-rustgen`, `tests/borrows.rs`,
`members_are_written_with_their_type`). Which records have members
or a finalizer, and which types hold an owner, are read from the
program once for its rendering (`Owners`), and a zero written as
`core::mem::zeroed()` is not first written out field by field, so that
the zeros of a record that holds many records with members are written
in time near linear in them (tested, `uast-rustgen`,
`tests/borrows.rs`,
`records_with_members_held_by_a_zero_written_often_are_written_in_time_near_linear_in_them`). A
record written with some of its fields is `T { a: x, ..zero }`, but
for a record with a finalizer or one that holds an owner, whose fields
left out are each written as their zero (`T { a: x, b: 0 }`): `..`
would make a second value, which Rust would end, and could not move an
owner out of a value with `Drop` (tested, `uast-rustgen`,
`tests/borrows.rs`,
`a_record_with_a_finalizer_written_in_part_is_one_value`); the fields
left out are found in a set of the names given, made once, where each
declared field scanned those given (tested,
`a_record_of_many_fields_written_in_part_is_written_in_time_near_linear_in_them`,
four times as many fields, half of them given, written in less than
eight times as long, where it took ten).

**Constructors from initializers (`Program::construct`).** Languages
whose constructors fill an object where it stands (C++, Objective-C,
Python's `__init__`) lower one to a method, stated an `Initializer`.
Where the method's first parameter is a borrow of the record that
writes and always reaches one, each variable of a function bound to the
record's zero and filled by the method in the next statement, with
nothing else of the variable used there, is bound to what a new
function gives (a variable of the top-level body is filled where it is
bound, and nothing is said of it). That
function takes the method's other parameters, binds a variable to the
zero, runs the method on it and returns it; it is a `Constructor` of
the record named `new` (`new_2`, ... beside others). The function's
variable ends when it returns, so this is done only where the method
holds the borrow it is given for the call alone: it reads and writes
through it (and measures or resizes a run there), and passes it, or a
borrow of a part of what it reaches, only to a parameter of a function
of the program that holds it so too (a fixed point, so a method that
passes it on to itself holds it so). A method that keeps it in a
record, a global, a value it gives, or passes it to what the program
does not define, makes no constructor, and its values are filled where
they are bound (tested, `uast-rustgen`, `tests/borrows.rs`,
`an_initializer_that_keeps_its_borrow_makes_no_constructor`). The
value is then the same wherever it was filled. Each initializer that
fills a variable and of which no constructor is made is given back by
`construct` (and by `infer_references` with its own reports), by its
function and its member's name, with why: it does not take such a
borrow first, takes its other parameters otherwise than plainly by
position, or gives a value (`InitializerShape`); it may keep the borrow
(`BorrowKept`); its record holds an owner, at any depth, and has no
finalizer, so no function gives a value of it back, since only a value
with a finalizer is moved out of the variable a function returns
(`OwnerHeld`; tested, `uast-rustgen`, `tests/borrows.rs`,
`an_initializer_of_a_record_that_holds_an_owner_nested_deep_makes_no_constructor`,
two records deep and a hundred); it takes an owner, which the new
function would have to hand on (`OwnerTaken`). What holds an owner is
found once for the program, from the parts that are owners up to each
type that has them (`Owners`), not read again for each initializer
(tested, `uast-rustgen`, `tests/borrows.rs`,
`initializers_of_one_record_make_constructors_named_in_turn`, with
initializers that take a borrow that reads, one that may reach nothing,
and a parameter with a default; an initializer that takes an address
first fills no variable, and nothing is said of it).
These are read once, before anything is made, and the others make
their constructors, each function named apart from every name of the
program, a parameter's or a variable's among them. The program is then
checked once with them all, and only where that fails is each kept
with a check of its own, in the order of their names, the rest given
back (`ConstructorUnchecked`; no program is known to reach this, since
what is read first is meant to be all the check holds the made program
to, and the check stays as a guard against a gap between the two)
(tested, `uast-rustgen`,
`tests/borrows.rs`,
`an_initializer_of_which_no_constructor_is_made_is_said_and_leaves_the_others`). The method stays, for a value filled where it stands: a
field of another record, or the place a caller gives. Nothing is made
of an initializer no variable is made by. `infer_references` runs this
once the pointers are references.

**Finalizers.** A value of a type with a finalizer is not copied: like
a record that holds an owner it has one holder (`Program::holds_owner`,
however deep in the value the owner is; tested, `uast-semantic`,
`tests/check.rs`, `a_record_that_holds_an_owner_nested_deep_is_not_copied`,
a hundred records down, where only sixty-four were looked at). The
check and the inference read which types hold one once, from the
program's types (`Owners`), and not by a walk of a value's parts for
each value read whole or allocated (tested,
`a_record_of_many_fields_read_whole_many_times_is_checked_in_time_near_linear_in_them`,
four times as many fields read whole four times as many times in less
than eight times as long, where it took thirteen). `Program::simplify`,
which leaves as it is a body that makes a value with a finalizer, reads
which records have one once, not by a scan of the members for each
call that gives a record (tested, `uast-semantic`, `tests/simplify.rs`,
`calls_that_give_records_of_many_with_finalizers_are_simplified_in_time_near_linear_in_them`,
four times as many in less than eight times as long, where it took
eleven).
The finalizer runs once, when the holder's life ends. A frontend lowers
a C++ destructor, a Swift `deinit` or a Rust `Drop` to it and does not
call it itself.

Built so far: a value held by a variable of a function, from where it
is made to the end of the variable's scope. The finalizers of a scope's
variables run in the reverse of the order they were bound, at the end
of the scope and before a `Return`, `Break` or `Continue` that leaves
it, after the value a `Return` gives is computed. The checker refuses
the rest, so that nothing ends a different number of times in the
evaluator and in Rust: a value with a finalizer is made only as what a
`Let` in a function binds or a `Return` gives (so one made for nothing,
which Rust would end at once, is not written); it is moved only out of
the variable that holds it, whole, where the function returns it
(`Return` of a `Move`), and the caller's variable then ends it (the
variable the name is of where the `Return` stands: an owner of the same
name bound in a scope inside hides the variable with a finalizer, which
then ends as the function returns; tested, `uast-rustgen`,
`tests/borrows.rs`, `a_constructor_moves_out_a_value_with_a_finalizer`); its
type is no field, element, parameter or global and nothing owns it; and
a function with a label holds none. The evaluator writes the calls out
before it runs the program (`uast-eval`, `machine::finalizers`). In
Rust the finalizer is a method of the `impl` like any other, and
`impl core::ops::Drop for T { fn drop(&mut self) { self.name() } }`
calls it; the trait is named by its path, since a record of the
program may be named `Drop` (tested, `uast-rustgen`, `tests/borrows.rs`,
`a_record_named_drop_hides_no_finalizer`).

**Finalizers from destructors (`Program::finalize`).** A frontend that
writes out where each value ends (as `uast-cxx` does, which calls a
destructor everywhere C++ ends an object) states the method it calls a
`Destructor`. It becomes the record's `Finalizer`, and its calls are no
longer written, when they are exactly the calls a finalizer runs: it
takes one borrow of the record that always reaches one and gives
nothing; every variable that holds the record is ended by a call of it
at the end of the variable's scope, the last bound first, and before
each `Return`, `Break` or `Continue` that leaves the scope, where the
`Return` gives a literal, a zero, or a variable of the function, in
a scope open at the `Return`, whose address is not taken and which is
not borrowed, moved, measured or resized (so no call changes it; a name no variable in scope has
there is a global's, though the function binds it elsewhere); no
variable whose address the function takes is bound after a variable of
the record while that one's scope is open (the destructor may reach it
by the address, and a finalizer would run once it has ended, where the
call ran before: tested, `uast-rustgen`, `tests/borrows.rs`,
`a_destructor_that_may_reach_a_later_variable_stays_called`); no variable that has a finalizer already and was bound later ends
in the same place (it would then end first, where it ended after); it
is called and named nowhere else; no function that holds the record
binds a name twice; and the program then passes the checker's rules
for a value with a finalizer. A variable holds the record where its
`Let` states it, or, stating no type, binds a call of a function or of
an interface method that gives it (`Program::returns`). Otherwise it
stays a method the program calls, and the program is as it was
(tested, `uast-rustgen`, `tests/borrows.rs`,
`a_destructor_stays_called_where_finalize_finds_what_it_asks_for_missing`;
a `break` to an outer loop, with each variable of the two scopes it
leaves ended before it, leaves them as a finalizer would:
`a_destructor_ended_before_a_break_that_leaves_two_scopes_is_a_finalizer`). A
program that does not check is left as it is (tested, `uast-rustgen`,
`tests/borrows.rs`,
`a_program_that_does_not_check_has_no_destructor_made_a_finalizer`).
What of the checker's rules the records' types and the values made of
them show is read once, before any check, and declines a destructor:
its record is a part of a type, a global's or a parameter's type, or
made other than as what a `Let` of a function binds or a `Return`
gives, or a function with a label holds it. The program is then checked
once with every finalizer made, and only where that fails is each kept
with a check of its own (tested, `uast-rustgen`, `tests/borrows.rs`,
`what_the_check_refuses_of_a_finalizer_is_declined_before_it`). The
destructors are tried in the
order of the members, again until a round makes no finalizer, since
one may be a finalizer's only once another called after it is. Each is
tried alone, while every other is still called: so two destructors
whose records' variables one function binds in one order and another
in the other stay called, both, since each finds the other's call
ending the block where its finalizer would run after it, and a
destructor that stays called keeps called each whose record has a
variable bound after one of its own in a scope (tested, `uast-rustgen`,
`tests/borrows.rs`,
`destructors_of_records_bound_in_both_orders_stay_called`). A known
limit: both would end as Rust ends them were they made finalizers
together, which asks for the set made at once to be found, and is not
built. `infer_references` runs this before `construct`,
whose constructor for a record with a finalizer moves its variable out.

Not built: a value with a finalizer that is moved anywhere but out of
the function that made it, passed by value, held in a field or an
element, or owned (`Box<T>`, `Vec<T>`), where the finalizer must run
when the holder is released or written over.

A known difference, where the program stops: an `Index` outside its
array, list or run, or a `Target` of a reference that reaches nothing,
stops the program, and the evaluator then runs no finalizer, where the
Rust stops with a panic that unwinds, as the crate written asks for no
other (`panic = "abort"`), and so runs the `Drop` of each value with a
finalizer in scope (and aborts where one panics again). A `Finalizer`
stated by a frontend had this from the first; `finalize` gives it to
the destructors it makes finalizers, whose calls, written, ran neither
in the evaluator nor in Rust on that path. C and C++ reach these stops
only through what they leave undefined (an index past the end, the
target of a null pointer), which the Rust reader of either takes for
no program's meaning, so a program of defined behaviour never shows
the difference; a frontend whose language defines them as an error the
program may survive would ask for the evaluator to run the finalizers
in scope there too.

**C++ classes (`uast-cxx`, implemented for plain classes).**
`uast_cxx::lower::lower_classes` is `lower` with classes kept. The
lowering itself is unchanged: an object's members are still read and
written at their offsets and `this` is still an address. What changes
is what is stated, which the semantic layer then checks as it checks C:

- A class whose layout is that of a record of its fields is held as
  that `Record` in place of a block of bytes: it has no bases, no
  virtual functions and no bit-fields, its fields are scalars, such
  classes and arrays of them, and the record's size and field offsets
  are the class's (checked against the Itanium layout, or the class
  stays bytes). A class in a namespace or made from a template is
  named by its spelling (`geo__Vec3`, `Box_int_`).
- `Claims::targets` says what each parameter that is an address
  reaches: `this`, a reference, a pointer, a class passed by value, and
  the place a class returned by value is built in.
- `Program::members` names each member function of a kept class.
  A function called on an object is a `Method`, a static member
  function `Associated`. A constructor fills an object where it stands,
  so it is an `Initializer` named `init` (`init_copy`, `init_move` for
  the copy and move constructors), of which `construct` makes `new`
  for the variables made by it. A destructor is a `Destructor` named
  `destroy` that the lowering calls where C++ ends the object, of which
  `finalize` makes the class's `Drop` where every object of the class
  is a variable that ends with its scope. An overloaded operator is
  named as Rust names the operation (`add`, `add_assign`, `eq`).
- `Program::bind_addresses` binds each address taken where it is used
  to a name of its own, which is how `infer_references` follows one.
  It is a pass of the semantic layer, for any frontend that writes
  `f(&x)` as it stands.

`infer_references` then makes `this` `&self` or `&mut self`, the loads
and stores at offsets field accesses, and a local object a variable
used in place. What it does not see to be a reference stays an address
and is reported: `*this` returned as a reference, an element of an
array member at an index that is not a constant, a local returned
through the caller's place, two arguments that reach one object.

What keeps a destructor a method called where C++ calls it: an object
of the class that is a member of another object, a temporary, an
argument passed by value, or a variable of a block that is neither a
branch nor a loop's body (the lowering writes such a block's statements
into the block around it, so its objects end before that block does).
A class returned by value is still built in the place the caller
gives, an `&mut T` parameter, and not returned.

Not built: classes with bases or virtual functions as records (they
stay bytes with the lowering's tables), a class returned by value as a
value, and `uast-to-rust` reading C++ through `uast-cxx` (it reads the
C-like part of C++ through the C frontend).

**Base records.** A record whose first field is its base record states
that with `Member`s of the base called on a borrow of that field; no new
intent is needed.

### 2.4e Interfaces (tranche 6; borrowed references to interfaces and C++ classes of pure virtual functions implemented)

An interface is stated, never inferred from how a program calls: which
function runs for a call through one is a fact of the source language.

**Intent.** Three things, each language-neutral:

- `TypeDefinition::Interface { name, methods }`, each method an
  `InterfaceMethod { name, function, parameters, return_type }`.
  `function` is the name the method is called by: a
  `Call { function, arguments }` whose first argument is the receiver.
  No function, declaration or global of the program has that name.
  The first of `parameters` is the receiver: a borrow of the interface
  that always reaches a value, one that writes where the method may
  write the value it is called on.
- A reference to the interface is a `Reference` to
  `Access { target: Aggregate(interface), hold, nullable }`: it reaches
  one value of some record that implements the interface, and which
  record is a matter of the reference and not of its type. No variable,
  field or element holds an interface itself, nothing reads the target
  of such a reference as a value and no field is reached through it:
  all that is done with it is to call the interface's methods, lend it
  on, and compare it with the zero of its type when it is `nullable`.
- `Program::implementations`, a list of `Implementation { interface,
  of, functions }`: the record `of` implements `interface`, and
  `functions[i]` is the function of the program that is method `i` for
  it. That function takes a borrow of `of` that always reaches one
  (one that writes only where the method's receiver does), then the
  method's other parameters, and gives the method's result. A record
  implements an interface once. The function is usually a `Member` of
  `of` as well.

A reference to an interface is made by `Borrow { place, value_type }`
where `place` is a value of a record that implements it: the one point
where the record is known and from which it is carried. It is lent on
by a `Borrow` of the target of another reference to the same interface.
A call of an interface method runs the implementing function of the
record the receiver was borrowed from, on a borrow of that value.

Nothing is said about how a value knows its record. A language that
keeps it in the object (C++, Java, C#, Swift classes) and one that keeps
it beside the address (Go, Rust) lower to the same statement.

**Checker.** An interface has a name of its own and methods whose names
and whose `function`s differ; a method's parameters have names that
differ, none the name of anything the program calls, as a function's
parameters have (`Program::name_variables_apart` gives one that has a
name of its own); an implementation names an interface and
a record, and one function per method with the signature above; a
`Borrow` to an interface reference is of a record with an implementation
or of another such reference's target, and a borrow that writes is made
only from a place that may be written; the target of a reference to an
interface is not read, addressed or reached into; no reference owns an
interface; the address of a method is not taken.

**Layout.** A reference to an interface takes sixteen bytes aligned to
eight (`Program::layout`): the address of the value and, beside it,
which implementation it was lent as, as Rust's `&dyn` is. Every other
reference to an access takes eight.

**Evaluator.** A reference to an interface is the address of the value
with the number of its record's implementation above it: one more than
where the implementation is among the program's, above bit 64, past
every bit an address has, put there by the `Borrow` that made it. A
`Borrow` of what a reference reaches, as a reference that may reach
nothing, gives one that reaches nothing where the first does, wherever
the first is held (a variable, a field, an element), and reads it once:
the number is put above an address, not above none (tested,
`uast-rustgen/tests/interfaces.rs`,
`what_a_held_reference_that_reaches_nothing_lends_as_an_interface_reaches_nothing`).
Memory holds it in its sixteen bytes; a global that holds a reference,
to an interface or not, is read from its block and set through it, as
one that holds a number is, so that one that reaches nothing tests null
(tested, `uast-rustgen/tests/interfaces.rs`,
`a_global_holds_a_reference_that_reaches_nothing`). No count of implementations is
taken for another: the number has the 63 bits the evaluator's integers
leave above an address, more than a list of implementations in memory
has entries, and a `Borrow` whose number had no room would stop the
program where it ran (`interfaces::mark`). Before the program runs,
each method is written out as a function of its name that calls the
implementing function for that number on the address (`uast-eval`,
beside the pass that writes out finalizers, which reads what a call of
a method gives as it reads a function's, so that a value with a
finalizer a method gives is ended where the variable bound to it ends,
stated or not: tested, `uast-rustgen/tests/interfaces.rs`,
`a_value_a_method_gives_is_held_as_a_function_s_is`, which also has a
destructor left one where a function binds its record from a method
and does not end it there, or ends it before what a method gave
another). A reference with no such
number calls nothing and stops the program, as reading through a null
reference does. Tested by `uast-eval/tests/interfaces.rs`, with 65,537
implementations, the last two lent, passed, and held in a record and in
an array.

**Rendering.**

| Semantic | Rust |
|---|---|
| `Interface` | `trait I { fn name(&self, ..) -> R; }`, `&mut self` where the receiver writes |
| `Implementation` | `impl I for T { fn name(&self, ..) -> R { T::f(self, ..) } }`, where `f` is the member the function is, or the function called with `self` |
| reference, borrowed | `&dyn I`, `&mut dyn I`; `Option<..>` when nullable |
| `Borrow` of a record | `&value` / `&mut value`, which Rust makes a `&dyn I` where one is expected |
| `Borrow`, as a reference that may be null, of what a reference `q` that may be null reaches: a record, or the interface where the borrow writes | `q.map(\|lent\| lent as &dyn I)`, `q.as_deref_mut().map(\|lent\| lent as &mut dyn I)`: inside an `Option` Rust makes no `&dyn I` of a `&T`, and lends a `&mut dyn I` on for no shorter than it was made for |
| call of a method | `receiver.name(..)` |
| call of a method whose name a value has whatever its type (`into`, `try_into`, `clone`, `clone_from`, `to_owned`, `clone_into`, `as_ref`, `as_mut`, `drop`, and `simd_into` of the `fearless_simd` prelude, which the crate imports where its vector operations are carried out by it) | `I::name(receiver, ..)`; a receiver lent to write that another argument reads is lent after the others, as for any call written by its path below (tested, `an_interface_method_called_by_its_path_lends_its_receiver_after_the_other_arguments`) |
| call of a method on a `Borrow` of a record, written where the record is known | the implementing function, called on the value |
| call of a member whose name is another function's method in a `trait` its record implements, or one a value has whatever its type | `T::name(value, ..)` |
| call written by its path whose first argument lends a place (a variable, or a part reached by fields and references) to write that another argument reads | `{ let argument = ..; T::name(&mut place, argument) }`, each variable named apart from the arguments and from what the call is written by (tested, `a_function_named_argument_is_not_hidden_by_what_is_evaluated_first`): the other arguments first, in order, then the borrow, which `value.name(..)` makes only once they are evaluated and a borrow written as an argument holds from where it is written; lending the place does nothing else, and where no other argument may write a reference on the way to the place the place is the same after them, so the program computes the same (tested, `a_member_called_by_its_path_lends_its_receiver_after_the_other_arguments`, `a_place_reached_through_a_reference_another_argument_may_write_is_not_lent_last`, `a_reference_another_argument_compares_with_null_is_read_not_written`, with the reference lent present and absent). A reference the variable is, or that lies in it, is written by naming the variable: by a borrow that writes, a move, a resize or an address of a place holding it, or by passing on the reference the variable is, to a call or into a value made of it, where naming it only to read it, as compared with null, writes nothing. Where the variable is a global, or the function lends it, or a part of it, to write or takes its address anywhere, and for a reference that lies where another reference reaches, another name may reach it too, bound before the call, and any call may write it (it may be given that name, or a global may hold one), as may a move or a resize of a place such a name reaches (tested, `a_place_another_name_reaches_is_not_lent_after_a_call_that_may_write_it`, `the_reference_a_variable_is_may_be_written_through_a_borrow_of_it_held_apart`, where an argument that reads through the other name, or calls a function where nothing holds the variable apart, still lets the place be lent after it). A known limit: a call given nothing that writes, where no global holds anything that does, writes nothing a reference reaches, and what an owner on the way reaches is reached by no other name unless the function lends a place on the way; the lowering does not show either, and refuses such a call |
| the same call where another argument may write a reference on the way to the place | refused, with why: the program lends what the reference reached before that argument runs, which Rust can lend neither after it (it may be another place) nor before it (two borrows that write would be held at once); one that swaps the owners of a record and so moves what one reaches gives 27 in the evaluator and gave 71 when lent last, given the record by its name or by a borrow of it bound before the call, the place reached through a field of the record or through a reference to it that may be null and that another argument compares with null; one that swaps an owner with another through a borrow of the variable that is the owner, bound before, gave 71 for the 37 the program computes (tested, `a_place_reached_through_a_reference_another_argument_may_write_is_not_lent_last`, `a_place_another_name_reaches_is_not_lent_after_a_call_that_may_write_it`, `the_reference_a_variable_is_may_be_written_through_a_borrow_of_it_held_apart`) |

`value.name(..)` is Rust's choice among the methods of that name in
reach of the value, made by how much of the value each borrows before
whose it is: a `trait`'s `&self` method is taken before the record's
own `&mut self` one, and a method of `Into` or `TryInto`, which every
type implements, before an `&self` method called on a `&mut dyn I`. A
call is of the function the program names, so where another method of
the name is in reach it is written by its path (tested,
`interface_named_alike.cc`: a `const` override `get` beside a member
`get` that writes, `size` overloaded, and members and methods named
`into` and `clone`; `uast-rustgen`, `tests/interfaces.rs`,
`a_member_named_as_a_method_of_the_simd_prelude_is_called_by_its_path`).

A method's parameters are written under their own names in the `trait`
and in each `impl`. A global of the same name is given another name in
the Rust, as it is for a parameter of a function: a parameter does not
hide a `static`.

An interface or a record named as something Rust's prelude gives every
module (`Drop`, `Option`, `Some`, `None`, `Box`, `Vec`, `String`,
`Clone`, `Copy`, `Into`, `From`, `Iterator`, and the rest of it) is
given another name in the Rust, with `_` added, so that the Rust
written out, which names those, does not name the program's item
instead (tested, `uast-rustgen`, `tests/interfaces.rs`,
`no_record_or_interface_hides_a_name_of_the_prelude`: an interface
`Drop` beside a finalizer, and a record `Option` beside a reference
that may reach nothing). A function, variable, parameter or field named
as a value of the prelude the Rust writes or a pattern may match
(`Some`, `None`, `Ok`, `Err`) is given another name likewise, and an
owner that ends is ended by `core::mem::drop`, named by its path, so
that a function of the program named `drop` is not called in its place
(tested, `uast-rustgen`, `tests/borrows.rs`,
`a_function_or_variable_named_as_a_prelude_value_hides_none_of_it`).
So is a name Rust keeps for itself and no raw identifier may spell
(`self`, `Self`, `super`, `crate`, `_`); a keyword is its raw identifier
(`r#type`), which no other name is spelled as. The other name is the
name with `_` after it, as many as make it no name the program gives
anything, so that it is spelled apart from every variable, parameter,
field, function and global, in whatever scope: `Some` beside `Some_`,
`self` beside `self_`, `_` beside `__` are each still their own (tested,
`uast-rustgen`, `tests/c_compile.rs`,
`a_name_rust_keeps_is_spelled_apart_from_every_name_of_the_program`,
which runs as the C program does). A function the system defines that
is so spelled keeps its own symbol, `#[link_name = "Some"]`, which calls
and addresses reach through the Rust spelling, and a constant of the
system's is taken from `libc` by its own name, `pub use libc::None as
None_` (tested, `a_system_function_spelled_apart_keeps_its_symbol`,
linked with a library that defines both `Some` and `Some_`). The
program's own functions keep no symbol of their own: none is written
`#[no_mangle]` or `#[export_name]`, and an exported function is a `pub`
item of the crate under its Rust spelling.

Dispatch is dynamic (`dyn`) wherever the record is not known where the
call is written. A parameter that is always passed one record could be
a type parameter (`impl I`); that is a later refinement and changes no
statement.

**Interfaces a lowering wrote out (`Claims::dispatchers`,
`Claims::tagged`).** A frontend whose lowering already wrote its own
dispatch, over addresses, states what that dispatch is, and
`infer_references` makes it the statement above where the program bears
it out. Nothing of this is specific to a language.

- `Claims::tagged` says of a record that it implements an interface and
  that each of its values holds a number, the record's own among those
  of the interface, in its first field (64 bits).
- `Claims::dispatchers` says of a function that it is a method written
  out: it takes the address of a value of some record of an interface
  (or of one stated record), reads the number, and calls the function
  that is the method for the record of that number on the same
  arguments.
- `Claims::targets` says a pointer reaches the interface, as it says of
  any other target.

A stated dispatcher is read, not trusted (`references::Dispatch`). Its
body must be exactly: the number loaded from where its first parameter
points; then, for each number, one call of one function on the
dispatcher's own parameters in order, whose result it returns; then
statements that name neither the parameter nor the number. Every record
stated to implement the interface must have its call, every call must
be some stated record's, and each record must have the stated field
first. A dispatcher that is not this is an ordinary function, and since
it loads through its parameter, which an interface does not allow, the
pointers passed to it stay addresses.

For one that is, the inference treats its first parameter as a
candidate reference to the interface like any other parameter, with
three additions: the load of the number is a use a reference bears; the
pass of the parameter on to each record's function is a pass of a
borrow of that record; and the address of a record stated to implement
an interface may be passed where a reference to the interface is
taken. Everything else is the fixed point of §2.2: a dispatcher whose
parameter falls (a caller passes an address that is no reference, or
null where no test has found it) stays a function, and what is passed
to it stays an address. A dispatcher's other parameters and the same
parameters of the functions it calls are made the same kind of
reference, writing or nullable where any of them is, or none is one.

Where a dispatcher stands: the interface gets a method called by the
dispatcher's name, with the dispatcher's parameters as the inference
typed them; each stated record gets an `Implementation` of the
functions the dispatchers called for it; a record's address passed for
the interface becomes a `Borrow` of the record as the interface; and
the dispatcher's function is dropped, its calls now calls of the
method. A dispatcher stated of one record alone (a call the lowering
could not prove was not virtual) has one call, and each call of it
becomes a call of that function. A declaration that only the functions
dropped called (what a dispatcher runs for a number no record has) is
dropped with them. Where no dispatcher of an interface stands, a
function may still take a reference to the interface and call nothing
on it: the interface then has no methods, and each stated record
implements it with no functions.

*What is taken from the frontend and what is checked.* The dispatcher
finds a record by the number in the value, and does what the lowering
wrote for a number no record has (the C++ lowering stops the program);
a reference to an interface finds it by the record the value was
borrowed as. They agree where a value, when it is lent as the
interface, holds its record's number and keeps it. None of that is
taken from the frontend: the inference shows it, on the program with
its references made, for each interface apart, or does not make that
interface. It is asked of the interfaces the program with its
references goes by (`Dispatch::made`): those a method was made of, and
those of a record whose own dispatcher became a call of its function. A
record of an interface no dispatcher stands of is found by its number
as before, and nothing is asked of it. An interface no record is stated
to implement is among those asked of where a method was made of it: its
dispatcher does what it does where no number is found for every value
it is given, which only a value the program did not make reaches, so a
function the program exports, or whose address it takes, that takes or
gives a reference to it leaves the interface (`Exposed`, below), and
the other interfaces are made as before (tested, `uast-rustgen`,
`tests/interfaces.rs`,
`a_method_written_out_for_no_record_stays_written_out_where_a_caller_is_not_seen`).

*The number is the stated one wherever it is written*
(`Dispatch::unheld`): every write of such a field writes the stated
number, every value of such a record written out whole has it, and the
field is reached in no other way (not borrowed, addressed, moved or
measured). Where not, the interface of that record is not made, and
the variable the field is reached by is reported with its function
(`Renumbered`).

*A value lent holds its number* (`references::Numbered`). Every
`Borrow` that lends a stated record as its interface, and every
receiver of a call that took the place of a call of a dispatcher stated
of one record, is of a value shown to hold its number there. Three
kinds of value are shown to:

- A variable bound to its record's zero and given its number by the
  first statement after that names it, in the same list of statements:
  a write of the number to its field, or a call that passes a borrow of
  it, and nothing else of it, to a parameter that fills what it
  reaches. It holds its number from that statement to the end of the
  list, so on every path to anything after. A variable bound to the
  record written out whole holds it at once. Such a variable is bound
  once in its function, is never assigned, written whole or moved, its
  address is never taken, and its function has no `Goto` or `Label`.
- What a parameter reaches, where the parameter fills it: the first
  statement of its function that names the parameter writes the number
  through it, or passes it on to a parameter that fills, and only
  statements that run on to the next come before (bindings,
  assignments, writes and calls, as where a constructor's initializer
  of its base has an effect). It holds its number from that
  statement on, so a constructor may lend the object it is making and
  call a virtual function on it.
- What any other parameter reaches, where every call of its function
  gives it such a variable, what such a parameter of the caller
  reaches, or nothing. Every call is one the program holds (below).
  Where the function is the method of an interface for some record, the
  same is asked at each call of the method, of every argument but the
  receiver, which was lent as the interface and held its number there.

And nothing unwrites a number once written. No statement writes whole a
value that is, or has in it, a stated record: the record itself, a
record or array that holds one, or an element of a run of them. What a
reference to such a value reaches is not moved.

*A number is written only by a statement that names it*
(`references::Enclosed`). The statements above are all there is to
read only where nothing reaches a stated record as bytes: an address
reaches every byte of its block, at whatever offset is computed for
it, and what the program does not define may write what it is given. A
value is *guarded* when it is a stated record, has one in it, or has in
it a reference that reaches a guarded value or a part of one; a
reference to an interface reaches the records that implement it, and
one whose target is not known may reach any. A reference reaches a
part of a guarded value where it is borrowed from a variable that holds
one, and every reference of that type is then taken to. A value is
guarded for the interfaces of the records it holds or reaches so, and
for every interface where what it holds is not known. On the program
as it stands, however it came to have its references:

- no `Address` is of a variable that holds a guarded value (the checker
  already refuses the address of what a reference reaches);
- no guarded value is the value of a `Store` or of a `Load`;
- no function the program declares takes or gives a guarded value, none
  is given one as an argument it does not declare, and none is passed
  to a call through an address or given by one;
- no function that is exported, or whose address is taken, takes or
  gives a guarded value: its callers are not seen, and may hold an
  address of what they pass;
- no record whose fields overlap has a guarded field, which its other
  fields would write.

An index into a run writes no number either. Where the evaluator runs
it, a run reaches on to the end of the block it starts in and no
further back than its start; the number of a value shown to hold it is
the first thing in its block (the value is a variable, and the number
its first field), and no run starts there but one of the variable
whole, whose one element is the record.

A value reached any other way is not shown to hold its number: a member
of another object, an element of an array, a global, what an owner
holds, what a function returned. Where such a value is lent, or any of
the above does not hold, the interface of that value's record is not
made (each of them, where the value holds or reaches records of
several, and every one where what it holds is not known): the
inference runs again as if `dispatchers` and `tagged` stated nothing of
that interface, its dispatchers stay functions called with addresses
(a dispatcher written out for one record alone is a function of a
reference to that record),
the program does exactly what it did, and the value is reported with
its function and name, as `Renumbered` where its number is not held to
the one stated, as `Unnumbered` where it is lent and not shown to hold
its number, and as `Exposed` where its bytes are reached. What is no
variable is named by what it is: a record written whole with another
number by its record, what a function returns by the function, what a
call through an address returns by the variable that holds the
address, and an argument by the first variable it reaches, or else by
the first function it calls. One that reaches no variable and calls
nothing, as a record written whole or an owner made of one, is named by
where it goes: a value stored through an address by the address, and an
argument by the function it is passed to, or for a call through an
address, by the address (and where that names nothing either, by the
function it is in, or in the top-level body, which is no function, as
`top level`, which no program names anything). No report but the one
that says nothing is changed (`Unchecked`) is named by nothing. Every
value found is reported, and the
interfaces of all of them are left out together. With them are left
out, at once, the interfaces of the records that an address the next
inference makes without them reaches, and so on
(`references::Addressed`): where an interface is not made, its methods
take an address, so a value lent as it is passed as one, and so is what
each function that is its method for one of its records, as its
implementations list them, is given first. A method written out for one
record alone, which the inference dropped for the function it called,
is none of them: the next inference no longer takes it for a method,
and keeps it, and what it calls, a function of a reference to its
record (tested, `uast-rustgen`, `tests/interfaces.rs`,
`a_method_written_out_for_one_record_takes_no_address_where_its_interface_is_not_made`,
where the interface of a record held beside one it is given is made). A parameter given an address takes one at each call of its
function, and gives one wherever the function passes it, or a part of
what it reaches, on, or returns it; a function whose result is a
reference or an address, and no other, takes one in each value it
returns, and gives one wherever its result is passed on; a reference a
function binds is what it is bound to, and not every value a reference
of its type reaches (tested,
`a_reference_a_function_binds_reaches_what_it_is_bound_to_where_it_takes_an_address`).
An owner a function binds is bound to what it allocates, which no other
variable reaches, and the next inference keeps no borrow of it: there
it is an address wherever it goes, so where it is reached, each
function it is passed to takes one, what it is returned or bound as is
one, and the bytes it owns are reached (tested, `uast-rustgen`,
`tests/interfaces.rs`,
`an_owner_lent_as_an_interface_not_made_takes_what_it_is_passed_to_to_addresses`,
two inferences where the owner's other uses left a third to find the
interface of a record what it is passed to is given elsewhere). Those
bytes hold what its target holds, the records in it and what a
reference among them may reach, and not the values of its target that
a reference of its type is borrowed from elsewhere, which what it
allocates is none of (tested,
`an_owner_lent_as_an_interface_not_made_reaches_no_record_a_borrow_of_its_type_is_in`,
where the interface of a record that holds a value of the owner's
target, borrowed by a function of a reference to that target, is made).
A variable or a global that holds a value whose bytes are reached, and
no reference, reaches with them whatever a reference in it may reach,
any part of a guarded value of that reference's target that one is
borrowed from.
A function that is a method of
an interface for a record is what a call of the method may call, and
the method's own written-out form passes each function that is it what
it is given, and gives what each gives: so where a parameter of one
such function takes an address, so does the same parameter of every
other, and each call of the method gives one there; and what a call of
the method gives is an address where one such function's result is,
wherever it is passed on (tested,
`an_interface_not_made_leaves_those_a_method_s_other_versions_reach_in_one_more_inference`,
with a chain of interfaces two and four long, and
`what_a_method_gives_is_an_address_where_a_function_that_is_it_gives_one`).
An address is followed through
the arithmetic of addresses and through numbers it is converted to and
back from, and no further: a number, such as one made of null tests of
two parameters, is no address, and gives none to either (tested,
`a_number_made_of_null_tests_is_no_address` and
`an_interface_not_made_leaves_made_one_whose_object_a_null_test_reads`).
Where such an address is of a variable, a parameter given a value
whole or a global, the numbers of the records it holds or reaches are
reached as bytes, and their interfaces are left out (tested,
`what_a_function_is_given_by_value_has_its_bytes_reached_where_it_is_lent`); where it is lent as an interface, or given
where a method of one is, so is that interface. Each interface so left
out is reported by its name, with why (`InterfaceReached`), and the
next inference does not find it again (tested,
`an_interface_not_made_leaves_those_its_classes_hold_in_one_more_inference`
and
`an_interface_not_made_leaves_those_lent_through_a_parameter_in_one_more_inference`).
An address made from a reference read out of a record, an array or
memory, or given by a call through an address, is not followed back to
what it is of: where that is a record of another interface, the next
inference finds it, and the references are inferred once more. The
program's other interfaces and its other references are made as they
would be without the one: a reference of one type that reaches a part
of a variable's value lent as the interface left out and a part of a
record of another, or a variable that holds a record of each and is
never lent, leaves the other made (tested,
`an_interface_not_made_leaves_made_one_no_address_reaches`). Where the
value lent is a parameter's, the parameter takes an address, and so
does the function it passes the part to, at each call of it: where one
of those calls passes a part of a record of the other interface, that
interface is left out too, as the next inference would leave it
(tested,
`an_interface_not_made_leaves_out_one_whose_part_goes_where_a_parameter_s_does`). Each
interface, variable, parameter and function is read once, each value a
function passes on, returns or binds a reference to, and the calls of
each function or method once for each place of an argument that gives
or is given an address, however many functions are the method (tested,
`a_method_many_call_and_many_records_implement_is_read_once_where_it_takes_an_address`);
and where the result of a function or method is an address, the
functions it names are held to give one once, however many calls give
what is reached, and its calls are followed for where their results go
once, however many functions that are the method give one (tested,
`a_method_many_call_and_many_records_implement_is_read_once_where_it_gives_an_address`).

The program with its references made is checked before any of this,
so the reading above never meets what only an evaluator runs (a `try`,
a spread, a closure, an `invoke`, a bound method, an import, a
namespace or a dynamic class), which the checker refuses; a function
that holds one is read as lending anything, every interface, under the
construct's name. Where it does not pass with interfaces stated (a
frontend that states what the checker refuses, two methods of one name
for one), the checker says what each fault was found in: the
definition of a type, an implementation, a function, the top-level
body, or anything else. Where each is found in an interface (its
definition, that of a reference to it, an implementation of it) or in
a function that takes, gives, binds or lends one, calls a method of one
or is one, the interfaces so found are not made, each is reported by
its name (`InterfaceUnchecked`), and the rest is inferred again with the
others stated (tested, `what_one_interface_is_not_made_for_leaves_the_others`).
Where a fault is found in what no interface is, or the program does not
pass without the interfaces found either, no interface is made, each is
reported so, and the rest is inferred as if none were stated; where
that does not pass either, nothing is changed, and the one report names
nothing. The faults are so read once: the inference that follows does
not read its own again.

The second check reads the program as it stands, and not how it was
made. The inference itself takes the address of a variable only to lend
it for one call, to a parameter that does not keep it, with no
reference to the variable held meanwhile, which is not a way to write a
number between the statement that writes it and the one that lends the
value; a program that came with references of its own has no such
limit. The check costs the programs that lend the address of a stated
record's variable at all: they keep their dispatchers.

Tested (`uast-cxx`, `tests/classes.rs`): an object written over whole
after its constructor ran, one lent before its constructor ran, a
constructor that lends its object before it writes the number, and a
constructor that runs on one path only each leave the dispatchers and
are reported, where before the first three ran the record's function
for a value the dispatcher stops at; an object whose address is lent to
a function that writes the bytes there is reached by that address, so
that it is lent as no interface, and so is one another class's object
is made over in place (placement `new`, `interface_placed.cc`) and one
whose constructor, stated to reach nothing, writes another number
through the address it is given; a function that lends
what its parameter reaches is a function of `&T` where every caller's
object is made, and leaves the dispatchers where it is exported or is
given an object no constructor ran on. In a program of two interfaces,
a function of one that is exported, and a constructor of the other
that writes the number as what it read there, each leave that
interface's dispatcher and are reported, and the other interface, a
pointer that is neither's and a plain class's method on its object are
made as before; a dispatcher stated with no method name leaves both,
reported by their names, and the pointer and the method's object are
still references (`interface_two.cc`). A function that takes a
reference to an interface and calls nothing on it, in a program that
calls no virtual function through the interface, takes `&dyn` of a
`trait` with no methods that the class implements, and a plain class's
method still takes `&mut self` (`interface_unused.cc`). Tested on a program of addresses with
its dispatch written out (`uast-rustgen`, `tests/interfaces.rs`,
`a_number_written_where_no_statement_names_it_leaves_the_interface`):
a number written through the variable's address by a function of
addresses, the zero of the record written over the value, and a copy
of a global that holds another number each leave the interface, and
the program runs the function of the number its value holds. Tested on
programs that have
their references already (`uast-semantic`,
`references/numbered_tests.rs`), a value written whole after its number
(its zero, a global's copy) and one for each way to reach a number's
bytes: an address of the variable, of a part of it, and of a value that
holds a reference to it; such a value stored through an address or
loaded from one; a reference given to a declared function, as a
parameter or as one more argument, or to a call through an address; a
record whose fields overlap; a function exported, or with its address
taken; and a reference to a part of the record, held where an address
is taken or given to a declared function.

**C++ (`uast-cxx`, `lower_classes`).** A class is stated as an
interface when it has no bases and no data, every member function is
virtual and pure, and it declares nothing else but, optionally, a
destructor that does nothing (defaulted or with an empty body). A
class is kept as a record that implements it when that interface is its
one base and the rest is what a plain class has: the record's first
field (`tag__`) is the eight bytes where the layout keeps the tag, and
its other fields the members; a class with no data members is a record
of its tag alone (tested, `interface_stateless.cc`). Its constructors
do not run the base's, and its destructor does not run the base's: either would only write
the base's tag where the class's own is written next or nothing reads
again. What a constructor's initializer of the base evaluates still
runs, as one full-expression: the base is made from nothing, or copied
or moved from an object of the class or of one derived from it, given
bare or as the one item of a braced list, which the copy's reference is
bound to (tested, `interface_base_initialized.cc` and
`interface_base_braced.cc`). An initializer that would run anything
else (a conversion function of another class) leaves the class as
bytes, with the lowering's own dispatch, as a class that is no record
is: the lowering finds it, states it with why in `Lowered::declined`,
and lowers the program again with that class not kept, so that its
base is made as it is without the classes kept; and each class kept
as a record before it that holds it, as a member or as the elements of
an array, at any depth, is left as bytes with it and stated there too,
after it, as holding what it holds that stays bytes (tested,
`an_interface_base_made_by_a_conversion_leaves_the_class_bytes`). `Claims::targets` says a pointer or reference to the base
reaches the interface; the lowering's dispatcher for each virtual
function of the base is stated as a dispatcher of the interface, and
the one for a virtual function called on the derived class as a
dispatcher of that record; a derived class of which objects are made is
stated `tagged` with its tag. A dispatcher's parameters have the names
the virtual function declares, where it names each one differently, so
the method is read as the class was written. An object of such a class
copied by the copy the language gives it is copied member by member,
each member whole as its field's type (so that each load and store
reaches one field, whatever its width and the padding after or in it;
a `bool` as the byte it is in memory, as the lowering reads and writes
it everywhere, since the checker moves no Boolean through memory),
and without its tag: a copy that makes an object writes the class's own
number as a constant first, as a constructor does, and an assignment
leaves the number of what is assigned to; one written out member by member
(where a member has an assignment of its own) assigns no base stated
as the interface, as a constructor makes none. The number is so written
only as itself, and a class whose objects are copied is still a record
that implements the interface (tested, `interface_copied.cc`, with an
enumeration, a pointer and floating point members, each holding another
value in the object assigned to before, so that one the copy left out
would change what the program gives, and the pointer copied reaching a
number the area reads, so that a copy that wrote it null would too). A
class kept as a record with no interface of its own that holds such an
object, as a member or as the elements of an array, at any depth, is
copied so too, into what it holds, an array element by element: a copy
that makes an object writes the number of each such object it holds as
that object's class's constant, as the holder's constructor gives it, and
an assignment leaves those of what is assigned to (tested,
`interface_held.cc`, with a member and an array of two, each member of
each copy read into what the program gives and holding another value
in the object assigned to before, so that one the copy left out would
change what the program gives, where the copy 8
bytes at a time read and wrote the number of what was held, and left the
interface written out). The assignment of a class kept as a record that
is written out member by member, where a member has an assignment of
its own, assigns an array of such objects it holds so too, element by
element into each, the number of each left as it is (tested,
`interface_held_assigned.cc`, where the array assigned 8 bytes at a
time read and wrote each number, and each member with the padding
after it, so that the object assigned from stayed an address). An array indexed by a number in the source is
indexed by its offset, the number times the element's size, written as
one number, as a member's offset is. A class with a
`bool` member it reads through `this` stays bytes, copied or not: the
inference reaches no Boolean part by its byte (tested,
`interface_copied_bool.cc`, in the C++, the evaluator before and after
the references and the Rust). An
assignment written out as a function gives the object assigned to,
whose address it is: that address stays one, and so does the object,
so the interface is not made where one is assigned so (tested,
`interface_assigned.cc`).

An interface and the classes that implement it may be declared in a
namespace or made from a template, and named by their spelling as a
plain class is (`geo__Shape`, `Box_int_`), and an interface's
destructor may be defaulted (tested, `interface_scoped.cc`).

Left as bytes with the lowering's own dispatch, and tested to run the
same: a base with data members (`interface_kept.cc`), with a virtual
function that has a body (`interface_default.cc`), or with other
members; more than one base, and virtual bases (these three,
`interface_bases.cc`); and a class that is both derived from and
derived (`interface_derived.cc`). A program that deletes an object
through a pointer to its base (`interface_deleted.cc`), keeps pointers
to the base in an array, a field or a global (an array and a global,
`interface_stored.cc`), or passes
one that may be null to a virtual call without a test
(`interface_untested.cc`) has those pointers stay addresses, and with
them every object they may reach.

**Not built.** `dynamic_cast` and `typeid`: the lowering does not
lower either yet, and a program that uses one is an error that says so
(tested). References to an interface that own (`Box<dyn I>`),
which a heap object reached through a pointer to its base needs, and
with them a virtual destructor run through such a pointer; references
to an interface kept in fields, arrays and globals; a member object, an
element of an array or a global object lent as an interface, none of
which is shown to hold its number yet; dropping the tag
field from a record once nothing reads it; a method named as the
member that implements it where a class overloads a virtual function
(the trait's methods are numbered in the order of the dispatchers'
names, the members in the order they were lowered, so `get` of the
`trait` may be `get_2` of the `impl`; each is called by its own name).

**Cost.** What is asked of the interfaces at each call, borrow or
method (which interface method a name calls, the implementation of an
interface by a record, the implementations of an interface, a function
by its name, the dispatcher of a virtual function) is read once per
pass into a map, by the checker, the inference, the evaluator, the Rust
backend and the C++ lowering: a call costs the same whatever the
number of types and implementations, and in a program with no
interface it costs one lookup. The C++ lowering names each member of a
class, and each method of an interface, apart from the others of its
class by the next number after the last one given with the same name,
from the names kept as each is given, where each member scanned every
member of the program for each number tried (tested, `uast-cxx`,
`many_members_of_one_name_are_named_in_time_near_linear_in_them`, four
times as many members of one name in less than eight times as long,
where a quarter as many took sixty-eight times as long as a
sixteenth). The evaluator finds the function of each
finalizer so too, by its name in a map of the functions made once
(tested, `uast-eval`,
`the_function_of_each_of_many_finalizers_is_found_in_time_near_linear_in_them`,
four times as many written out in less than eight times as long, where
a scan of the functions for each took sixteen), and where the owners
in a value of each type lie, and where each field of a record that is
named lies, once for each record, from the offsets of its fields found
in one walk of them, where each field's offset was found by a walk of
those before it for each field named and for each value with owners
made or copied (tested, `uast-eval`,
`the_owners_in_a_record_of_many_fields_are_found_in_time_near_linear_in_them`,
four times as many fields made and read in less than eight times as
long, where it took sixteen). What it keeps of them is linear in the
types as well: each record or array keeps its own parts that hold an
owner, one step down, and only a type a value is made or copied of
keeps where all its owners lie, so that a chain of nested records,
each with an owner, keeps three entries for each record, where each
record in it kept every owner of those it holds (tested, `uast-eval`,
`the_owners_of_a_chain_of_nested_records_are_kept_in_memory_linear_in_them`,
119 and 479 kept for 40 and 160 records, where 821 and 12,881 were).
It lays out each record and array once for the lowering, from the
layouts it keeps of their parts (`ProgramLayouts`, which `uast-semantic`
gives any reader that asks of many types, and which holds the program
it answers for, borrowed while it is kept, so that no other program
can be asked of it: one cache given a program on each question gave
another program the layouts of the first, tested,
`a_cache_of_layouts_answers_for_its_own_program`), where each size it asked for and
each record's field offsets laid out again every record nested below
(tested, `uast-eval`,
`a_chain_of_nested_records_is_laid_out_in_time_near_linear_in_it`, a
chain of four times as many records of one field over an owner lowered
in less than eight times as long, where it took seventeen).
Whether a value of a record or an array holds an owner, and where its
owners lie, are found with lists of what is left to find and to walk
kept on the heap, not by a call for each record or array nested, so
that a chain of 100,000 records of one field over one nullable owner,
or of records and arrays of one in turn, is lowered and run on a thread
of 256 KiB of stack, where a call for each ran out of it (tested,
`uast-eval`,
`a_deep_chain_of_records_over_one_owner_is_lowered_on_a_small_stack`).
The owners of an array of several elements are found at each element,
one element's size after the one before, in arrays of arrays too, and
the block a value of them is written to holds what each reaches (tested,
`uast-eval`, `the_owners_in_arrays_of_several_elements_are_found_at_each`:
a grid of two rows of three owners in a record written to a global by a
function, written through and read back once it has returned).
The inference finds the
type of what a call gives and of what a global holds so too, by name in
maps made once for the program (tested, `uast-semantic`,
`tests/references.rs`,
`values_stored_through_pointers_are_typed_in_time_near_linear_in_the_functions`,
four times as many functions in less than eight times as long, where a
scan of the functions, declarations and globals for each took more than
ten); each run and access it gives a variable or a field is found
among the program's types by what it is, in an index that reads the
types in as they grow, each once, where each scanned every type (tested,
`references::accesses_tests`,
`the_accesses_of_many_records_are_made_looking_at_each_type_once`, 500
and 2,000 types read in for 250 and 1,000 records each reached through
a parameter of its own, where 93,625 and 1,499,500 were looked at); and
the type of a field of a record by its name in an index of
the record's fields made once (tested,
`fields_stored_through_a_pointer_are_typed_in_time_near_linear_in_them`,
four times as many fields stored in less than eight times as long,
where a scan of the fields for each took ten). So are the function a
call names, among the functions and the declarations, for whether it
measures text and for what it takes, and whether a name a function
binds is a global's or a declaration's too, where each call scanned the
functions and the declarations and each function the globals and the
declarations (tested,
`a_function_among_many_that_measures_its_text_often_is_inferred_in_time_near_linear_in_them`,
four times as many in less than eight times as long, where it took
eleven). The rewrite reads those types as the scan read them, from the
program as it was, not from the program it is changing, where a
function being rewritten is not found (tested, `uast-rustgen`,
`tests/borrows.rs`,
`a_function_that_stores_through_its_pointer_what_it_gives_itself_takes_a_reference`,
in the evaluator before and after the inference and as Rust, where the
whole inference had fallen back). Which functions give an owner is
found so too: each function by its place, found by its name once, and
the calls of each and the owners bound to what each gives counted once
for each name, where each function that gives one scanned the
functions, every function's calls and every owner, and each call that
binds what one gives scanned the functions (tested, `uast-semantic`,
`tests/references.rs`,
`owners_given_by_many_functions_are_found_in_time_near_linear_in_them`,
four times as many in less than eight times as long, where it took
more than eighteen). Where the inference reaches a part of a
record at an offset, where each field lies is found in one walk of the
record's fields for its reading of the program, and the field an offset
is in by a search of them, where each was walked to from the first
field, and each field before it from the first again; the size of a
record, which says which element of a run an offset into it is in, and
whether a value of a type has a size at all, are found once for its
reading too, where each part reached through a parameter that reaches
a run walked the record's fields again; a field a place names, where
the inference finds the field a store or a set reaches, the type of the
part an address is taken of, whether that part is within its variable
and whether a record on its way has fields that overlap, and, where
what is shown of the numbers is found, the type of a place written
over, of a place a number may be written through and of a value stored
through an address, is found in an index of the record's fields by name
made once for its reading, apart from where they lie, so that a field
found by its name lays nothing out, where the record was laid out to
find it; a record or an array is laid out once, from the layouts found
of its fields or its element, so that a record nested in many others,
each reached, is laid out once, where each that held it laid it out
again with every record it holds, and by a walk that keeps the records
it is laying out on the heap, so that a record nested in thousands of
others is laid out, and the program that defines them checked, on a
thread with the default stack, where a call for each record nested
took near a kibibyte of the stack in a build for tests (tested,
`a_record_nested_in_thousands_is_laid_out_on_a_thread_of_the_default_stack`); and
whether another address of a variable fell in a set of the variables
an address of which fell, kept as each falls, where each was found by a
scan from the first field, and the second by a scan of every address
taken; the checker finds a field by its name in an index of the
record's or object's fields made once for its reading, where a place
names it and where a record value or a new object gives it, and lays
out each record and array once for its reading, from the layouts it
keeps of their parts, where it laid out each record on its own, and so
each record a chain of nested records holds once for each record
before it, and the
C++ lowering copies an object field by field
from its record's offsets found once, giving each object it holds of a
class that implements an interface the number of its class from an
index of the numbers by class, not from a scan of those of every class
whose objects are made (tested,
`the_parts_of_a_record_of_many_fields_are_reached_in_time_near_linear_in_them`,
where a record of four times as many fields, each read and written
through a pointer, is made references of in less than eight times as
long, where it took sixty-four;
`the_parts_of_a_run_of_records_of_many_fields_are_reached_in_time_near_linear_in_them`,
the same through a parameter that reaches a run of the records, in
less than eight times as long, where it took ten;
`the_fields_of_a_record_of_many_addresses_are_found_in_time_near_linear_in_them`,
a record of four times as many fields that hold addresses, each
written through a pointer and set by its name, in less than eight
times as long, where it took nine;
`the_fields_of_a_record_of_many_fields_lent_by_name_are_found_in_time_near_linear_in_them`,
four times as many addresses of fields of a variable, in less than
eight times as long, where the scans of the fields took ten, and so
did those of the addresses;
`the_fields_of_a_record_of_many_are_found_by_name_in_time_near_linear_in_them`,
what is shown of a program that sets four times as many fields by name
and stores each through an address, in less than eight times as long,
where each of the three scans of the fields alone took twelve;
`a_field_found_by_its_name_lays_out_no_record`, the type of a field of
each of a chain of records, each holding the next, found by its name
without laying out any;
`each_record_of_a_chain_of_nested_records_is_laid_out_once`, where each
field of each of four times as many such records starts is found in
less than eight times as long, where it took fourteen, as
`the_records_laid_out_from_their_fields_are_as_the_program_lays_them_out`
finds it where the program's own layouts do;
`the_fields_a_check_names_are_found_in_time_near_linear_in_them`, a
record value, a new object and borrows of four times as many fields
checked in less than eight times as long, where they took ten or
more; `a_chain_of_nested_records_is_laid_out_looking_at_each_type_a_few_times_where_it_is_checked`,
in `uast-semantic`'s own tests, where the walks of the check of a chain
of 1000 and of 4000 records, each holding the next, look at 3,998 and
15,998 types, counted each time one is looked at, laid out already or
not, where they looked at 1,500,500 of the 1000 with each record laid
out on its own, and 1,001,999 where one asked for, laid out already, is
looked into again;
`an_object_with_many_members_is_copied_in_time_linear_in_them`;
and
`an_array_of_implementing_objects_is_copied_in_time_linear_in_them_and_the_classes`,
where sixteen times as many classes made and elements copied are
lowered in less than thirty-two times as long, where it took
over forty). Whether every value of a tagged record
holds its number reads each function once, with the globals bound
once for all: which parameters fill what they reach is found from one
reading of each, a parameter passed on waiting for the one it is
passed to, and what is needed of the parameters is found reading the
functions callees first, in the order a search that follows calls
leaves them in, a method's callers after the functions that are the
method for some record, the method one step of the search however
many call it and however many records it is for, which each call of it
and each function that is it reaches once: each function is read after every function
whose needs its reading turns on, but those that call each other, and
again only where what one of those needs has grown since it was read,
as in a cycle of calls, so that a function that calls many is read once
after them all (tested,
`what_is_needed_and_what_fills_are_found_in_time_near_linear_in_the_functions`,
`a_function_that_calls_many_is_read_once_after_them`, where `run` lends
a value to many functions that ask for its number, some directly and
some along a chain, and a reading of `run` again for each would take
sixteen times as long for four times as many;
`a_method_many_call_and_many_records_implement_is_one_step_of_the_order`,
where four times as many functions call a method that four times as
many records implement in less than eight times as many steps, where a
step from each caller to each function that is the method would make
sixteen times as many). The references are inferred once for a program
(`Program::inferences` counts each time), and once more where
interfaces are not made: what is found is first closed over what an
address the next inference makes without them reaches
(`references::Addressed`, above), each interface, name, parameter and
function read once, so that the next inference finds none of them
again. It finds more only where an address is made of what the
closure does not follow (a reference read out of a record, an array or
memory, or given by a call through an address), and each such step
costs one inference more; there is no cap. A program that does not check with
its interfaces is inferred once more without those its faults are found
in, and once more without any where that does not check either; its
faults are read once. Fields made owners that the program's uses or its
check refute are tried again without them, once for each round that
refutes some.

**Other frontends.** A Go, Java, C# or Kotlin interface, a Swift
protocol and a Rust trait state the interface and the implementations
directly and call the methods by name; none needs `Claims::dispatchers`,
which is for a lowering that already wrote its own dispatch.

### 2.5 Interfaces from tables of functions (tranche 6, proposed)

A record whose fields are function addresses, of which every value in the
program is a constant `Record` of `FunctionAddress`es, is an interface;
each such constant is an implementation. A table that is ever written
field by field at run time stays a record of addresses.

## 3. Rendering

`uast-rustgen` renders what the semantic program says; it infers nothing.

| Semantic | Rust |
|---|---|
| `Reference` to `Access { Borrowed { mutable: false } }` | `&T` |
| … `mutable: true` | `&mut T` |
| … `nullable: true` | `Option<&T>`, `Option<&mut T>` |
| `Target { r }` | `*r`; nullable: `*r.expect("file:line:col: …")`, `*r.as_deref().expect(…)` |
| a field or element of `Target { r }` | `r.field`, `r[i]`; nullable: `r.expect(…).field` |
| `Set` through `Projection::Target` | `*r = v`, `r.field = v`; nullable: through `as_deref_mut().expect(…)` |
| `Borrow { place }` | `&place`, `&mut place`; nullable: `Some(..)` |
| nullable `Borrow` of the target of a nullable reference | `r.as_deref()`, `r.as_deref_mut()` (`r` itself for `Option<&T>`) |
| `Convert` from an access to its nullable twin | `Some(value)` |
| `Zero` of a nullable access | `None` |
| `r == Zero`, `r != Zero` | `r.is_none()`, `r.is_some()` |
| a nullable mutable reference passed on | `r.as_deref_mut()` |
| `Reference` to `Access { Owned }` | `Box<T>`; nullable: `Option<Box<T>>` |
| `Own { value }` | `Box::new(value)` |
| `Borrow` of what an owner reaches | `&*p`, `&mut *p`, `&mut p.field` |
| `Evaluate { Move { p } }` | `core::mem::drop(p);`, by its path, so that a function of the program named `drop` is not called (tested, `a_function_or_variable_named_as_a_prelude_value_hides_none_of_it`) |
| `Move { p }` elsewhere | `p` |
| `Move` of a part that may hold nothing | `place.take()`; evaluated for nothing: `core::mem::drop(place.take())` |
| a record that holds an owner | no `#[derive(Clone, Copy)]`; its zero is written out, `None` for each owner |
| `Pointer` | `*mut u8`, as before |

A function that only takes and uses references is not `unsafe fn`.
Lifetimes are elided: tranche 1 makes references only of parameters and
never returns one. A `Borrow` of a global or of a union's field is
refused, since Rust does not lend those safely; the analysis never
produces one.

Constant-time properties carried through rustgen are untouched: tranche 1
changes how a value is reached, not which operations compute on it, and
adds no branch except the null check `unwrap` performs where the source
dereferenced a possibly-null pointer.

## 4. Tranches

Each lands complete, with differential tests against `cc` and tests on
programs built directly in the semantic IR.

| | Tranche | Visible in generated Rust |
|---|---|---|
| 1 | Access with borrowed holds; `infer_references`; variables used in place | `&T`, `&mut T`, `Option<&T>`; safe `fn`; no `&raw mut` for locals |
| 2a | `Hold::Owned`; `Own`; `Move`; allocator and release roles; an owner in one function | `Box<T>`, `drop` |
| 2b | Owners that move: fields, returns, owning parameters (implemented, but for chains of records) | `Option<Box<T>>`, `take`, moves |
| 3 | `View`; pointer-and-length inference; owned views | `&[T]`, `&mut [T]`, `Vec<T>` |
| 3b | Counts a view already carries: a count parameter shown to equal the length of the view beside it is removed, at the definition and at every call. Then a caller's prefix passed as a view of that length, only where the function is shown never to reach an element at or past its count (one that reads a delimiter at `p[n]` keeps the whole run and its count) and the caller's count is shown to fit its run (planned) | `fn copy(dst: &mut [u8], src: &[u8])`, `p.len()`, `&buf[..n]` |
| 3c | Library calls that copy, move, fill or compare a counted amount of data, and loops that do the same, as operations on runs and values; no foreign call (planned) | assignment, `copy_from_slice`, `copy_within`, `fill`, `==` |
| 4 | Terminated views; UTF-8 proof | `&CStr`, `Vec<u8>`, `String`, `&str` |
| 5 | Types with methods; constructors; finalizers; C++ classes from `uast-cxx` | `impl T`, `&self`, `fn new`, `impl Drop` |
| 6 | Interfaces (borrowed references implemented); `Hold::Shared` | `trait`, `dyn`, `Rc`, `Arc` |

The order differs from "strings before classes" only in putting owned
references second: views of owned storage (`Vec`) and class members that
own (`unique_ptr` fields, destructors that free) both need `Owned`
first.

**Where C++ class information comes from.** `uast-cxx` already has a C++
parser and a sema that resolves names, overloads, templates, special
members, base classes and virtual functions; its `lower` module turns
them into a machine program (bytes at Itanium offsets, vtables as data)
for the host-tool interpreter, which erases exactly the intents this spec
adds. The tree-sitter frontend in `uast-rustgen/src/c` has no sema for
C++ beyond namespaces. Tranche 5 therefore keeps classes in `uast-cxx`
(§2.4d): not as a second lowering, which would have to read every body
again, but as the same lowering with the classes that are records held
as records and what its addresses reach stated, so that
`infer_references` finds the references as it does for C.

## 5. Open questions

- **Q1. Narrowing an exported signature.** `void f(T *p)` that always
  dereferences `p` becomes `fn f(p: &mut T)`. Calls that were undefined in
  C (null, or two arguments reaching one value) can no longer be written.
  That is the intent, but it changes the crate's public interface from
  the raw-pointer one, and existing harnesses that call the raw interface
  must change. There is no switch to turn the inference off in
  `COptions`, because adding a field there breaks callers that build it
  field by field.
- **Q2. Declared targets in the program (decided).** `Claims` is a
  field of `Program` with a serde default, so it is serialized with it
  and no program built with `..Program::default()` changes. `Pointer`
  does not name its target: that would break every match on `ValueType`.
- **Q3. Methods by inference.** Whether a C function whose first
  parameter is a reference to a record defined in the same file should be
  grouped as a method of it. The grouping changes no behavior, so it is
  sound; whether it is wanted is a matter of taste.
- **Q4. Layout of records that are only ever reached by reference.** They
  are still `#[repr(C)]` and `Copy`. Dropping both is natural Rust and
  needs a proof that no bytes of them are observed.
- **Q5. Null checks that panic.** Decided: a nullable reference
  dereferenced without a check renders as `expect("file:line:col: a null
  pointer is used to reach a value")`, so that where the source's behavior
  was undefined the Rust stops and names the place in the source. A
  program built without source files has the message without a place.
