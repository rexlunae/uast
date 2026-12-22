//! Lvalues: variables, globals, members, elements and memory, and reading,
//! writing and taking the address of each.
#[allow(unused_imports)]
use super::*;

impl Lowering<'_, '_> {
    /// Whether `n` is an expression that designates an object.
    pub(crate) fn is_lvalue(&self, n: NodeId) -> bool {
        match self.kind(n) {
            "parenthesized_expression" => self
                .children(n)
                .first()
                .is_some_and(|&inner| self.is_lvalue(inner)),
            // A kept constant's name stands for its value, which is none.
            "identifier" => !self.is_named_constant(n),
            "qualified_identifier"
            | "field_expression"
            | "subscript_expression"
            | "string_literal"
            | "concatenated_string" => true,
            "pointer_expression" => self.operator(n).ok() == Some("*"),
            _ => false,
        }
    }

    /// The object an lvalue expression designates. Parts with effects go to
    /// `out`, as in [`Self::expression`].
    pub(crate) fn lvalue(
        &mut self,
        n: NodeId,
        out: &mut Vec<Statement>,
        hoist: bool,
    ) -> Result<Lvalue> {
        match self.kind(n) {
            "parenthesized_expression" => {
                let inner = self.children(n).first().copied().context("expression")?;
                self.lvalue(inner, out, hoist)
            }
            "identifier" | "qualified_identifier" => self.variable(n),
            "field_expression" => {
                let argument = self.required(n, "argument")?;
                let member = self.text(self.required(n, "field")?).to_string();
                let base = if self.operator(n)? == "->" {
                    let (pointer, ty) = self.expression(argument, out, hoist)?;
                    let CType::Pointer(target) = ty else {
                        return Err(self.error_at(n, "`->` on a value that is not a pointer"));
                    };
                    Lvalue::Memory {
                        address: pointer,
                        ty: *target,
                    }
                } else if self.is_lvalue(argument) {
                    self.lvalue(argument, out, hoist)?
                } else {
                    // A member of a value no variable holds, such as a call's result.
                    if !hoist {
                        return self.unsupported(
                            n,
                            "a member of a computed struct inside an operand that only runs conditionally",
                        );
                    }
                    let (value, ty) = self.expression(argument, out, hoist)?;
                    let temporary = self.temporary();
                    out.push(Statement::Let {
                        name: temporary.clone(),
                        value_type: Some(ty.value_type()),
                        value,
                        span: self.span(argument),
                    });
                    Lvalue::Place {
                        root: temporary,
                        path: vec![],
                        root_ty: ty.clone(),
                        ty,
                        local: Some(Local::Temporary),
                    }
                };
                self.member(n, base, &member)
            }
            "subscript_expression" => {
                let array = self.required(n, "argument")?;
                let index = self.required(n, "index")?;
                let (a, at) = if self.is_lvalue(array) {
                    let place = self.lvalue(array, out, hoist)?;
                    if let CType::Array { element, .. } = place.ty().clone() {
                        let (i, it) = self.expression(index, out, hoist)?;
                        if !it.is_integer() {
                            return Err(
                                self.error_at(index, "an array index that is not an integer")
                            );
                        }
                        let i = self.convert(index, i, &it, &CType::PTRDIFF_T, false)?;
                        return self.element(n, place, i, *element);
                    }
                    self.value_of(array, place)?
                } else {
                    self.expression(array, out, hoist)?
                };
                let (i, it) = self.expression(index, out, hoist)?;
                let (pointer, element, index, index_type) = match (at, it) {
                    (CType::Pointer(e), it) if it.is_integer() => (a, *e, i, it),
                    (at, CType::Pointer(e)) if at.is_integer() => (i, *e, a, at),
                    _ => return Err(self.error_at(n, "subscript needs a pointer and an integer")),
                };
                let address =
                    self.offset(n, pointer, &element, index, &index_type, BinaryOp::Add)?;
                Ok(Lvalue::Memory {
                    address,
                    ty: element,
                })
            }
            "pointer_expression" if self.operator(n)? == "*" => {
                let argument = self.required(n, "argument")?;
                let (pointer, ty) = self.expression(argument, out, hoist)?;
                let CType::Pointer(target) = ty else {
                    return Err(self.error_at(n, "dereferences a value that is not a pointer"));
                };
                Ok(Lvalue::Memory {
                    address: pointer,
                    ty: *target,
                })
            }
            "string_literal" | "concatenated_string" => self.string(n),
            _ => self.unsupported(n, "this kind of assignment target or memory access"),
        }
    }

