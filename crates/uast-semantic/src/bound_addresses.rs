use crate::names::{bodies_mut, each_statement, expressions_mut};
use crate::references::children_mut;
use crate::{Expression, ExpressionKind as K, Literal, Program, Projection, Statement, ValueType};
use std::collections::HashSet;
use uast_core::Span;

/// Gives each address of a variable taken where it is used a name of its
/// own.
struct Binder {
    /// What an address named is not the address of: the globals and
    /// what the system defines.
    outside: HashSet<String>,
    /// Every name the function binds.
    taken: HashSet<String>,
    made: usize,
}

impl Binder {
    fn block(&mut self, body: &mut Vec<Statement>) {
        let mut out = Vec::with_capacity(body.len());
        for mut statement in std::mem::take(body) {
            for inner in bodies_mut(&mut statement) {
                self.block(inner);
            }
            // One a variable is bound to has its name already.
            let bound = matches!(
                &statement,
                Statement::Let { value, .. } if matches!(value.kind, K::Address(_))
            );
            if !bound {
                for expression in expressions_mut(&mut statement) {
                    self.bind(expression, &mut out);
                }
            }
            out.push(statement);
        }
        *body = out;
    }

    /// Binds the addresses taken within `e` before the statement `e` is
    /// in.
    fn bind(&mut self, e: &mut Expression, out: &mut Vec<Statement>) {
        if let K::Address(place) = &e.kind
            && !self.outside.contains(&place.root)
            && place.path.iter().all(|step| match step {
                Projection::Field(_) => true,
                Projection::Index(index) => {
                    matches!(index.kind, K::Literal(Literal::Fixed { .. }))
                }
                Projection::Target => false,
            })
        {
            let name = loop {
                self.made += 1;
                let name = format!("at__{}", self.made);
                if self.taken.insert(name.clone()) {
                    break name;
                }
            };
            let span = e.span;
            let address = std::mem::replace(e, Expression::new(K::Name(name.clone()), span));
            out.push(Statement::Let {
                name,
                value_type: Some(ValueType::Pointer),
                value: address,
                span: Span::EMPTY,
            });
            return;
        }
        for child in children_mut(e) {
            self.bind(child, out);
        }
    }
}

impl Program {
    /// Binds each address of a variable of a function, or of a part of
    /// one at constant indices, that is taken where it is used (passed
    /// to a call, read or written through) to a name of its own before
    /// the statement that uses it. The program computes what it did:
    /// such an address is the same wherever it is taken.
    /// [`infer_references`](Self::infer_references) follows an address
    /// through the one name it is bound to, so a frontend that takes
    /// addresses where it uses them (`f(&x)`) calls this first.
    pub fn bind_addresses(&mut self) {
        let outside: HashSet<String> = self
            .globals
            .iter()
            .map(|g| g.name.clone())
            .chain(self.declarations.iter().map(|d| d.name.clone()))
            .collect();
        // A variable has the name of no function either.
        let functions: Vec<String> = self.functions.iter().map(|f| f.name.clone()).collect();
        for function in &mut self.functions {
            let mut taken: HashSet<String> =
                function.parameters.iter().map(|p| p.name.clone()).collect();
            each_statement(&function.body, &mut |statement| {
                if let Statement::Let { name, .. } = statement {
                    taken.insert(name.clone());
                }
            });
            taken.extend(outside.iter().cloned());
            taken.extend(functions.iter().cloned());
            let mut binder = Binder {
                outside: outside.clone(),
                taken,
                made: 0,
            };
            binder.block(&mut function.body);
        }
    }
}

/// Names `to` what `from` named, in the calls and addresses of functions
/// in `e`.
fn rename(e: &mut Expression, from: &str, to: &str) {
    if let K::Call { function: name, .. } | K::FunctionAddress { name } = &mut e.kind
        && name == from
    {
        *name = to.to_string();
    }
    for child in children_mut(e) {
        rename(child, from, to);
    }
}

/// [`rename`], in the statements of `body`.
fn rename_in(body: &mut [Statement], from: &str, to: &str) {
    for statement in body {
        for expression in expressions_mut(statement) {
            rename(expression, from, to);
        }
        for inner in bodies_mut(statement) {
            rename_in(inner, from, to);
        }
    }
}

impl Program {
    /// Gives the function `from` the name `to`, which nothing has, where
    /// it is defined, called, has its address taken and is stated of.
    pub fn rename_function(&mut self, from: &str, to: &str) {
        for function in &mut self.functions {
            if function.name == from {
                function.name = to.to_string();
            }
            rename_in(&mut function.body, from, to);
            for default in function
                .parameters
                .iter_mut()
                .filter_map(|p| p.default.as_mut())
            {
                rename(default, from, to);
            }
        }
        // A global may hold the function's address.
        for global in &mut self.globals {
            rename(&mut global.value, from, to);
        }
        rename_in(&mut self.body, from, to);
        for member in &mut self.members {
            if member.function == from {
                member.function = to.to_string();
            }
        }
        if let Some(targets) = self.claims.targets.remove(from) {
            self.claims.targets.insert(to.to_string(), targets);
        }
        if let Some(locals) = self.claims.locals.remove(from) {
            self.claims.locals.insert(to.to_string(), locals);
        }
        if self.claims.exported.remove(from) {
            self.claims.exported.insert(to.to_string());
        }
        if let Some(encoding) = self.claims.text.functions.remove(from) {
            self.claims.text.functions.insert(to.to_string(), encoding);
        }
        if let Some(encodings) = self.claims.text.parameters.remove(from) {
            self.claims
                .text
                .parameters
                .insert(to.to_string(), encodings);
        }
    }
}
