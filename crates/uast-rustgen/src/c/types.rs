//! Structs, unions and arrays: their semantic types and layouts.
use super::*;
#[allow(unused_imports)]
use uast_core::AttributeKey;
use uast_semantic::Field;

impl Lowering<'_, '_> {
    /// A `struct` or `union` specifier, defining the type when it has a body.
    pub(crate) fn record_specifier(&mut self, n: NodeId) -> Result<CType> {
        let union = self.kind(n) == "union_specifier";
        let keyword = if union { "union" } else { "struct" };
        for child in self.children(n) {
            if matches!(
                self.kind(child),
                "attribute_specifier" | "ms_declspec_modifier"
            ) {
                return self.unsupported(child, "an attribute");
            }
        }
        let tag_node = self.field(n, "name");
        let body = self.field(n, "body");
        // A definition declares its tag in the current namespace; a use
        // names a tag declared there or in an enclosing one.
        let tag = match tag_node {
            None => None,
            Some(t) if body.is_none() && !self.forward => Some(
                match self.resolve(t, |unit, name| unit.tags.contains_key(name))? {
                    Some(name) => name,
                    None => self.qualified(self.text(t)),
                },
            ),
            Some(t) if matches!(self.kind(t), "type_identifier" | "identifier") => {
                Some(self.qualified(self.text(t)))
            }
            Some(t) => return self.unsupported(t, "a definition under a qualified name"),
        };
        let id = match &tag {
            Some(tag) => match self.unit.tags.get(tag).copied() {
                Some(id) => {
                    if self.unit.records[&id].union != union {
                        return Err(self.error_at(
                            n,
                            &format!("`{tag}` is used as both a struct and a union tag"),
                        ));
                    }
                    id
                }
                None => {
                    self.reserved(n, tag)?;
                    let id = self.placeholder(n, tag.clone(), union);
                    let order = self.unit.next_declaration_order();
                    self.unit.tags.insert(tag.clone(), id);
                    self.unit.tag_order.insert(tag.clone(), order);
                    id
                }
            },
            None => {
                if body.is_none() {
                    return Err(self.error_at(n, &format!("{keyword} without a tag or members")));
                }
                // The same definition read again (a function lowered again)
                // is the same type.
                let at = (self.file_index, self.file.tree.node(n).span.start);
                match self.unit.anonymous_records.get(&at) {
                    Some(&id) => id,
                    None => {
                        let name = format!("__anon{}", self.unit.anonymous_records.len() + 1);
                        let id = self.placeholder(n, name, union);
                        self.unit.anonymous_records.insert(at, id);
                        id
                    }
                }
            }
        };
        if let Some(body) = body {
            let members = self.members(body)?;
            if members.is_empty() {
                return self.unsupported(n, &format!("a {keyword} without members"));
            }
            match &self.unit.records[&id].members {
                Some(existing) if *existing == members => {}
                Some(_) => {
                    return Err(self.error_at(
                        n,
                        &format!(
                            "{keyword} `{}` is defined twice with different members",
                            tag.unwrap_or_default()
                        ),
                    ));
                }
                None => self.define_record(id, members),
            }
        }
        Ok(CType::Record(id))
    }

    fn placeholder(&mut self, n: NodeId, name: String, union: bool) -> TypeId {
        let span = self.span(n);
        let id = self.unit.add_type(
            TypeDefinition::Record {
                name,
                fields: vec![],
                overlapping: union,
                span,
            },
            None,
        );
        self.unit.records.insert(
            id,
            CRecord {
                union,
                members: None,
            },
        );
        id
    }

    /// Completes a record with its members, which are all complete.
    fn define_record(&mut self, id: TypeId, members: Vec<(String, CType)>) {
        let union = self.unit.records[&id].union;
        let mut size = 0u64;
        let mut align = 1u64;
        for (_, ty) in &members {
            let layout = self.unit.layout(ty).expect("members are complete");
            align = align.max(layout.align);
            size = if union {
                size.max(layout.size)
            } else {
                size.next_multiple_of(layout.align) + layout.size
            };
        }
        let layout = Layout {
            size: size.next_multiple_of(align),
            align,
        };
        if let TypeDefinition::Record { fields, .. } = &mut self.unit.types[id.0 as usize] {
            *fields = members
                .iter()
                .map(|(name, ty)| Field {
                    name: name.clone(),
                    value_type: ty.value_type(),
                })
                .collect();
        }
        self.unit.layouts[id.0 as usize] = Some(layout);
        self.unit.records.get_mut(&id).expect("record").members = Some(members);
    }

