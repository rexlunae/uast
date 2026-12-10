//! Lambdas' closure types: each lambda-expression, where it is read for
//! a set of template arguments, is a class of its own, holding its
//! captures as members, with a function call operator whose body is the
//! lambda's.

use std::rc::Rc;

use super::{
    Context, Entity, EntityId, EntityKind, Field, Function, FunctionKind, Record, ScopeTable, Sema,
    TypeId,
};
use crate::syntax::{
    Attribute, Definition, Lambda, Name, NamePart, Operator, RecordKind, TemplateParameter,
    TypeName, UnqualifiedName,
};

impl Sema {
    /// The closure class of the lambda at `at`, read in `ctx`, whose
    /// members hold `captures` (each a name and the member's type): its
    /// definition, made once for the lambda and the arguments `ctx`
    /// gives its template parameters.
    /// Whether record `r` is a lambda's closure class.
    pub(crate) fn is_closure(&self, r: EntityId) -> bool {
        self.closures.values().any(|c| *c == r)
    }

    pub(crate) fn closure(
        &mut self,
        at: usize,
        lambda: &Lambda,
        ctx: &Context,
        captures: &[(Rc<str>, TypeId)],
    ) -> EntityId {
        let key = (at, ctx.scope, self.env_spelling(ctx.env.as_deref()));
        if let Some(&c) = self.closures.get(&key) {
            return c;
        }
        let no_attributes = || Rc::from(Vec::<Attribute>::new());
        let id = EntityId(self.entities.len() as u32);
        let record = self.push(Entity {
            kind: EntityKind::Record(Box::new(Record {
                kind: RecordKind::Class,
                bases: Rc::from(vec![]),
                defined: true,
                pack: None,
                parameters: None,
                written_arguments: None,
                template: None,
                arguments: None,
                instance_of: None,
                env: ctx.env.clone(),
                instantiated: true,
                first: id,
                final_: false,
            })),
            name: Rc::from(""),
            parent: Some(ctx.scope),
            at: Some(at),
            attributes: no_attributes(),
            children: vec![],
            pattern: None,
        });
        // Each closure is a type of its own, and its name says which, so
        // that what is made for it (a template's specialization, a
        // deduced result) is not taken for another lambda's.
        self.unnamed
            .insert(record, Rc::from(format!("(lambda {})", record.0).as_str()));
        let mut table = ScopeTable::default();
        let mut children = vec![];
        for (name, t) in captures {
            let field = self.push(Entity {
                kind: EntityKind::Field(Box::new(Field {
                    ty: Rc::new(TypeName::Resolved(*t)),
                    bit_width: None,
                    mutable: false,
                    default: None,
                })),
                name: name.clone(),
                parent: Some(record),
                at: Some(at),
                attributes: no_attributes(),
                children: vec![],
                pattern: None,
            });
            table.add(name, field);
            children.push(field);
        }
        let call: Rc<str> = Rc::from(Operator::Call.function_name());
        let mut fn_ty = lambda.ty.clone();
        let mut written: Vec<TemplateParameter> = lambda
            .template_parameters
            .clone()
            .and_then(|range| self.lambda_template_parameters(range, ctx))
            .unwrap_or_default();
        // Generic lambda `auto` parameters (`auto x`, `const auto& x`,
        // `auto&&... xs`) introduce invented type template parameters on
        // the closure's `operator()`.
        let mut auto_index = 0usize;
        for param in &mut fn_ty.parameters {
            let is_pack = matches!(param.ty, TypeName::Pack(_));
            if contains_auto(&param.ty) {
                let param_name: Rc<str> = Rc::from(format!("__lambda_auto_{auto_index}"));
                auto_index += 1;
                let replacement = TypeName::Named(Name {
                    global: false,
                    parts: vec![NamePart {
                        name: UnqualifiedName::Identifier(param_name.clone()),
                        arguments: None,
                        template_keyword: false,
                        at,
                    }],
                });
                replace_auto(&mut param.ty, &replacement);
                written.push(TemplateParameter::Type {
                    name: Some(param_name),
                    at,
                    pack: is_pack,
                    default: None,
                    constraint: None,
                });
            }
        }
        let function = self.push(Entity {
            kind: EntityKind::Function(Box::new(Function {
                kind: FunctionKind::Method,
                ty: Rc::new(TypeName::Function(Box::new(fn_ty))),
                definition: Definition::Body(lambda.body.clone()),
                is_static: lambda.is_static,
                is_virtual: false,
                constexpr: false,
                parameters: None,
            })),
            name: call.clone(),
            parent: Some(record),
            at: Some(at),
            attributes: no_attributes(),
            children: vec![],
            pattern: None,
        });
        // A generic lambda's template parameters are its call operator's.
        if !written.is_empty() {
            let params = super::builder::template_parameter_entities(self, written, function);
            if let EntityKind::Function(f) = &mut self.entity_mut(function).kind {
                f.parameters = Some(params);
            }
        }
        table.add(&call, function);
        children.push(function);
        self.entity_mut(record).children = children;
        self.scopes.insert(record, table);
        self.closures.insert(key, record);
        record
    }

