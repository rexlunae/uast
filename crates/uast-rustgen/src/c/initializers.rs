//! Initializers: braced lists with designators, and strings for char arrays.
#[allow(unused_imports)]
use super::*;

impl Lowering<'_, '_> {
    pub(crate) fn is_string(&self, n: NodeId) -> bool {
        match self.kind(n) {
            "string_literal" | "concatenated_string" => true,
            "parenthesized_expression" => self
                .children(n)
                .first()
                .is_some_and(|&inner| self.is_string(inner)),
            _ => false,
        }
    }

    /// The value an initializer gives an object of type `ty`.
    pub(crate) fn initializer(
        &mut self,
        n: NodeId,
        ty: &CType,
        out: &mut Vec<Statement>,
        hoist: bool,
    ) -> Result<Expression> {
        let span = self.span(n);
        let list = self.kind(n) == "initializer_list";
        match ty {
            CType::Array {
                element, length, ..
            } => {
                if self.is_string(n) && matches!(**element, CType::Int { bits: 8, .. }) {
                    let bytes = self.string_bytes(n)?;
                    if bytes.len() as u64 > *length {
                        return Err(
                            self.error_at(n, "a string longer than the array it initializes")
                        );
                    }
                    let CType::Int { signed, .. } = **element else {
                        unreachable!()
                    };
                    let elements = bytes
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| **b != 0)
                        .map(|(i, b)| {
                            (
                                i as u64,
                                fixed_literal(wrap(i128::from(*b), 8, signed), 8, signed, span),
                            )
                        })
                        .collect();
                    return Ok(Expression::new(
                        K::Array {
                            value_type: ty.value_type(),
                            elements,
                        },
                        span,
                    ));
                }
                if !list {
                    return self
                        .unsupported(n, "an array initialized without braces (brace elision)");
                }
                let mut elements: BTreeMap<u64, Expression> = BTreeMap::new();
                let mut cursor = 0u64;
                for item in self.children(n) {
                    let (index, value) = match self.designator(item)? {
                        Some((Designator::Index(index), value)) => (index, value),
                        Some((Designator::Member(_), _)) => {
                            return Err(
                                self.error_at(item, "a member designator in an array initializer")
                            );
                        }
                        None => (cursor, item),
                    };
                    if index >= *length {
                        return Err(
                            self.error_at(item, "more initializers than the array has elements")
                        );
                    }
                    let value = self.initializer(value, element, out, hoist)?;
                    elements.insert(index, value);
                    cursor = index + 1;
                }
                Ok(Expression::new(
                    K::Array {
                        value_type: ty.value_type(),
                        elements: elements.into_iter().collect(),
                    },
                    span,
                ))
            }
            CType::Record(id) if list => {
                let id = *id;
                let members = self.unit.records[&id].members.clone().ok_or_else(|| {
                    self.error_at(n, "initializes a struct or union not yet defined")
                })?;
                let union = self.unit.records[&id].union;
                let mut fields: BTreeMap<usize, Expression> = BTreeMap::new();
                let mut cursor = 0usize;
                for item in self.children(n) {
                    let (index, value) = match self.designator(item)? {
                        Some((Designator::Member(name), value)) => {
                            let index =
                                members
                                    .iter()
                                    .position(|(m, _)| *m == name)
                                    .ok_or_else(|| {
                                        self.error_at(item, &format!("there is no member `{name}`"))
                                    })?;
                            (index, value)
                        }
                        Some((Designator::Index(_), _)) => {
                            return Err(
                                self.error_at(item, "an index designator in a struct initializer")
                            );
                        }
                        None => (cursor, item),
                    };
                    if index >= members.len() || (union && !fields.is_empty()) {
                        return Err(self.error_at(
                            item,
                            "more initializers than the struct or union has members",
                        ));
                    }
                    let value = self.initializer(value, &members[index].1, out, hoist)?;
                    fields.insert(index, value);
                    cursor = index + 1;
                }
                Ok(Expression::new(
                    K::Record {
                        value_type: ty.value_type(),
                        fields: fields
                            .into_iter()
                            .map(|(index, value)| (members[index].0.clone(), value))
                            .collect(),
                    },
                    span,
                ))
            }
            _ if list => {
                let items = self.children(n);
                match items.as_slice() {
                    [] => zero(ty, span),
                    [item] if self.designator(*item)?.is_none() => {
                        self.initializer(*item, ty, out, hoist)
                    }
                    _ => Err(self.error_at(
                        n,
                        "a braced initializer with more than one value for a scalar",
                    )),
                }
            }
            _ => {
                let (value, from) = self.expression(n, out, hoist)?;
                if ty.is_aggregate() && from != *ty {
                    return self.unsupported(
                        n,
                        "a struct initialized from a value of another type (brace elision)",
                    );
                }
                self.convert(n, value, &from, ty, false)
            }
        }
    }

    /// The designator of an initializer item and the value it designates, or
    /// `None` for a positional item.
    fn designator(&mut self, item: NodeId) -> Result<Option<(Designator, NodeId)>> {
        if self.kind(item) != "initializer_pair" {
            return Ok(None);
        }
        let designators: Vec<_> = self
            .children(item)
            .into_iter()
            .filter(|&c| self.syntax_field(c) == Some("designator"))
            .collect();
        let value = self.required(item, "value")?;
        let [designator] = designators.as_slice() else {
            return self.unsupported(item, "a nested designator");
        };
        let designator = *designator;
        match self.kind(designator) {
            "field_designator" => {
                let name = self
                    .children(designator)
                    .first()
                    .map(|&c| self.text(c).to_string())
                    .context("designator")?;
                Ok(Some((Designator::Member(name), value)))
            }
            "subscript_designator" => {
                let index = self
                    .children(designator)
                    .first()
                    .copied()
                    .context("designator")?;
                let (e, _) = self.expression(index, &mut vec![], false)?;
                let index = self
                    .fold_named(&e)
                    .and_then(|i| u64::try_from(i).ok())
                    .ok_or_else(|| {
                        self.error_at(index, "an array designator that is not a constant")
                    })?;
                Ok(Some((Designator::Index(index), value)))
            }
            _ => self.unsupported(designator, "this designator"),
        }
    }

    /// Elements an initializer list gives an array whose length is left out.
    pub(crate) fn list_length(&mut self, list: NodeId) -> Result<u64> {
        let mut cursor = 0u64;
        let mut length = 0u64;
        for item in self.children(list) {
            let index = match self.designator(item)? {
                Some((Designator::Index(index), _)) => index,
                Some((Designator::Member(_), _)) => {
                    return Err(self.error_at(item, "a member designator in an array initializer"));
                }
                None => cursor,
            };
            cursor = index + 1;
            length = length.max(cursor);
        }
        if length == 0 {
            return self.unsupported(list, "an array of length zero");
        }
        Ok(length)
    }
}
