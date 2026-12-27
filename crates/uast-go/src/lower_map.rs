use crate::lowerer::Lowerer;
use crate::node_support::error;
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_semantic::{Expression, ExpressionKind as K, Statement};

impl Lowerer<'_> {
    /// Resolves a Go type through package aliases.
    pub(crate) fn resolve_alias(&self, ty: &GoType) -> GoType {
        let mut current = ty.clone();
        for _ in 0..64 {
            if let GoType::Named(name) = &current
                && let Some(alias) = self.types.alias(name)
            {
                current = alias.clone();
                continue;
            }
            break;
        }
        current
    }

    /// Lowers `m[k] = v` when the target is a map index.
    pub(crate) fn try_map_target(
        &mut self,
        target: Node<'_>,
        value: LoweredExpression,
        node: Node<'_>,
    ) -> Result<Option<Vec<Statement>>, Error> {
        if target.kind() != "index_expression" {
            return Ok(None);
        }
        let Some(operand) = target.child_by_field_name("operand") else {
            return Ok(None);
        };
        let Some(index_node) = target.child_by_field_name("index") else {
            return Ok(None);
        };
        let map = self.lower_expr(operand)?;
        let GoType::Map(key_go, val_go) = self.resolve_alias(&map.ty) else {
            return Ok(None);
        };
        let index = self.lower_expr(index_node)?;
        let index = self.coerce(index, &key_go, index_node)?;
        let value = self.coerce(value, &val_go, node)?;
        let mut out = map.prelude;
        out.extend(index.prelude);
        out.extend(value.prelude);
        out.push(Statement::MapInsert {
            map: map.value,
            key: index.value,
            value: value.value,
        });
        Ok(Some(out))
    }

    /// Lowers `v, ok := m[k]` when the right side is a map index.
    pub(crate) fn try_map_comma_ok(
        &mut self,
        node: Node<'_>,
        left: &[Node<'_>],
        right: Node<'_>,
        declaring: bool,
    ) -> Result<Option<Vec<Statement>>, Error> {
        let Some(operand) = right.child_by_field_name("operand") else {
            return Ok(None);
        };
        let Some(index_node) = right.child_by_field_name("index") else {
            return Ok(None);
        };
        let map = self.lower_expr(operand)?;
        let GoType::Map(key_go, val_go) = self.resolve_alias(&map.ty) else {
            return Ok(None);
        };
        let index = self.lower_expr(index_node)?;
        let index = self.coerce(index, &key_go, index_node)?;
        let val_vt = self.value_type(&val_go, right)?;
        let option_vt = self.types.optional_value_type(val_vt);
        let mut out = map.prelude;
        out.extend(index.prelude);
        let opt_name = self.fresh_name("map_get");
        let map_get = Expression::new(
            K::MapGet {
                map: Box::new(map.value),
                key: Box::new(index.value),
                result_type: option_vt,
            },
            Self::span(right),
        );
        out.push(Statement::Let {
            name: opt_name.clone(),
            value_type: Some(option_vt),
            value: map_get,
            span: Self::span(right),
        });
        let opt_expression = Expression::new(K::Name(opt_name.clone()), Self::span(right));
        if let Some(name) = crate::lower_stmt::target_name(left[0], self.source)
            && name != "_"
        {
            let helper = self.optional_get_helper(&val_go, right)?;
            let value = Expression::new(
                K::Call {
                    function: helper,
                    arguments: vec![opt_expression.clone()],
                },
                Self::span(left[0]),
            );
            out.extend(self.assign_to_target(
                left[0],
                LoweredExpression::new(value, (*val_go).clone()),
                declaring,
                node,
            )?);
        }
        if let Some(name) = crate::lower_stmt::target_name(left[1], self.source)
            && name != "_"
        {
            let helper = self.optional_is_some_helper(&val_go, right)?;
            let value = Expression::new(
                K::Call {
                    function: helper,
                    arguments: vec![opt_expression],
                },
                Self::span(left[1]),
            );
            out.extend(self.assign_to_target(
                left[1],
                LoweredExpression::new(value, GoType::Bool),
                declaring,
                node,
            )?);
        }
        Ok(Some(out))
    }

    /// Lowers `v, ok := <-ch`.
    pub(crate) fn try_receive_comma_ok(
        &mut self,
        node: Node<'_>,
        left: &[Node<'_>],
        right: Node<'_>,
        declaring: bool,
    ) -> Result<Option<Vec<Statement>>, Error> {
        let Some(operand) = right.child_by_field_name("operand") else {
            return Ok(None);
        };
        let channel = self.lower_expr(operand)?;
        let Some(element_go) = self.channel_element_go_type(&channel.ty) else {
            return Ok(None);
        };
        let channel = self.channel_aggregate(channel, right)?;
        let element_vt = self.value_type(&element_go, right)?;
        let option_vt = self.types.optional_value_type(element_vt);
        let mut out = channel.prelude;
        let opt_name = self.fresh_name("recv");
        let receive = Expression::new(
            K::Receive {
                channel: Box::new(channel.value),
                result_type: option_vt,
            },
            Self::span(right),
        );
        out.push(Statement::Let {
            name: opt_name.clone(),
            value_type: Some(option_vt),
            value: receive,
            span: Self::span(right),
        });
        let opt_expression = Expression::new(K::Name(opt_name.clone()), Self::span(right));
        if let Some(name) = crate::lower_stmt::target_name(left[0], self.source)
            && name != "_"
        {
            let helper = self.optional_get_helper(&element_go, right)?;
            let value = Expression::new(
                K::Call {
                    function: helper,
                    arguments: vec![opt_expression.clone()],
                },
                Self::span(left[0]),
            );
            out.extend(self.assign_to_target(
                left[0],
                LoweredExpression::new(value, element_go.clone()),
                declaring,
                node,
            )?);
        }
        if let Some(name) = crate::lower_stmt::target_name(left[1], self.source)
            && name != "_"
        {
            let helper = self.optional_is_some_helper(&element_go, right)?;
            let value = Expression::new(
                K::Call {
                    function: helper,
                    arguments: vec![opt_expression],
                },
                Self::span(left[1]),
            );
            out.extend(self.assign_to_target(
                left[1],
                LoweredExpression::new(value, GoType::Bool),
                declaring,
                node,
            )?);
        }
        Ok(Some(out))
    }

    /// Lowers a channel send statement.
    pub(crate) fn lower_send(
        &mut self,
        channel_node: Node<'_>,
        value_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<Vec<Statement>, Error> {
        let channel = self.lower_expr(channel_node)?;
        let element_go = self
            .channel_element_go_type(&channel.ty)
            .ok_or_else(|| error(channel_node, "send needs a channel"))?;
        let channel = self.channel_aggregate(channel, node)?;
        let value = self.lower_expr(value_node)?;
        let value = self.coerce(value, &element_go, value_node)?;
        let mut out = channel.prelude;
        out.extend(value.prelude);
        out.push(Statement::Evaluate {
            value: Expression::new(
                K::Send {
                    channel: Box::new(channel.value),
                    value: Box::new(value.value),
                },
                Self::span(node),
            ),
        });
        Ok(out)
    }
}
