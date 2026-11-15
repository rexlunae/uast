//! Virtual bases. A class's virtual bases are made once, by the complete
//! object's constructor, where its layout puts them; a subobject finds
//! them through its tag, which names the complete object's class and so
//! where they are.
//!
//! A constructor or destructor of a class with virtual bases learns from
//! the tag its object holds when it starts whether it makes or destroys a
//! complete object (zero) or a subobject (the first tag of that
//! subobject's parts in the complete object, which its maker wrote). As a
//! subobject, it leaves the virtual bases alone, and while it runs its
//! parts' tags, the virtual bases' included, name it as the class whose
//! virtual functions they run, as C++ has a base's virtual functions run
//! while it is made.

use uast_core::{ByteOrder, Span};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Function, Parameter, Statement, ValueType,
};

use super::base_path::BasePath;
use super::body::{Result, Returns, THIS};
use super::conversions::{address_integer, binary, constant, name, offset_integer};
use super::tag::Tag;
use super::{Body, LowerError, ProgramLowering};
use crate::sema::{Context, EntityId, TypeId};

impl Body<'_, '_> {
    /// Whether the class `def` has virtual bases, direct or inherited.
    pub(crate) fn has_virtual_bases(&mut self, def: EntityId) -> bool {
        self.p
            .sema
            .layout(def)
            .is_some_and(|l| !l.virtual_bases.is_empty())
    }

    /// The bases of a `def` that are not virtual, direct and each with its
    /// offset, by definition.
    pub(crate) fn nonvirtual_bases(&mut self, def: EntityId) -> Vec<(EntityId, u64)> {
        let Some(layout) = self.p.sema.layout(def) else {
            return vec![];
        };
        layout.bases[..layout.nonvirtual_bases.min(layout.bases.len())].to_vec()
    }

    /// The offset of class `base` in class `derived` through bases that
    /// are not virtual, when it is one of them or `derived` itself.
    pub(crate) fn static_offset(&mut self, derived: EntityId, base: EntityId) -> Option<u64> {
        if derived == base {
            return Some(0);
        }
        for (b, offset) in self.nonvirtual_bases(derived) {
            if let Some(inner) = self.static_offset(b, base) {
                return Some(offset + inner);
            }
        }
        None
    }

    /// Where a complete `complete` puts its virtual base `v`.
    pub(crate) fn virtual_base_offset(
        &mut self,
        complete: EntityId,
        v: EntityId,
        at: usize,
    ) -> Result<u64> {
        let layout = self
            .p
            .sema
            .layout(complete)
            .ok_or_else(|| LowerError::at(at, "a class with no layout"))?;
        let n = layout.nonvirtual_bases.min(layout.bases.len());
        layout.bases[n..]
            .iter()
            .find(|(b, _)| *b == v)
            .map(|(_, o)| *o)
            .ok_or_else(|| LowerError::at(at, "a virtual base the complete class does not have"))
    }

    /// How class `base`'s subobject is reached from an object of class
    /// `derived`, when it is a base of it or the class itself.
    pub(crate) fn base_path(&mut self, derived: TypeId, base: TypeId) -> Option<BasePath> {
        let d = self.class_definition(derived)?;
        let b = self.class_definition(base)?;
        if let Some(offset) = self.static_offset(d, b) {
            return Some(BasePath {
                virtual_base: None,
                offset,
            });
        }
        let virtual_bases = self.p.sema.layout(d)?.virtual_bases.clone();
        for v in virtual_bases {
            if let Some(offset) = self.static_offset(v, b) {
                return Some(BasePath {
                    virtual_base: Some(v),
                    offset,
                });
            }
        }
        None
    }

    /// The address of the base subobject `path` reaches from the object at
    /// `address`, which is evaluated once; a null pointer stays null
    /// through a virtual base.
    pub(crate) fn base_address(
        &mut self,
        address: Expression,
        path: BasePath,
        at: usize,
    ) -> Result<Expression> {
        let address = match path.virtual_base {
            Some(v) => {
                let function = self.virtual_base_function(v);
                Expression::new(
                    K::Call {
                        function,
                        arguments: vec![address],
                    },
                    self.span(at),
                )
            }
            None => address,
        };
        self.at_offset(address, path.offset, at)
    }

