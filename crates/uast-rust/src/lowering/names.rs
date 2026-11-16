//! What a name in Rust source means where it is written.

use super::{Lowering, R};
use crate::ir::*;
use uast_core::{NodeId, Span};
use uast_semantic::Expression;

/// What a name the lowering resolves stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Binding {
    /// A variable, or an item of the module: a name the program binds.
    Local,
    /// A path a `use` brought in under this name.
    Alias(Vec<String>),
}

impl Lowering<'_> {
    pub fn bind_local(&mut self, name: &str) {
        if let Some(scope) = self.s.scopes.last_mut() {
            scope.insert(name.to_string(), Binding::Local);
        }
    }

    pub fn bind_alias(&mut self, name: &str, path: Vec<String>) {
        if let Some(scope) = self.s.scopes.last_mut() {
            scope.insert(name.to_string(), Binding::Alias(path));
        }
    }

    pub fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        self.s.scopes.push(Default::default());
        let result = f(self);
        self.s.scopes.pop();
        result
    }

    fn binding(&self, name: &str) -> Option<&Binding> {
        self.s.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// The expression a path of segments stands for.
    pub fn path(&self, segments: &[String], span: Span) -> Expression {
        let Some((first, rest)) = segments.split_first() else {
            return none(span);
        };
        let (root, rest, aliased): (&str, &[String], bool) = match first.as_str() {
            "crate" | "self" | "super" => {
                // Every module's items are seen from the modules inside it,
                // so the path is its first item's name, looked up from here.
                let mut rest = rest;
                while let Some(("super" | "self", inner)) =
                    rest.split_first().map(|(a, b)| (a.as_str(), b))
                {
                    rest = inner;
                }
                match rest.split_first() {
                    Some((head, tail)) => (head.as_str(), tail, false),
                    None => return none(span),
                }
            }
            "Self" => match self.s.self_type.last().cloned().flatten() {
                Some(mut path) => {
                    path.extend(rest.iter().cloned());
                    return self.path(&path, span);
                }
                None => ("Self", rest, false),
            },
            "core" | "alloc" => ("std", rest, false),
            other => (other, rest, true),
        };
        let binding = if aliased { self.binding(root) } else { None };
        let mut value = match binding {
            Some(Binding::Alias(path)) if path.first().map(String::as_str) != Some(root) => {
                let mut whole = path.clone();
                whole.extend(rest.iter().cloned());
                return self.path(&whole, span);
            }
            // The first segment of a path through a module names the
            // module, whatever variable has its name.
            _ if !rest.is_empty() && self.names_module(root) => name(&format!("$mod${root}"), span),
            _ => name(root, span),
        };
        for segment in rest {
            value = field(value, segment, span);
        }
        value
    }

    /// The expression a path stands for when its first segment is one the
    /// lowering knows (a name bound where it is written, an alias, a
    /// module, `crate`, `self` and `super`, or `Self` in an impl of one
    /// type), and `None` for any other: a name that may be bound nowhere
    /// when the program runs (a type parameter, `Self` in an impl for
    /// every type, a type of the standard library's).
    pub fn known_path(&self, segments: &[String], span: Span) -> Option<Expression> {
        let first = segments.first()?;
        let known = match first.as_str() {
            // `Self` names a type only in an impl of one: in an impl for
            // every type it is whatever type the call is on, and nothing
            // is bound to it.
            "Self" => matches!(self.s.self_type.last(), Some(Some(_))),
            "crate" | "self" | "super" => true,
            other => self.binding(other).is_some() || self.names_module(other),
        };
        known.then(|| self.path(segments, span))
    }

    /// Whether `root` names a module declared in the module being lowered
    /// or one around it.
    fn names_module(&self, root: &str) -> bool {
        let mut path = self.s.module.clone();
        loop {
            let mut candidate = path.clone();
            candidate.push(root.to_string());
            if self.s.modules.contains_key(&candidate) {
                return true;
            }
            if path.pop().is_none() {
                return false;
            }
        }
    }

    /// The segments of a path written at `n` (`a::b::c`, `Vec::<u8>::new`,
    /// `<T>::f`), without generic arguments.
    pub fn segments(&self, n: NodeId) -> R<Vec<String>> {
        let t = self.t;
        Ok(match t.kind(n) {
            "identifier"
            | "type_identifier"
            | "field_identifier"
            | "primitive_type"
            | "shorthand_field_identifier" => vec![raw(t.text(n))],
            "self" => vec!["self".into()],
            "super" => vec!["super".into()],
            "crate" => vec!["crate".into()],
            "scoped_identifier" | "scoped_type_identifier" => {
                let mut out = match t.field(n, "path") {
                    Some(p) => self.segments(p)?,
                    None => vec![],
                };
                let name = t
                    .required(n, "name")
                    .map_err(|_| self.error(n, "a path without a name"))?;
                out.extend(self.segments(name)?);
                out
            }
            "generic_type" | "generic_type_with_turbofish" => {
                let ty = t
                    .field(n, "type")
                    .ok_or_else(|| self.error(n, "a generic type without its type"))?;
                self.segments(ty)?
            }
            "generic_function" => {
                let f = t
                    .field(n, "function")
                    .ok_or_else(|| self.error(n, "a generic function"))?;
                self.segments(f)?
            }
            "bracketed_type" => {
                let inner = t.children(n);
                match inner.as_slice() {
                    [ty] => self.segments(*ty)?,
                    _ => return self.unsupported(n, "the qualified path"),
                }
            }
            "reference_type" => {
                let ty = t
                    .field(n, "type")
                    .ok_or_else(|| self.error(n, "a reference type"))?;
                self.segments(ty)?
            }
            _ => return self.unsupported(n, "the path"),
        })
    }
}

/// An identifier as written, without `r#`.
pub(crate) fn raw(text: &str) -> String {
    text.strip_prefix("r#").unwrap_or(text).to_string()
}
