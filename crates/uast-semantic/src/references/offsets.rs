use crate::{Layout, Program, TypeDefinition, TypeId, ValueType};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Where each field of a record lies, the start and the size of each in
/// order, and each field's place among them by its name.
type Laid = Rc<(Vec<(u64, u64)>, HashMap<String, usize>)>;

/// Where the fields of the records the inference reaches parts of lie,
/// and how large the records are: each record's found in one walk of its
/// fields the first time it is asked for and kept for every other part
/// reached, so that reaching each of many parts of a record of many
/// fields takes time near linear in them, where each was walked to from
/// the first field, and each field before it from the first again. It
/// is kept while the records it has found are not changed: for one
/// reading of a program, which adds types and changes none.
#[derive(Debug, Default)]
pub(crate) struct Offsets {
    records: RefCell<HashMap<TypeId, Laid>>,
    layouts: RefCell<HashMap<TypeId, Layout>>,
}

impl Offsets {
    /// Where the fields of the record `id` lie, found once: as far as
    /// the first field whose type has no layout, as
    /// [`Program::field_offset`] finds each.
    fn laid(&self, program: &Program, id: TypeId) -> Option<Laid> {
        if let Some(laid) = self.records.borrow().get(&id) {
            return Some(Rc::clone(laid));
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
        let mut named = HashMap::with_capacity(fields.len());
        for (at, field) in fields.iter().enumerate() {
            named.entry(field.name.clone()).or_insert(at);
        }
        let laid = Rc::new((spans, named));
        self.records.borrow_mut().insert(id, Rc::clone(&laid));
        Some(laid)
    }

    /// Where a value of type `ty` sits in memory: a record's or an
    /// array's found once.
    fn layout(&self, program: &Program, ty: ValueType) -> Option<Layout> {
        let ValueType::Aggregate(id) = ty else {
            return program.layout(ty);
        };
        if let Some(layout) = self.layouts.borrow().get(&id) {
            return Some(*layout);
        }
        let layout = program.layout(ty)?;
        self.layouts.borrow_mut().insert(id, layout);
        Some(layout)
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
        let laid = self.laid(program, id)?;
        let spans = &laid.0;
        let at = spans
            .partition_point(|(start, _)| *start <= offset)
            .checked_sub(1)?;
        let (start, size) = spans[at];
        (offset - start < size).then_some((at, start))
    }

    /// The type of the field `name` of the record `id`, the first so
    /// named, found in the index of its fields by name.
    pub(crate) fn field_type(
        &self,
        program: &Program,
        id: TypeId,
        name: &str,
    ) -> Option<ValueType> {
        let TypeDefinition::Record { fields, .. } = program.definition(id)? else {
            return None;
        };
        let laid = self.laid(program, id)?;
        Some(fields[*laid.1.get(name)?].value_type)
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
        let laid = self.laid(program, id)?;
        let at = *laid.1.get(name)?;
        let (start, _) = laid.0.get(at)?;
        Some((*start, fields[at].value_type))
    }
}