    /// The function giving the address of virtual base `v` of the object
    /// at the address it is given, from the object's tag.
    fn virtual_base_function(&mut self, v: EntityId) -> String {
        let spelling = self.virtual_base_spelling(v);
        if let Some((_, n)) = self
            .p
            .virtual_base_functions
            .iter()
            .find(|(s, _)| *s == spelling)
        {
            return n.clone();
        }
        let n = self.p.fresh(&format!("virtual base {spelling}"));
        self.p.virtual_base_functions.push((spelling, n.clone()));
        n
    }

    /// How a virtual base is named across translation units: its type's
    /// spelling.
    fn virtual_base_spelling(&mut self, v: EntityId) -> String {
        let t = self.p.sema.type_of_entity(v);
        self.p.sema.spelling(t)
    }

    /// The offset of class `target` in the subobject of class `behaving`
    /// at `behaving_offset` of a complete `complete`.
    pub(crate) fn context_offset(
        &mut self,
        complete: EntityId,
        behaving_offset: u64,
        behaving: EntityId,
        target: EntityId,
        at: usize,
    ) -> Result<Option<u64>> {
        if let Some(offset) = self.static_offset(behaving, target) {
            return Ok(Some(behaving_offset + offset));
        }
        let virtual_bases = self
            .p
            .sema
            .layout(behaving)
            .map(|l| l.virtual_bases.clone())
            .unwrap_or_default();
        for v in virtual_bases {
            if let Some(inner) = self.static_offset(v, target) {
                return Ok(Some(self.virtual_base_offset(complete, v, at)? + inner));
            }
        }
        Ok(None)
    }

    /// The parts of a `def` that hold a tag, its own first: each with the
    /// virtual base it is in, if it is in one, and its offset there or
    /// in `def`.
    pub(crate) fn context_parts(&mut self, def: EntityId) -> Vec<(Option<EntityId>, u64)> {
        let mut parts = vec![];
        self.nonvirtual_parts(def, None, 0, &mut parts);
        let virtual_bases = self
            .p
            .sema
            .layout(def)
            .map(|l| l.virtual_bases.clone())
            .unwrap_or_default();
        for v in virtual_bases {
            self.nonvirtual_parts(v, Some(v), 0, &mut parts);
        }
        parts
    }

    fn nonvirtual_parts(
        &mut self,
        def: EntityId,
        within: Option<EntityId>,
        offset: u64,
        parts: &mut Vec<(Option<EntityId>, u64)>,
    ) {
        if self.is_dynamic(def) && !parts.contains(&(within, offset)) {
            parts.push((within, offset));
        }
        for (b, o) in self.nonvirtual_bases(def) {
            self.nonvirtual_parts(b, within, offset + o, parts);
        }
    }

    /// The subobjects with virtual bases of their own a `def` makes, in
    /// order: its direct bases that are not virtual, then its virtual
    /// bases, which it makes only as a complete object.
    pub(crate) fn subobjects(&mut self, def: EntityId) -> Vec<(EntityId, BasePath)> {
        let mut out = vec![];
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        let direct = self.nonvirtual_bases(def);
        for (i, b) in bases.into_iter().enumerate() {
            if flags.get(i).copied().unwrap_or(false) {
                continue;
            }
            let Some(bdef) = self.class_definition(b) else {
                continue;
            };
            if !self.has_virtual_bases(bdef) {
                continue;
            }
            let offset = direct
                .iter()
                .find(|(d, _)| *d == bdef)
                .map(|(_, o)| *o)
                .unwrap_or(0);
            out.push((
                bdef,
                BasePath {
                    virtual_base: None,
                    offset,
                },
            ));
        }
        let virtual_bases = self
            .p
            .sema
            .layout(def)
            .map(|l| l.virtual_bases.clone())
            .unwrap_or_default();
        for v in virtual_bases {
            if self.has_virtual_bases(v) {
                out.push((
                    v,
                    BasePath {
                        virtual_base: Some(v),
                        offset: 0,
                    },
                ));
            }
        }
        out
    }

