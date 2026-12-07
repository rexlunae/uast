//! Sizes, alignments and offsets for x86-64 Linux, as clang lays out
//! classes under the Itanium C++ ABI, `#pragma pack` and `alignas`
//! honored.

use std::rc::Rc;

use super::{Builtin, Context, EntityId, EntityKind, FunctionKind, Layout, Sema, Type, TypeId};
use crate::syntax::{Access, Attribute, Operator, RecordKind};

impl Sema {
    /// A type's size and alignment in bytes, as `sizeof` and `alignof`
    /// give them; none for an incomplete or dependent type.
    pub fn size_align(&mut self, t: TypeId) -> Option<(u64, u64)> {
        let c = self.canonical(t);
        let c = self.unqualified(c);
        match self.ty(c).clone() {
            Type::Builtin(Builtin::Void) => None,
            Type::Builtin(b) => Some(b.size_align()),
            Type::Pointer(_) => Some((8, 8)),
            Type::LValueReference(i) | Type::RValueReference(i) => self.size_align(i),
            Type::MemberPointer { pointee, .. } => {
                let pc = self.canonical(pointee);
                match self.ty(pc) {
                    Type::Function { .. } => Some((16, 8)),
                    _ => Some((8, 8)),
                }
            }
            Type::ConstantArray { element, size } => {
                let (s, a) = self.size_align(element)?;
                Some((s * size, a))
            }
            Type::Record(r) => {
                let def = self.definition(r)?;
                let l = self.layout(def)?;
                Some((l.size, l.align))
            }
            Type::Enum(e) => {
                let u = self.enum_underlying(e);
                self.size_align(u)
            }
            Type::Atomic(inner) => {
                let (s, a) = self.size_align(inner)?;
                let mut width = s;
                if !width.is_power_of_two() {
                    width = width.next_power_of_two();
                }
                let align = if width != a && width <= 16 { width } else { a };
                Some((width.div_ceil(align) * align, align))
            }
            Type::Vector { bytes, .. } => {
                let b = bytes.next_power_of_two();
                Some((b, b))
            }
            _ => None,
        }
    }