    /// The object a name designates.
    fn variable(&mut self, n: NodeId) -> Result<Lvalue> {
        let written = self.text(n);
        let local = if self.is_qualified(n) {
            None
        } else {
            self.lookup(written).cloned()
        };
        if let Some(variable) = local {
            let name = written;
            return Ok(match variable.storage {
                Storage::Value(declaration) => Lvalue::Place {
                    root: name.into(),
                    path: vec![],
                    root_ty: variable.ty.clone(),
                    ty: variable.ty,
                    local: Some(Local::Declared(declaration)),
                },
                Storage::Memory(pointer) => Lvalue::Memory {
                    address: Expression::new(K::Name(pointer), self.span(n)),
                    ty: variable.ty,
                },
                Storage::Global(global) => self.global_lvalue(n, &global, variable.ty),
            });
        }
        let name = &self
            .resolve(n, |unit, name| {
                unit.global_types.contains_key(name) || unit.signatures.contains_key(name)
            })?
            .unwrap_or_else(|| written.to_string());
        if let Some(ty) = self.unit.global_types.get(name).cloned() {
            if let CType::Unsized(_) = ty {
                return Err(self.error_at(
                    n,
                    &format!("uses `{name}`, an array whose length no declaration gives"),
                ));
            }
            return Ok(self.global_lvalue(n, name, ty));
        }
        if self.unit.signatures.contains_key(name) {
            return self.unsupported(n, "a function used as a value");
        }
        Err(self.error_at(n, &format!("`{name}` is not declared")))
    }

    fn global_lvalue(&mut self, n: NodeId, name: &str, ty: CType) -> Lvalue {
        self.unit
            .used_globals
            .entry(name.into())
            .or_insert((self.file_index, self.file.tree.node(n).span));
        if self.unit.memory_globals.contains(name) {
            Lvalue::Memory {
                address: Expression::new(
                    K::Address(Place {
                        root: name.into(),
                        path: vec![],
                    }),
                    self.span(n),
                ),
                ty,
            }
        } else {
            Lvalue::Place {
                root: name.into(),
                path: vec![],
                root_ty: ty.clone(),
                ty,
                local: None,
            }
        }
    }

    /// The `member` of a struct or union object.
    pub(crate) fn member(&self, n: NodeId, base: Lvalue, member: &str) -> Result<Lvalue> {
        let CType::Record(id) = *base.ty() else {
            return Err(self.error_at(
                n,
                &format!(
                    "takes member `{member}` of {}, which is not a struct or union",
                    describe(base.ty())
                ),
            ));
        };
        let (offset, ty) = self.member_of(n, id, member)?;
        Ok(match base {
            Lvalue::Place {
                root,
                mut path,
                root_ty,
                local,
                ..
            } => {
                path.push(Projection::Field(member.into()));
                Lvalue::Place {
                    root,
                    path,
                    root_ty,
                    ty,
                    local,
                }
            }
            Lvalue::Memory { address, .. } => Lvalue::Memory {
                address: self.add_bytes(n, address, offset),
                ty,
            },
        })
    }

    /// The element at `index` (a `ptrdiff_t`) of an array object.
    fn element(
        &self,
        n: NodeId,
        base: Lvalue,
        index: Expression,
        element: CType,
    ) -> Result<Lvalue> {
        Ok(match base {
            Lvalue::Place {
                root,
                mut path,
                root_ty,
                local,
                ..
            } => {
                path.push(Projection::Index(index));
                Lvalue::Place {
                    root,
                    path,
                    root_ty,
                    ty: element,
                    local,
                }
            }
            Lvalue::Memory { address, .. } => Lvalue::Memory {
                address: self.offset(
                    n,
                    address,
                    &element,
                    index,
                    &CType::PTRDIFF_T,
                    BinaryOp::Add,
                )?,
                ty: element,
            },
        })
    }

    /// `address` moved `bytes` forward.
    fn add_bytes(&self, n: NodeId, address: Expression, bytes: u64) -> Expression {
        if bytes == 0 {
            return address;
        }
        let span = self.span(n);
        binary(
            BinaryOp::Add,
            address,
            fixed_literal(i128::from(bytes), 64, true, span),
            span,
        )
    }

