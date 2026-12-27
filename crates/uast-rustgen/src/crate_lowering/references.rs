//! Shared objects and lists in the Rust crate. A reference to an object is
//! `Rc<RefCell<Name>>` and a reference to a list is `Rc<RefCell<Vec<T>>>`:
//! copying a reference clones the `Rc`, so every copy reaches the same value,
//! and the `RefCell` lets any copy change it.
//!
//! A borrow lasts until the end of the Rust statement it is made in, so every
//! read is a `let` of its own inside a block, and a value or index that might
//! itself borrow the object (a call, or a read of the same object) is computed
//! in a `let` before the object is borrowed mutably. Nothing here can then
//! borrow one object twice at once, even across a call.
#[allow(unused_imports)]
use super::*;
use uast_semantic::{Place, Projection, TypeDefinition, TypeId};

/// `std::rc::Rc<std::cell::RefCell<inner>>`.
fn shared(inner: S) -> S {
    generic_type(&["std", "cell"], "RefCell", inner, |cell| {
        generic_type(&["std", "rc"], "Rc", cell, |t| t)
    })
}

/// `std::sync::Arc<std::sync::Mutex<inner>>`.
fn atomic_shared(inner: S) -> S {
    generic_type(&["std", "sync"], "Mutex", inner, |mutex| {
        generic_type(&["std", "sync"], "Arc", mutex, |t| t)
    })
}

/// `path::name<argument>`, passed to `wrap`.
fn generic_type(path: &[&str], name: &str, argument: S, wrap: impl FnOnce(S) -> S) -> S {
    wrap(S::node(
        "generic_type",
        vec![
            S::node(
                "scoped_type_identifier",
                vec![
                    scoped(path).at("path"),
                    tok("::"),
                    S::leaf("type_identifier", name).at("name"),
                ],
            )
            .at("type"),
            S::node("type_arguments", vec![tok("<"), argument, tok(">")]).at("type_arguments"),
        ],
    ))
}

/// `std::vec::Vec<element>`.
fn vector(element: S) -> S {
    generic_type(&["std", "vec"], "Vec", element, |t| t)
}

/// `std::rc::Rc::new(std::cell::RefCell::new(value))`.
fn share(value: S) -> S {
    call(
        scoped(&["std", "rc", "Rc", "new"]),
        vec![call(
            scoped(&["std", "cell", "RefCell", "new"]),
            vec![value],
        )],
    )
}

