use crate::{
    CaptureKind, CellKind, Layout, Program, RecordLayout, TypeDefinition, TypeId, ValueType,
};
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
/// Its answers are kept by the program's own numbers of its types, so
/// each is that of the program first asked of them: it is given the
/// program it was made for on each question, or one that has only added
/// types to it, as a reading of the program does. Outside this crate a
/// reader keeps a [`ProgramLayouts`](crate::ProgramLayouts) instead,
/// which holds the program it answers for.
#[derive(Debug, Default)]
pub(crate) struct Layouts {
    found: HashMap<TypeId, Option<Layout>>,
}

/// The size and alignment of a record before its first field.
const START: Layout = Layout { size: 0, align: 1 };

impl Layouts {
    /// Where a value of type `ty` sits in memory, as [`Program::layout`]
    /// says: a record's or an array's found once.
    pub(crate) fn layout(&mut self, program: &Program, ty: ValueType) -> Option<Layout> {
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
            let record_layout = program
                .type_meta
                .get(&at)
                .map(|m| m.record_layout)
                .unwrap_or_default();
            // Function pointer (no captures) has pointer layout directly.
            if matches!(
                definition,
                Some(TypeDefinition::Function {
                    capture: CaptureKind::None,
                    ..
                })
            ) {
                self.found.insert(
                    at,
                    Some(Layout {
                        size: u64::from(program.target_layout.pointer_bytes),
                        align: u64::from(program.target_layout.pointer_align),
                    }),
                );
                laying.pop();
                continue;
            }
            let part = match definition {
                Some(TypeDefinition::Record { fields, .. }) => {
                    fields.get(next).map(|field| field.value_type)
                }
                Some(TypeDefinition::Tuple { elements }) => elements.get(next).copied(),
                Some(TypeDefinition::Array { element, .. }) => (next == 0).then_some(*element),
                Some(TypeDefinition::Optional { value }) => (next == 0).then_some(*value),
                Some(TypeDefinition::Cell {
                    inner,
                    kind: CellKind::Copy,
                }) => (next == 0).then_some(*inner),
                Some(TypeDefinition::Enum {
                    variants,
                    discriminant,
                    ..
                }) => {
                    // Lay out discriminant first (slot 0), then all variant fields flattened.
                    if next == 0 {
                        let disc = discriminant.unwrap_or(ValueType::Fixed {
                            bits: 32,
                            signedness: crate::Signedness::Unsigned,
                        });
                        Some(disc)
                    } else {
                        let mut rem = next - 1;
                        let mut found_field = None;
                        for v in variants {
                            if rem < v.fields.len() {
                                found_field = Some(v.fields[rem].value_type);
                                break;
                            }
                            rem -= v.fields.len();
                        }
                        found_field
                    }
                }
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
                let whole = Self::whole(program, &self.found, definition, record_layout, so_far);
                self.found.insert(at, whole);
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
            match laid.and_then(|laid| Self::after(definition, record_layout, next, so_far, laid)) {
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
        let record_layout = program
            .type_meta
            .get(&id)
            .map(|m| m.record_layout)
            .unwrap_or_default();
        let mut offset = 0u64;
        let mut offsets = Vec::with_capacity(fields.len());
        for f in fields {
            let layout = self.layout(program, f.value_type)?;
            if *overlapping {
                offsets.push((0, f.value_type));
                continue;
            }
            let align = match record_layout {
                RecordLayout::Packed(n) => layout.align.min(n.max(1)),
                _ => layout.align,
            };
            offset = offset.checked_next_multiple_of(align)?;
            offsets.push((offset, f.value_type));
            offset = offset.checked_add(layout.size)?;
        }
        Some(offsets)
    }

    /// A record's size and alignment so far, `so_far`, with its next field,
    /// laid out as `part`: put at the next multiple of its alignment, or at
    /// 0 where the fields overlap. An array's element is all it holds.
    fn after(
        definition: Option<&TypeDefinition>,
        record_layout: RecordLayout,
        next: usize,
        so_far: Layout,
        part: Layout,
    ) -> Option<Layout> {
        match definition? {
            TypeDefinition::Record { overlapping, .. } => {
                let eff_align = match record_layout {
                    RecordLayout::Packed(n) => part.align.min(n.max(1)),
                    _ => part.align,
                };
                Some(Layout {
                    size: if *overlapping {
                        so_far.size.max(part.size)
                    } else {
                        so_far
                            .size
                            .checked_next_multiple_of(eff_align)?
                            .checked_add(part.size)?
                    },
                    align: so_far.align.max(eff_align),
                })
            }
            TypeDefinition::Tuple { .. } => Some(Layout {
                size: so_far
                    .size
                    .checked_next_multiple_of(part.align)?
                    .checked_add(part.size)?,
                align: so_far.align.max(part.align),
            }),
            TypeDefinition::Array { .. }
            | TypeDefinition::Cell {
                kind: CellKind::Copy,
                ..
            } => Some(part),
            TypeDefinition::Optional { .. } => {
                // 1-byte discriminant + aligned payload
                let align = part.align.max(1);
                let payload_offset = 1u64.checked_next_multiple_of(align)?;
                let size = payload_offset
                    .checked_add(part.size)?
                    .checked_next_multiple_of(align)?;
                Some(Layout { size, align })
            }
            TypeDefinition::Enum { .. } => {
                if next == 0 {
                    // Discriminant layout
                    Some(part)
                } else {
                    // Track max alignment across variants; exact variant sizes computed in `whole`.
                    Some(Layout {
                        size: so_far.size,
                        align: so_far.align.max(part.align),
                    })
                }
            }
            _ => None,
        }
    }

    /// A record laid out to its last field, aligned to its most aligned
    /// field and its size rounded up to that alignment; an array its
    /// elements end to end, aligned as one element.
    fn whole(
        program: &Program,
        found: &HashMap<TypeId, Option<Layout>>,
        definition: Option<&TypeDefinition>,
        record_layout: RecordLayout,
        so_far: Layout,
    ) -> Option<Layout> {
        match definition? {
            TypeDefinition::Record { .. } => {
                let align = match record_layout {
                    RecordLayout::Aligned(n) => so_far.align.max(n.max(1)),
                    RecordLayout::Packed(n) => so_far.align.min(n.max(1)),
                    RecordLayout::C | RecordLayout::Transparent => so_far.align,
                };
                Some(Layout {
                    size: so_far.size.checked_next_multiple_of(align)?,
                    align,
                })
            }
            TypeDefinition::Tuple { .. } => Some(Layout {
                size: so_far.size.checked_next_multiple_of(so_far.align)?,
                align: so_far.align,
            }),
            TypeDefinition::Array { length, .. } => Some(Layout {
                size: so_far.size.checked_mul(*length)?,
                align: so_far.align,
            }),
            TypeDefinition::Optional { .. }
            | TypeDefinition::Cell {
                kind: CellKind::Copy,
                ..
            } => Some(so_far),
            TypeDefinition::Enum {
                variants,
                discriminant,
                ..
            } => {
                let disc_ty = discriminant.unwrap_or(ValueType::Fixed {
                    bits: 32,
                    signedness: crate::Signedness::Unsigned,
                });
                let disc_layout = program.unit_layout(disc_ty)?;
                let mut max_payload_size = 0u64;
                let mut max_align = disc_layout.align.max(so_far.align);
                for v in variants {
                    let mut v_size = 0u64;
                    let mut v_align = 1u64;
                    for f in &v.fields {
                        let fl = match f.value_type {
                            ValueType::Aggregate(inner) => found.get(&inner).copied().flatten()?,
                            other => program.unit_layout(other)?,
                        };
                        v_size = v_size
                            .checked_next_multiple_of(fl.align)?
                            .checked_add(fl.size)?;
                        v_align = v_align.max(fl.align);
                    }
                    v_size = v_size.checked_next_multiple_of(v_align)?;
                    max_payload_size = max_payload_size.max(v_size);
                    max_align = max_align.max(v_align);
                }
                let payload_offset = disc_layout.size.checked_next_multiple_of(max_align)?;
                let total = payload_offset
                    .checked_add(max_payload_size)?
                    .checked_next_multiple_of(max_align)?;
                Some(Layout {
                    size: total,
                    align: max_align,
                })
            }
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