    /// Where `x` is among the subobjects with virtual bases a `def` makes.
    pub(crate) fn subobject_index(&mut self, def: EntityId, x: EntityId) -> Option<usize> {
        self.subobjects(def).iter().position(|(d, _)| *d == x)
    }

    /// The first tag of the parts of the subobject of class `behaving` at
    /// `behaving_offset` of a complete `complete`, made with its parts'
    /// tags, in the order of [`context_parts`](Self::context_parts),
    /// and those of the subobjects it makes.
    pub(crate) fn context_tag(
        &mut self,
        complete: EntityId,
        behaving_offset: u64,
        behaving: EntityId,
        at: usize,
    ) -> Result<u64> {
        let unit = self.p.unit;
        let key = (unit, complete, behaving_offset, behaving);
        if let Some(&first) = self.p.contexts.get(&key) {
            return Ok(first);
        }
        let parts = self.context_parts(behaving);
        let complete_virtual = self
            .p
            .sema
            .layout(complete)
            .map(|l| l.virtual_bases.clone())
            .unwrap_or_default();
        let mut virtual_bases = vec![];
        for v in complete_virtual {
            let spelling = self.virtual_base_spelling(v);
            virtual_bases.push((spelling, self.virtual_base_offset(complete, v, at)?));
        }
        let first = self.p.tags.len() as u64 + 1;
        self.p.contexts.insert(key, first);
        for (within, part) in parts {
            let offset = match within {
                None => behaving_offset + part,
                Some(v) => self.virtual_base_offset(complete, v, at)? + part,
            };
            self.p.tags.push(Tag {
                unit,
                complete,
                offset,
                behaving,
                behaving_offset,
                virtual_bases: virtual_bases
                    .iter()
                    .map(|(s, o)| (s.clone(), i128::from(*o) - i128::from(offset)))
                    .collect(),
                subobjects: vec![],
            });
        }
        let mut subobjects = vec![];
        for (x, path) in self.subobjects(behaving) {
            let offset = match path.virtual_base {
                None => behaving_offset + path.offset,
                Some(v) => self.virtual_base_offset(complete, v, at)?,
            };
            subobjects.push(self.context_tag(complete, offset, x, at)?);
        }
        self.p.tags[first as usize - 1].subobjects = subobjects;
        Ok(first)
    }

    /// At the start of a constructor or destructor of a `def` with
    /// virtual bases: reads the tag its object was given, and binds the
    /// first tag of its parts.
    pub(crate) fn enter_context(
        &mut self,
        def: EntityId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if !self.has_virtual_bases(def) {
            return Ok(());
        }
        let complete = self.context_tag(def, 0, def, at)?;
        let given = self.temporary();
        out.push(Statement::Let {
            name: given.clone(),
            value_type: Some(address_integer()),
            value: Expression::new(
                K::Load {
                    value_type: address_integer(),
                    address: Box::new(name(THIS)),
                    order: Some(ByteOrder::Little),
                },
                Span::EMPTY,
            ),
            span: Span::EMPTY,
        });
        let first = self.temporary();
        out.push(Statement::Let {
            name: first.clone(),
            value_type: Some(address_integer()),
            value: constant(i128::from(complete), address_integer(), at)?,
            span: Span::EMPTY,
        });
        out.push(Statement::If {
            condition: binary(
                BinaryOp::NotEqual,
                name(&given),
                constant(0, address_integer(), at)?,
            ),
            then_body: vec![Statement::Assign {
                name: first.clone(),
                value: name(&given),
                span: Span::EMPTY,
            }],
            else_body: vec![],
        });
        // The object's own tag at once, through which its virtual bases'
        // members are found while its bases' initializers run.
        let own = self.store_tag(name(THIS), name(&first));
        out.push(own);
        self.context = Some((given, first));
        Ok(())
    }