    /// The layout of a class's definition.
    pub fn layout(&mut self, def: EntityId) -> Option<Rc<Layout>> {
        if let Some(l) = self.layouts.get(&def) {
            return Some(l.clone());
        }
        let r = self.record(def)?.clone();
        if !r.defined {
            return None;
        }
        self.instantiate_members(def);
        // Guards a class that contains itself.
        self.layouts.insert(
            def,
            Rc::new(Layout {
                align: 1,
                ..Layout::default()
            }),
        );
        let attrs = self.entity(def).attributes.clone();
        let packed = has(&attrs, "packed");
        let max_field_align = if packed { Some(1) } else { r.pack };
        let mut align: u64 = 1;
        let mut data_bits: u64 = 0;
        let mut size_bits: u64 = 0;
        let mut layout = Layout::default();
        let union = r.kind == RecordKind::Union;
        // Bases.
        let bases = self.bases(def);
        let flags = self.virtual_flags(def);
        let mut dynamic_base = false;
        let mut base_defs = vec![];
        // Virtual bases, direct and inherited: each base before its own,
        // in the order the bases are written.
        let mut virtual_bases: Vec<EntityId> = vec![];
        for (i, b) in bases.iter().enumerate() {
            let Some(rec) = self.record_of(*b) else {
                continue;
            };
            let Some(bdef) = self.definition(rec) else {
                continue;
            };
            let Some(bl) = self.layout(bdef) else {
                continue;
            };
            dynamic_base |= bl.dynamic;
            if flags.get(i).copied().unwrap_or(false) {
                if !virtual_bases.contains(&bdef) {
                    virtual_bases.push(bdef);
                }
            } else {
                base_defs.push((bdef, bl.clone()));
            }
            for v in bl.virtual_bases.iter() {
                if !virtual_bases.contains(v) {
                    virtual_bases.push(*v);
                }
            }
        }
        let own_virtual = self
            .entity(def)
            .children
            .clone()
            .iter()
            .any(|m| matches!(&self.entity(*m).kind, EntityKind::Function(f) if f.is_virtual));
        let dynamic = own_virtual || dynamic_base || !virtual_bases.is_empty();
        // A primary base: the first dynamic base. Without one, a dynamic
        // class begins with its own virtual table pointer.
        let primary = base_defs.iter().position(|(_, bl)| bl.dynamic);
        if dynamic && primary.is_none() {
            data_bits = 64;
            size_bits = 64;
            // `#pragma pack` limits the table pointer's alignment too.
            align = max_field_align.map_or(8, |m| m.min(8));
        }
        let mut order: Vec<usize> = (0..base_defs.len()).collect();
        if let Some(p) = primary {
            order.retain(|i| *i != p);
            order.insert(0, p);
        }
        let mut at_zero: Vec<EntityId> = vec![];
        for i in order {
            let (bdef, bl) = base_defs[i].clone();
            let mut balign = bl.nv_align.max(1);
            if let Some(m) = max_field_align {
                balign = balign.min(m);
            }
            let first = self.record(bdef).map(|r| r.first).unwrap_or(bdef);
            if bl.empty {
                let mut offset = 0;
                if at_zero.contains(&first) {
                    offset = (data_bits / 8).div_ceil(balign) * balign;
                }
                if offset == 0 {
                    at_zero.push(first);
                }
                layout.bases.push((bdef, offset));
                size_bits = size_bits.max((offset + bl.size) * 8);
            } else {
                let offset = (data_bits / 8).div_ceil(balign) * balign;
                if offset == 0 {
                    at_zero.push(first);
                }
                layout.bases.push((bdef, offset));
                let base_data = if self.is_pod(bdef) {
                    bl.size * 8
                } else {
                    bl.nv_data_bits.div_ceil(8) * 8
                };
                data_bits = offset * 8 + base_data;
                size_bits = size_bits.max(data_bits);
            }
            align = align.max(balign);
        }
        // Fields.
        let mut zero_size = 0;
        let mut empty_at: Vec<(EntityId, u64)> = at_zero.iter().map(|f| (*f, 0)).collect();
        let members = self.entity(def).children.clone();
        let mut last_unit: Option<(u64, u64)> = None;
        for m in members {
            let EntityKind::Field(f) = self.entity(m).kind.clone() else {
                continue;
            };
            let ctx = self.context_of(m);
            let ty = self.resolve_type(&f.ty, &ctx);
            let mattrs = self.entity(m).attributes.clone();
            let canonical = self.canonical(ty);
            let is_reference = matches!(
                self.ty(self.unqualified(canonical)),
                Type::LValueReference(_) | Type::RValueReference(_)
            );
            let (fsize, mut falign) = if is_reference {
                (8, 8)
            } else {
                match self.size_align(ty) {
                    Some(sa) => sa,
                    None => match *self.ty(self.unqualified(canonical)) {
                        Type::IncompleteArray(e) => {
                            let (_, a) = self.size_align(e).unwrap_or((0, 1));
                            (0, a)
                        }
                        _ => (0, 1),
                    },
                }
            };
            if let Some(n) = self.aligned(&mattrs, &ctx) {
                falign = falign.max(n);
            }
            if packed || has(&mattrs, "packed") {
                falign = 1;
            }
            if let Some(m) = r.pack {
                falign = falign.min(m);
            }
            let falign = falign.max(1);
            if let Some(width) = &f.bit_width {
                let width = self
                    .evaluate(width.clone(), &ctx)
                    .ok()
                    .and_then(|v| v.integer())
                    .unwrap_or(0) as u64;
                let unit_bits = fsize * 8;
                let unit_align_bits = falign * 8;
                let mut offset = if union { 0 } else { data_bits };
                if width == 0 {
                    offset = offset.div_ceil(unit_align_bits.max(8)) * unit_align_bits.max(8);
                    data_bits = offset;
                    last_unit = None;
                    continue;
                }
                let straddles = unit_bits > 0
                    && !packed
                    && r.pack.is_none_or(|p| p * 8 >= unit_bits)
                    && offset / unit_bits != (offset + width - 1) / unit_bits;
                if straddles {
                    offset = offset.div_ceil(unit_bits) * unit_bits;
                }
                layout.fields.insert(m, offset);
                let end = offset + width;
                if union {
                    data_bits = data_bits.max(end);
                } else {
                    data_bits = end;
                }
                size_bits = size_bits.max(data_bits);
                if !self.entity(m).name.is_empty() {
                    align = align.max(falign);
                }
                last_unit = Some((offset, unit_bits));
                continue;
            }
            last_unit = None;
            // `[[no_unique_address]]`: an empty member takes no room, and
            // a member's tail padding may hold what follows.
            let overlapping = !is_reference && has(&mattrs, "no_unique_address");
            let class = if overlapping {
                self.record_of(ty)
            } else {
                None
            };
            let class_def = class.and_then(|c| self.definition(c));
            let class_layout = class_def.and_then(|d| self.layout(d));
            if let (Some(c), Some(cl)) = (class, &class_layout)
                && cl.empty
                && !union
            {
                let first = self.record(c).map(|r| r.first).unwrap_or(c);
                let mut offset = 0;
                while empty_at.contains(&(first, offset)) {
                    offset += falign;
                }
                empty_at.push((first, offset));
                zero_size += 1;
                layout.fields.insert(m, offset * 8);
                size_bits = size_bits.max((offset + fsize) * 8);
                align = align.max(falign);
                continue;
            }
            let used = match (class_def, &class_layout) {
                (Some(d), Some(cl)) if !self.is_pod(d) => cl.data_bits.div_ceil(8),
                _ => fsize,
            };
            let start = if union { 0 } else { data_bits.div_ceil(8) * 8 };
            let offset_bytes = (start / 8).div_ceil(falign) * falign;
            layout.fields.insert(m, offset_bytes * 8);
            if let Some(c) = class
                && class_layout.as_ref().is_some_and(|l| l.empty)
            {
                let first = self.record(c).map(|r| r.first).unwrap_or(c);
                empty_at.push((first, offset_bytes));
            }
            let end = (offset_bytes + used) * 8;
            if union {
                data_bits = data_bits.max(end);
            } else {
                data_bits = end;
            }
            size_bits = size_bits.max(data_bits).max((offset_bytes + fsize) * 8);
            align = align.max(falign);
        }
        let _ = last_unit;
        if let Some(n) = self.aligned(&attrs, &self.context_of(def)) {
            align = align.max(n);
        }
        // Without its virtual bases: what it takes as another's base.
        layout.nv_data_bits = data_bits;
        layout.nv_align = align;
        layout.nonvirtual_bases = layout.bases.len();
        // Virtual bases, after everything else, each once.
        if !union {
            for v in &virtual_bases {
                let Some(vl) = self.layout(*v) else {
                    continue;
                };
                let valign = vl.nv_align.max(1);
                let offset = if vl.empty {
                    let first = self.record(*v).map(|r| r.first).unwrap_or(*v);
                    if at_zero_virtual(&layout, first, self) {
                        (data_bits / 8).div_ceil(valign) * valign
                    } else {
                        0
                    }
                } else {
                    (data_bits / 8).div_ceil(valign) * valign
                };
                layout.bases.push((*v, offset));
                if !vl.empty {
                    data_bits = offset * 8 + vl.nv_data_bits.div_ceil(8) * 8;
                }
                size_bits = size_bits
                    .max(data_bits)
                    .max((offset + vl.size.min(vl.nv_data_bits.div_ceil(8).max(1))) * 8);
                align = align.max(valign);
            }
        }
        layout.virtual_bases = virtual_bases.clone();
        let empty = !dynamic
            && layout.fields.len() == zero_size
            && base_defs.iter().all(|(_, bl)| bl.empty);
        let mut size = size_bits.div_ceil(8);
        if size == 0 {
            size = 1;
        }
        size = size.div_ceil(align) * align;
        layout.size = size;
        layout.align = align;
        layout.data_bits = if empty { 0 } else { data_bits };
        layout.dynamic = dynamic;
        layout.empty = empty;
        let layout = Rc::new(layout);
        self.layouts.insert(def, layout.clone());
        Some(layout)
    }

