//! Copies C++ elides: a class prvalue initializing an object of its own
//! type is built in that object (guaranteed since C++17), and a function
//! whose every `return` names one local builds that local in its result
//! (the named return value optimization compilers make).

use uast_semantic::{Expression, ExpressionKind as K, Statement};

use super::conversions::address_of_binding;
use super::{Body, Lvalue, Operand};
use crate::sema::{Category, TypeId};

/// Replaces the address of the object `binding` holds with `target`.
fn replace_statement(s: &mut Statement, binding: &str, target: &Expression) {
    match s {
        Statement::Let { value, .. }
        | Statement::Assign { value, .. }
        | Statement::Return { value }
        | Statement::Evaluate { value } => replace(value, binding, target),
        Statement::Set { value, .. } => replace(value, binding, target),
        Statement::Store { address, value, .. } => {
            replace(address, binding, target);
            replace(value, binding, target);
        }
        Statement::If {
            condition,
            then_body,
            else_body,
        } => {
            replace(condition, binding, target);
            for s in then_body.iter_mut().chain(else_body.iter_mut()) {
                replace_statement(s, binding, target);
            }
        }
        Statement::While {
            condition, body, ..
        } => {
            replace(condition, binding, target);
            for s in body {
                replace_statement(s, binding, target);
            }
        }
        _ => {}
    }
}

fn replace(e: &mut Expression, binding: &str, target: &Expression) {
    if let K::Address(place) = &e.kind
        && place.root == binding
        && place.path.is_empty()
    {
        *e = target.clone();
        return;
    }
    match &mut e.kind {
        K::Binary { left, right, .. } => {
            replace(left, binding, target);
            replace(right, binding, target);
        }
        K::Unary { operand, .. } => replace(operand, binding, target),
        K::Call { arguments, .. } => {
            for a in arguments {
                replace(a, binding, target);
            }
        }
        K::CallAddress {
            address, arguments, ..
        } => {
            replace(address, binding, target);
            for a in arguments {
                replace(a, binding, target);
            }
        }
        K::Convert { value, .. } => replace(value, binding, target),
        K::Load { address, .. } => replace(address, binding, target),
        _ => {}
    }
}

impl Body<'_, '_> {
    /// Builds the class prvalue `op` in the object of type `t` at
    /// `target` instead of a temporary, when it is one: the temporary's
    /// binding is dropped and its address replaced. Whether it was.
    pub(crate) fn elide(
        &mut self,
        op: &Operand,
        target: &Expression,
        t: TypeId,
        out: &mut [Statement],
    ) -> bool {
        let Operand::Object(Lvalue::Memory(address), from, Category::PRValue) = op else {
            return false;
        };
        let K::Address(place) = &address.kind else {
            return false;
        };
        if !place.path.is_empty() || self.bare(*from) != self.bare(t) {
            return false;
        }
        let binding = place.root.clone();
        let Some(at) = out
            .iter()
            .position(|s| matches!(s, Statement::Let { name, .. } if *name == binding))
        else {
            return false;
        };
        for s in out[at..].iter_mut() {
            replace_statement(s, &binding, target);
        }
        // The binding's `Let` stays, holding nothing used.
        let address = address_of_binding(&binding);
        self.temporaries.retain(|c| c.address != address);
        true
    }

    /// The local every `return` in the body `open..close` names, when they
    /// all name one.
    pub(crate) fn returned_local(&self, open: usize, close: usize) -> Option<std::rc::Rc<str>> {
        let mut named: Option<std::rc::Rc<str>> = None;
        for i in open..close {
            if self.text(i) != "return" {
                continue;
            }
            let token = self.p.sema.tokens.get(i + 1)?;
            if !token.is_identifier() || self.text(i + 2) != ";" {
                return None;
            }
            match &named {
                Some(n) if *n != token.text => return None,
                _ => named = Some(token.text.clone()),
            }
        }
        named
    }
}
