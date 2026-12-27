//! C++ function bodies lowered to the semantic layer (`uast-semantic`), so
//! that a program runs in the generic evaluator.
//!
//! Lowering starts at an entry function and follows calls: only functions
//! that run are lowered, each function template once for each set of
//! template arguments it is called with. Bodies are read from their tokens
//! with the unit's meaning: names are looked up, overloads chosen and
//! templates deduced by [`Sema`], and classes are laid out as the Itanium
//! C++ ABI lays them out on x86-64.
//!
//! The lowered program is a machine program. A class object or array is a
//! block of bytes with the class's own layout, and its members are read and
//! written at their offsets, so that `sizeof`, `memcpy` and pointer
//! arithmetic see the bytes a compiler's build sees. A scalar local lives
//! in a binding until its address is taken. References and pointers are
//! addresses. A class returned by value is built where the caller says,
//! and a class passed by value is a copy the caller makes and passes the
//! address of.
//!
//! A construct without an exact lowering is a [`LowerError`] naming the
//! token it starts at; nothing is approximated.

mod base_path;
mod bit_fields;
mod body;
mod body_declarations;
mod braced_arguments;
mod builtins;
mod calls;
mod capture;
mod classes;
mod cleanup;
mod conversions;
mod declaration_specifiers;
mod declarations;
mod deduction;
mod deferred_return;
mod destructors;
mod elision;
mod expansion;
mod expressions;
mod field_place;
#[cfg(test)]
mod fresh_tests;
mod function_key;
mod function_values;
mod heap;
mod implementing;
mod inheriting;
mod init;
mod initial;
mod jump;
mod lambdas;
mod linked_arg;
mod linked_type;
mod linking;
mod list_items;
mod local;
mod local_alias;
mod lower_error;
mod lowered;
mod lvalue;
mod operand;
mod order_frame;
mod order_side;
mod packs;
mod pending;
mod pending_kind;
mod pointer_operator;
mod program_lowering;
mod range_for;
mod returns;
mod scope;
mod special_members;
mod statements;
mod storage;
mod tag;
mod typed;
#[cfg(test)]
mod typed_tests;
mod virtual_bases;
mod virtuals;

pub use lower_error::LowerError;
pub use lowered::Lowered;

use crate::sema::Sema;
use body::Body;
use capture::Capture;
use cleanup::Cleanup;
use deferred_return::DeferredReturn;
use expansion::Expansion;
use function_key::FunctionKey;
use init::Init;
use local::Local;
use lvalue::Lvalue;
use operand::Operand;
use order_frame::OrderFrame;
use order_side::OrderSide;
use pending::Pending;
use pending_kind::PendingKind;
use pointer_operator::PointerOperator;
use program_lowering::ProgramLowering;
use scope::Scope;
use std::collections::HashSet;
use storage::Storage;

/// Lowers the program whose entry is the function named `entry` at
/// namespace scope (`main`), with every function it may call.
pub fn lower(sema: &mut Sema, entry: &str) -> Result<Lowered, LowerError> {
    ProgramLowering::new(vec![sema]).run(entry)
}

/// [`lower`], with classes kept: each class whose layout is that of a
/// record of its fields (it has no bases, virtual functions or
/// bit-fields) is held as that record, and the program states which
/// functions are the class's members ([`uast_semantic::Program::members`])
/// and what each function's pointers reach
/// ([`uast_semantic::Claims::targets`]), for
/// [`uast_semantic::Program::infer_references`] to make references of
/// them. The program computes what [`lower`]'s does. A function named
/// `main` is given another name (`cxx_main`), which the entry returned
/// is when it was `main`.
pub fn lower_classes(sema: &mut Sema, entry: &str) -> Result<Lowered, LowerError> {
    // A class the lowering finds it cannot lower as a record is left as
    // bytes, and the program lowered again: each round leaves one more
    // as bytes, or ends.
    let mut unkept = HashSet::new();
    let mut declined = vec![];
    // The classes the first lowering keeps, where none is left as bytes:
    // those that could be kept.
    let mut first_kept = None;
    let (mut lowered, holding) = loop {
        let mut lowering = ProgramLowering::new(vec![&mut *sema]);
        lowering.typed = true;
        lowering.unkept = unkept.clone();
        lowering.first_kept = first_kept.clone().unwrap_or_default();
        let declining = std::rc::Rc::clone(&lowering.declining);
        let kept = std::rc::Rc::clone(&lowering.kept);
        let holding = std::rc::Rc::clone(&lowering.holding_bytes);
        let ran = lowering.run(entry);
        first_kept.get_or_insert_with(|| std::rc::Rc::new(kept.take()));
        let mut more = false;
        for (class, why) in declining.take() {
            if unkept.insert(class) {
                declined.push(why);
                more = true;
            }
        }
        if !more {
            break (ran?, holding.take());
        }
    };
    // Each class left as bytes because it holds one that is, in the
    // last lowering, after those left so for themselves.
    declined.extend(holding.into_iter().map(|(_, why)| why));
    lowered.declined = declined;
    // Each address taken where it is used has a name, which
    // `infer_references` follows.
    lowered.program.bind_addresses();
    // A backend's own entry point is `main`.
    if lowered.program.functions.iter().any(|f| f.name == "main") {
        // A name nothing the program binds has.
        let program = &lowered.program;
        let taken = |name: &str| {
            program.functions.iter().any(|f| f.name == name)
                || program.globals.iter().any(|g| g.name == name)
                || program.declarations.iter().any(|d| d.name == name)
        };
        let mut name = String::from("cxx_main");
        while taken(&name) {
            name.push('_');
        }
        lowered.program.rename_function("main", &name);
        if lowered.entry == "main" {
            lowered.entry = name;
        }
        // No variable has the name the function now has.
        lowered.program.name_variables_apart();
    }
    Ok(lowered)
}

/// Lowers the program made by linking the translation units `units`, in
/// that order, whose entry is the function named `entry` at namespace
/// scope in one of them: a function or variable one unit declares and
/// another defines is the other's. An error's `unit` is the place in
/// `units` of the unit its token is in.
pub fn lower_units(units: &mut [Sema], entry: &str) -> Result<Lowered, LowerError> {
    if units.is_empty() {
        return Err(LowerError::new("no translation unit to lower"));
    }
    ProgramLowering::new(units.iter_mut().collect()).run(entry)
}

/// Lowers the translation units `units`, linked as [`lower_units`] links
/// them, as a library rather than a program: every function they define
/// with external linkage in their own source files (not in a header they
/// include, and not a template) is lowered, with every function it may
/// call, and named in [`Lowered::exported`]. There is no entry. Classes
/// are not kept, as in [`lower_units`]. A library whose globals need code
/// run before its first call is refused.
pub fn lower_library(units: &mut [Sema]) -> Result<Lowered, LowerError> {
    if units.is_empty() {
        return Err(LowerError::new("no translation unit to lower"));
    }
    ProgramLowering::new(units.iter_mut().collect()).run_library()
}
