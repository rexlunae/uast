use crate::node_support::error;
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Literal, Place, Projection, Statement, ValueType,
};

impl crate::lowerer::Lowerer<'_> {
    /// A Go zero value of `go_ty`, whose `ValueType` is `value_type`.
    pub(crate) fn zero_expression(
        &mut self,
        go_ty: GoType,
        value_type: ValueType,
    ) -> Result<Expression, Error> {
        if let GoType::Named(name) = &go_ty
            && let Some(alias) = self.types.alias(name).cloned()
        {
            let alias_value = self.types.value_type(&alias).map_err(Error::new)?;
            return self.zero_expression(alias, alias_value);
        }
        let kind = match &go_ty {
            GoType::String | GoType::Error => K::Literal(Literal::String(String::new())),
            GoType::Slice(_) => K::Sequence {
                value_type,
                elements: Vec::new(),
            },
            GoType::Map(_, _) => K::TypedMap {
                value_type,
                entries: Vec::new(),
            },
            GoType::Chan(_) => {
                return Err(Error::new("a nil channel has no representation"));
            }
            GoType::Void => K::Literal(Literal::Unit),
            GoType::Unknown => return Err(Error::new("unknown type has no zero value")),
            _ => K::Zero(value_type),
        };
        Ok(Expression::new(kind, Span::EMPTY))
    }

    /// A Go `nil` value in `target` context.
    pub(crate) fn nil_expression(
        &mut self,
        target: &GoType,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        if let GoType::Named(name) = target
            && let Some(alias) = self.types.alias(name).cloned()
        {
            let mut lowered = self.nil_expression(&alias, node)?;
            lowered.ty = target.clone();
            return Ok(lowered);
        }
        let value_type = self.value_type(target, node)?;
        let value = match target {
            GoType::String | GoType::Error => {
                Expression::new(K::Literal(Literal::String(String::new())), Span::EMPTY)
            }
            GoType::Pointer(_) => Expression::new(K::Zero(value_type), Span::EMPTY),
            GoType::Slice(_) | GoType::Map(_, _) => {
                self.zero_expression(target.clone(), value_type)?
            }
            GoType::Chan(_) => return Err(error(node, "a nil channel is not supported")),
            GoType::Func { .. } => {
                return Err(error(node, "a nil function value is not supported"));
            }
            GoType::Named(name) => {
                if self.types.interface_id(name).is_some() {
                    return Err(error(node, "a nil interface value is not supported"));
                }
                self.zero_expression(target.clone(), value_type)?
            }
            _ => return Err(error(node, "nil is not valid for this type")),
        };
        Ok(LoweredExpression::new(value, target.clone()))
    }

    /// Converts `lowered` to the Go type `target`, inserting a conversion
    /// or a borrow where Go has one.
    pub(crate) fn coerce(
        &mut self,
        lowered: LoweredExpression,
        target: &GoType,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        if lowered.ty == *target {
            return Ok(lowered);
        }
        if lowered.ty == GoType::Nil {
            return self.nil_expression(target, node);
        }
        if let GoType::Named(name) = target
            && let Some(alias) = self.types.alias(name).cloned()
        {
            let converted = self.coerce(lowered, &alias, node)?;
            return Ok(LoweredExpression::with_prelude(
                converted.prelude,
                converted.value,
                target.clone(),
            ));
        }
        let from_ty = lowered.ty.clone();
        let from_value = self
            .types
            .value_type(&from_ty)
            .map_err(|e| error(node, e))?;
        let to_value = self.value_type(target, node)?;
        if from_value == to_value {
            return Ok(LoweredExpression::with_prelude(
                lowered.prelude,
                lowered.value,
                target.clone(),
            ));
        }
        if let GoType::Named(interface_name) = target
            && let Some(interface_receiver) = self.types.interface_receiver(interface_name)
            && matches!(from_ty, GoType::Named(_))
        {
            let (prelude, place) = self.place_for_lowered(lowered, node)?;
            let borrow = Expression::new(
                K::Borrow {
                    place,
                    value_type: interface_receiver,
                },
                Self::span(node),
            );
            return Ok(LoweredExpression::with_prelude(
                prelude,
                borrow,
                target.clone(),
            ));
        }
        let numeric = matches!(
            from_ty,
            GoType::Bool
                | GoType::Int8
                | GoType::Int16
                | GoType::Int32
                | GoType::Int64
                | GoType::Uint8
                | GoType::Uint16
                | GoType::Uint32
                | GoType::Uint64
                | GoType::Uintptr
                | GoType::Float32
                | GoType::Float64
        ) && matches!(
            target,
            GoType::Bool
                | GoType::Int8
                | GoType::Int16
                | GoType::Int32
                | GoType::Int64
                | GoType::Uint8
                | GoType::Uint16
                | GoType::Uint32
                | GoType::Uint64
                | GoType::Uintptr
                | GoType::Float32
                | GoType::Float64
        );
        if numeric {
            let converted = Expression::new(
                K::Convert {
                    to: to_value,
                    value: Box::new(lowered.value),
                },
                Self::span(node),
            );
            return Ok(LoweredExpression::with_prelude(
                lowered.prelude,
                converted,
                target.clone(),
            ));
        }
        Err(error(
            node,
            format!("cannot use a {from_ty:?} value as {target:?}"),
        ))
    }
}