    /// A named data member's offset in bits within a class, and its type,
    /// looking into anonymous members and bases.
    pub fn field_offset(&mut self, record: EntityId, name: &str) -> Option<(u64, TypeId)> {
        let def = self.definition(record)?;
        let layout = self.layout(def)?;
        for m in self.entity(def).children.clone() {
            let EntityKind::Field(f) = self.entity(m).kind.clone() else {
                continue;
            };
            let ctx = self.context_of(m);
            let ty = self.resolve_type(&f.ty, &ctx);
            let at = layout.fields.get(&m).copied().unwrap_or(0);
            if *self.entity(m).name == *name {
                return Some((at, ty));
            }
            if self.entity(m).name.is_empty()
                && let Some(inner) = self.record_of(ty)
                && let Some((o, t)) = self.field_offset(inner, name)
            {
                return Some((at + o, t));
            }
        }
        for (b, offset) in layout.bases.clone() {
            if let Some((o, t)) = self.field_offset(b, name) {
                return Some((offset * 8 + o, t));
            }
        }
        None
    }

    /// The alignment an `alignas(N)` or `__attribute__((aligned(N)))`
    /// asks for, the largest when several do.
    fn aligned(&mut self, attrs: &[Attribute], ctx: &Context) -> Option<u64> {
        let mut out = None;
        for a in attrs {
            if &*a.name != "aligned" && &*a.name != "__aligned__" && &*a.name != "alignas" {
                continue;
            }
            let n = match &a.arguments {
                None => 16,
                Some(tokens) => {
                    let inner = tokens.clone();
                    match crate::Parser::type_in(&self.tokens, inner.clone()) {
                        Some(t) if &*a.name == "alignas" && self.names_type(&t, ctx) => {
                            let ty = self.resolve_type(&t, ctx);
                            self.size_align(ty).map(|s| s.1).unwrap_or(1)
                        }
                        _ => match self.evaluate(inner, ctx) {
                            Ok(v) => v.integer().unwrap_or(1) as u64,
                            Err(_) => continue,
                        },
                    }
                }
            };
            out = Some(out.map_or(n, |o: u64| o.max(n)));
        }
        out
    }

