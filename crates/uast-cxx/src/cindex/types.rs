//! What libclang answers about a type.

use std::rc::Rc;

use super::{Cursor, TranslationUnit, TypeKind};
use crate::sema::{Arg, Builtin, Context, EntityId, EntityKind, Type, TypeId};

impl TranslationUnit {
    /// What a type is. Names as written keep their own kind (a typedef's
    /// name is a typedef), as clang 24 has no elaborated types.
    pub fn type_kind(&self, t: TypeId) -> TypeKind {
        match self.sema.ty(t) {
            Type::Builtin(b) => builtin_kind(*b),
            Type::Qualified { inner, .. } => self.type_kind(*inner),
            Type::Pointer(_) => TypeKind::Pointer,
            Type::LValueReference(_) => TypeKind::LValueReference,
            Type::RValueReference(_) => TypeKind::RValueReference,
            Type::MemberPointer { .. } => TypeKind::MemberPointer,
            Type::ConstantArray { .. } => TypeKind::ConstantArray,
            Type::IncompleteArray(_) => TypeKind::IncompleteArray,
            Type::DependentArray { .. } => TypeKind::DependentSizedArray,
            Type::Record(_) => TypeKind::Record,
            Type::Enum(_) => TypeKind::Enum,
            Type::Typedef { .. } => TypeKind::Typedef,
            Type::Elaborated { named, .. } => self.type_kind(*named),
            Type::Function { .. } => TypeKind::FunctionProto,
            Type::Atomic(_) => TypeKind::Atomic,
            Type::Vector { .. } => TypeKind::Vector,
            Type::Specialization { .. }
            | Type::InitList(_)
            | Type::Overloaded(_)
            | Type::Parameter(_)
            | Type::Substituted { .. }
            | Type::DependentName { .. }
            | Type::Unknown(_)
            | Type::Decltype(_) => TypeKind::Unexposed,
        }
    }

    /// How clang spells a type.
    pub fn type_spelling(&mut self, t: TypeId) -> String {
        self.sema.spelling(t)
    }

    /// How a type reached as a canonical type is spelled: when it depends
    /// on template parameters, it names them by place
    /// (`type-parameter-0-1`) and its templates in full, as clang prints
    /// a canonical type; a parameter as written is spelled by its name.
    pub fn canonical_spelling(&mut self, t: TypeId) -> String {
        if self.sema.is_dependent(t) {
            self.sema.parameters_by_place = true;
            self.sema.qualify_templates = true;
            let s = self.sema.spelling(t);
            self.sema.parameters_by_place = false;
            self.sema.qualify_templates = false;
            return s;
        }
        self.sema.spelling(t)
    }

    /// The canonical type; a specialization that depends on template
    /// parameters has its template's defaults filled in, as clang's does.
    pub fn canonical_type(&mut self, t: TypeId) -> TypeId {
        let c = self.sema.canonical(t);
        if let Type::Specialization {
            template,
            arguments,
            aliased: None,
        } = self.sema.ty(c).clone()
            && self.sema.record(template).is_some()
            && self.sema.is_dependent(c)
        {
            let ctx = Context::new(template, None);
            if let Some(full) = self.sema.complete_arguments(template, &arguments, &ctx)
                && full.len() > arguments.len()
            {
                return self.sema.intern(Type::Specialization {
                    template,
                    arguments: full,
                    aliased: None,
                });
            }
        }
        c
    }

    /// Whether a type is `const` (at its top level).
    pub fn is_const(&self, t: TypeId) -> bool {
        match self.sema.ty(t) {
            Type::Qualified {
                constant, inner, ..
            } => *constant || self.is_const(*inner),
            Type::Elaborated { named, .. } => self.is_const(*named),
            _ => false,
        }
    }

    /// The declaration a type names: for a class, its first declaration
    /// when asked of the canonical type, its definition when asked of a
    /// name as written (where libclang gives the declaration then
    /// visible); an enumeration's definition, a typedef's, a dependent
    /// specialization's template. Template parameters and other types
    /// name none.
    pub fn type_declaration(&mut self, t: TypeId) -> Option<Cursor> {
        self.declaration_of(t, false)
    }

    fn declaration_of(&mut self, t: TypeId, written: bool) -> Option<Cursor> {
        let decl = |tu: &Self, e: EntityId| {
            Cursor::Entity(match tu.sema.record(e) {
                Some(r) if !written => r.first,
                _ => tu.sema.definition(e).unwrap_or(e),
            })
        };
        match self.sema.ty(t).clone() {
            Type::Qualified { inner, .. } => self.declaration_of(inner, written),
            Type::Elaborated { named, .. } => self.declaration_of(named, true),
            Type::Record(r) | Type::Enum(r) => Some(decl(self, r)),
            Type::Typedef { declaration, .. } => Some(Cursor::Entity(declaration)),
            Type::Specialization {
                template, aliased, ..
            } => {
                if let Some(a) = aliased
                    && let Some(r) = self.sema.record_of(a)
                {
                    return Some(Cursor::Entity(self.sema.definition(r).unwrap_or(r)));
                }
                Some(Cursor::Entity(
                    self.sema.definition(template).unwrap_or(template),
                ))
            }
            _ => None,
        }
    }

