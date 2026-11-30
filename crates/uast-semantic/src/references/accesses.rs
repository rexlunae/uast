//! The runs and the accesses among a program's types, found by what each
//! is.
use crate::{Hold, Program, TypeDefinition, TypeId, ValueType};
use std::collections::HashMap;

/// The runs and the accesses among a program's types, each by what it
/// is, the first of each: read in as the types grow, each type once, so
/// that finding or making one costs near constant time, where each
/// scanned every type before it. It is kept while the program's types
/// only grow, as they do where the inference gives its variables their
/// types; were they to shrink it would read them all again.
#[derive(Debug, Default)]
pub(crate) struct Accesses {
    runs: HashMap<(ValueType, bool, bool), TypeId>,
    accesses: HashMap<(ValueType, Hold, bool), TypeId>,
    /// How many of the program's types are read in.
    read: usize,
}

impl Accesses {
    /// Reads in the types of `program` added since it was last asked.
    fn read_in(&mut self, program: &Program) {
        if self.read > program.types.len() {
            *self = Self::default();
        }
        #[cfg(test)]
        LOOKED.with(|looked| looked.set(looked.get() + program.types.len() - self.read));
        for (at, definition) in program.types.iter().enumerate().skip(self.read) {
            let id = TypeId(at as u32);
            match *definition {
                TypeDefinition::Run {
                    element,
                    terminated,
                    utf8,
                } => {
                    self.runs.entry((element, terminated, utf8)).or_insert(id);
                }
                TypeDefinition::Access {
                    target,
                    hold,
                    nullable,
                } => {
                    self.accesses.entry((target, hold, nullable)).or_insert(id);
                }
                _ => {}
            }
        }
        self.read = program.types.len();
    }

    /// The run of `element`s, null-terminated or UTF-8 as asked, made the
    /// first time.
    pub(crate) fn run(
        &mut self,
        program: &mut Program,
        element: ValueType,
        terminated: bool,
        utf8: bool,
    ) -> ValueType {
        self.read_in(program);
        let id = match self.runs.get(&(element, terminated, utf8)) {
            Some(id) => *id,
            None => {
                program.types.push(TypeDefinition::Run {
                    element,
                    terminated,
                    utf8,
                });
                self.read_in(program);
                self.runs[&(element, terminated, utf8)]
            }
        };
        ValueType::Aggregate(id)
    }

    /// The reference to `target` that holds it as `hold` says, and may
    /// be null where `nullable`, made the first time.
    pub(crate) fn access(
        &mut self,
        program: &mut Program,
        target: ValueType,
        hold: Hold,
        nullable: bool,
    ) -> ValueType {
        self.read_in(program);
        let id = match self.accesses.get(&(target, hold, nullable)) {
            Some(id) => *id,
            None => {
                program.types.push(TypeDefinition::Access {
                    target,
                    hold,
                    nullable,
                });
                self.read_in(program);
                self.accesses[&(target, hold, nullable)]
            }
        };
        ValueType::Reference(id)
    }

    /// How many types the inference has read in, on this thread, to find
    /// or make a run or an access: each time it read one.
    #[cfg(test)]
    pub(crate) fn looked() -> usize {
        LOOKED.with(std::cell::Cell::get)
    }
}

#[cfg(test)]
thread_local! {
    /// [`Accesses::looked`].
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