impl crate::lowerer::Lowerer<'_> {
    /// The place of a lowered lvalue, binding anything else to a temporary.
    pub(crate) fn place_for_lowered(
        &mut self,
        lowered: LoweredExpression,
        node: Node<'_>,
    ) -> Result<(Vec<Statement>, Place), Error> {
        if let Some(place) = expression_place(&lowered.value) {
            return Ok((lowered.prelude, place));
        }
        let name = self.fresh_name("tmp");
        let value_type = self.value_type(&lowered.ty, node)?;
        let mut prelude = lowered.prelude;
        prelude.push(Statement::Let {
            name: name.clone(),
            value_type: Some(value_type),
            value: lowered.value,
            span: Self::span(node),
        });
        Ok((
            prelude,
            Place {
                root: name,
                path: Vec::new(),
            },
        ))
    }

    /// A `len(x)` expression for a lowered Go container.
    pub(crate) fn length_expression(
        &mut self,
        value: Expression,
        ty: &GoType,
        node: Node<'_>,
    ) -> Result<Expression, Error> {
        let i64_type = self.types.value_type(&GoType::Int64).map_err(Error::new)?;
        if let GoType::Named(name) = ty
            && let Some(alias) = self.types.alias(name).cloned()
        {
            return self.length_expression(value, &alias, node);
        }
        match ty {
            GoType::Slice(_) => Ok(Expression::new(
                K::Length {
                    value: Box::new(value),
                    value_type: i64_type,
                },
                Self::span(node),
            )),
            GoType::String | GoType::Map(_, _) | GoType::Array(_, _) | GoType::Chan(_) => {
                Ok(Expression::new(
                    K::ContainerLen {
                        container: Box::new(value),
                        value_type: i64_type,
                    },
                    Self::span(node),
                ))
            }
            _ => Err(error(node, format!("cannot take len of {ty:?}"))),
        }
    }

    /// Wraps a channel reference expression in a `Target` so a channel
    /// operation sees the channel aggregate itself.
    pub(crate) fn channel_aggregate(
        &mut self,
        lowered: LoweredExpression,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let value_type = self.value_type(&lowered.ty, node)?;
        if self.types.channel_element(value_type).is_some()
            || self.types.channel_base_of(value_type).is_some()
        {
            return Ok(lowered);
        }
        Err(error(node, "send or receive needs a channel"))
    }

    /// The channel aggregate and reference value types of a Go channel
    /// type.
    pub(crate) fn channel_value_types(
        &mut self,
        ty: &GoType,
        node: Node<'_>,
    ) -> Result<(ValueType, ValueType), Error> {
        if let GoType::Named(name) = ty
            && let Some(alias) = self.types.alias(name).cloned()
        {
            return self.channel_value_types(&alias, node);
        }
        let GoType::Chan(element) = ty else {
            return Err(error(node, format!("{ty:?} is not a channel")));
        };
        let element = self.value_type(element, node)?;
        Ok(self.types.channel_types(element))
    }

    /// The element Go type of a channel type.
    pub(crate) fn channel_element_go_type(&self, ty: &GoType) -> Option<GoType> {
        match ty {
            GoType::Chan(element) => Some((**element).clone()),
            GoType::Named(name) => self.types.alias(name).and_then(|alias| {
                if let GoType::Chan(element) = alias {
                    Some((**element).clone())
                } else {
                    None
                }
            }),
            _ => None,
        }
    }
}

/// A place read straight from an expression tree, when it is a variable,
/// field, index or target path.
pub(crate) fn expression_place(expression: &Expression) -> Option<Place> {
    match &expression.kind {
        K::Name(name) => Some(Place {
            root: name.clone(),
            path: Vec::new(),
        }),
        K::Field { value, field } => {
            let mut place = expression_place(value)?;
            place.path.push(Projection::Field(field.clone()));
            Some(place)
        }
        K::Index { value, index } => {
            let mut place = expression_place(value)?;
            place.path.push(Projection::Index((**index).clone()));
            Some(place)
        }
        K::Target { reference } => {
            let mut place = expression_place(reference)?;
            place.path.push(Projection::Target);
            Some(place)
        }
        _ => None,
    }
}
