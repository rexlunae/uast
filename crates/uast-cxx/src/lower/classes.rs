//! Class objects constructed: by a constructor chosen for the arguments,
//! as an aggregate, by the default constructor a class has without one
//! written, or copied byte for byte when the class copies trivially.

use std::collections::HashMap;

use uast_core::Span;
use uast_semantic::{BinaryOp, Expression, ExpressionKind as K, Statement, ValueType};

use super::body::{Result, THIS};
use super::conversions::{address_integer, binary, constant, name, offset_integer, order};
use super::{Body, Init, LowerError, Lvalue, Operand};
use crate::sema::{EntityId, EntityKind, FunctionKind, TypeId};
use crate::syntax::{Definition, Operator, Tokens};

/// The address `offset` bytes past `address`.
fn plus(address: Expression, offset: u64, at: usize) -> Result<Expression> {
    Ok(if offset == 0 {
        address
    } else {
        binary(
            BinaryOp::Add,
            address,
            constant(offset as i128, offset_integer(), at)?,
        )
    })
}

impl Body<'_, '_> {
    /// The constructors a class declares.
    pub(crate) fn constructors(&mut self, def: EntityId) -> Vec<EntityId> {
        self.p
            .sema
            .entity(def)
            .children
            .clone()
            .into_iter()
            .filter(|c| matches!(&self.p.sema.entity(*c).kind, EntityKind::Function(f) if f.kind == FunctionKind::Constructor))
            .collect()
    }

