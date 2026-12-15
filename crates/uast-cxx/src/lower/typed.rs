//! Classes kept as records: in a lowering asked to keep them
//! ([`lower_classes`](super::lower_classes)), a class whose layout is
//! that of a record of the semantic layer is held as one, and the
//! program states what its pointers reach and which functions are the
//! class's members, so that the semantic layer can make references of
//! the pointers and a backend can write the class with its methods.
//! Nothing else about the lowered program changes: members are still
//! read and written at their offsets.
use std::collections::{HashMap, HashSet};

use uast_core::Span;
use uast_semantic::{
    Dispatcher, Field, Function, Member, MemberRole, Signedness, Tagged, TypeDefinition, ValueType,
};

use super::body::THIS;
use super::implementing::Implementing;
use super::{Pending, PendingKind, ProgramLowering};
use crate::sema::{EntityId, EntityKind, FunctionKind, Type, TypeId};
use crate::syntax::{Definition, Operator, RecordKind};

impl ProgramLowering<'_> {
    /// The record a class is held as, when classes are kept and this one
    /// is plain: it has fields, each a scalar or such a class, no
    /// bit-fields, and either no bases and no virtual functions, or one
    /// base that is an interface ([`interface`](Self::interface)), whose
    /// functions it overrides; and the record made of its fields (after
    /// the tag, where it has that base) lies in memory as the class
    /// does.
    pub(crate) fn record(&mut self, t: TypeId) -> Option<ValueType> {
        if !self.typed {
            return None;
        }
        let r = self.sema.record_of(t)?;
        let def = self.sema.definition(r)?;
        let key = (self.unit, def);
        if let Some(known) = self.records.get(&key) {
            return *known;
        }
        // A class that contains itself is no record, nor one a lowering
        // with it kept could not lower so.
        self.records.insert(key, None);
        if self.unkept.contains(&key) {
            return None;
        }
        let made = self.make_record(t, def);
        self.records.insert(key, made);
        if made.is_some() {
            self.kept.borrow_mut().insert(key);
        }
        made
    }

    fn make_record(&mut self, t: TypeId, def: EntityId) -> Option<ValueType> {
        let layout = self.sema.layout(def)?;
        let class = self.sema.record(def)?.clone();
        if class.kind == RecordKind::Union || !layout.virtual_bases.is_empty() || layout.empty {
            return None;
        }
        // The interface it implements: its one base, where it lies.
        let interface = match layout.bases.as_slice() {
            [] if !layout.dynamic => None,
            [(base, 0)] if layout.dynamic => {
                let base = self.sema.type_of_entity(*base);
                match self.interface(base)? {
                    ValueType::Aggregate(id) => Some(id),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let mut fields = vec![];
        let mut offsets = vec![];
        // The fields that are pointers, with their types: what each
        // points at is stated once the record is made.
        let mut pointers = vec![];
        for m in self.sema.entity(def).children.clone() {
            let EntityKind::Field(f) = self.sema.entity(m).kind.clone() else {
                continue;
            };
            let name = self.sema.entity(m).name.to_string();
            if f.bit_width.is_some() || name.is_empty() {
                return None;
            }
            let ctx = self.sema.context_of(m);
            let ty = self.sema.resolve_type(&f.ty, &ctx);
            let Some(value_type) = self.part(ty) else {
                self.holds_bytes(t, def, ty);
                return None;
            };
            offsets.push((name.clone(), *layout.fields.get(&m)?));
            if value_type == ValueType::Pointer {
                pointers.push((name.clone(), ty));
            }
            fields.push(Field { name, value_type });
        }
        // A class with no data of its own is no record, but one that
        // implements an interface is: of its number alone.
        if fields.is_empty() && interface.is_none() {
            return None;
        }
        // Where the layout keeps the class's tag: a field of its own,
        // first, named as no member is.
        let mut tag = String::from("tag__");
        while fields.iter().any(|f: &Field| f.name == tag) {
            tag.push('_');
        }
        if interface.is_some() {
            offsets.insert(0, (tag.clone(), 0));
            fields.insert(
                0,
                Field {
                    name: tag.clone(),
                    value_type: ValueType::Fixed {
                        bits: 64,
                        signedness: Signedness::Unsigned,
                    },
                },
            );
        }
        let (name, base, number) = self.type_name(t);
        let id = uast_semantic::TypeId(self.program.types.len() as u32);
        self.program.types.push(TypeDefinition::Record {
            name: name.clone(),
            fields,
            overlapping: false,
            span: Span::EMPTY,
        });
        let record = ValueType::Aggregate(id);
        // The fields and their offsets are in the same order.
        let same = self
            .program
            .layout(record)
            .is_some_and(|l| l.size == layout.size)
            && self.program.field_offsets(id).is_some_and(|found| {
                found.len() == offsets.len()
                    && found
                        .iter()
                        .zip(&offsets)
                        .all(|((offset, _), (_, bits))| offset * 8 == *bits)
            });
        if !same {
            self.program.types.pop();
            return None;
        }
        self.take_type_name(name, base, number);
        // What each pointer field is declared to point at, for the
        // inference to check: one value, or a run of them.
        let targets: std::collections::BTreeMap<String, ValueType> = pointers
            .into_iter()
            .filter_map(|(field, ty)| Some((field, self.pointee(ty)?)))
            .collect();
        if !targets.is_empty() {
            self.program.claims.fields.insert(id, targets);
        }
        if let Some(interface) = interface {
            self.implemented.insert(id, def);
            self.implementing.insert(
                (self.unit, def),
                Implementing {
                    record: id,
                    interface,
                    field: tag,
                },
            );
        }
        Some(record)
    }

    /// Says why the class `t`, `def`, is left as bytes where it was kept
    /// as a record in the first lowering and its member of type `ty` is
    /// no part of a record now: that member is, or is an array of, a
    /// class that is left as bytes, which nothing else of the class
    /// changes between the lowerings.
    fn holds_bytes(&mut self, t: TypeId, def: EntityId, ty: TypeId) {
        if !self.first_kept.contains(&(self.unit, def)) {
            return;
        }
        let mut held = ty;
        loop {
            let canonical = self.sema.canonical(held);
            held = self.sema.unqualified(canonical);
            let Type::ConstantArray { element, .. } = self.sema.ty(held).clone() else {
                break;
            };
            held = element;
        }
        let why = format!(
            "`{}` stays bytes: it holds `{}`, which stays bytes",
            self.sema.spelling(t),
            self.sema.spelling(held),
        );
        self.holding_bytes
            .borrow_mut()
            .push(((self.unit, def), why));
    }

    /// The name of the type `t`, spelled as an identifier, that no
    /// record or interface of the program has yet, with the spelling
    /// and the number put after it (1 for none): the spelling, or the
    /// first of `_2`, `_3`, .. after it that is free, counted on from
    /// the last given to a type spelled so, so that each name is found
    /// in a few lookups however many classes spell alike.
    fn type_name(&mut self, t: TypeId) -> (String, String, usize) {
        let mut base: String = self
            .sema
            .spelling(t)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            base.insert(0, '_');
        }
        // Two classes may spell alike so (`Box<int>` and `Box_int_`, or
        // `a::S` and `b::S`): each has a name of its own.
        let mut n = self.type_numbers.get(&base).copied().unwrap_or(0);
        loop {
            n += 1;
            let name = match n {
                1 => base.clone(),
                _ => format!("{base}_{n}"),
            };
            if !self.type_names.contains(&name) {
                return (name, base, n);
            }
        }
    }

    /// Takes `name`, given by [`type_name`](Self::type_name) with
    /// `base` and `number`, for the record or interface made of it.
    fn take_type_name(&mut self, name: String, base: String, number: usize) {
        self.type_names.insert(name);
        self.type_numbers.insert(base, number);
    }

    /// The interface a class is stated as, when classes are kept and
    /// this one is nothing but functions for the classes derived from
    /// it to define: it has no bases and no data, and every member of
    /// it is a virtual function that is pure, but for a destructor that
    /// does nothing. Its methods are stated
    /// once the functions that call them are made
    /// ([`state_dispatch`](Self::state_dispatch)).
    pub(crate) fn interface(&mut self, t: TypeId) -> Option<ValueType> {
        if !self.typed {
            return None;
        }
        let r = self.sema.record_of(t)?;
        let def = self.sema.definition(r)?;
        let key = (self.unit, def);
        if let Some(known) = self.interfaces.get(&key) {
            return *known;
        }
        let made = self.make_interface(t, def);
        self.interfaces.insert(key, made);
        made
    }

    fn make_interface(&mut self, t: TypeId, def: EntityId) -> Option<ValueType> {
        let layout = self.sema.layout(def)?;
        let class = self.sema.record(def)?.clone();
        if class.kind == RecordKind::Union
            || !layout.bases.is_empty()
            || !layout.virtual_bases.is_empty()
            || !layout.dynamic
        {
            return None;
        }
        let mut methods = 0;
        for m in self.sema.entity(def).children.clone() {
            match self.sema.entity(m).kind.clone() {
                // A destructor that does nothing: an object of a class
                // derived from this one has nothing of it to destroy.
                EntityKind::Function(f) if f.kind == FunctionKind::Destructor => {
                    let nothing = match &f.definition {
                        Definition::Default => true,
                        Definition::Body(tokens) => tokens.end == tokens.start + 2,
                        _ => false,
                    };
                    if !nothing {
                        return None;
                    }
                }
                EntityKind::Function(f) => {
                    let pure = f.kind == FunctionKind::Method
                        && f.is_virtual
                        && !f.is_static
                        && f.parameters.is_none()
                        && f.definition == Definition::Pure;
                    if !pure {
                        return None;
                    }
                    methods += 1;
                }
                EntityKind::Access(_) => {}
                _ => return None,
            }
        }
        if methods == 0 {
            return None;
        }
        let (name, base, number) = self.type_name(t);
        self.take_type_name(name.clone(), base, number);
        let id = uast_semantic::TypeId(self.program.types.len() as u32);
        self.program.types.push(TypeDefinition::Interface {
            name,
            methods: vec![],
            span: Span::EMPTY,
        });
        Some(ValueType::Aggregate(id))
    }

    /// The fields of the record `id`, each with its offset and type,
    /// found in one walk of them the first time they are asked for.
    pub(crate) fn record_fields(
        &mut self,
        id: uast_semantic::TypeId,
    ) -> Option<super::program_lowering::RecordFields> {
        if let Some(fields) = self.record_fields.get(&id) {
            return Some(fields.clone());
        }
        let Some(TypeDefinition::Record { fields, .. }) = self.program.definition(id) else {
            return None;
        };
        let found: super::program_lowering::RecordFields = fields
            .iter()
            .zip(self.program.field_offsets(id)?)
            .map(|(field, (offset, ty))| (field.name.clone(), offset, ty))
            .collect();
        self.record_fields.insert(id, found.clone());
        Some(found)
    }

    /// Whether a value of type `ty` is a record that implements an
    /// interface or holds one, in a field or an element, at any depth.
    /// A record or an array holds only what was made before it, so what
    /// is found of each holds for the rest of the lowering.
    pub(crate) fn holds_implementing(&mut self, ty: ValueType) -> bool {
        let ValueType::Aggregate(id) = ty else {
            return false;
        };
        if let Some(known) = self.holding.get(&id) {
            return *known;
        }
        let holds = self.implemented.contains_key(&id)
            || match self.program.definition(id).cloned() {
                Some(TypeDefinition::Record { fields, .. }) => fields
                    .iter()
                    .any(|field| self.holds_implementing(field.value_type)),
                Some(TypeDefinition::Array { element, .. }) => self.holds_implementing(element),
                _ => false,
            };
        self.holding.insert(id, holds);
        holds
    }

    /// Whether the class `def` is kept as a record that implements the
    /// interface its base is: that base has nothing to make or destroy
    /// but the tag, which the class's own is written over.
    pub(crate) fn implements(&mut self, def: EntityId) -> bool {
        let class = self.sema.type_of_entity(def);
        let unit = self.unit;
        self.record(class).is_some() && self.implementing.contains_key(&(unit, def))
    }

    /// States, where classes are kept, which of the dispatchers `made`
    /// are methods written out: those of the virtual functions of a
    /// class stated as an interface; and of each class kept as a record
    /// that implements an interface and has objects made, the tag they
    /// hold.
    pub(crate) fn state_dispatch(&mut self, made: &[Function]) {
        if !self.typed {
            return;
        }
        // The names of the methods stated of each, which another may not
        // have.
        let mut taken: HashSet<(uast_semantic::TypeId, String)> = self
            .program
            .claims
            .dispatchers
            .values()
            .map(|d| (d.of, d.method.clone()))
            .collect();
        // The number last put after each name, so that many of one name
        // are each named in time near constant.
        let mut numbers: HashMap<(uast_semantic::TypeId, String), usize> = HashMap::new();
        for ((unit, f, deleting, name), function) in self.dispatchers.clone().into_iter().zip(made)
        {
            if function.name != name {
                continue;
            }
            // The class it is a function of, as an interface or as a
            // record that implements one, and its name there, when it
            // is a member function that is no destructor.
            let stated = self
                .in_unit(unit, |p| {
                    let method = matches!(
                        &p.sema.entity(f).kind,
                        EntityKind::Function(func) if func.kind == FunctionKind::Method
                    );
                    let Some(class) = p.sema.entity(f).parent.filter(|_| method) else {
                        return Ok(None);
                    };
                    let implements = p
                        .sema
                        .definition(class)
                        .is_some_and(|def| p.implementing.contains_key(&(p.unit, def)));
                    let class = p.sema.type_of_entity(class);
                    let of = match p.interface(class) {
                        Some(interface) => Some(interface),
                        None => p.record(class).filter(|_| implements),
                    };
                    // An operator is named as Rust names the operation.
                    let name = p.sema.entity(f).name.to_string();
                    let name = match Operator::from_function_name(&name).and_then(operator_name) {
                        Some(word) => word.to_string(),
                        None => name,
                    };
                    Ok(of.map(|of| (of, name)))
                })
                .unwrap_or(None);
            let Some((ValueType::Aggregate(of), base)) = stated.filter(|_| !deleting) else {
                continue;
            };
            if self.program.claims.dispatchers.contains_key(&name) {
                continue;
            }
            // A name of its own among those stated of the same, one
            // Rust can spell.
            let spelled = base.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            let base = if spelled { base } else { name.clone() };
            let numbered = (of, base);
            let mut n = numbers.get(&numbered).copied().unwrap_or(0);
            let method = loop {
                n += 1;
                let method = match n {
                    1 => numbered.1.clone(),
                    _ => format!("{}_{n}", numbered.1),
                };
                if taken.insert((of, method.clone())) {
                    break method;
                }
            };
            numbers.insert(numbered, n);
            self.program
                .claims
                .dispatchers
                .insert(name, Dispatcher { of, method });
        }
        // The first tag of each complete object of a class, where the
        // class is the one that behaves and is the whole.
        let mut whole: HashMap<(usize, EntityId), usize> = HashMap::new();
        for (at, t) in self.tags.iter().enumerate().rev() {
            if t.offset == 0 && t.behaving == t.complete && t.behaving_offset == 0 {
                whole.insert((t.unit, t.complete), at);
            }
        }
        for (class, implementing) in &self.implementing {
            let tag = whole.get(class).copied();
            if let Some(tag) = tag {
                self.program.claims.tagged.insert(
                    implementing.record,
                    Tagged {
                        interface: implementing.interface,
                        field: implementing.field.clone(),
                        tag: tag as u64 + 1,
                    },
                );
            }
        }
    }

    /// The type a part of a record is held as: a scalar, a class kept
    /// as a record, or an array of either.
    pub(crate) fn part(&mut self, t: TypeId) -> Option<ValueType> {
        if let Some(scalar) = self.scalar(t) {
            return Some(scalar);
        }
        let c = self.sema.canonical(t);
        let u = self.sema.unqualified(c);
        let Type::ConstantArray { element, size } = self.sema.ty(u).clone() else {
            return self.record(t);
        };
        let element = self.part(element)?;
        Some(ValueType::Aggregate(self.array(element, size)))
    }

    /// The program's array of `length` elements of `element`, made the
    /// first time.
    pub(crate) fn array(&mut self, element: ValueType, length: u64) -> uast_semantic::TypeId {
        if let Some(id) = self.arrays.get(&(element, length)) {
            return *id;
        }
        let id = uast_semantic::TypeId(self.program.types.len() as u32);
        self.program
            .types
            .push(TypeDefinition::Array { element, length });
        self.arrays.insert((element, length), id);
        id
    }

    /// What an address of a value of type `t` reaches, when it can be
    /// stated: a scalar, or a class held as a record.
    pub(crate) fn target(&mut self, t: TypeId) -> Option<ValueType> {
        if !self.typed {
            return None;
        }
        match self.scalar(t) {
            Some(scalar) => Some(scalar),
            None => self.record(t).or_else(|| self.interface(t)),
        }
    }

    /// What a pointer of type `t` reaches, when `t` is a pointer to a
    /// value whose type can be stated.
    pub(crate) fn pointee(&mut self, t: TypeId) -> Option<ValueType> {
        let c = self.sema.canonical(t);
        let u = self.sema.unqualified(c);
        match self.sema.ty(u).clone() {
            Type::Pointer(to) => self.target(to),
            _ => None,
        }
    }

    /// States what the function lowered from `pending` is to its class
    /// and what its parameters reach, where classes are kept.
    pub(crate) fn describe(&mut self, pending: &Pending, function: &Function) {
        if !self.typed {
            return;
        }
        let def = pending.definition;
        let parent = self.sema.entity(def).parent;
        // The class it belongs to, the name it has there and whether it
        // is called on an object.
        let mut initializes = matches!(
            pending.kind,
            PendingKind::DefaultConstructor
                | PendingKind::BaseDefaultConstructor
                | PendingKind::CopyConstructor { .. }
                | PendingKind::InheritingConstructor { .. }
        );
        let mut destroys = matches!(pending.kind, PendingKind::DefaultDestructor);
        let (class, name) = match pending.kind {
            PendingKind::Function => {
                let EntityKind::Function(f) = self.sema.entity(def).kind.clone() else {
                    return;
                };
                let name = match f.kind {
                    FunctionKind::Constructor => {
                        initializes = true;
                        "init".to_string()
                    }
                    FunctionKind::Destructor => {
                        destroys = true;
                        "destroy".to_string()
                    }
                    FunctionKind::Free | FunctionKind::Method | FunctionKind::Conversion => {
                        let name = self.sema.entity(def).name.to_string();
                        match Operator::from_function_name(&name).and_then(operator_name) {
                            Some(word) => word.to_string(),
                            None => name,
                        }
                    }
                };
                (parent, name)
            }
            PendingKind::DefaultConstructor | PendingKind::BaseDefaultConstructor => {
                (Some(def), "init".into())
            }
            PendingKind::DefaultDestructor => (Some(def), "destroy".into()),
            PendingKind::CopyConstructor { moving: false } => (Some(def), "init_copy".into()),
            PendingKind::CopyConstructor { moving: true } => (Some(def), "init_move".into()),
            PendingKind::Assignment { moving: false } => (Some(def), "assign".into()),
            PendingKind::Assignment { moving: true } => (Some(def), "assign_move".into()),
            PendingKind::MemberInitializer => {
                let field = self.sema.entity(def).name.to_string();
                (parent, format!("init_{field}"))
            }
            PendingKind::InheritingConstructor { class, .. } => (Some(class), "init".into()),
            PendingKind::GlobalInitializer => return,
        };
        let Some(class) = class.filter(|c| self.sema.record(*c).is_some()) else {
            return;
        };
        let class_type = self.sema.type_of_entity(class);
        let Some(record @ ValueType::Aggregate(of)) = self.record(class_type) else {
            return;
        };
        let on_object = function.parameters.first().is_some_and(|p| p.name == THIS);
        // What the function's own lowering did not state: the object it
        // runs on, and the other object an implicit copy reads.
        if on_object && !self.program.claims.targets.contains_key(&function.name) {
            let copies = matches!(
                pending.kind,
                PendingKind::CopyConstructor { .. } | PendingKind::Assignment { .. }
            );
            let targets = function
                .parameters
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    (p.value_type == ValueType::Pointer && (i == 0 || copies)).then_some(record)
                })
                .collect();
            self.program
                .claims
                .targets
                .insert(function.name.clone(), targets);
        }
        // A name of its own among the class's members, one Rust can
        // spell.
        let spelled = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        // The names the class's members have are kept as each is
        // stated, and the number last put after each base, so that a
        // member of a class of many is named in time near constant,
        // where each scanned every member stated, once for each number
        // tried.
        let base = if spelled { name } else { function.name.clone() };
        let numbered = (of, base);
        let mut n = self.member_numbers.get(&numbered).copied().unwrap_or(0);
        let name = loop {
            n += 1;
            let name = match n {
                1 => numbered.1.clone(),
                _ => format!("{}_{n}", numbered.1),
            };
            if self.member_names.insert((of, name.clone())) {
                break name;
            }
        };
        self.member_numbers.insert(numbered, n);
        self.program.members.push(Member {
            of,
            function: function.name.clone(),
            name,
            role: if on_object && initializes {
                MemberRole::Initializer
            } else if on_object && destroys {
                MemberRole::Destructor
            } else if on_object {
                MemberRole::Method
            } else {
                MemberRole::Associated
            },
        });
    }
}

/// The word an overloaded operator is named by among its class's
/// members, as Rust names the same operation.
fn operator_name(operator: Operator) -> Option<&'static str> {
    use Operator as O;
    Some(match operator {
        O::Plus => "add",
        O::Minus => "sub",
        O::Star => "mul",
        O::Slash => "div",
        O::Percent => "rem",
        O::PlusAssign => "add_assign",
        O::MinusAssign => "sub_assign",
        O::StarAssign => "mul_assign",
        O::SlashAssign => "div_assign",
        O::PercentAssign => "rem_assign",
        O::EqualEqual => "eq",
        O::ExclaimEqual => "ne",
        O::Less => "lt",
        O::LessEqual => "le",
        O::Greater => "gt",
        O::GreaterEqual => "ge",
        O::Assign => "assign",
        O::Subscript => "index",
        O::Call => "call",
        O::Exclaim => "not",
        O::LessLess => "shl",
        O::GreaterGreater => "shr",
        O::Amp => "bitand",
        O::Pipe => "bitor",
        O::Caret => "bitxor",
        _ => return None,
    })
}
