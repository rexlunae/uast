use crate::{Layout, Program, TypeDefinition, TypeId, ValueType};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Where each field of a record lies, the start and the size of each in
/// order.
type Spans = Rc<Vec<(u64, u64)>>;

/// Each field of a record's place among its fields, by its name.
type Named = Rc<HashMap<String, usize>>;

/// Where the fields of the records the inference reaches parts of lie,
/// and how large the records are: each record's found in one walk of its
/// fields the first time it is asked for and kept for every other part
/// reached, so that reaching each of many parts of a record of many
/// fields takes time near linear in them, where each was walked to from
/// the first field, and each field before it from the first again. The
/// fields of a record by their names are kept apart from where they lie,
/// so that a field found by its name lays nothing out; and a record or
/// an array is laid out from the layouts found of its fields or its
/// element, so that each record nested in others is laid out once,
/// however many hold it. It is kept while the records it has found are
/// not changed: for one reading of a program, which adds types and
/// changes none.
#[derive(Debug, Default)]
pub(crate) struct Offsets {
    records: RefCell<HashMap<TypeId, Spans>>,
    named: RefCell<HashMap<TypeId, Named>>,
    /// The layout of each record and array found, none where it has
    /// none: one that holds itself is held to have none while its
    /// layout is found, as [`Program::layout`] finds none for it.
    layouts: RefCell<HashMap<TypeId, Option<Layout>>>,
}

impl Offsets {
    /// Where the fields of the record `id` lie, found once: as far as
    /// the first field whose type has no layout, as
    /// [`Program::field_offset`] finds each.
    fn laid(&self, program: &Program, id: TypeId) -> Option<Spans> {
        if let Some(spans) = self.records.borrow().get(&id) {
            return Some(Rc::clone(spans));
        }
        let TypeDefinition::Record {
            fields,
            overlapping,
            ..
        } = program.definition(id)?
        else {
            return None;
        };
        let mut spans = Vec::with_capacity(fields.len());
        let mut offset = 0u64;
        for field in fields {
            let Some(layout) = self.layout(program, field.value_type) else {
                break;
            };
            if *overlapping {
                spans.push((0, layout.size));
                continue;
            }
            let Some(start) = offset.checked_next_multiple_of(layout.align) else {
                break;
            };
            spans.push((start, layout.size));
            let Some(end) = start.checked_add(layout.size) else {
                break;
            };
            offset = end;
        }
        let spans = Rc::new(spans);
        self.records.borrow_mut().insert(id, Rc::clone(&spans));
        Some(spans)
    }

    /// The place of each field of the record `id` among its fields, by
    /// its name, found once: the first of each name.
    fn named(&self, program: &Program, id: TypeId) -> Option<Named> {
        if let Some(named) = self.named.borrow().get(&id) {
            return Some(Rc::clone(named));
        }
        let TypeDefinition::Record { fields, .. } = program.definition(id)? else {
            return None;
        };
        let mut named = HashMap::with_capacity(fields.len());
        for (at, field) in fields.iter().enumerate() {
            named.entry(field.name.clone()).or_insert(at);
        }
        let named = Rc::new(named);
        self.named.borrow_mut().insert(id, Rc::clone(&named));
        Some(named)
    }

    /// Where a value of type `ty` sits in memory: a record's or an
    /// array's found once, from those found of its fields or its
    /// element, as [`Program::layout`] finds it.
    fn layout(&self, program: &Program, ty: ValueType) -> Option<Layout> {
        let ValueType::Aggregate(id) = ty else {
            return program.layout(ty);
        };
        if let Some(layout) = self.layouts.borrow().get(&id) {
            return *layout;
        }
        self.layouts.borrow_mut().insert(id, None);
        let layout = program.layout_of_parts(id, |part| self.layout(program, part));
        self.layouts.borrow_mut().insert(id, layout);
        layout
    }

    /// The size in bytes of a value of type `ty`: a record's or an
    /// array's found once.
    pub(crate) fn size(&self, program: &Program, ty: ValueType) -> Option<u64> {
        Some(self.layout(program, ty)?.size)
    }

    /// The field of the record `id`, whose fields do not overlap, that
    /// the byte `offset` bytes into it is in: its place among the fields
    /// and where it starts. The fields lie in order, each after the one
    /// before, so it is the last that starts at or before the offset.
    pub(crate) fn field_at(
        &self,
        program: &Program,
        id: TypeId,
        offset: u64,
    ) -> Option<(usize, u64)> {
        let spans = self.laid(program, id)?;
        let at = spans
            .partition_point(|(start, _)| *start <= offset)
            .checked_sub(1)?;
        let (start, size) = spans[at];
        (offset - start < size).then_some((at, start))
    }

    /// The type of the field `name` of the record `id`, the first so
    /// named, found in the index of its fields by name, without laying
    /// out the record.
    pub(crate) fn field_type(
        &self,
        program: &Program,
        id: TypeId,
        name: &str,
    ) -> Option<ValueType> {
        let TypeDefinition::Record { fields, .. } = program.definition(id)? else {
            return None;
        };
        Some(fields[*self.named(program, id)?.get(name)?].value_type)
    }

    /// Where the field `name` of the record `id` starts, and its type.
    pub(crate) fn field_named(
        &self,
        program: &Program,
        id: TypeId,
        name: &str,
    ) -> Option<(u64, ValueType)> {
        let TypeDefinition::Record { fields, .. } = program.definition(id)? else {
            return None;
        };
        let at = *self.named(program, id)?.get(name)?;
        let (start, _) = self.laid(program, id)?.get(at).copied()?;
        Some((start, fields[at].value_type))
    }

    /// How many records have had their fields laid out, and how many
    /// records and arrays have had their layouts found.
    #[cfg(test)]
    pub(crate) fn laid_out(&self) -> usize {
        self.records.borrow().len() + self.layouts.borrow().len()
    }
}