    /// Writes the first tag of the object's parts back where its own tag
    /// is, which a base made there overwrote.
    pub(crate) fn restore_own_tag(&mut self, out: &mut Vec<Statement>) {
        if let Some((_, first)) = self.context.clone() {
            let own = self.store_tag(name(THIS), name(&first));
            out.push(own);
        }
    }

    /// A `def`'s virtual bases in the order a complete object makes them:
    /// as a depth-first, left-to-right walk of its bases meets them, each
    /// after its own bases.
    pub(crate) fn virtual_base_order(&mut self, def: EntityId) -> Vec<EntityId> {
        let mut order = vec![];
        self.visit_virtual_bases(def, &mut order);
        order
    }

    fn visit_virtual_bases(&mut self, def: EntityId, order: &mut Vec<EntityId>) {
        let bases = self.p.sema.bases(def).iter().copied().collect::<Vec<_>>();
        let flags = self.p.sema.virtual_flags(def);
        for (i, b) in bases.into_iter().enumerate() {
            let Some(bdef) = self.class_definition(b) else {
                continue;
            };
            self.visit_virtual_bases(bdef, order);
            if flags.get(i).copied().unwrap_or(false) && !order.contains(&bdef) {
                order.push(bdef);
            }
        }
    }

    /// Whether the constructor or destructor running makes or destroys a
    /// complete object.
    pub(crate) fn as_complete_object(&mut self, at: usize) -> Result<Expression> {
        let (given, _) = self.context.clone().ok_or_else(|| {
            LowerError::at(at, "virtual bases outside a constructor or destructor")
        })?;
        Ok(binary(
            BinaryOp::Equal,
            name(&given),
            constant(0, address_integer(), at)?,
        ))
    }

    /// The first tag of the parts of subobject `x` of the object a
    /// constructor or destructor of `def` runs on.
    pub(crate) fn subobject_tag(
        &mut self,
        def: EntityId,
        x: EntityId,
        at: usize,
    ) -> Result<Expression> {
        let (_, first) = self.context.clone().ok_or_else(|| {
            LowerError::at(at, "virtual bases outside a constructor or destructor")
        })?;
        let index = self
            .subobject_index(def, x)
            .ok_or_else(|| LowerError::at(at, "a subobject with no virtual bases"))?;
        let function = match &self.p.subobject_function {
            Some(f) => f.clone(),
            None => {
                let f = self.p.fresh("subobject tags");
                self.p.subobject_function = Some(f.clone());
                f
            }
        };
        Ok(Expression::new(
            K::Call {
                function,
                arguments: vec![
                    name(&first),
                    constant(index as i128, address_integer(), at)?,
                ],
            },
            self.span(at),
        ))
    }

    /// Writes the tags of the parts of the object `address` points to, a
    /// `def` with virtual bases, in the constructor or destructor running:
    /// its own first, through which the parts in virtual bases are found.
    pub(crate) fn set_context_tags(
        &mut self,
        def: EntityId,
        address: Expression,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let (_, first) = self.context.clone().ok_or_else(|| {
            self.unsupported(at, "an object of a class with virtual bases copied")
        })?;
        for (k, (within, offset)) in self.context_parts(def).into_iter().enumerate() {
            let base = match within {
                None => address.clone(),
                Some(v) => self.base_address(
                    address.clone(),
                    BasePath {
                        virtual_base: Some(v),
                        offset: 0,
                    },
                    at,
                )?,
            };
            let place = self.at_offset(base, offset, at)?;
            let tag = if k == 0 {
                name(&first)
            } else {
                binary(
                    BinaryOp::Add,
                    name(&first),
                    constant(k as i128, address_integer(), at)?,
                )
            };
            out.push(Statement::Store {
                address: place,
                value: tag,
                order: Some(ByteOrder::Little),
            });
        }
        Ok(())
    }

    /// Stores `tag` in the tag of the object at `address`.
    pub(crate) fn store_tag(&mut self, address: Expression, tag: Expression) -> Statement {
        Statement::Store {
            address,
            value: tag,
            order: Some(ByteOrder::Little),
        }
    }

