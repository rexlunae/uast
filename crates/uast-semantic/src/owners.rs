use crate::{Hold, MemberRole, Program, TypeDefinition, TypeId, ValueType};
use std::collections::HashMap;

/// What of a program's types has one holder, read from the program once:
/// the finalizer of each record that has one, and whether a value of
/// each type is, or has as a part, a reference that owns what it reaches
/// or a record with a finalizer ([`Program::holds_owner`]). Each answer
/// is then found without reading the program again.
#[derive(Debug, Clone, Default)]
pub struct Owners {
    /// The function of each record's finalizer, the first stated.
    finalizers: HashMap<TypeId, String>,
    /// For each type the program defines, whether a value of it, as a
    /// record, an array or a run, holds an owner.
    holding: Vec<bool>,
    /// For each type the program defines, whether it is a reference that
    /// owns what it reaches.
    owning: Vec<bool>,
}

impl Owners {
    /// Reads `program`'s types and members once: a type holds an owner
    /// where a part of it does, found from the parts that are owners up
    /// to each type that has them, so that each part of each type is
    /// read once, however deep the types are nested.
    pub fn new(program: &Program) -> Self {
        let mut finalizers = HashMap::new();
        for member in &program.members {
            if member.role == MemberRole::Finalizer {
                finalizers
                    .entry(member.of)
                    .or_insert_with(|| member.function.clone());
            }
        }
        let count = program.types.len();
        let owning: Vec<bool> = program
            .types
            .iter()
            .map(|definition| {
                matches!(
                    definition,
                    TypeDefinition::Access {
                        hold: Hold::Owned,
                        ..
                    }
                )
            })
            .collect();
        let mut holding = vec![false; count];
        // For each type, the types that have a value of it as a part.
        let mut wholes: Vec<Vec<usize>> = vec![vec![]; count];
        let mut found = vec![];
        for (at, definition) in program.types.iter().enumerate() {
            let (finalized, parts): (bool, Vec<ValueType>) = match definition {
                TypeDefinition::Record { fields, .. } => (
                    finalizers.contains_key(&TypeId(at as u32)),
                    fields.iter().map(|field| field.value_type).collect(),
                ),
                TypeDefinition::Enum { variants, .. } => (
                    finalizers.contains_key(&TypeId(at as u32)),
                    variants
                        .iter()
                        .flat_map(|v| v.fields.iter().map(|f| f.value_type))
                        .collect(),
                ),
                TypeDefinition::Optional { value } => (false, vec![*value]),
                TypeDefinition::Tuple { elements } => (false, elements.clone()),
                TypeDefinition::Cell { inner, .. } => (false, vec![*inner]),
                TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. } => {
                    (false, vec![*element])
                }
                _ => continue,
            };
            let mut holds = finalized;
            for part in parts {
                match part {
                    ValueType::Reference(id) => {
                        holds |= owning.get(id.0 as usize).copied().unwrap_or(false);
                    }
                    ValueType::Aggregate(id) => {
                        if let Some(of) = wholes.get_mut(id.0 as usize) {
                            of.push(at);
                        }
                    }
                    _ => {}
                }
            }
            if holds {
                holding[at] = true;
                found.push(at);
            }
        }
        while let Some(at) = found.pop() {
            for &whole in &wholes[at] {
                if !holding[whole] {
                    holding[whole] = true;
                    found.push(whole);
                }
            }
        }
        Self {
            finalizers,
            holding,
            owning,
        }
    }

    /// The function of the finalizer of the record `of`, when it has one
    /// ([`Program::finalizer`]).
    pub fn finalizer(&self, of: TypeId) -> Option<&str> {
        self.finalizers.get(&of).map(String::as_str)
    }

    /// Whether a value of type `ty` is a record with a finalizer
    /// ([`Program::finalized`]).
    pub fn finalized(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if self.finalizers.contains_key(&id))
    }

    /// Whether any record has a finalizer.
    pub fn any_finalized(&self) -> bool {
        !self.finalizers.is_empty()
    }

    /// Whether a value of type `ty` holds an owner
    /// ([`Program::holds_owner`]).
    pub fn holds_owner(&self, ty: ValueType) -> bool {
        match ty {
            ValueType::Reference(id) => self.owning.get(id.0 as usize).copied().unwrap_or(false),
            ValueType::Aggregate(id) => self.holding.get(id.0 as usize).copied().unwrap_or(false),
            _ => false,
        }
    }
}
