use crate::{Error, GoType};
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, Literal, MatchArm, Parameter, Pattern, Statement,
};

impl crate::lowerer::Lowerer<'_> {
    /// A helper returning the value inside an optional, or the type's zero.
    pub(crate) fn optional_get_helper(
        &mut self,
        inner: &GoType,
        node: Node<'_>,
    ) -> Result<String, Error> {
        let inner_vt = self.value_type(inner, node)?;
        let option_vt = self.types.optional_value_type(inner_vt);
        let zero = self.zero_expression(inner.clone(), inner_vt)?;
        let name = self.fresh_name("optional_get");
        let inner_name = self.fresh_name("inner");
        self.program.functions.push(Function {
            name: name.clone(),
            parameters: vec![Parameter::new("value", option_vt, Span::EMPTY)],
            return_type: inner_vt,
            body: vec![Statement::Match {
                scrutinee: Expression::new(K::Name("value".into()), Span::EMPTY),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Some(Box::new(Pattern::Binding(inner_name.clone()))),
                        guard: None,
                        body: vec![Statement::Return {
                            value: Expression::new(K::Name(inner_name), Span::EMPTY),
                        }],
                    },
                    MatchArm {
                        pattern: Pattern::None,
                        guard: None,
                        body: vec![Statement::Return { value: zero }],
                    },
                ],
            }],
            span: Span::EMPTY,
        });
        Ok(name)
    }

    /// A helper telling whether an optional holds a value.
    pub(crate) fn optional_is_some_helper(
        &mut self,
        inner: &GoType,
        node: Node<'_>,
    ) -> Result<String, Error> {
        let inner_vt = self.value_type(inner, node)?;
        let option_vt = self.types.optional_value_type(inner_vt);
        let name = self.fresh_name("optional_some");
        self.program.functions.push(Function {
            name: name.clone(),
            parameters: vec![Parameter::new("value", option_vt, Span::EMPTY)],
            return_type: uast_semantic::ValueType::Boolean,
            body: vec![Statement::Match {
                scrutinee: Expression::new(K::Name("value".into()), Span::EMPTY),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Some(Box::new(Pattern::Wildcard)),
                        guard: None,
                        body: vec![Statement::Return {
                            value: Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY),
                        }],
                    },
                    MatchArm {
                        pattern: Pattern::None,
                        guard: None,
                        body: vec![Statement::Return {
                            value: Expression::new(
                                K::Literal(Literal::Boolean(false)),
                                Span::EMPTY,
                            ),
                        }],
                    },
                ],
            }],
            span: Span::EMPTY,
        });
        Ok(name)
    }
}