    /// The template arguments of a type: those of the class
    /// specialization it names (through typedefs), all of them with
    /// defaults filled in; else those written in a dependent
    /// specialization.
    pub fn type_template_arguments(&mut self, t: TypeId) -> Option<Rc<[Arg]>> {
        // As libclang has them: the arguments as written when the type
        // is sugar for a specialization, else those of the class it
        // names, with each pack spread into its elements.
        let mut at = t;
        let found = loop {
            match self.sema.ty(at).clone() {
                Type::Qualified { inner, .. } => at = inner,
                Type::Elaborated { named, .. } => at = named,
                Type::Typedef { underlying, .. } => at = underlying,
                Type::Substituted { replacement, .. } => at = replacement,
                Type::Specialization { arguments, .. } => break Some(arguments),
                _ => break None,
            }
        };
        let found = found.or_else(|| {
            let r = self.sema.record_of(t)?;
            self.sema.record(r).and_then(|x| x.arguments.clone())
        })?;
        fn spread(args: &[Arg], out: &mut Vec<Arg>) {
            for a in args {
                match a {
                    Arg::Pack(items) => spread(items, out),
                    _ => out.push(a.clone()),
                }
            }
        }
        let mut out = vec![];
        spread(&found, &mut out);
        Some(out.into())
    }

    /// `sizeof` a type, or libclang's error codes: -2 incomplete, -3
    /// dependent.
    pub fn type_size(&mut self, t: TypeId) -> i64 {
        self.size_or_align(t).map_or_else(|e| e, |(s, _)| s as i64)
    }

    /// `alignof` a type, or libclang's error codes.
    pub fn type_align(&mut self, t: TypeId) -> i64 {
        self.size_or_align(t).map_or_else(|e| e, |(_, a)| a as i64)
    }

    fn size_or_align(&mut self, t: TypeId) -> Result<(u64, u64), i64> {
        if self.sema.is_pattern_dependent(t) {
            return Err(-3);
        }
        if let Some(r) = self.sema.record_of(t)
            && self.sema.in_template_pattern(r)
        {
            return Err(-3);
        }
        self.sema.size_align(t).ok_or(-2)
    }

    /// An array type's element type.
    pub fn element_type(&self, t: TypeId) -> Option<TypeId> {
        match self.sema.ty(t) {
            Type::ConstantArray { element, .. }
            | Type::DependentArray { element, .. }
            | Type::IncompleteArray(element) => Some(*element),
            Type::Vector { element, .. } => Some(*element),
            Type::Qualified { inner, .. } => self.element_type(*inner),
            _ => None,
        }
    }

    /// A constant array's length; -1 for any other type.
    pub fn array_size(&self, t: TypeId) -> i64 {
        match self.sema.ty(t) {
            Type::ConstantArray { size, .. } => *size as i64,
            Type::Qualified { inner, .. } => self.array_size(*inner),
            _ => -1,
        }
    }

    /// What a pointer, reference or member pointer points to.
    pub fn pointee(&self, t: TypeId) -> Option<TypeId> {
        match self.sema.ty(t) {
            Type::Pointer(p) | Type::LValueReference(p) | Type::RValueReference(p) => Some(*p),
            Type::MemberPointer { pointee, .. } => Some(*pointee),
            Type::Qualified { inner, .. } => self.pointee(*inner),
            _ => None,
        }
    }

    /// A function type's result type.
    pub fn result_type(&self, t: TypeId) -> Option<TypeId> {
        match self.sema.ty(t) {
            Type::Function { result, .. } => Some(*result),
            Type::Qualified { inner, .. } => self.result_type(*inner),
            _ => None,
        }
    }

    /// The class definition a type names, its members made.
    fn record_definition(&mut self, t: TypeId) -> Option<EntityId> {
        let r = self.sema.record_of(t)?;
        let def = self.sema.definition(r)?;
        self.sema.instantiate_members(def);
        Some(def)
    }

    /// A class type's fields, anonymous members among them.
    pub fn fields(&mut self, t: TypeId) -> Vec<Cursor> {
        let Some(def) = self.record_definition(t) else {
            return vec![];
        };
        self.sema
            .entity(def)
            .children
            .iter()
            .copied()
            .filter(|m| matches!(self.sema.entity(*m).kind, EntityKind::Field(_)))
            .map(Cursor::Entity)
            .collect()
    }

    /// A class type's base specifiers.
    pub fn bases_of(&mut self, t: TypeId) -> Vec<Cursor> {
        let Some(def) = self.record_definition(t) else {
            return vec![];
        };
        let n = self.sema.bases(def).len() as u32;
        (0..n)
            .map(|index| Cursor::Base { record: def, index })
            .collect()
    }
}

fn builtin_kind(b: Builtin) -> TypeKind {
    use Builtin::*;
    match b {
        Void => TypeKind::Void,
        Bool => TypeKind::Bool,
        Char => TypeKind::CharS,
        SignedChar => TypeKind::SChar,
        UnsignedChar => TypeKind::UChar,
        WChar => TypeKind::WChar,
        Char8 => TypeKind::Unexposed,
        Char16 => TypeKind::Char16,
        Char32 => TypeKind::Char32,
        Short => TypeKind::Short,
        UnsignedShort => TypeKind::UShort,
        Int => TypeKind::Int,
        UnsignedInt => TypeKind::UInt,
        Long => TypeKind::Long,
        UnsignedLong => TypeKind::ULong,
        LongLong => TypeKind::LongLong,
        UnsignedLongLong => TypeKind::ULongLong,
        Int128 => TypeKind::Int128,
        UnsignedInt128 => TypeKind::UInt128,
        Half => TypeKind::Half,
        Float16 => TypeKind::Float16,
        BFloat16 => TypeKind::BFloat16,
        Float => TypeKind::Float,
        Double => TypeKind::Double,
        LongDouble => TypeKind::LongDouble,
        Float128 => TypeKind::Float128,
        NullPtr => TypeKind::NullPtr,
    }
}
