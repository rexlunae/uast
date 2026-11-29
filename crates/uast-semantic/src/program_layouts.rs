use crate::layouts::Layouts;
use crate::{Layout, Program, TypeId, ValueType};

/// The layouts of the records and arrays of one program, each found once
/// and kept, with the program they are of: a reader that asks for the
/// layouts of many types, or the offsets of the fields of many records,
/// keeps one for all its questions, so that a record nested in many
/// others is laid out once for the reader, not again for each question
/// that reaches it ([`Program::layout`] lays out again what each call
/// reaches). It holds the program it was made for, borrowed for as long
/// as it is kept, so that what it answers is that program's: no other
/// can be asked of it, and the program cannot change while it is kept.
#[derive(Debug)]
pub struct ProgramLayouts<'p> {
    program: &'p Program,
    layouts: Layouts,
}

impl<'p> ProgramLayouts<'p> {
    /// The layouts of `program`, none found yet.
    pub fn new(program: &'p Program) -> Self {
        Self {
            program,
            layouts: Layouts::default(),
        }
    }

    /// The program these are the layouts of.
    pub fn program(&self) -> &'p Program {
        self.program
    }

    /// Where a value of type `ty` sits in memory, as [`Program::layout`]
    /// says: a record's or an array's found once.
    pub fn layout(&mut self, ty: ValueType) -> Option<Layout> {
        self.layouts.layout(self.program, ty)
    }

    /// The offset in bytes of each field of record `id`, in order, and
    /// its type, as [`Program::field_offsets`] says: each field's layout
    /// found once.
    pub fn field_offsets(&mut self, id: TypeId) -> Option<Vec<(u64, ValueType)>> {
        self.layouts.field_offsets(self.program, id)
    }
}
