use crate::{Layout, Program, TypeDefinition, TypeId, ValueType};
use std::collections::HashMap;

/// The layouts of the records and arrays of a program, each found once
/// and kept ([`Program::layout`]). A record or an array is laid out from
/// the layouts of its fields or its element by a walk that keeps what it
/// is laying out on the heap, each record or array with the place of its
/// next part and its size and alignment so far, and not on the stack: so
/// a record nested in thousands of others is laid out on a thread with
/// little stack, in time linear in the records and their fields. One that
/// holds itself, through any number of others, has no layout: it is held
/// to have none while it is laid out, so a part of it that holds it has
/// none, and so has it, as a value of it would be endless.
///
/// A reader that asks for the layouts of many types of one program, or
/// the offsets of the fields of many of its records, keeps one of these
/// for all its questions, so that a record nested in many others is laid
/// out once for the reader and not again for each question that reaches
/// it. Its answers are those of that one program, as it was when first
/// asked: a reader whose program's types change makes a new one.
#[derive(Debug, Default)]
pub struct Layouts {
    found: HashMap<TypeId, Option<Layout>>,
}

/// The size and alignment of a record before its first field.
const START: Layout = Layout { size: 0, align: 1 };

impl Layouts {
    /// Where a value of type `ty` sits in memory, as [`Program::layout`]
    /// says: a record's or an array's found once.
    pub fn layout(&mut self, program: &Program, ty: ValueType) -> Option<Layout> {
        let ValueType::Aggregate(id) = ty else {
            return program.unit_layout(ty);
        };
        Self::visit();
        if let Some(found) = self.found.get(&id) {
            return *found;
        }
        self.found.insert(id, None);
        let mut laying = vec![(id, 0, START)];
        while let Some(&(at, next, so_far)) = laying.last() {
            let definition = program.definition(at);
            let part = match definition {
                Some(TypeDefinition::Record { fields, .. }) => {
                    fields.get(next).map(|field| field.value_type)
                }
                Some(TypeDefinition::Array { element, .. }) => (next == 0).then_some(*element),
                // Nothing else is held in place: what an object or a
                // list is is reached through a reference, how many
                // elements a run has is not in its type, nor which
                // record implements an interface.
                _ => {
                    laying.pop();
                    continue;
                }
            };
            let Some(part) = part else {
                // Every part is laid out, and so is the whole.
                self.found.insert(at, Self::whole(definition, so_far));
                laying.pop();
                continue;
            };
            Self::visit();
            let laid = match part {
                ValueType::Aggregate(inner) => match self.found.get(&inner) {
                    Some(found) => *found,
                    None => {
                        self.found.insert(inner, None);
                        laying.push((inner, 0, START));
                        continue;
                    }
                },
                _ => program.unit_layout(part),
            };
            match laid.and_then(|laid| Self::after(definition, so_far, laid)) {
                Some(so_far) => {
                    if let Some(top) = laying.last_mut() {
                        *top = (at, next + 1, so_far);
                    }
                }
                // A part with no layout leaves the whole with none.
                None => {
                    laying.pop();
                }
            }
        }
        self.found.get(&id).copied().flatten()
    }

    /// The offset in bytes of each field of record `id`, in order, and its
    /// type, as [`Program::field_offsets`] says: each field's layout
    /// found once, as [`layout`](Self::layout) finds it.
    pub fn field_offsets(
        &mut self,
        program: &Program,
        id: TypeId,
    ) -> Option<Vec<(u64, ValueType)>> {
        let TypeDefinition::Record {
            fields,
            overlapping,
            ..
        } = program.definition(id)?
        else {
            return None;
        };
        let mut offset = 0u64;
        let mut offsets = Vec::with_capacity(fields.len());
        for f in fields {
            let layout = self.layout(program, f.value_type)?;
            if *overlapping {
                offsets.push((0, f.value_type));
                continue;
            }
            offset = offset.checked_next_multiple_of(layout.align)?;
            offsets.push((offset, f.value_type));
            offset = offset.checked_add(layout.size)?;
        }
        Some(offsets)
    }

    /// A record's size and alignment so far, `so_far`, with its next field,
    /// laid out as `part`: put at the next multiple of its alignment, or at
    /// 0 where the fields overlap. An array's element is all it holds.
    fn after(definition: Option<&TypeDefinition>, so_far: Layout, part: Layout) -> Option<Layout> {
        match definition? {
            TypeDefinition::Record { overlapping, .. } => Some(Layout {
                size: if *overlapping {
                    so_far.size.max(part.size)
                } else {
                    so_far
                        .size
                        .checked_next_multiple_of(part.align)?
                        .checked_add(part.size)?
                },
                align: so_far.align.max(part.align),
            }),
            TypeDefinition::Array { .. } => Some(part),
            _ => None,
        }
    }

    /// A record laid out to its last field, aligned to its most aligned
    /// field and its size rounded up to that alignment; an array its
    /// elements end to end, aligned as one element.
    fn whole(definition: Option<&TypeDefinition>, so_far: Layout) -> Option<Layout> {
        match definition? {
            TypeDefinition::Record { .. } => Some(Layout {
                size: so_far.size.checked_next_multiple_of(so_far.align)?,
                align: so_far.align,
            }),
            TypeDefinition::Array { length, .. } => Some(Layout {
                size: so_far.size.checked_mul(*length)?,
                align: so_far.align,
            }),
            _ => None,
        }
    }

    /// How many records and arrays have been laid out, or found to have
    /// no layout.
    #[cfg(test)]
    pub(crate) fn found(&self) -> usize {
        self.found.len()
    }

    /// Counts, in a test, one type a walk looks at
    /// ([`visits`](Self::visits)).
    fn visit() {
        #[cfg(test)]
        VISITS.with(|visits| visits.set(visits.get() + 1));
    }

    /// How many types every walk has looked at, on this thread, each time
    /// it looked at one: each record or array it is asked for, laid out
    /// already or not, and each part of one it lays out, a record or an
    /// array among them looked at again once it is laid out.
    #[cfg(test)]
    pub(crate) fn visits() -> usize {
        VISITS.with(std::cell::Cell::get)
    }
}

#[cfg(test)]
thread_local! {
    /// [`Layouts::visits`].
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
