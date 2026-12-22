# UAST Specification 0007 — Universal Programming Semantics

| | |
|---|---|
| **Number** | 0007 |
| **Title** | Universal programming semantics in `uast-semantic` |
| **Status** | Draft — implemented across `uast-semantic`, `uast-eval`, and `uast-rustgen` |
| **Spec version** | 1.0.0-draft.1 |
| **Requires** | [0001](0001-universal-ast-specification.md), [0005](0005-references-text-and-types-with-methods.md), [0006](0006-cxx-standard-library-as-rust-std.md) |
| **Obsoletes** | — |
| **Obsoleted by** | — |

## 0. Summary

Prior to this specification, `uast-semantic` held two largely disjoint layers inside `Program`:

1. A statically checked scalar/machine/reference layer (C, C++, Rust, lifted machine code), and
2. An untyped, Python-shaped `Dynamic` layer (`ValueType::Dynamic`, maps, tuples, closures, exceptions, classes, modules, iteration) rejected by `Program::check`.

As a result, statically typed languages beyond C/C++ (Java, C#, Go, Swift, Kotlin, TypeScript, Rust, OCaml, Haskell, Zig, Ada, Fortran) lacked typed representations for sum types, pattern matching, generics, closures, typed collections, shared/managed ownership, interior mutability, lifetimes, exceptions/unwinding, `defer`, async/generators, concurrency/atomics, target-parameterized layouts, modules, visibility, and linkage.

This specification extends `uast-semantic` with language-neutral semantic intents covering those paradigms while keeping full source and serialization backward compatibility (`#[serde(default)]` on new `Program` fields and additive enum variants).

### Design rules

1. **Types over strings.** Every closed semantic set (`ArithmeticMode`, `MemoryOrdering`, `AtomicOp`, `CellKind`, `CaptureMode`, `CaptureKind`, `Variance`, `Visibility`, `Linkage`, `CallingConvention`, `StorageClass`, `RecordLayout`, `ObjectModel`, `TextFormat`, `FloatFormat`, `ThreadSafety`, `EvaluationOrder`) is an enum, never a string tag.
2. **One layer, not two.** Constructs that exist in both static and dynamic languages (`Conditional`, `ForEach`, `Slice`, tuples, maps, sets, closures, exceptions) are statically checked when their operands carry static types, while remaining executable for `ValueType::Dynamic`.
3. **Equivalence is shown, never guessed.** Overflow semantics (`Wrapping`, `Checked`, `Saturating`, `Trapping`, `UndefinedOnOverflow`), memory ordering (`MemoryOrdering`), volatility (`VolatileLoad`/`VolatileStore`), and constant-time guarantees (`FunctionEffects::constant_time`) are stated explicitly so analyses and emitters preserve them without guessing.
4. **Backward compatibility.** Existing `Program` values and serialized JSON remain valid. Per-item metadata attaches via typed side-tables on `Program` (`function_meta`, `type_meta`, `global_meta`, `declaration_meta`), following the pattern of `Program::claims` and `Program::members` from Spec 0005.

## 1. Scalar, Numeric, and Text Types

### 1.1 Additional `ValueType` variants

| Variant | Meaning | Memory layout | Rust target |
|---|---|---|---|
| `Char` | Unicode scalar value (`U+0000..=U+D7FF`, `U+E000..=U+10FFFF`) | 4 bytes, align 4 | `char` |
| `Never` | Uninhabited bottom type (`!`, `never`, `Nothing`) | uninhabited (0 bytes) | `!` |
| `Float16` | IEEE-754 binary16 | 2 bytes, align 2 | `f16` / half |
| `Float128` | IEEE-754 binary128 | 16 bytes, align 16 | `f128` |
| `Decimal { precision, scale }` | Exact base-10 fixed-precision decimal | — | decimal type |
| `Complex { format: FloatFormat }` | Complex `(re, im)` pair of IEEE-754 floats | `2 * format.bytes()`, align `format.bytes()` | `(fN, fN)` / complex |
| `FloatVector { lanes, format }` | SIMD vector of IEEE-754 float lanes | `lanes * format.bytes()`, align `format.bytes()` | SIMD float vector |
| `TypeParam(u16)` | Enclosing generic type parameter by index | — (parametric) | `T0`, `T1`, ... |

### 1.2 Arithmetic overflow modes

`ExpressionKind::CheckedBinary` and `ExpressionKind::CheckedUnary` carry an explicit `ArithmeticMode`:

- `Wrapping` — modular 2^bits arithmetic (C unsigned, Rust `wrapping_*`, Go/Java/JS integers).
- `Checked` — yields `Optional<T>` (`None` on overflow; Rust `checked_*`).
- `Saturating` — clamps at type minimum/maximum (Rust `saturating_*`, DSP/SIMD).
- `Trapping` — aborts/panics on overflow (Swift, C# `checked`, Rust debug, Ada).
- `UndefinedOnOverflow` — source language declares overflow undefined (C/C++ signed integer arithmetic).

### 1.3 Text encodings

`TypeMeta::text_format: Option<TextFormat>` (`RawBytes`, `Utf8`, `Utf16`, `Utf32`) states the encoding of a `Run` independently of whether `terminated` is set, allowing non-NUL-terminated UTF-8 slices (`&str`, Go `string`) and UTF-16 strings (Java, C#, JS/TS, Win32).

## 2. Algebraic Data, Collections, Closures, and Generics

### 2.1 Sum types, `Optional`, and `Match`

- `TypeDefinition::Enum { name, variants: Vec<Variant>, discriminant: Option<ValueType>, span }` represents tagged unions and enums. Each `Variant` carries a name, named or positional `fields: Vec<Field>`, and an optional explicit integer `discriminant`.
- `TypeDefinition::Optional { value }` represents a value-level optional (`Option<T>`, `std::optional<T>`, Swift `T?`). Constructed with `ExpressionKind::Some` and `ExpressionKind::None`.
- `Statement::Match { scrutinee, arms: Vec<MatchArm> }` matches `Enum`, `Optional`, `Tuple`, and scalar values against structured `Pattern` trees (`Wildcard`, `Binding`, `Literal`, `Range`, `Variant`, `Some`, `None`, `Tuple`, `Or`) with optional `guard` expressions.

### 2.2 Typed collections

- `TypeDefinition::Tuple { elements: Vec<ValueType> }` — fixed-arity typed product (`ExpressionKind::TypedTuple`, `Projection::TupleIndex(usize)`).
- `TypeDefinition::Mapping { key, value, ordered }` — typed associative map (`ExpressionKind::TypedMap`, `ExpressionKind::MapGet`, `Statement::MapInsert`, `Statement::ContainerRemove`).
- `TypeDefinition::Set { element, ordered }` — typed set (`ExpressionKind::SetLiteral`, `Statement::SetInsert`, `Statement::ContainerRemove`).
- `ExpressionKind::MapContains` and `ExpressionKind::ContainerLen` query membership and size across typed containers.

### 2.3 Typed function values and closures

- `TypeDefinition::Function { parameters, return_type, capture: CaptureKind, calling_convention, variadic }` gives callable values a static type.
- `ExpressionKind::Closure { function, value_type, captures: Vec<Capture> }` binds an environment of captured outer variables, each with an explicit `CaptureMode` (`ByValue`, `ByBorrow`, `ByMutBorrow`, `ByShared`).
- `ExpressionKind::CallValue { callee, arguments }` calls a typed function or closure value.

### 2.4 Parametric polymorphism (generics)

- `TypeParameter { name, bounds: Vec<TypeId>, variance: Variance }` is attached to generic functions (`FunctionMeta::type_parameters`) and generic types (`TypeMeta::type_parameters`).
- `ValueType::TypeParam(u16)` references an in-scope type parameter; `TypeDefinition::GenericInstance { base, arguments }` instantiates a generic type with concrete arguments.

## 3. Ownership, Interior Mutability, Lifetimes, and Layouts

### 3.1 Extended `Hold` modes

- `Hold::Shared { atomic: bool }` — reference-counted shared ownership (`Rc<T>` / `Arc<T>`, `std::shared_ptr`, ARC).
- `Hold::Weak { atomic: bool }` — non-owning weak handle (`Weak<T>`, `std::weak_ptr`, Swift `weak`).
- `Hold::Managed` — tracing-GC managed reference (Java, C#, Go, JS, Python, Ruby).

Manipulated via `ExpressionKind::Share`, `CloneRef`, `Downgrade`, and `Upgrade`.

### 3.2 Interior mutability (`TypeDefinition::Cell`)

`TypeDefinition::Cell { inner, kind: CellKind }` models interior mutability (`Copy`, `RuntimeChecked`, `Mutex`, `RwLock`, `Atomic`), operated on by `ExpressionKind::CellNew`, `CellGet`, and `CellSet`.

### 3.3 Owned/shared interfaces, inheritance, and downcasting

- `TypeDefinition::Access` targeting an `Interface` may use any `Hold` (`Borrowed`, `Owned`, `Shared`, `Weak`, `Managed`), representing `&dyn I`, `&mut dyn I`, `Box<dyn I>`, `Rc<dyn I>`, `Arc<dyn I>`, and GC interface references.
- `TypeMeta::super_types` records base classes and super-interfaces; `TypeMeta::object_model` records `Nominal`, `Structural`, `Prototype`, or `MessagePassing` dispatch semantics.
- `ExpressionKind::IsInstance` and `ExpressionKind::Downcast` model runtime type checks and checked downcasts.

### 3.4 Lifetimes and target layouts

- `LifetimeId(u16)` and `LifetimeRelation` (`ReturnBorrowsFrom`, `Outlives`) in `FunctionMeta::lifetimes` express borrow-return and outlives relationships.
- `Program::target_layout: TargetLayout` parameterizes pointer width, pointer alignment, byte order, and maximum alignment (defaulting to LP64 little-endian).
- `TypeMeta::record_layout: RecordLayout` (`C`, `Packed`, `Aligned(u64)`, `Transparent`) and `TypeMeta::bitfields` express explicit layout attributes.
- `ExpressionKind::VolatileLoad` and `Statement::VolatileStore` express side-effecting volatile memory accesses that `Program::simplify` never eliminates or reorders.

## 4. Effects, Unwinding, Suspension, and Concurrency

### 4.1 Typed exceptions, `Defer`, and function effects

- `Statement::TypedTry { body, handlers: Vec<TypedHandler>, finally_body }` and `Statement::TypedRaise { value }` provide statically checked exception handling and unwinding.
- `Statement::Defer { body }` schedules LIFO cleanup on every exit from the enclosing block (normal exit, `Return`, `Break`, `Continue`, or `TypedRaise`).
- `FunctionEffects` records `is_async`, `is_generator`, `yield_type`, `throws`, `is_pure`, `no_return`, and `constant_time`.

### 4.2 Async/await and generators

- `TypeDefinition::Future { output }` and `ExpressionKind::Await { future }` represent asynchronous computations (valid inside `is_async` functions).
- `TypeDefinition::Generator { yielded, returned }` and `ExpressionKind::Yield { value }` represent resumable generators (valid inside `is_generator` functions).

### 4.3 Concurrency and memory ordering

- `MemoryOrdering` (`Relaxed`, `Acquire`, `Release`, `AcqRel`, `SeqCst`), `AtomicOp` (`Load`, `Store`, `Exchange`, `CompareExchange`, `FetchAdd`, `FetchSub`, `FetchAnd`, `FetchOr`, `FetchXor`), `ExpressionKind::Atomic`, and `Statement::Fence`.
- `TypeDefinition::ThreadHandle { result }`, `ExpressionKind::Spawn`, and `ExpressionKind::Join`.
- `TypeDefinition::Channel { element, capacity }`, `ExpressionKind::ChannelNew`, `ExpressionKind::Send`, `ExpressionKind::Receive`, and `Statement::Select { arms, default_body }`.
- `GlobalMeta::storage: StorageClass` (`Static`, `ThreadLocal`) and `GlobalMeta::init_order: GlobalInit` (`Constant`, `Runtime { priority }`).

## 5. Modules, Visibility, Linkage, and ABI

- `Program::modules: Vec<Module>` with `ModuleId(u32)`, `ModuleImport`, and `Visibility` (`Private`, `Module`, `Package`, `Public`).
- `Linkage` (`Internal`, `External`, `Weak`, `LinkOnce`) and `CallingConvention` (`Default`, `C`, `System`, `Stdcall`, `Fastcall`, `Rust`, `Swift`).
- `DeclarationKind::MutableGlobal` represents external mutable globals (in addition to `DeclarationKind::Constant`).
- `EvaluationOrder` (`LeftToRight`, `Unspecified`) records argument/operand evaluation guarantees.