    /// The functions finding virtual bases and subobjects' tags, given
    /// every tag the program's objects take.
    pub(crate) fn virtual_base_functions(p: &mut ProgramLowering<'_>) -> Result<Vec<Function>> {
        let tags = p.tags.clone();
        let mut made = vec![];
        let functions = p.virtual_base_functions.clone();
        let subobject = p.subobject_function.clone();
        p.in_unit(0, |p| {
            let mut body = Body::new(
                p,
                Context::new(EntityId::UNIT, None),
                None,
                Returns::Nothing,
            );
            for (spelling, function) in functions {
                made.push(body.virtual_base_lookup(&tags, &spelling, function)?);
            }
            if let Some(function) = subobject {
                made.push(body.subobject_lookup(&tags, function)?);
            }
            Ok(())
        })?;
        Ok(made)
    }

    /// The function finding the virtual base spelled `spelling` of the
    /// object at `object`, by its tag.
    fn virtual_base_lookup(
        &mut self,
        tags: &[Tag],
        spelling: &str,
        function: String,
    ) -> Result<Function> {
        let object = "object";
        let tag = "tag";
        let mut body = vec![
            Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    name(object),
                    constant(0, ValueType::Pointer, 0)?,
                ),
                then_body: vec![Statement::Return {
                    value: name(object),
                }],
                else_body: vec![],
            },
            Statement::Let {
                name: tag.into(),
                value_type: Some(address_integer()),
                value: Expression::new(
                    K::Load {
                        value_type: address_integer(),
                        address: Box::new(name(object)),
                        order: Some(ByteOrder::Little),
                    },
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
            },
        ];
        for (i, t) in tags.iter().enumerate() {
            let Some((_, delta)) = t.virtual_bases.iter().find(|(s, _)| s == spelling) else {
                continue;
            };
            let found = if *delta == 0 {
                name(object)
            } else {
                binary(
                    BinaryOp::Add,
                    name(object),
                    constant(*delta, offset_integer(), 0)?,
                )
            };
            body.push(Statement::If {
                condition: binary(
                    BinaryOp::Equal,
                    name(tag),
                    constant(i as i128 + 1, address_integer(), 0)?,
                ),
                then_body: vec![Statement::Return { value: found }],
                else_body: vec![],
            });
        }
        let abort = self.c_library("abort", &[], ValueType::Unit, vec![], 0);
        body.push(Statement::Evaluate { value: abort });
        body.push(Statement::Return {
            value: name(object),
        });
        Ok(Function {
            name: function,
            parameters: vec![Parameter::new(object, ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Pointer,
            body,
            span: Span::EMPTY,
        })
    }

    /// The function giving the first tag of the parts of a subobject, by
    /// the first tag of its maker's parts and its place among the
    /// subobjects that maker makes.
    fn subobject_lookup(&mut self, tags: &[Tag], function: String) -> Result<Function> {
        let (first, index) = ("first", "index");
        let mut body = vec![];
        for (i, t) in tags.iter().enumerate() {
            for (j, s) in t.subobjects.iter().enumerate() {
                body.push(Statement::If {
                    condition: binary(
                        BinaryOp::And,
                        binary(
                            BinaryOp::Equal,
                            name(first),
                            constant(i as i128 + 1, address_integer(), 0)?,
                        ),
                        binary(
                            BinaryOp::Equal,
                            name(index),
                            constant(j as i128, address_integer(), 0)?,
                        ),
                    ),
                    then_body: vec![Statement::Return {
                        value: constant(i128::from(*s), address_integer(), 0)?,
                    }],
                    else_body: vec![],
                });
            }
        }
        let abort = self.c_library("abort", &[], ValueType::Unit, vec![], 0);
        body.push(Statement::Evaluate { value: abort });
        body.push(Statement::Return {
            value: constant(0, address_integer(), 0)?,
        });
        Ok(Function {
            name: function,
            parameters: vec![
                Parameter::new(first, address_integer(), Span::EMPTY),
                Parameter::new(index, address_integer(), Span::EMPTY),
            ],
            return_type: address_integer(),
            body,
            span: Span::EMPTY,
        })
    }
}