    /// An lvalue used as a value: an array becomes the address of its first
    /// element, and anything else is read.
    pub(crate) fn value_of(&mut self, n: NodeId, place: Lvalue) -> Result<(Expression, CType)> {
        if let CType::Array { element, .. } = place.ty().clone() {
            let address = self.address_of(n, place)?;
            return Ok((address, CType::Pointer(element)));
        }
        let ty = place.ty().clone();
        Ok((self.read(n, &place)?, ty))
    }

    /// The value an object holds.
    pub(crate) fn read(&self, n: NodeId, place: &Lvalue) -> Result<Expression> {
        let span = self.span(n);
        match place {
            Lvalue::Place { root, path, .. } => {
                let mut value = Expression::new(K::Name(root.clone()), span);
                for step in path {
                    value = Expression::new(
                        match step {
                            Projection::Field(field) => K::Field {
                                value: Box::new(value),
                                field: field.clone(),
                            },
                            Projection::Index(index) => K::Index {
                                value: Box::new(value),
                                index: Box::new(index.clone()),
                            },
                            Projection::Target => K::Target {
                                reference: Box::new(value),
                            },
                            Projection::TupleIndex(idx) => K::Index {
                                value: Box::new(value),
                                index: Box::new(Expression::new(
                                    K::Literal(Literal::Integer(idx.to_string())),
                                    span,
                                )),
                            },
                        },
                        span,
                    );
                }
                Ok(value)
            }
            Lvalue::Memory { address, ty } => self
                .load(address.clone(), ty, span)
                .map_err(|e| self.error_at(n, &e.to_string())),
        }
    }

    /// Writes `value`, already of the object's type.
    fn write(
        &self,
        n: NodeId,
        place: Lvalue,
        value: Expression,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let span = self.span(n);
        match place {
            Lvalue::Place {
                root, path, local, ..
            } => {
                if path.is_empty() && local.is_some() {
                    out.push(Statement::Assign {
                        name: root,
                        value,
                        span,
                    });
                } else {
                    out.push(Statement::Set {
                        place: Place { root, path },
                        value,
                        span,
                    });
                }
                Ok(())
            }
            Lvalue::Memory { address, ty } => self.store(n, address, &ty, value, out),
        }
    }

    /// The address of an object. A variable held as a value is marked to be
    /// held in memory instead, and its function (or, for a global, the
    /// program) is lowered again.
    pub(crate) fn address_of(&mut self, n: NodeId, place: Lvalue) -> Result<Expression> {
        let (root, path, root_ty, local) = match place {
            Lvalue::Memory { address, .. } => return Ok(address),
            Lvalue::Place {
                root,
                path,
                root_ty,
                local,
                ..
            } => (root, path, root_ty, local),
        };
        match local {
            Some(Local::Declared(declaration)) => {
                self.memory_locals.insert(declaration);
            }
            Some(Local::Temporary) => {
                return self.unsupported(n, "taking the address of a value no variable holds");
            }
            None => {
                self.unit.memory_globals.insert(root.clone());
            }
        }
        // The address of the whole variable moved to the part: arithmetic, not
        // an indexed borrow, so an index one past the end is still an address.
        let span = self.span(n);
        let mut address = Expression::new(K::Address(Place { root, path: vec![] }), span);
        let mut ty = root_ty;
        for step in path {
            match step {
                Projection::Field(member) => {
                    let CType::Record(id) = ty else {
                        bail!("member of a value that is not a record");
                    };
                    let (offset, member_ty) = self.member_of(n, id, &member)?;
                    address = self.add_bytes(n, address, offset);
                    ty = member_ty;
                }
                Projection::Index(index) => {
                    let CType::Array { element, .. } = ty else {
                        bail!("element of a value that is not an array");
                    };
                    address = self.offset(
                        n,
                        address,
                        &element,
                        index,
                        &CType::PTRDIFF_T,
                        BinaryOp::Add,
                    )?;
                    ty = *element;
                }
                Projection::Target => bail!("the address of what a reference reaches"),
                Projection::TupleIndex(_) => bail!("tuple index in C lvalue"),
            }
        }
        Ok(address)
    }