    /// Whether objects of a class must be destroyed by code: it, a base
    /// or a member has a destructor with a body.
    pub(crate) fn needs_destruction(&mut self, def: EntityId) -> bool {
        let children = self.p.sema.entity(def).children.clone();
        for c in &children {
            match self.p.sema.entity(*c).kind.clone() {
                EntityKind::Function(f) if f.kind == FunctionKind::Destructor => {
                    if matches!(f.definition, Definition::Body(_))
                        || self.p.sema.with_body(*c).is_some()
                        || f.definition == Definition::None && self.p.defined_in_another_unit(*c)
                    {
                        return true;
                    }
                }
                EntityKind::Field(_) => {
                    let t = self.p.sema.declared_type(*c);
                    if self.needs_cleanup(t) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        for b in self.p.sema.bases(def).iter().copied().collect::<Vec<_>>() {
            if let Some(d) = self.class_definition(b)
                && self.needs_destruction(d)
            {
                return true;
            }
        }
        false
    }

    /// The class a type is, or the class of its arrays' elements.
    pub(crate) fn element_class(&mut self, t: TypeId) -> Option<EntityId> {
        let b = self.bare(t);
        match self.p.sema.ty(b).clone() {
            crate::sema::Type::ConstantArray { element, .. } => self.element_class(element),
            _ => self.class_definition(b),
        }
    }

    /// Whether the copy a class has without one written is a copy of its
    /// bytes (its tags set again after): no copy or move constructor or
    /// assignment written, no virtual bases, and its bases and members
    /// copied so too.
    pub(crate) fn trivially_copyable(&mut self, def: EntityId) -> bool {
        if self
            .p
            .sema
            .layout(def)
            .is_none_or(|l| !l.virtual_bases.is_empty())
        {
            return false;
        }
        let children = self.p.sema.entity(def).children.clone();
        for c in &children {
            match self.p.sema.entity(*c).kind.clone() {
                EntityKind::Function(f) => {
                    let special = match f.kind {
                        FunctionKind::Constructor => self.copies_or_moves(*c, def),
                        // A destructor written leaves the implicit copy
                        // a copy of the bytes.
                        FunctionKind::Destructor => false,
                        _ => {
                            self.p.sema.entity(*c).name.as_ref() == Operator::Assign.function_name()
                        }
                    };
                    if special && !matches!(f.definition, Definition::Default) {
                        return false;
                    }
                }
                EntityKind::Field(_) => {
                    let t = self.p.sema.declared_type(*c);
                    let c = self.p.sema.canonical(t);
                    let reference = matches!(
                        self.p.sema.ty(c),
                        crate::sema::Type::LValueReference(_)
                            | crate::sema::Type::RValueReference(_)
                    );
                    if !reference
                        && let Some(d) = self.element_class(t)
                        && !self.trivially_copyable(d)
                    {
                        return false;
                    }
                    // A reference member's copy is bound where the
                    // original is: its bytes, the address, copied.
                }
                _ => {}
            }
        }
        for b in self.p.sema.bases(def).iter().copied().collect::<Vec<_>>() {
            if let Some(d) = self.class_definition(b)
                && !self.trivially_copyable(d)
            {
                return false;
            }
        }
        true
    }

    /// Whether constructor `f` of class `def` is a copy or move
    /// constructor: its one parameter a reference to the class.
    pub(crate) fn copies_or_moves(&mut self, f: EntityId, def: EntityId) -> bool {
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return false;
        };
        let crate::syntax::TypeName::Function(ft) = &*func.ty else {
            return false;
        };
        let required = ft.parameters.iter().filter(|p| p.default.is_none()).count();
        if ft.parameters.is_empty() || required > 1 {
            return false;
        }
        let ctx = self.p.sema.context_of(f);
        let t = self.p.sema.resolve_type(&ft.parameters[0].ty, &ctx);
        let c = self.p.sema.canonical(t);
        match self.p.sema.ty(c).clone() {
            crate::sema::Type::LValueReference(r) | crate::sema::Type::RValueReference(r) => {
                self.class_definition(r) == Some(def)
            }
            _ => false,
        }
    }

    /// Whether a class's default constructor does nothing: it has none
    /// written, and its bases and members have none either and no default
    /// member initializers.
    fn trivially_default_constructible(&mut self, def: EntityId) -> bool {
        if !self.constructors(def).is_empty() || self.is_dynamic(def) {
            return false;
        }
        let children = self.p.sema.entity(def).children.clone();
        for c in &children {
            if let EntityKind::Field(f) = self.p.sema.entity(*c).kind.clone() {
                if f.default.is_some() {
                    return false;
                }
                let t = self.p.sema.declared_type(*c);
                if let Some(d) = self.element_class(t)
                    && !self.trivially_default_constructible(d)
                {
                    return false;
                }
            }
        }
        for b in self.p.sema.bases(def).iter().copied().collect::<Vec<_>>() {
            if let Some(d) = self.class_definition(b)
                && !self.trivially_default_constructible(d)
            {
                return false;
            }
        }
        true
    }

    /// Constructs an object of class type `t` at `target`.
    pub(crate) fn construct(
        &mut self,
        target: &Lvalue,
        t: TypeId,
        init: Init,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let def = self
            .class_definition(t)
            .ok_or_else(|| LowerError::at(at, "an object of a class that is not defined"))?;
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        // Its constructor learns from its tag whether it makes a complete
        // object (zero) or, as a subobject, which.
        let virtual_bases = !layout.virtual_bases.is_empty();
        let ctors = self.constructors(def);
        // Those inherited through `using Base::Base;` are chosen with
        // them.
        let inherited = self.inherited_constructors(def);
        let mut candidates = ctors.clone();
        candidates.extend(inherited.iter().map(|(f, _)| *f));
        // `T()` and `T{}`: value-initialization, which zeroes the object
        // first unless a constructor written provides the default one.
        let mut value_init =
            matches!(&init, Init::Parenthesized(items) | Init::Braced(items) if items.is_empty());
        // Made as a base by the constructor of a class deriving from it,
        // as its own tag says: its virtual bases are left to that class.
        // (A delegating constructor's tag is known only as it runs.)
        let subobject = matches!(&self.subobject_tag, Some(e) if !matches!(e.kind, K::Load { .. }));
        if virtual_bases {
            let tag = match self.subobject_tag.take() {
                Some(tag) => tag,
                None => constant(0, super::conversions::address_integer(), at)?,
            };
            let address = self.address(target);
            // Zeroed first, when value-initialized, so the tag stays.
            if value_init {
                self.zero_object(address.clone(), t, at, out)?;
                value_init = false;
            }
            let store = self.store_tag(address, tag);
            out.push(store);
        }
        // A list initializes through an initializer-list constructor
        // first, when one takes it.
        if let Init::Braced(items) = &init
            && !items.is_empty()
        {
            let list_ctors: Vec<EntityId> = candidates
                .iter()
                .copied()
                .filter(|c| self.p.sema.is_initializer_list_constructor(*c))
                .collect();
            if !list_ctors.is_empty() {
                let list = self.list_operand(items.clone())?;
                let typed = vec![self.typed(&list, at)?];
                if let Ok((f, _, env)) = self.p.sema.choose_with_env(&list_ctors, None, &typed) {
                    let address = self.address(target);
                    self.call_constructor(def, &inherited, f, env, address, vec![list], at, out)?;
                    return Ok(());
                }
            }
        }
        // A subobject whose inherited constructor would make a virtual
        // base the complete object makes: neither that constructor nor
        // its arguments run, only what its default constructor does.
        let omissible = subobject
            && inherited
                .clone()
                .into_iter()
                .any(|(f, _)| self.inherited_through_virtual_base(def, f));
        let mut lowered = vec![];
        let mark = self.temporaries.len();
        let args = match init {
            Init::Default => vec![],
            // A class with virtual bases is no aggregate.
            Init::Braced(items) if candidates.is_empty() && !virtual_bases => {
                return self.aggregate(target, def, &items, at, out);
            }
            Init::Parenthesized(items) | Init::Braced(items) => {
                self.arguments(&items, &mut lowered)?
            }
            Init::Expression(r) => vec![self.operand_in(r, &mut lowered)?],
            Init::Operand(op, _) => vec![op],
        };
        let nulls: Vec<bool> = args
            .iter()
            .map(|a| super::calls::is_null_pointer_constant(a, &self.p.sema.tokens))
            .collect();
        if omissible && !args.is_empty() {
            let mut typed = vec![];
            for a in &args {
                typed.push(self.typed(a, at)?);
            }
            if let Ok((f, _, _)) = self
                .p
                .sema
                .choose_with_nulls(&candidates, None, &typed, &nulls)
                && inherited.iter().any(|(g, _)| *g == f)
                && self.inherited_through_virtual_base(def, f)
            {
                self.temporaries.truncate(mark);
                let function = self
                    .p
                    .implicit(def, super::PendingKind::BaseDefaultConstructor);
                let address = self.address(target);
                out.push(Statement::Evaluate {
                    value: Expression::new(
                        K::Call {
                            function,
                            arguments: vec![address],
                        },
                        self.span(at),
                    ),
                });
                return Ok(());
            }
        }
        out.append(&mut lowered);
        let address = self.address(target);
        if let [single] = args.as_slice()
            && self.elide(single, &address, t, out)
        {
            return Ok(());
        }
        // A copy from an object of the class, when no constructor written
        // takes it.
        // A move, from an rvalue, where the class has the implicit move
        // constructor: it declares no copy or move or destructor.
        let copy_from = match args.as_slice() {
            [Operand::Object(place, from, category)] if self.base_path(*from, t).is_some() => {
                let moving = !matches!(category, crate::sema::Category::LValue)
                    && !self.declares_copy_or_destructor(def);
                Some((place.clone(), *from, moving))
            }
            _ => None,
        };
        if ctors.is_empty() {
            if args.is_empty() {
                if value_init {
                    self.zero_object(address.clone(), t, at, out)?;
                }
                if !self.trivially_default_constructible(def) {
                    let function = self.p.implicit(def, super::PendingKind::DefaultConstructor);
                    out.push(Statement::Evaluate {
                        value: Expression::new(
                            K::Call {
                                function,
                                arguments: vec![address],
                            },
                            self.span(at),
                        ),
                    });
                }
                return Ok(());
            }
            if let Some((place, from, moving)) = copy_from {
                return self.copy_object(address, place, from, t, moving, at, out);
            }
            // `std::less<std::string>(c)`: the implicit copy from the
            // object another class's conversion function gives, explicit
            // ones too in direct-initialization.
            if inherited.is_empty()
                && let [Operand::Object(place, from, category)] = args.as_slice()
            {
                let from_bare = self.bare(*from);
                let to = self.bare(t);
                let to = self.p.sema.canonical(to);
                if let Some((g, genv)) = self.p.sema.conversion_function(*from, *category, to) {
                    let object = self.address(place);
                    let this = self.adjusted_this(object, from_bare, g, at)?;
                    let dynamic = self.is_virtual(g);
                    let converted = self.invoke(g, genv, Some(this), vec![], dynamic, at, out)?;
                    return self.construct(target, t, Init::Operand(converted, at), at, out);
                }
            }
            if inherited.is_empty() {
                let spelled = self.p.sema.spelling(t);
                return Err(LowerError::at(
                    at,
                    format!("`{spelled}` has no constructor taking these arguments"),
                ));
            }
        }
        // The implicit copy constructor, an exact match, when none is
        // written.
        if let Some((place, from, moving)) = copy_from.clone()
            && !ctors.iter().any(|c| self.copies_or_moves(*c, def))
        {
            return self.copy_object(address, place, from, t, moving, at, out);
        }
        let mut typed = vec![];
        for a in &args {
            typed.push(self.typed(a, at)?);
        }
        // An inherited constructor taking a base's object is no copy or
        // move of this class's.
        if args.len() == 1 {
            let excluded: Vec<EntityId> = inherited
                .iter()
                .filter(|(f, _)| self.p.sema.inherited_copies(*f, def))
                .map(|(f, _)| *f)
                .collect();
            candidates.retain(|c| !excluded.contains(c));
        }
        match self
            .p
            .sema
            .choose_with_nulls(&candidates, None, &typed, &nulls)
        {
            Ok((f, _, env)) if inherited.iter().any(|(g, _)| *g == f) => {
                self.call_constructor(def, &inherited, f, env, address, args, at, out)
            }
            Ok((f, _, env)) => {
                let provided = self.p.sema.with_body(f).is_some()
                    || !matches!(
                        &self.p.sema.entity(f).kind,
                        EntityKind::Function(func) if func.definition == Definition::Default
                    );
                // `T() = default`: the default constructor the class
                // would have without one written.
                if args.is_empty() && !provided {
                    if value_init {
                        self.zero_object(address.clone(), t, at, out)?;
                    }
                    if !self.trivially_default_constructible(def) {
                        let function = self.p.implicit(def, super::PendingKind::DefaultConstructor);
                        out.push(Statement::Evaluate {
                            value: Expression::new(
                                K::Call {
                                    function,
                                    arguments: vec![address],
                                },
                                self.span(at),
                            ),
                        });
                    }
                    return Ok(());
                }
                // `T(const T&) = default` and the move one: the copy the
                // class would have without one written.
                if !provided
                    && self.copies_or_moves(f, def)
                    && let Some((place, from, _)) = copy_from
                {
                    let moving = self.special_parameter(f, def) == Some(true);
                    return self.copy_object(address, place, from, t, moving, at, out);
                }
                // The same from an object of another class, converted by
                // its conversion function: the object the conversion
                // gives, then copied or moved.
                if !provided
                    && self.copies_or_moves(f, def)
                    && let [Operand::Object(place, from, category)] = args.as_slice()
                {
                    let from_bare = self.bare(*from);
                    let to = self.bare(t);
                    let to = self.p.sema.canonical(to);
                    if let Some((g, genv)) = self.p.sema.conversion_function(*from, *category, to) {
                        let object = self.address(place);
                        let this = self.adjusted_this(object, from_bare, g, at)?;
                        let dynamic = self.is_virtual(g);
                        let converted =
                            self.invoke(g, genv, Some(this), vec![], dynamic, at, out)?;
                        return self.construct(target, t, Init::Operand(converted, at), at, out);
                    }
                }
                self.invoke(f, env, Some(address), args, false, at, out)?;
                Ok(())
            }
            Err(_) => match copy_from {
                Some((place, from, moving))
                    if !ctors.iter().any(|c| self.copies_or_moves(*c, def)) =>
                {
                    self.copy_object(address, place, from, t, moving, at, out)
                }
                _ => {
                    let spelled = self.p.sema.spelling(t);
                    let given: Vec<String> = typed
                        .iter()
                        .map(|(t, c)| format!("{} {c:?}", self.p.sema.spelling(*t)))
                        .collect();
                    Err(LowerError::at(
                        at,
                        format!(
                            "no constructor of `{spelled}` takes these arguments ({})",
                            given.join(", ")
                        ),
                    ))
                }
            },
        }
    }

    /// Calls constructor `f` of class `def` for `env` on the object at
    /// `address`: its own, or one it inherits, which makes the rest of
    /// the object too.
    #[allow(clippy::too_many_arguments)]
    fn call_constructor(
        &mut self,
        def: EntityId,
        inherited: &[(EntityId, EntityId)],
        f: EntityId,
        env: Option<std::rc::Rc<crate::sema::Env>>,
        address: Expression,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let named = inherited
            .iter()
            .find(|(g, _)| *g == f)
            .map(|(_, via)| self.p.inheriting(def, *via, f, env.clone()));
        self.invoke_as(f, env, Some(address), args, false, named, at, out)?;
        Ok(())
    }

    /// Zeroes the bytes of the object of type `t` at `address`.
    fn zero_object(
        &mut self,
        address: Expression,
        t: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let size = self.p.size_of(t, at)?;
        let int = self
            .p
            .sema
            .intern(crate::sema::Type::Builtin(crate::sema::Builtin::Int));
        let int_vt = self.scalar_of(int, at)?;
        let call = self.c_library(
            "memset",
            &[
                ValueType::Pointer,
                int_vt,
                super::conversions::address_integer(),
            ],
            ValueType::Pointer,
            vec![
                address,
                super::conversions::constant(0, int_vt, at)?,
                super::conversions::constant(
                    i128::from(size),
                    super::conversions::address_integer(),
                    at,
                )?,
            ],
            at,
        );
        out.push(Statement::Evaluate { value: call });
        Ok(())
    }

    /// Copies the object of type `from` at `place` (`t` or a class derived
    /// from it) to `address`, as the copy constructor a class without one
    /// written copies it.
    #[allow(clippy::too_many_arguments)]
    fn copy_object(
        &mut self,
        address: Expression,
        place: Lvalue,
        from: TypeId,
        t: TypeId,
        moving: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let source = self.address(&place);
        let source = match self.base_path(from, t) {
            Some(path) => self.base_address(source, path, at)?,
            None => source,
        };
        self.copy_construct(address, source, t, moving, at, out)
    }

    /// Copies the bytes of an object of class type `t` from `source` to
    /// `target`, when the class is copied so.
    /// The target of an assignment (`assign`) keeps its tags, its class
    /// unchanged; a new object takes those of its own class.
    pub(crate) fn copy_trivially(
        &mut self,
        target: Expression,
        source: Expression,
        t: TypeId,
        assign: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let def = self
            .class_definition(t)
            .ok_or_else(|| LowerError::at(at, "copying an object that is not a class object"))?;
        if !self.trivially_copyable(def) {
            return Err(self.unsupported(at, "copying an object member by member"));
        }
        let size = self.p.size_of(t, at)?;
        if !self.is_dynamic(def) {
            // A class kept as a record that holds an object of a class
            // that implements an interface, in a member or an element,
            // is copied field by field, into what it holds, so that the
            // number of each object it holds is written only as itself.
            if let Some(ValueType::Aggregate(record)) = self.p.record(t)
                && self.p.holds_implementing(ValueType::Aggregate(record))
            {
                return self.copy_fields(target, source, record, assign, at, out);
            }
            return self.copy_bytes(target, source, size, at, out);
        }
        let target = self.kept(target, ValueType::Pointer, out);
        // A class kept as a record that says which class it is in its
        // first word: that word is no part of what is copied. A new
        // object is given its own before anything else of it is
        // written, as its constructor gives it; the target of an
        // assignment keeps the one it has.
        if self.p.implements(def) {
            if !assign {
                self.set_tags(def, target.clone(), at, out)?;
            }
            let record = self
                .p
                .implementing
                .get(&(self.p.unit, def))
                .map(|i| i.record)
                .ok_or_else(|| LowerError::at(at, "a class that implements no interface"))?;
            return self.copy_fields(target, source, record, assign, at, out);
        }
        let restore = if assign {
            self.saved_tags(def, target.clone(), at, out)?
        } else {
            vec![]
        };
        self.copy_bytes(target.clone(), source, size, at, out)?;
        if assign {
            out.extend(restore);
        } else {
            self.set_tags(def, target, at, out)?;
        }
        Ok(())
    }

    /// Copies each field of the object kept as `record` from `source` to
    /// `target` ([`copy_part`](Self::copy_part)), but its own tag where
    /// it implements an interface, which its caller writes or keeps.
    fn copy_fields(
        &mut self,
        target: Expression,
        source: Expression,
        record: uast_semantic::TypeId,
        assign: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let (to, from) = self.bound_addresses(target, source, out);
        self.copy_record(&to, &from, record, 0, false, assign, at, out)
    }

    /// Copies the part of type `ty` from `source` to `target`, as
    /// [`copy_part`](Self::copy_part) does: where it is or holds a
    /// record that implements an interface, field by field, an array
    /// element by element, writing the number of each such record for a
    /// new object (not `assign`) and else keeping it.
    pub(crate) fn copy_held(
        &mut self,
        target: Expression,
        source: Expression,
        ty: ValueType,
        assign: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let (to, from) = self.bound_addresses(target, source, out);
        self.copy_part(&to, &from, ty, 0, assign, at, out)
    }

    /// Binds the addresses `target` and `source` to temporaries, which
    /// it gives, so that each part copied reads each once.
    fn bound_addresses(
        &mut self,
        target: Expression,
        source: Expression,
        out: &mut Vec<Statement>,
    ) -> (String, String) {
        let to = self.temporary();
        let from = self.temporary();
        out.push(Statement::Let {
            name: to.clone(),
            value_type: Some(ValueType::Pointer),
            value: target,
            span: Span::EMPTY,
        });
        out.push(Statement::Let {
            name: from.clone(),
            value_type: Some(ValueType::Pointer),
            value: source,
            span: Span::EMPTY,
        });
        (to, from)
    }

    /// Copies each field of the record `record` at `offset` bytes past
    /// the addresses `to` and `from` ([`copy_part`](Self::copy_part)).
    /// Where the record implements an interface its tag is no part of
    /// what is copied: it is written with its class's own (`tag`), as
    /// that class's constructor writes it, for a new object, and else
    /// kept.
    #[allow(clippy::too_many_arguments)]
    fn copy_record(
        &mut self,
        to: &str,
        from: &str,
        record: uast_semantic::TypeId,
        offset: u64,
        tag: bool,
        assign: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let fields = self
            .p
            .record_fields(record)
            .ok_or_else(|| LowerError::at(at, "a class kept as no record with a layout"))?;
        let own = match self.p.implemented.get(&record).copied() {
            Some(def) => {
                let field = self
                    .p
                    .implementing
                    .get(&(self.p.unit, def))
                    .map(|i| i.field.clone())
                    .ok_or_else(|| LowerError::at(at, "a class that implements no interface"))?;
                Some((def, field))
            }
            None => None,
        };
        for (field, at_field, ty) in fields.iter() {
            let offset = offset + at_field;
            match &own {
                Some((def, own)) if field == own => {
                    if tag && !assign {
                        let number = self.p.tag(*def, 0);
                        out.push(Statement::Store {
                            address: plus(name(to), offset, at)?,
                            value: constant(i128::from(number), address_integer(), at)?,
                            order: Some(uast_core::ByteOrder::Little),
                        });
                    }
                }
                _ => self.copy_part(to, from, *ty, offset, assign, at, out)?,
            }
        }
        Ok(())
    }

    /// Copies the part of type `ty` at `offset` bytes past the addresses
    /// `to` and `from`: a load and a store of it whole, as its type, so
    /// that each reaches one part, but where it is or holds a record
    /// that implements an interface, which is copied field by field
    /// ([`copy_record`](Self::copy_record)), and an array element by
    /// element. Padding is no part, and is not copied.
    #[allow(clippy::too_many_arguments)]
    fn copy_part(
        &mut self,
        to: &str,
        from: &str,
        ty: ValueType,
        offset: u64,
        assign: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if let ValueType::Aggregate(id) = ty
            && self.p.holds_implementing(ty)
        {
            match self.p.program.definition(id) {
                Some(uast_semantic::TypeDefinition::Record { .. }) => {
                    return self.copy_record(to, from, id, offset, true, assign, at, out);
                }
                Some(&uast_semantic::TypeDefinition::Array { element, length }) => {
                    let size = self
                        .p
                        .program
                        .layout(element)
                        .ok_or_else(|| LowerError::at(at, "an element with no layout"))?
                        .size;
                    for index in 0..length {
                        self.copy_part(to, from, element, offset + index * size, assign, at, out)?;
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        // A `bool` in memory is a byte, 0 or 1, and is copied as that
        // byte, as it is read and written everywhere else.
        let ty = if ty == ValueType::Boolean {
            super::conversions::BOOL_BYTE
        } else {
            ty
        };
        out.push(Statement::Store {
            address: plus(name(to), offset, at)?,
            value: Expression::new(
                K::Load {
                    value_type: ty,
                    address: Box::new(plus(name(from), offset, at)?),
                    order: order(ty),
                },
                Span::EMPTY,
            ),
            order: order(ty),
        });
        Ok(())
    }

    /// Copies `size` bytes from `source` to `target`.
    pub(crate) fn copy_bytes(
        &mut self,
        target: Expression,
        source: Expression,
        size: u64,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let to = self.temporary();
        let from = self.temporary();
        out.push(Statement::Let {
            name: to.clone(),
            value_type: Some(ValueType::Pointer),
            value: target,
            span: Span::EMPTY,
        });
        out.push(Statement::Let {
            name: from.clone(),
            value_type: Some(ValueType::Pointer),
            value: source,
            span: Span::EMPTY,
        });
        let mut offset = 0;
        for width in [8u64, 4, 2, 1] {
            while size - offset >= width {
                let vt = ValueType::Fixed {
                    bits: (width * 8) as u16,
                    signedness: uast_semantic::Signedness::Unsigned,
                };
                let order = if width > 1 {
                    Some(uast_core::ByteOrder::Little)
                } else {
                    None
                };
                out.push(Statement::Store {
                    address: plus(name(&to), offset, at)?,
                    value: Expression::new(
                        K::Load {
                            value_type: vt,
                            address: Box::new(plus(name(&from), offset, at)?),
                            order,
                        },
                        Span::EMPTY,
                    ),
                    order,
                });
                offset += width;
            }
        }
        Ok(())
    }

    /// Initializes an aggregate from a braced list: bases, then fields, in
    /// order; those the list leaves out from their default member
    /// initializers, or with zero.
    fn aggregate(
        &mut self,
        target: &Lvalue,
        def: EntityId,
        items: &[Tokens],
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let address = self.address(target);
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        let mut items = self.list_items(items)?;
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        for b in bases {
            let bdef = self
                .class_definition(b)
                .ok_or_else(|| LowerError::at(at, "a base that is not defined"))?;
            let offset = layout
                .bases
                .iter()
                .find(|(d, _)| *d == bdef)
                .map(|(_, o)| *o)
                .unwrap_or(0);
            let place = Lvalue::Memory(plus(address.clone(), offset, at)?);
            let init = self
                .next_item(&mut items, out)?
                .unwrap_or(Init::Braced(vec![]));
            self.initialize(&place, b, init, at, out)?;
        }
        let children = self.p.sema.entity(def).children.clone();
        // A union's list initializes its first member only, which becomes
        // its active one.
        let union = self
            .p
            .sema
            .record(def)
            .is_some_and(|r| r.kind == crate::syntax::RecordKind::Union);
        for c in children {
            let EntityKind::Field(f) = self.p.sema.entity(c).kind.clone() else {
                continue;
            };
            // An unnamed bit-field is padding no initializer is for.
            if f.bit_width.is_some() && self.p.sema.entity(c).name.is_empty() {
                continue;
            }
            let (place, ty) = self.field_lvalue(def, c, address.clone(), at)?;
            let init = match self.next_item(&mut items, out)? {
                Some(init) => init,
                // Its default member initializer runs as it would in a
                // constructor, with `this` the aggregate.
                None if f.default.is_some() => {
                    let function = self.p.implicit(c, super::PendingKind::MemberInitializer);
                    out.push(Statement::Evaluate {
                        value: Expression::new(
                            K::Call {
                                function,
                                arguments: vec![address.clone()],
                            },
                            self.span(at),
                        ),
                    });
                    if union {
                        break;
                    }
                    continue;
                }
                None => Init::Braced(vec![]),
            };
            self.initialize_item(&place, ty, init, &mut items, at, out)?;
            if union {
                break;
            }
        }
        if items.left > 0 {
            return Err(LowerError::at(
                at,
                "more initializers than the class has members",
            ));
        }
        Ok(())
    }

    /// Reads a constructor's member initializers, from `start` (its `:`
    /// or its body's `{`), and initializes the object's bases and members
    /// from them, their default member initializers or by default. Gives
    /// the index of the body's `{`.
    pub(crate) fn constructor_initializers(
        &mut self,
        start: usize,
        out: &mut Vec<Statement>,
    ) -> Result<usize> {
        let class = self
            .this
            .ok_or_else(|| LowerError::at(start, "a constructor of no class"))?;
        let def = self
            .class_definition(class)
            .ok_or_else(|| LowerError::at(start, "a constructor of a class not defined"))?;
        let mut given: HashMap<EntityId, (Init, usize)> = HashMap::new();
        self.pos = start;
        if self.eat(":") {
            loop {
                let at = self.pos;
                let name = self.read_name()?;
                let init = self.member_initializer_init()?;
                // Bases named by a pack expansion: one initializer for
                // each element, read with that element.
                if self.peek() == "..." {
                    let after = self.pos;
                    self.base_expansion(def, at, after, &mut given)?;
                    self.pos = after + 1;
                    if !self.eat(",") {
                        break;
                    }
                    continue;
                }
                let identifier = name.identifier().unwrap_or("").to_string();
                let mut target = None;
                if !name.is_qualified() {
                    target = self.own_member(def, &identifier);
                }
                if target.is_none()
                    && let Some(t) = self.name_type(&name)
                    && let Some(b) = self.class_definition(t)
                {
                    if b == def {
                        // A delegating constructor: another constructor
                        // makes the whole object, then the body runs.
                        if !given.is_empty() || self.peek() == "," {
                            return Err(LowerError::at(
                                at,
                                "a delegating constructor's only initializer is the class",
                            ));
                        }
                        let open = self.pos;
                        let place = Lvalue::Memory(super::conversions::name(THIS));
                        // The constructor delegated to makes what this one
                        // would: a complete object or the same subobject.
                        if self.has_virtual_bases(def) {
                            self.subobject_tag = Some(Expression::new(
                                K::Load {
                                    value_type: super::conversions::address_integer(),
                                    address: Box::new(super::conversions::name(THIS)),
                                    order: Some(uast_core::ByteOrder::Little),
                                },
                                Span::EMPTY,
                            ));
                        }
                        self.initialize(&place, class, init, at, out)?;
                        return Ok(open);
                    }
                    target = Some(b);
                }
                let target = target.ok_or_else(|| {
                    LowerError::at(
                        at,
                        format!("`{identifier}` is not a member or base to initialize"),
                    )
                })?;
                given.insert(target, (init, at));
                if !self.eat(",") {
                    break;
                }
            }
        }
        let open = self.pos;
        self.member_initializations(def, &given, out)?;
        Ok(open)
    }

    /// A member initializer's `(...)` or `{...}`, read.
    fn member_initializer_init(&mut self) -> Result<Init> {
        Ok(match self.peek() {
            "(" => {
                let close = self.matching(self.pos)?;
                let items = self.items(self.pos + 1, close);
                self.pos = close + 1;
                Init::Parenthesized(items)
            }
            "{" => Init::Braced(self.braced_items()?),
            _ => return Err(self.error("expected a member initializer")),
        })
    }

    /// The member initializers `at..after` (before its `...`) give for
    /// each element of the packs they name: `Storage<Ts, I>(args)...`
    /// initializes one base for each of `Ts`.
    fn base_expansion(
        &mut self,
        def: EntityId,
        at: usize,
        after: usize,
        given: &mut HashMap<EntityId, (Init, usize)>,
    ) -> Result<()> {
        let expansion = self.expansion(at..after)?;
        for k in 0..expansion.length {
            let locals: Vec<super::Local> = expansion
                .functions
                .iter()
                .map(|f| self.packs[*f].1[k].clone())
                .collect();
            let saved = self.ctx.clone();
            let element = super::packs::element_context(&saved, &expansion.templates, k);
            self.ctx = element.clone();
            self.scopes.push(super::Scope {
                locals: locals.clone(),
                ..super::Scope::default()
            });
            self.pos = at;
            let read = (|| {
                let name = self.read_name()?;
                let init = self.member_initializer_init()?;
                let base = self
                    .name_type(&name)
                    .and_then(|t| self.class_definition(t))
                    .filter(|b| *b != def)
                    .ok_or_else(|| LowerError::at(at, "a pack expansion that names no base"))?;
                Ok((base, init))
            })();
            self.scopes.pop();
            self.ctx = saved;
            let (base, init) = read?;
            given.insert(base, (init, at));
            self.base_elements.push((base, element, locals));
        }
        Ok(())
    }

    /// The field of `def` named `identifier`: its own, or one of an
    /// anonymous union or struct in it, which is its member too.
    fn own_member(&mut self, def: EntityId, identifier: &str) -> Option<EntityId> {
        for m in self.p.sema.lookup_member(def, identifier) {
            if matches!(self.p.sema.entity(m).kind, EntityKind::Field(_))
                && self.p.sema.entity(m).parent == Some(def)
            {
                return Some(m);
            }
        }
        for c in self.p.sema.entity(def).children.clone() {
            if let Some(inner) = self.anonymous_member_class(c)
                && let Some(m) = self.own_member(inner, identifier)
            {
                return Some(m);
            }
        }
        None
    }

    /// The class of field `c`, when it is an anonymous union or struct.
    fn anonymous_member_class(&mut self, c: EntityId) -> Option<EntityId> {
        if !matches!(self.p.sema.entity(c).kind, EntityKind::Field(_))
            || !self.p.sema.entity(c).name.is_empty()
        {
            return None;
        }
        let t = self.p.sema.declared_type(c);
        let inner = self.class_definition(t)?;
        self.p.sema.entity(inner).name.is_empty().then_some(inner)
    }

    /// Whether a member initializer in `given` is for a member of the
    /// anonymous union or struct `inner`.
    fn initializes_within(
        &mut self,
        inner: EntityId,
        given: &HashMap<EntityId, (Init, usize)>,
    ) -> bool {
        given.keys().any(|k| {
            let mut p = self.p.sema.entity(*k).parent;
            while let Some(e) = p {
                if e == inner {
                    return true;
                }
                p = self.p.sema.entity(e).parent;
            }
            false
        })
    }

    /// Initializes the members of anonymous union or struct `inner` in an
    /// object of `def`: those `given`, and for a struct the rest by their
    /// defaults.
    fn initialize_anonymous(
        &mut self,
        def: EntityId,
        inner: EntityId,
        given: &HashMap<EntityId, (Init, usize)>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let union = self
            .p
            .sema
            .record(inner)
            .is_some_and(|r| r.kind == crate::syntax::RecordKind::Union);
        for c in self.p.sema.entity(inner).children.clone() {
            if !matches!(self.p.sema.entity(c).kind, EntityKind::Field(_)) {
                continue;
            }
            if let Some(nested) = self.anonymous_member_class(c) {
                if self.initializes_within(nested, given) {
                    self.initialize_anonymous(def, nested, given, at, out)?;
                }
                continue;
            }
            match given.get(&c) {
                Some(init) => self.initialize_member(def, c, Some(init.clone()), at, out)?,
                None if !union => self.initialize_member(def, c, None, at, out)?,
                None => {}
            }
        }
        Ok(())
    }

    /// [`initialize_base`](Self::initialize_base), for a base a pack
    /// expansion's initializer names (`Bases(args)...`) read with its
    /// element's context and the function's pack locals.
    fn initialize_named_base(
        &mut self,
        place: &Lvalue,
        bdef: EntityId,
        b: TypeId,
        init: Init,
        init_at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let element = self
            .base_elements
            .iter()
            .position(|(d, ..)| *d == bdef)
            .map(|i| self.base_elements.remove(i));
        let Some((_, ctx, locals)) = element else {
            return self.initialize_base(place, bdef, b, init, init_at, out);
        };
        let saved = std::mem::replace(&mut self.ctx, ctx);
        self.scopes.push(super::Scope {
            locals,
            ..super::Scope::default()
        });
        let made = self.initialize_base(place, bdef, b, init, init_at, out);
        self.scopes.pop();
        self.ctx = saved;
        made
    }

    /// Runs what the initializer `init` of the base `bdef`, of type `b`,
    /// evaluates, where the base is a class stated as an interface and
    /// has nothing of its own to make: read as
    /// [`initialize_named_base`](Self::initialize_named_base) reads it.
    fn evaluate_interface_base(
        &mut self,
        def: EntityId,
        bdef: EntityId,
        b: TypeId,
        init: Init,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let element = self
            .base_elements
            .iter()
            .position(|(d, ..)| *d == bdef)
            .map(|i| self.base_elements.remove(i));
        let Some((_, ctx, locals)) = element else {
            return self.evaluate_interface_initializer(def, b, init, out);
        };
        let saved = std::mem::replace(&mut self.ctx, ctx);
        self.scopes.push(super::Scope {
            locals,
            ..super::Scope::default()
        });
        let made = self.evaluate_interface_initializer(def, b, init, out);
        self.scopes.pop();
        self.ctx = saved;
        made
    }

    /// Runs the arguments of `init`, the initializer of a base of type
    /// `b` that is a class stated as an interface, as one
    /// full-expression: what they do is done, and the temporaries they
    /// make end. Such a class has no constructor but the implicit ones,
    /// which make nothing but the tag: the default one, and the copy or
    /// move from an object of the class or of one derived from it,
    /// given bare or as the one item of a braced list, which the
    /// constructor's reference is then bound to. An initializer that
    /// would run anything else (a conversion function of another
    /// class) leaves the class `def` as bytes: the lowering says so
    /// (`ProgramLowering::declining`), and its caller
    /// lowers the program again with the class not kept.
    fn evaluate_interface_initializer(
        &mut self,
        def: EntityId,
        b: TypeId,
        init: Init,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let mark = self.temporaries.len();
        let mut args = match init {
            Init::Default => vec![],
            Init::Parenthesized(items) | Init::Braced(items) => self.arguments(&items, out)?,
            Init::Expression(r) => vec![self.operand_in(r, out)?],
            Init::Operand(op, _) => vec![op],
        };
        // A braced list of one item, which is typed and not lowered
        // until what it initializes is known: here it is the reference
        // the copy or move constructor takes, bound to the item, which
        // is evaluated as an argument given bare is.
        while let [Operand::Braced(items, _)] = args.as_slice()
            && let [item] = items.as_slice()
        {
            let item = item.clone();
            args = self.arguments(&[item], out)?;
        }
        let base = self.p.sema.canonical(b);
        let base = self.p.sema.unqualified(base);
        match args.as_slice() {
            [] => {}
            [Operand::Object(_, from, _)] if self.base_path(*from, base).is_some() => {}
            // The class is not lowered as a record: the lowering goes on,
            // and its caller lowers again with the class left as bytes.
            _ => {
                let class = self.p.sema.type_of_entity(def);
                let why = format!(
                    "`{}` stays bytes: its base `{}`, stated as an interface, is initialized \
                     from what is no object of it, by a conversion that runs where the base \
                     is made",
                    self.p.sema.spelling(class),
                    self.p.sema.spelling(base),
                );
                let key = (self.p.unit, def);
                self.p.declining.borrow_mut().push((key, why));
            }
        }
        self.end_temporaries(mark, out)
    }

    /// Initializes the bases and fields of the object `this` points to,
    /// a `def`, in declaration order.
    pub(crate) fn member_initializations(
        &mut self,
        def: EntityId,
        given: &HashMap<EntityId, (Init, usize)>,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let at = self.p.sema.entity(def).at.unwrap_or(0);
        let layout = self
            .p
            .sema
            .layout(def)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        self.enter_context(def, at, out)?;
        // A complete object's virtual bases first, each once, where its
        // layout puts them.
        if !layout.virtual_bases.is_empty() && !self.leave_virtual_bases {
            let mut made = vec![];
            for v in self.virtual_base_order(def) {
                let offset = self.virtual_base_offset(def, v, at)?;
                let place = Lvalue::Memory(plus(name(THIS), offset, at)?);
                let (init, init_at) = match given.get(&v) {
                    Some((init, a)) => (init.clone(), *a),
                    None => (Init::Default, at),
                };
                if self.has_virtual_bases(v) {
                    self.subobject_tag = Some(self.subobject_tag(def, v, at)?);
                }
                let vt = self.p.sema.type_of_entity(v);
                self.initialize_named_base(&place, v, vt, init, init_at, &mut made)?;
            }
            let complete = self.as_complete_object(at)?;
            out.push(Statement::If {
                condition: complete,
                then_body: made,
                else_body: vec![],
            });
        }
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        // Whether the class is kept as a record that implements the
        // interface its base is.
        let implements = self.p.implements(def);
        for (i, b) in bases.into_iter().enumerate() {
            if flags.get(i).copied().unwrap_or(false) {
                continue;
            }
            let bdef = self
                .class_definition(b)
                .ok_or_else(|| LowerError::at(at, "a base that is not defined"))?;
            let offset = layout
                .bases
                .iter()
                .find(|(d, _)| *d == bdef)
                .map(|(_, o)| *o)
                .unwrap_or(0);
            let place = Lvalue::Memory(plus(name(THIS), offset, at)?);
            let (init, init_at) = match given.get(&bdef) {
                Some((init, a)) => (init.clone(), *a),
                None => (Init::Default, at),
            };
            // A base stated as an interface has nothing to make but its
            // tag, which the object's own is written over next. What its
            // initializer evaluates still runs.
            if implements {
                self.evaluate_interface_base(def, bdef, b, init, out)?;
                continue;
            }
            // A base made where the object's tag is overwrites it: what
            // the next base's initializer finds through it comes back.
            self.restore_own_tag(out);
            if self.has_virtual_bases(bdef) {
                self.subobject_tag = Some(self.subobject_tag(def, bdef, at)?);
            }
            self.initialize_named_base(&place, bdef, b, init, init_at, out)?;
        }
        // Once its bases are made, the object is a `def`: its virtual
        // functions are its own.
        self.set_tags(def, name(THIS), at, out)?;
        let children = self.p.sema.entity(def).children.clone();
        for c in children {
            let EntityKind::Field(f) = self.p.sema.entity(c).kind.clone() else {
                continue;
            };
            // An unnamed bit-field is padding, never initialized.
            if f.bit_width.is_some() && self.p.sema.entity(c).name.is_empty() {
                continue;
            }
            // An anonymous union or struct a member initializer names a
            // member of: that member made.
            if let Some(inner) = self.anonymous_member_class(c)
                && self.initializes_within(inner, given)
            {
                self.initialize_anonymous(def, inner, given, at, out)?;
                continue;
            }
            self.initialize_member(def, c, given.get(&c).cloned(), at, out)?;
        }
        Ok(())
    }

    /// Initializes the field `c` of the object `this` points to, a `def`:
    /// from `given`, else from its default member initializer, else by
    /// default.
    pub(crate) fn initialize_member(
        &mut self,
        def: EntityId,
        c: EntityId,
        given: Option<(Init, usize)>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let EntityKind::Field(f) = self.p.sema.entity(c).kind.clone() else {
            return Err(LowerError::at(at, "a member that is not a field"));
        };
        let (place, ty) = self.field_lvalue(def, c, name(THIS), at)?;
        let tc = self.p.sema.canonical(ty);
        let referee = match *self.p.sema.ty(tc) {
            crate::sema::Type::LValueReference(r) | crate::sema::Type::RValueReference(r) => {
                Some(r)
            }
            _ => None,
        };
        let (init, init_at) = match given {
            Some((init, a)) => (init, a),
            None => match &f.default {
                Some(d) => {
                    let braced = d.start > 0 && self.text(d.start - 1) == "{";
                    // `= {a, b}`: list-initialization too.
                    let init = if braced {
                        Init::Braced(self.items(d.start, d.end))
                    } else if self.text(d.start) == "{" && self.matching(d.start)? + 1 == d.end {
                        Init::Braced(self.items(d.start + 1, d.end - 1))
                    } else {
                        Init::Expression(d.clone())
                    };
                    (init, d.start)
                }
                None => (Init::Default, at),
            },
        };
        // A reference member holds the address it is bound to.
        if let Some(referee) = referee {
            if matches!(init, Init::Default) {
                return Err(LowerError::at(at, "a reference member not initialized"));
            }
            let op = self.single_operand(init, init_at, out)?;
            let address = self.bind_reference(op, referee, init_at, out)?;
            let pointer = self.p.sema.intern(crate::sema::Type::Pointer(referee));
            self.store(&place, pointer, address, init_at, out)?;
            return Ok(());
        }
        // Each member's initializer is a full-expression: its temporaries
        // are destroyed once the member is made.
        let mark = self.temporaries.len();
        self.initialize(&place, ty, init, init_at, out)?;
        self.end_temporaries(mark, out)
    }
}
