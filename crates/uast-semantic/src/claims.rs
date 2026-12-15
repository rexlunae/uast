use crate::{Dispatcher, MemoryRole, Tagged, TextEncodings, TypeId, ValueType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a frontend states about a program's addresses that a
/// [`Pointer`](ValueType::Pointer) does not say, kept with the program
/// ([`Program::claims`](crate::Program::claims)). Nothing here is trusted:
/// [`Program::infer_references`](crate::Program::infer_references) checks
/// every claim against the program before acting on it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// The functions that code outside the program may call, so that not
    /// every call of them is in the program.
    pub exported: BTreeSet<String>,
    /// For each function named, what each of its parameters, in order, is
    /// declared to point at: the type of the one value its address is the
    /// address of. `None` for a parameter that is not a pointer, or whose
    /// declaration does not say.
    pub targets: BTreeMap<String, Vec<Option<ValueType>>>,
    /// For each function named, what each pointer variable it declares, by
    /// name, is declared to point at.
    pub locals: BTreeMap<String, BTreeMap<String, ValueType>>,
    /// For each record named, what each of its fields that hold a
    /// pointer, by name, is declared to point at.
    #[serde(default)]
    pub fields: BTreeMap<TypeId, BTreeMap<String, ValueType>>,
    /// What the functions the program calls but does not define do with
    /// memory, by name.
    pub roles: BTreeMap<String, MemoryRole>,
    /// The globals the source language does not let the program write,
    /// by name: reading one, through any address, reads its initial
    /// value. A string literal's array in C is one.
    #[serde(default)]
    pub constants: BTreeSet<String>,
    /// What the program's text is meant to be: UTF-8 unless it says
    /// bytes, for all of it or for a function or parameter by name.
    #[serde(default)]
    pub text: TextEncodings,
    /// The functions that are methods of an interface written out, by
    /// name: each reads the number its first argument's record holds
    /// ([`tagged`](Self::tagged)) and calls the function that is the
    /// method for that record. A lowering that wrote its own dispatch
    /// states them, so that a call of one can be a call of the method.
    #[serde(default)]
    pub dispatchers: BTreeMap<String, Dispatcher>,
    /// The records that implement an interface and say so in each of
    /// their values, by a number in their first field.
    #[serde(default)]
    pub tagged: BTreeMap<TypeId, Tagged>,
    /// The functions, by name, whose result the source language declares
    /// a reference (C++'s `T&`): the address of an object alive when the
    /// function returns, never null and never one past the end of a run.
    #[serde(default)]
    pub referring: BTreeSet<String>,
}