    /// The object with any address or index that is not a name or literal
    /// computed once into a binding, so it can be read and written.
    pub(crate) fn stabilize(&mut self, place: Lvalue, out: &mut Vec<Statement>) -> Lvalue {
        let simple = |e: &Expression| matches!(e.kind, K::Name(_) | K::Literal(_) | K::Address(_));
        match place {
            Lvalue::Memory { address, ty } if !simple(&address) => {
                let span = address.span;
                let temporary = self.temporary().replacen("__t", "__a", 1);
                out.push(Statement::Let {
                    name: temporary.clone(),
                    value_type: Some(ValueType::Pointer),
                    value: address,
                    span,
                });
                Lvalue::Memory {
                    address: Expression::new(K::Name(temporary), span),
                    ty,
                }
            }
            Lvalue::Place {
                root,
                path,
                root_ty,
                ty,
                local,
            } => {
                let path = path
                    .into_iter()
                    .map(|step| match step {
                        Projection::Index(index) if !simple(&index) => {
                            let span = index.span;
                            let temporary = self.temporary();
                            out.push(Statement::Let {
                                name: temporary.clone(),
                                value_type: Some(CType::PTRDIFF_T.value_type()),
                                value: index,
                                span,
                            });
                            Projection::Index(Expression::new(K::Name(temporary), span))
                        }
                        step => step,
                    })
                    .collect();
                Lvalue::Place {
                    root,
                    path,
                    root_ty,
                    ty,
                    local,
                }
            }
            place => place,
        }
    }

    /// `place op= value` (or `place = value` when `op` is `None`).
    pub(crate) fn assign_to(
        &mut self,
        n: NodeId,
        place: Lvalue,
        op: Option<BinaryOp>,
        value: Expression,
        value_type: CType,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        if let CType::Array { .. } | CType::Unsized(_) = place.ty() {
            return Err(self.error_at(n, "assigns to an array"));
        }
        let place = if op.is_some() {
            self.stabilize(place, out)
        } else {
            place
        };
        let ty = place.ty().clone();
        let value = match op {
            None => self.convert(n, value, &value_type, &ty, false)?,
            Some(op) => {
                let current = self.read(n, &place)?;
                let (result, result_type) =
                    self.arithmetic(n, op, current, ty.clone(), value, value_type)?;
                self.convert(n, result, &result_type, &ty, true)?
            }
        };
        self.write(n, place, value, out)
    }

    /// How a local or parameter declared at `declaration` and already bound
    /// by `name` is held: in memory, through a new pointer binding, when its
    /// address is taken.
    pub(crate) fn storage_for(
        &mut self,
        declaration: NodeId,
        name: &str,
        out: &mut Vec<Statement>,
    ) -> Storage {
        if !self.memory_locals.contains(&declaration) {
            return Storage::Value(declaration);
        }
        self.pointers += 1;
        let pointer = format!("__p{}", self.pointers);
        let span = self.span(declaration);
        out.push(Statement::Let {
            name: pointer.clone(),
            value_type: Some(ValueType::Pointer),
            value: Expression::new(
                K::Address(Place {
                    root: name.into(),
                    path: vec![],
                }),
                span,
            ),
            span,
        });
        Storage::Memory(pointer)
    }