/// Whether evaluating `e` calls a function, which might borrow any object.
fn calls(e: &Expression) -> bool {
    match &e.kind {
        K::Call { .. } | K::CallAddress { .. } => true,
        K::Literal(_) | K::Name(_) | K::Zero(_) | K::Text { .. } | K::FunctionAddress { .. } => {
            false
        }
        K::Binary { left, right, .. } => calls(left) || calls(right),
        K::Unary { operand, .. } => calls(operand),
        K::Convert { value, .. } | K::Field { value, .. } | K::Length { value, .. } => calls(value),
        K::Load { address, .. } => calls(address),
        K::Target { reference } => calls(reference),
        K::Own { value, .. } => calls(value),
        K::Repeat { value, count, .. } | K::Resize { value, count, .. } => {
            calls(value) || calls(count)
        }
        K::Index { value, index } => calls(value) || calls(index),
        K::Record { fields, .. } | K::New { fields, .. } => fields.iter().any(|(_, v)| calls(v)),
        K::Array { elements, .. } => elements.iter().any(|(_, v)| calls(v)),
        K::Sequence { elements, .. } => elements.iter().any(calls),
        // `check` rejects dynamic expressions before lowering; assume the worst.
        K::Map { .. }
        | K::Tuple { .. }
        | K::Function { .. }
        | K::Invoke { .. }
        | K::Conditional { .. }
        | K::Slice { .. }
        | K::Import { .. }
        | K::Namespace { .. }
        | K::Class { .. }
        | K::Bound { .. }
        | K::Assign { .. }
        | K::CheckedBinary { .. }
        | K::CheckedUnary { .. }
        | K::Variant { .. }
        | K::Some { .. }
        | K::None { .. }
        | K::Closure { .. }
        | K::CallValue { .. }
        | K::Share { .. }
        | K::CloneRef { .. }
        | K::Downgrade { .. }
        | K::Upgrade { .. }
        | K::CellNew { .. }
        | K::CellGet { .. }
        | K::CellSet { .. }
        | K::IsInstance { .. }
        | K::Downcast { .. }
        | K::Await { .. }
        | K::Yield { .. }
        | K::Atomic { .. }
        | K::VolatileLoad { .. }
        | K::Spawn { .. }
        | K::Join { .. }
        | K::ChannelNew { .. }
        | K::Send { .. }
        | K::Receive { .. }
        | K::TypedTuple { .. }
        | K::TypedMap { .. }
        | K::SetLiteral { .. }
        | K::MapGet { .. }
        | K::MapContains { .. }
        | K::ContainerLen { .. } => true,
        K::Address(place)
        | K::Measure { place, .. }
        | K::Count { place, .. }
        | K::Duplicate { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => place.path.iter().any(|step| match step {
            Projection::Index(index) => calls(index),
            Projection::Field(_) | Projection::Target | Projection::TupleIndex(_) => false,
        }),
    }
}

/// A name starting with `base` that none of `expressions` reads.
fn fresh(base: &str, expressions: &[&Expression]) -> String {
    let mut name = base.to_string();
    while expressions
        .iter()
        .any(|e| super::aggregates::mentions(e, &name))
    {
        name.push('_');
    }
    name
}

pub(crate) fn let_binding(name: &str, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            S::leaf("identifier", name).at("pattern"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

/// `{ let value = read; value }`: a read that borrows an object, made in a
/// statement of its own so the borrow ends before the value is used. A borrow
/// left in a call's argument would last through the call, which might change
/// the object.
fn released(read: S) -> S {
    block(vec![
        let_binding("value", read),
        S::leaf("identifier", "value"),
    ])
}

/// `value.field`, `field` spelled as Rust spells it.
fn field_access(value: S, field: String) -> S {
    S::node(
        "field_expression",
        vec![
            operand(value).at("value"),
            tok("."),
            S::leaf("field_identifier", field).at("field"),
        ],
    )
}

fn index_access(value: S, index: S) -> S {
    S::node(
        "index_expression",
        vec![
            operand(value),
            tok("["),
            cast(index, S::leaf("primitive_type", "usize")),
            tok("]"),
        ],
    )
}

impl Lowerer<'_> {
    /// The Rust type a reference to type `id` has.
    pub(crate) fn reference_type(&self, id: TypeId) -> Result<S> {
        Ok(match self.definition(id)? {
            TypeDefinition::Object { .. } => shared(
                self.type_reference(
                    id,
                    &self.names.types[id.0 as usize]
                        .clone()
                        .context("an object without a name")?,
                ),
            ),
            TypeDefinition::List { element } => {
                // Rust has no unnamed type for a list that holds lists of
                // its own type; one through an object is named by the object.
                let mut seen = vec![id];
                let mut inner = *element;
                while let ValueType::Reference(next) = inner
                    && let TypeDefinition::List { element } = self.definition(next)?
                {
                    if seen.contains(&next) {
                        bail!("a list that holds lists of its own type has no Rust type here");
                    }
                    seen.push(next);
                    inner = *element;
                }
                shared(vector(self.ty(*element)?))
            }
            TypeDefinition::Access {
                target,
                hold: uast_semantic::Hold::Borrowed { mutable },
                nullable,
            } => {
                // `&T` or `&mut T`; one that may be null is an `Option` of it.
                let mut children = vec![tok("&")];
                if *mutable {
                    children.push(S::leaf("mutable_specifier", "mut"));
                }
                children.push(self.ty(*target)?.at("type"));
                let reference = S::node("reference_type", children);
                if *nullable {
                    S::node(
                        "generic_type",
                        vec![
                            S::leaf("type_identifier", "Option").at("type"),
                            S::node("type_arguments", vec![tok("<"), reference, tok(">")])
                                .at("type_arguments"),
                        ],
                    )
                } else {
                    reference
                }
            }
            TypeDefinition::Access {
                target,
                hold: uast_semantic::Hold::Owned,
                nullable,
            } => {
                // `Box<T>`; one that may be null is an `Option` of it.
                let generic = |name: &str, of: S| {
                    S::node(
                        "generic_type",
                        vec![
                            S::leaf("type_identifier", name).at("type"),
                            S::node("type_arguments", vec![tok("<"), of, tok(">")])
                                .at("type_arguments"),
                        ],
                    )
                };
                // What owns a run owns as many elements as it was made
                // with: a `Vec<T>`.
                let owner = match target {
                    ValueType::Aggregate(run) => match self.definition(*run)? {
                        TypeDefinition::Run { element, .. } => generic("Vec", self.ty(*element)?),
                        _ => generic("Box", self.ty(*target)?),
                    },
                    _ => generic("Box", self.ty(*target)?),
                };
                if *nullable {
                    generic("Option", owner)
                } else {
                    owner
                }
            }
            TypeDefinition::Access {
                target,
                hold: uast_semantic::Hold::Shared { atomic },
                nullable,
            } => {
                let ptr = if *atomic {
                    scoped_type(&["std", "sync", "Arc"])
                } else {
                    scoped_type(&["std", "rc", "Rc"])
                };
                let mut inner = self.ty(*target)?;
                if matches!(target, ValueType::Aggregate(run) if matches!(self.definition(*run)?, TypeDefinition::Channel { .. }))
                {
                    inner = S::node(
                        "generic_type",
                        vec![
                            scoped_type(&["std", "sync", "Mutex"]).at("type"),
                            S::node("type_arguments", vec![tok("<"), inner, tok(">")])
                                .at("type_arguments"),
                        ],
                    );
                }
                let wrapped = S::node(
                    "generic_type",
                    vec![
                        ptr.at("type"),
                        S::node("type_arguments", vec![tok("<"), inner, tok(">")])
                            .at("type_arguments"),
                    ],
                );
                if *nullable {
                    S::node(
                        "generic_type",
                        vec![
                            S::leaf("type_identifier", "Option").at("type"),
                            S::node("type_arguments", vec![tok("<"), wrapped, tok(">")])
                                .at("type_arguments"),
                        ],
                    )
                } else {
                    wrapped
                }
            }
            TypeDefinition::Access {
                target,
                hold: uast_semantic::Hold::Weak { atomic },
                nullable,
            } => {
                let ptr = if *atomic {
                    scoped_type(&["std", "sync", "Weak"])
                } else {
                    scoped_type(&["std", "rc", "Weak"])
                };
                let wrapped = S::node(
                    "generic_type",
                    vec![
                        ptr.at("type"),
                        S::node(
                            "type_arguments",
                            vec![tok("<"), self.ty(*target)?, tok(">")],
                        )
                        .at("type_arguments"),
                    ],
                );
                if *nullable {
                    S::node(
                        "generic_type",
                        vec![
                            S::leaf("type_identifier", "Option").at("type"),
                            S::node("type_arguments", vec![tok("<"), wrapped, tok(">")])
                                .at("type_arguments"),
                        ],
                    )
                } else {
                    wrapped
                }
            }
            TypeDefinition::Access {
                target,
                hold: uast_semantic::Hold::Managed,
                nullable,
            } => {
                let wrapped = if self.thread_managed.contains(&id) {
                    atomic_shared(self.ty(*target)?)
                } else {
                    shared(self.ty(*target)?)
                };
                if *nullable {
                    S::node(
                        "generic_type",
                        vec![
                            S::leaf("type_identifier", "Option").at("type"),
                            S::node("type_arguments", vec![tok("<"), wrapped, tok(">")])
                                .at("type_arguments"),
                        ],
                    )
                } else {
                    wrapped
                }
            }
            TypeDefinition::Mapping { .. }
            | TypeDefinition::Set { .. }
            | TypeDefinition::Function { .. }
            | TypeDefinition::Future { .. }
            | TypeDefinition::Generator { .. }
            | TypeDefinition::Channel { .. }
            | TypeDefinition::ThreadHandle { .. }
            | TypeDefinition::GenericInstance { .. } => self.ty(ValueType::Aggregate(id))?,
            _ => bail!("type {} is not an object or a list", id.0),
        })
    }

    /// The item for an object type: a plain struct, reached through `Rc<RefCell<..>>`.
    pub(crate) fn object_item(&self, index: usize) -> Result<Option<S>> {
        let TypeDefinition::Object { fields, .. } = &self.program.types[index] else {
            return Ok(None);
        };
        let name = self.names.types[index].clone().context("object name")?;
        let mut body = vec![tok("{")];
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                body.push(tok(","));
            }
            body.push(S::node(
                "field_declaration",
                vec![
                    S::node("visibility_modifier", vec![tok("pub")]),
                    S::leaf("field_identifier", self.names.identifier(&field.name)?).at("name"),
                    tok(":"),
                    self.ty(field.value_type)?.at("type"),
                ],
            ));
        }
        body.push(tok("}"));
        let mut children = vec![];
        if let Some(visibility) = self.type_visibility(TypeId(index as u32))? {
            children.push(visibility);
        }
        children.extend([
            tok("struct"),
            S::leaf("type_identifier", name).at("name"),
            S::node("field_declaration_list", body).at("body"),
        ]);
        Ok(Some(S::node("struct_item", children)))
    }

    /// The element type of a list reference.
    pub(crate) fn list_element(&self, ty: ValueType) -> Result<Option<ValueType>> {
        if let ValueType::Reference(id) = ty
            && let TypeDefinition::List { element } = self.definition(id)?
        {
            return Ok(Some(*element));
        }
        Ok(None)
    }

    /// `e` as the receiver of a borrow: a variable is borrowed where it is,
    /// anything else is computed first.
    fn receiver(&self, e: &Expression) -> Result<S> {
        match &e.kind {
            K::Name(n) if self.global(n).is_none() => self.local(n),
            _ => self.expression(e),
        }
    }

    /// `value.borrow().field.clone()`.
    pub(crate) fn object_field(&self, value: &Expression, field: &str) -> Result<S> {
        let borrowed = method(self.receiver(value)?, "borrow", vec![]);
        Ok(released(method(
            field_access(borrowed, self.names.identifier(field)?),
            "clone",
            vec![],
        )))
    }

    /// `list.borrow()[index as usize].clone()`, computing an index that calls
    /// a function first.
    pub(crate) fn list_element_read(&self, value: &Expression, index: &Expression) -> Result<S> {
        if !calls(index) {
            let borrowed = method(self.receiver(value)?, "borrow", vec![]);
            return Ok(released(method(
                index_access(borrowed, self.expression(index)?),
                "clone",
                vec![],
            )));
        }
        let list = fresh("list", &[index]);
        let at = fresh("index", &[]);
        let at = if at == list { format!("{at}_") } else { at };
        let borrowed = method(S::leaf("identifier", list.clone()), "borrow", vec![]);
        Ok(block(vec![
            let_binding(&list, self.expression(value)?),
            let_binding(&at, self.expression(index)?),
            let_binding(
                "value",
                method(
                    index_access(borrowed, S::leaf("identifier", at)),
                    "clone",
                    vec![],
                ),
            ),
            S::leaf("identifier", "value"),
        ]))
    }

    /// `list.borrow().len() as T`.
    pub(crate) fn length(&self, value: &Expression, value_type: ValueType) -> Result<S> {
        let borrowed = method(self.receiver(value)?, "borrow", vec![]);
        Ok(released(cast(
            method(borrowed, "len", vec![]),
            self.ty(value_type)?,
        )))
    }

    /// A new object or list.
    pub(crate) fn allocation(&self, e: &Expression) -> Result<S> {
        Ok(match &e.kind {
            K::New { value_type, fields } => {
                let ValueType::Reference(id) = value_type else {
                    bail!("{value_type:?} is not a reference");
                };
                let name = self.names.types[id.0 as usize]
                    .clone()
                    .context("an object without a name")?;
                let mut body = vec![tok("{")];
                for (i, (field, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        body.push(tok(","));
                    }
                    body.push(S::node(
                        "field_initializer",
                        vec![
                            S::leaf("field_identifier", self.names.identifier(field)?).at("field"),
                            tok(":"),
                            self.expression(value)?.at("value"),
                        ],
                    ));
                }
                body.push(tok("}"));
                share(S::node(
                    "struct_expression",
                    vec![
                        self.type_reference(*id, &name).at("name"),
                        S::node("field_initializer_list", body).at("body"),
                    ],
                ))
            }
            K::Sequence {
                value_type,
                elements,
            } => {
                let element = self
                    .list_element(*value_type)?
                    .with_context(|| format!("{value_type:?} is not a list"))?;
                if elements.is_empty() {
                    // `Vec::new()` with its type stated, so it is known
                    // wherever the list is used.
                    let vector_type = vector(self.ty(element)?);
                    block(vec![
                        S::node(
                            "let_declaration",
                            vec![
                                tok("let"),
                                S::leaf("identifier", "list").at("pattern"),
                                tok(":"),
                                vector_type.at("type"),
                                tok("="),
                                call(scoped(&["std", "vec", "Vec", "new"]), vec![]).at("value"),
                                tok(";"),
                            ],
                        ),
                        share(S::leaf("identifier", "list")),
                    ])
                } else {
                    let mut children = vec![tok("[")];
                    for (i, value) in elements.iter().enumerate() {
                        if i > 0 {
                            children.push(tok(","));
                        }
                        children.push(self.expression(value)?);
                    }
                    children.push(tok("]"));
                    share(call(
                        scoped(&["std", "vec", "Vec", "from"]),
                        vec![S::node("array_expression", children)],
                    ))
                }
            }
            _ => bail!("not an allocation"),
        })
    }

    /// `{ let value = v; list.borrow_mut().push(value); }`.
    pub(crate) fn push(&self, list: &Expression, value: &Expression) -> Result<S> {
        let mut statements = vec![];
        let target = match &list.kind {
            K::Name(n) if self.global(n).is_none() => self.local(n)?,
            _ => {
                let name = fresh("list", &[value]);
                statements.push(let_binding(&name, self.expression(list)?));
                S::leaf("identifier", name)
            }
        };
        let mut element = fresh("value", &[value]);
        if matches!(&list.kind, K::Name(n) if *n == element) {
            element.push('_');
            while super::aggregates::mentions(value, &element) {
                element.push('_');
            }
        }
        statements.push(let_binding(&element, self.expression(value)?));
        statements.push(statement(method(
            method(target, "borrow_mut", vec![]),
            "push",
            vec![S::leaf("identifier", element)],
        )));
        Ok(statement(block(statements)))
    }

    /// `place = value;` where the place is inside a shared object or list:
    /// the value and any index that calls a function are computed first, and
    /// the last reference on the path is borrowed mutably.
    pub(crate) fn shared_set(&self, place: &Place, value: &Expression) -> Result<S> {
        let mut steps = vec![];
        let mut ty = self.type_of(&Expression::new(
            K::Name(place.root.clone()),
            uast_core::Span::EMPTY,
        ))?;
        let mut last_reference = 0;
        for (i, step) in place.path.iter().enumerate() {
            if matches!(ty, ValueType::Reference(_)) {
                last_reference = i;
            }
            let (next, union) = match step {
                Projection::Field(field) => self.field_type(ty, field)?,
                Projection::Target => bail!("a shared object is not reached through a borrow"),
                Projection::Index(_) => match self.list_element(ty)? {
                    Some(element) => (element, false),
                    None => (self.element_type(ty)?.0, false),
                },
                Projection::TupleIndex(idx) => {
                    let ValueType::Aggregate(tid) = ty else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    let TypeDefinition::Tuple { elements } = self.definition(tid)? else {
                        bail!("tuple index on non-tuple {ty:?}");
                    };
                    (
                        *elements.get(*idx).context("tuple index out of range")?,
                        false,
                    )
                }
            };
            steps.push((ty, union));
            ty = next;
        }
        let mut reads: Vec<&Expression> = vec![value];
        for step in &place.path {
            if let Projection::Index(index) = step {
                reads.push(index);
            }
        }
        let mut taken = vec![place.root.clone()];
        let bind = |base: &str, taken: &mut Vec<String>| {
            let mut name = fresh(base, &reads);
            while taken.contains(&name) {
                name.push('_');
                name = fresh(&name, &reads);
            }
            taken.push(name.clone());
            name
        };
        let mut statements = vec![];
        let held = bind("value", &mut taken);
        statements.push(let_binding(&held, self.expression(value)?));
        if self.global(&place.root).is_some() {
            bail!("a shared object or list cannot be held in a global here");
        }
        // The object the last reference reaches is fetched first (the reads
        // before it borrow and let go), so it is the only one borrowed while
        // the assignment runs, even when the path passes through it twice.
        let mut target = if last_reference == 0 {
            self.local(&place.root)?
        } else {
            let mut reach = Expression::new(K::Name(place.root.clone()), uast_core::Span::EMPTY);
            for step in &place.path[..last_reference] {
                reach = Expression::new(
                    match step {
                        Projection::Field(field) => K::Field {
                            value: Box::new(reach),
                            field: field.clone(),
                        },
                        Projection::Index(index) => K::Index {
                            value: Box::new(reach),
                            index: Box::new(index.clone()),
                        },
                        Projection::Target => K::Target {
                            reference: Box::new(reach),
                        },
                        Projection::TupleIndex(idx) => K::Index {
                            value: Box::new(reach),
                            index: Box::new(Expression::new(
                                K::Literal(Literal::Integer(idx.to_string())),
                                uast_core::Span::EMPTY,
                            )),
                        },
                    },
                    uast_core::Span::EMPTY,
                );
            }
            let name = bind("object", &mut taken);
            statements.push(let_binding(&name, self.expression(&reach)?));
            S::leaf("identifier", name)
        };
        target = method(target, "borrow_mut", vec![]);
        let mut union = false;
        for (i, step) in place.path.iter().enumerate().skip(last_reference) {
            union |= steps[i].1;
            target = match step {
                Projection::Target => bail!("a shared object is not reached through a borrow"),
                Projection::Field(field) => field_access(target, self.names.identifier(field)?),
                Projection::TupleIndex(idx) => field_access(target, idx.to_string()),
                Projection::Index(index) => {
                    // The object is borrowed mutably before the index is
                    // computed, so an index that reads anything is computed first.
                    let index = if !matches!(index.kind, K::Literal(_) | K::Name(_)) {
                        let name = bind("index", &mut taken);
                        statements.push(let_binding(&name, self.expression(index)?));
                        S::leaf("identifier", name)
                    } else {
                        self.expression(index)?
                    };
                    index_access(target, index)
                }
            };
        }
        let assignment = S::node(
            "assignment_expression",
            vec![
                target.at("left"),
                tok("="),
                S::leaf("identifier", held).at("right"),
            ],
        );
        statements.push(statement(if union {
            unsafe_block(assignment)
        } else {
            assignment
        }));
        Ok(statement(block(statements)))
    }
}
