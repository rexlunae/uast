use crate::{MemoryRole, TextEncodings, TypeId, ValueType};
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
}