    /// The global array holding a string literal's bytes and its final zero.
    fn string(&mut self, n: NodeId) -> Result<Lvalue> {
        let mut bytes = self.string_bytes(n)?;
        bytes.push(0);
        let ty = self.array_type(n, CType::CHAR, bytes.len() as u64)?;
        let name = match self.unit.strings.get(&bytes) {
            Some(name) => name.clone(),
            None => {
                let name = format!("__s{}", self.unit.strings.len() + 1);
                let span = self.span(n);
                let elements = bytes
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| **b != 0)
                    .map(|(i, b)| {
                        (
                            i as u64,
                            fixed_literal(wrap(i128::from(*b), 8, true), 8, true, span),
                        )
                    })
                    .collect();
                self.unit.set_global(Global {
                    name: name.clone(),
                    value_type: ty.value_type(),
                    value: Expression::new(
                        K::Array {
                            value_type: ty.value_type(),
                            elements,
                        },
                        span,
                    ),
                    span,
                    constant: false,
                });
                self.unit.memory_globals.insert(name.clone());
                self.unit.strings.insert(bytes, name.clone());
                name
            }
        };
        Ok(Lvalue::Memory {
            address: Expression::new(
                K::Address(Place {
                    root: name,
                    path: vec![],
                }),
                self.span(n),
            ),
            ty,
        })
    }

    /// The bytes of a string literal or adjacent literals, without the final zero.
    pub(crate) fn string_bytes(&self, n: NodeId) -> Result<Vec<u8>> {
        match self.kind(n) {
            "parenthesized_expression" => {
                let inner = self.children(n).first().copied().context("expression")?;
                self.string_bytes(inner)
            }
            "concatenated_string" => {
                let mut bytes = vec![];
                for part in self.children(n) {
                    bytes.extend(self.string_bytes(part)?);
                }
                Ok(bytes)
            }
            "string_literal" => {
                let text = self.text(n);
                let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else {
                    return self.unsupported(n, "a wide or Unicode string literal");
                };
                let mut bytes = vec![];
                let mut rest = inner.as_bytes();
                while let Some((&first, tail)) = rest.split_first() {
                    if first != b'\\' {
                        bytes.push(first);
                        rest = tail;
                        continue;
                    }
                    let (byte, tail) = escape(tail).ok_or_else(|| {
                        self.error_at(n, "an escape this translation does not know")
                    })?;
                    bytes.push(byte);
                    rest = tail;
                }
                Ok(bytes)
            }
            _ => self.unsupported(n, "this string"),
        }
    }

    /// The type `sizeof` measures, without evaluating its operand.
    pub(crate) fn sizeof_type(&mut self, n: NodeId) -> Result<CType> {
        if let Some(t) = self.field(n, "type") {
            // `sizeof (x)` parses as a type when `x` could name one.
            let text = self.text(t).trim();
            // `sizeof (N)`, `N` a kept constant: the size of its value.
            // Before the typedefs, which another unit's may name alike.
            if let Some(base) = self.field(t, "type")
                && self.text(base) == text
                && self.is_named_constant(base)
            {
                return Ok(self.named_constant(base)?.1);
            }
            if !self.unit.typedefs.contains_key(text)
                && (self.lookup(text).is_some() || self.unit.global_types.contains_key(text))
            {
                let base = self.required(t, "type")?;
                let place = self.variable(base)?;
                return Ok(place.ty().clone());
            }
            return self.type_descriptor(t);
        }
        let value = self.required(n, "value")?;
        if self.is_lvalue(value) {
            Ok(self.lvalue(value, &mut vec![], false)?.ty().clone())
        } else {
            Ok(self.expression(value, &mut vec![], false)?.1)
        }
    }

    pub(crate) fn casts_to_void(&mut self, n: NodeId) -> bool {
        match self.field(n, "type") {
            Some(t) => self.type_descriptor(t).ok() == Some(CType::Void),
            None => false,
        }
    }

    /// Bytes a value of a complete type takes.
    pub(crate) fn size_of(&self, n: NodeId, ty: &CType) -> Result<u64> {
        match self.unit.layout(ty) {
            Some(layout) => Ok(layout.size),
            None if *ty == CType::Void => {
                Err(self.error_at(n, "pointer arithmetic or sizeof on void"))
            }
            None => Err(self.error_at(
                n,
                &format!("the size of {}, a type not yet complete", describe(ty)),
            )),
        }
    }
}

/// The byte an escape (after its backslash) stands for, and the rest.
fn escape(text: &[u8]) -> Option<(u8, &[u8])> {
    let (&first, tail) = text.split_first()?;
    let simple = match first {
        b'n' => Some(10),
        b't' => Some(9),
        b'r' => Some(13),
        b'\\' => Some(92),
        b'\'' => Some(39),
        b'"' => Some(34),
        b'?' => Some(63),
        b'a' => Some(7),
        b'b' => Some(8),
        b'f' => Some(12),
        b'v' => Some(11),
        _ => None,
    };
    if let Some(byte) = simple {
        return Some((byte, tail));
    }
    if first == b'x' {
        let digits = tail.iter().take_while(|c| c.is_ascii_hexdigit()).count();
        let value = u32::from_str_radix(std::str::from_utf8(&tail[..digits]).ok()?, 16).ok()?;
        return Some((u8::try_from(value).ok()?, &tail[digits..]));
    }
    if first.is_ascii_digit() && first < b'8' {
        let digits = text
            .iter()
            .take(3)
            .take_while(|c| (b'0'..b'8').contains(c))
            .count();
        let value = u32::from_str_radix(std::str::from_utf8(&text[..digits]).ok()?, 8).ok()?;
        return Some((u8::try_from(value).ok()?, &text[digits..]));
    }
    None
}