    /// The members a `field_declaration_list` declares.
    fn members(&mut self, list: NodeId) -> Result<Vec<(String, CType)>> {
        let mut members: Vec<(String, CType)> = vec![];
        for item in self.children(list) {
            if self.kind(item) != "field_declaration" {
                return self.unsupported(item, "this inside a struct or union");
            }
            for child in self.children(item) {
                if self.kind(child) == "bitfield_clause" {
                    return self.unsupported(child, "a bit-field");
                }
            }
            let base = self.base_type(item)?;
            let declarators: Vec<_> = self
                .children(item)
                .into_iter()
                .filter(|&c| self.syntax_field(c) == Some("declarator"))
                .collect();
            if declarators.is_empty() {
                return self.unsupported(item, "an anonymous struct or union member");
            }
            for d in declarators {
                let (name, ty) = self.declarator(d, base.clone())?;
                let name = name.ok_or_else(|| self.error_at(d, "member without a name"))?;
                if let CType::Unsized(_) = ty {
                    return self.unsupported(d, "a flexible array member");
                }
                if self.unit.layout(&ty).is_none() {
                    return Err(self.error_at(
                        d,
                        &format!(
                            "member `{name}` has {}, a type not yet complete",
                            describe(&ty)
                        ),
                    ));
                }
                if members.iter().any(|(m, _)| *m == name) {
                    return Err(self.error_at(d, &format!("member `{name}` is declared twice")));
                }
                members.push((name, ty));
            }
        }
        Ok(members)
    }

    pub(crate) fn syntax_field(&self, n: NodeId) -> Option<&str> {
        self.file
            .tree
            .node(n)
            .attribute(AttributeKey::SyntaxField)
            .and_then(AttributeValue::as_text)
    }

    /// Names a record that has no tag after the typedef that names it.
    pub(crate) fn name_anonymous(&mut self, ty: &CType, typedef: &str) {
        if let CType::Record(id) = ty
            && let TypeDefinition::Record { name, .. } = &mut self.unit.types[id.0 as usize]
            && name.starts_with("__anon")
        {
            *name = typedef.to_string();
        }
    }

    /// The byte offset and type of a record's member.
    pub(crate) fn member_of(&self, n: NodeId, id: TypeId, member: &str) -> Result<(u64, CType)> {
        let record = &self.unit.records[&id];
        let Some(members) = &record.members else {
            return Err(self.error_at(
                n,
                &format!("takes member `{member}` of a struct or union not yet defined"),
            ));
        };
        let mut offset = 0u64;
        for (name, ty) in members {
            let layout = self.unit.layout(ty).context("member layout")?;
            if !record.union {
                offset = offset.next_multiple_of(layout.align);
            }
            if name == member {
                return Ok((if record.union { 0 } else { offset }, ty.clone()));
            }
            if !record.union {
                offset += layout.size;
            }
        }
        Err(self.error_at(n, &format!("the struct or union has no member `{member}`")))
    }

    /// The array type an array declarator applies to `element`.
    pub(crate) fn array_declarator(&mut self, n: NodeId, element: CType) -> Result<CType> {
        for child in self.children(n) {
            if self.kind(child) == "type_qualifier" {
                return self.unsupported(child, "a qualifier inside array brackets");
            }
        }
        if self.tokens(n).iter().any(|&t| self.text(t) == "static") {
            return self.unsupported(n, "`static` inside array brackets");
        }
        let Some(size) = self.field(n, "size") else {
            return Ok(CType::Unsized(Box::new(element)));
        };
        if self.text(size) == "*" {
            return self.unsupported(n, "a variable-length array");
        }
        let (value, _) = self.expression(size, &mut vec![], false)?;
        let Some(length) = self.fold_named(&value) else {
            return self.unsupported(
                size,
                "an array length that is not a constant (a variable-length array)",
            );
        };
        let length = u64::try_from(length)
            .map_err(|_| self.error_at(size, "an array with a negative length"))?;
        self.array_type(n, element, length)
    }

    /// `length` elements of a complete `element` type.
    pub(crate) fn array_type(&mut self, n: NodeId, element: CType, length: u64) -> Result<CType> {
        if length == 0 {
            return self.unsupported(n, "an array of length zero");
        }
        let Some(layout) = self.unit.layout(&element) else {
            return Err(self.error_at(
                n,
                &format!(
                    "an array of {}, a type not yet complete",
                    describe(&element)
                ),
            ));
        };
        let key = (element.value_type(), length);
        let id = match self.unit.arrays.get(&key) {
            Some(&id) => id,
            None => {
                let size = layout
                    .size
                    .checked_mul(length)
                    .ok_or_else(|| self.error_at(n, "an array larger than memory"))?;
                let id = self.unit.add_type(
                    TypeDefinition::Array {
                        element: key.0,
                        length,
                    },
                    Some(Layout {
                        size,
                        align: layout.align,
                    }),
                );
                self.unit.arrays.insert(key, id);
                id
            }
        };
        Ok(CType::Array {
            element: Box::new(element),
            length,
            id,
        })
    }

    /// A declared type with an array's missing length taken from its initializer.
    pub(crate) fn complete(
        &mut self,
        n: NodeId,
        ty: CType,
        value: Option<NodeId>,
    ) -> Result<CType> {
        let CType::Unsized(element) = ty else {
            return Ok(ty);
        };
        let Some(value) = value else {
            return Err(self.error_at(n, "an array without a length or an initializer"));
        };
        let length = if self.is_string(value) {
            self.string_bytes(value)?.len() as u64 + 1
        } else if self.kind(value) == "initializer_list" {
            self.list_length(value)?
        } else {
            return Err(self.error_at(
                value,
                "an array must be initialized with braces or a string",
            ));
        };
        self.array_type(n, *element, length)
    }
}