    /// A lambda's template parameters, from the tokens inside its angles,
    /// read where the lambda is: which names are types and which concepts
    /// is known here, as it is not to the parser that kept the tokens.
    fn lambda_template_parameters(
        &mut self,
        range: crate::syntax::Tokens,
        ctx: &Context,
    ) -> Option<Vec<TemplateParameter>> {
        let mut out = vec![];
        for piece in self.top_level_pieces(range) {
            let text = |i: usize| self.tokens[i].text.clone();
            let first = text(piece.start);
            // `= default`, read as written.
            let equals = (piece.start..piece.end).find(|i| &*text(*i) == "=");
            let declared_end = equals.unwrap_or(piece.end);
            let default = equals.map(|e| e + 1..piece.end);
            let named = declared_end > piece.start
                && self.tokens[declared_end - 1].kind == crate::TokenKind::Identifier
                && !crate::is_keyword(&text(declared_end - 1));
            let name_at = if named {
                declared_end - 1
            } else {
                declared_end
            };
            let name = named.then(|| text(name_at));
            let pack = name_at > piece.start && &*text(name_at - 1) == "...";
            let type_end = if pack { name_at - 1 } else { name_at };
            if &*first == "template" {
                return None;
            }
            if matches!(&*first, "class" | "typename") && type_end == piece.start + 1 {
                let default = match default {
                    Some(d) => Some(crate::Parser::type_in(&self.tokens, d)?),
                    None => None,
                };
                out.push(TemplateParameter::Type {
                    name,
                    at: name_at,
                    pack,
                    default,
                    constraint: None,
                });
                continue;
            }
            let ty = crate::Parser::type_in(&self.tokens, piece.start..type_end)?;
            // `C T`: a type constrained by the concept `C`.
            let concept = match &ty {
                TypeName::Named(n) => self.resolve_name(n, ctx).is_some_and(|(f, _)| {
                    matches!(f, super::Found::Entity(e)
                            if matches!(self.entity(e).kind, EntityKind::Concept))
                }),
                _ => false,
            };
            if concept {
                let default = match default {
                    Some(d) => Some(crate::Parser::type_in(&self.tokens, d)?),
                    None => None,
                };
                out.push(TemplateParameter::Type {
                    name,
                    at: name_at,
                    pack,
                    default,
                    constraint: Some(piece.start..type_end),
                });
            } else {
                out.push(TemplateParameter::Value {
                    name,
                    at: name_at,
                    ty,
                    pack,
                    default,
                });
            }
        }
        Some(out)
    }

    /// The comma-separated pieces of `range`, commas inside brackets or
    /// angles not separating.
    fn top_level_pieces(&self, range: crate::syntax::Tokens) -> Vec<crate::syntax::Tokens> {
        let mut out = vec![];
        let mut depth = 0i32;
        let mut start = range.start;
        for i in range.clone() {
            match &*self.tokens[i].text {
                "(" | "[" | "{" | "<" => depth += 1,
                ")" | "]" | "}" | ">" => depth -= 1,
                ">>" => depth -= 2,
                "," if depth == 0 => {
                    out.push(start..i);
                    start = i + 1;
                }
                _ => {}
            }
        }
        if start < range.end {
            out.push(start..range.end);
        }
        out
    }
}

/// Whether a parameter's type contains an `auto` placeholder.
fn contains_auto(t: &TypeName) -> bool {
    match t {
        TypeName::Auto => true,
        TypeName::Qualified(_, i)
        | TypeName::Pointer(i)
        | TypeName::LvalueReference(i)
        | TypeName::RvalueReference(i)
        | TypeName::Array(i, _)
        | TypeName::MemberPointer(_, i)
        | TypeName::Pack(i) => contains_auto(i),
        TypeName::Function(ft) => {
            contains_auto(&ft.result) || ft.parameters.iter().any(|p| contains_auto(&p.ty))
        }
        _ => false,
    }
}

/// Replaces every `TypeName::Auto` inside `t` with `replacement`.
fn replace_auto(t: &mut TypeName, replacement: &TypeName) {
    match t {
        TypeName::Auto => *t = replacement.clone(),
        TypeName::Qualified(_, i)
        | TypeName::Pointer(i)
        | TypeName::LvalueReference(i)
        | TypeName::RvalueReference(i)
        | TypeName::Array(i, _)
        | TypeName::MemberPointer(_, i)
        | TypeName::Pack(i) => replace_auto(i, replacement),
        TypeName::Function(ft) => {
            replace_auto(&mut ft.result, replacement);
            for p in &mut ft.parameters {
                replace_auto(&mut p.ty, replacement);
            }
        }
        _ => {}
    }
}