    fn names_type(&mut self, t: &crate::syntax::TypeName, ctx: &Context) -> bool {
        use crate::syntax::TypeName;
        match t {
            TypeName::Named(n) => match self.resolve_name(n, ctx) {
                Some((super::Found::Type(_), _)) => true,
                Some((super::Found::Entity(e), _)) => matches!(
                    self.entity(e).kind,
                    EntityKind::Record(_) | EntityKind::Enumeration(_) | EntityKind::Alias(_)
                ),
                None => false,
            },
            TypeName::Builtin(_) => true,
            _ => false,
        }
    }

    /// Whether a class has no data: what an empty base takes no room for.
    pub fn is_empty_class(&mut self, r: EntityId) -> bool {
        match self.definition(r).and_then(|d| self.layout(d)) {
            Some(l) => l.empty,
            None => false,
        }
    }

    /// Whether a class is a POD as C++03 defines it, which the Itanium ABI
    /// lays out without reusing its tail padding.
    pub fn is_pod(&mut self, def: EntityId) -> bool {
        let r = match self.record(def) {
            Some(r) => r.clone(),
            None => return true,
        };
        self.instantiate_members(def);
        if !r.bases.is_empty() {
            return false;
        }
        let mut access = if r.kind == RecordKind::Class {
            Access::Private
        } else {
            Access::Public
        };
        let name = self.entity(def).name.clone();
        for m in self.entity(def).children.clone() {
            match self.entity(m).kind.clone() {
                EntityKind::Access(a) => access = a,
                EntityKind::Function(f) => {
                    if f.is_virtual {
                        return false;
                    }
                    match f.kind {
                        FunctionKind::Constructor | FunctionKind::Destructor => return false,
                        _ => {
                            if &*self.entity(m).name == Operator::Assign.function_name() {
                                let _ = &name;
                                return false;
                            }
                        }
                    }
                }
                EntityKind::Field(f) => {
                    if access != Access::Public {
                        return false;
                    }
                    let ctx = self.context_of(m);
                    let t = self.resolve_type(&f.ty, &ctx);
                    let mut c = self.canonical(t);
                    c = self.unqualified(c);
                    while let Type::ConstantArray { element, .. } = *self.ty(c) {
                        c = self.canonical(element);
                        c = self.unqualified(c);
                    }
                    match *self.ty(c) {
                        Type::LValueReference(_) | Type::RValueReference(_) => return false,
                        Type::Record(fr) => {
                            if let Some(fd) = self.definition(fr)
                                && fd != def
                                && !self.is_pod(fd)
                            {
                                return false;
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        true
    }
}

fn has(attrs: &[Attribute], name: &str) -> bool {
    attrs
        .iter()
        .any(|a| &*a.name == name || a.name.trim_matches('_') == name)
}

/// Whether an empty virtual base's class already has a subobject at
/// offset 0 of the class being laid out.
fn at_zero_virtual(layout: &Layout, first: EntityId, sema: &Sema) -> bool {
    layout
        .bases
        .iter()
        .any(|(b, o)| *o == 0 && sema.record(*b).map(|r| r.first).unwrap_or(*b) == first)
}
