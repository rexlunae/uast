use crate::names::{bodies_mut, each_mut, each_statement, expressions, expressions_mut};
use crate::{Expression, ExpressionKind as K, Place, Program, Statement, TypeDefinition};
use std::collections::BTreeSet;

/// Gives one variable of a function another name wherever the name is
/// the variable's: throughout the function where a parameter has it,
/// and from the statement that binds it to the end of that statement's
/// list where a statement does.
struct Apart<'a> {
    from: &'a str,
    to: &'a str,
}

impl Apart<'_> {
    fn named(&self, name: &mut String) {
        if name == self.from {
            *name = self.to.to_string();
        }
    }

    fn place(&self, place: &mut Place) {
        self.named(&mut place.root);
    }

    /// Renames in `e`, where the variable is in scope if `bound`.
    fn expression(&self, e: &mut Expression, bound: bool) {
        each_mut(e, &mut |part| match &mut part.kind {
            K::Name(name) | K::Assign { name, .. } | K::Bound { name } if bound => self.named(name),
            K::Address(place)
            | K::Borrow { place, .. }
            | K::Measure { place, .. }
            | K::Move { place }
            | K::Resize { place, .. }
                if bound =>
            {
                self.place(place);
            }
            // What it holds runs where it is, over the variables in
            // scope there.
            K::Namespace { body } => self.block(body, bound),
            _ => {}
        });
    }

    /// Renames in the statements of `body`, where the variable is in
    /// scope at the first of them if `bound`.
    fn block(&self, body: &mut [Statement], mut bound: bool) {
        for statement in body {
            match statement {
                // The name is the loop's own inside it.
                Statement::ForEach {
                    name,
                    iterable,
                    body,
                    ..
                } => {
                    self.expression(iterable, bound);
                    let inside = bound || name == self.from;
                    self.named(name);
                    self.block(body, inside);
                    continue;
                }
                // And a handler's inside the handler.
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    self.block(body, bound);
                    for handler in handlers {
                        if let Some(matches) = &mut handler.matches {
                            self.expression(matches, bound);
                        }
                        let inside = bound || handler.name.as_deref() == Some(self.from);
                        if let Some(name) = &mut handler.name {
                            self.named(name);
                        }
                        self.block(&mut handler.body, inside);
                    }
                    self.block(else_body, bound);
                    self.block(finally_body, bound);
                    continue;
                }
                _ => {}
            }
            // What a statement evaluates, it evaluates before it binds.
            for e in expressions_mut(statement) {
                self.expression(e, bound);
            }
            match statement {
                Statement::Let { name, .. } if name == self.from => {
                    self.named(name);
                    bound = true;
                }
                Statement::Assign { name, .. } | Statement::Unbind { name } if bound => {
                    self.named(name);
                }
                Statement::Set { place, .. } if bound => self.place(place),
                _ => {}
            }
            for inner in bodies_mut(statement) {
                self.block(inner, bound);
            }
        }
    }
}

impl Program {
    /// Gives a name of its own to each variable of a function, and each
    /// parameter of a method of an interface, that has the name of
    /// something the program calls: a function, a declaration, or a
    /// method of an interface.
    /// [`check`](Self::check) takes no such variable, since a call by
    /// that name could then be of either. A frontend that names its
    /// variables before it knows every function there will be (one
    /// that lowers the functions a program reaches as it reaches them)
    /// runs this once the program is whole.
    ///
    /// The new name is the old with `_` after it, as many as it takes
    /// to be the name of nothing the program calls, of no global, and
    /// of nothing else the function names. A parameter is renamed
    /// throughout its function, and a variable a statement binds from
    /// that statement to the end of its list, so each use still reaches
    /// what it reached. What is claimed of the variable by name
    /// ([`Claims::locals`](crate::Claims::locals), and the encoding of
    /// a parameter's text) is claimed of it under the new name.
    pub fn name_variables_apart(&mut self) {
        let mut called: BTreeSet<String> = self
            .functions
            .iter()
            .map(|f| f.name.clone())
            .chain(self.declarations.iter().map(|d| d.name.clone()))
            .collect();
        for definition in &self.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                called.extend(methods.iter().map(|m| m.function.clone()));
            }
        }
        let globals: BTreeSet<String> = self.globals.iter().map(|g| g.name.clone()).collect();
        for function in &mut self.functions {
            // Every name the function binds, and every name it names.
            let mut bound: BTreeSet<String> =
                function.parameters.iter().map(|p| p.name.clone()).collect();
            let mut named: BTreeSet<String> = BTreeSet::new();
            each_statement(&function.body, &mut |statement| {
                match statement {
                    Statement::Let { name, .. } | Statement::ForEach { name, .. } => {
                        bound.insert(name.clone());
                    }
                    Statement::Assign { name, .. } | Statement::Unbind { name } => {
                        named.insert(name.clone());
                    }
                    Statement::Set { place, .. } => {
                        named.insert(place.root.clone());
                    }
                    Statement::Try { handlers, .. } => {
                        bound.extend(handlers.iter().filter_map(|h| h.name.clone()));
                    }
                    _ => {}
                }
                for e in expressions(statement) {
                    crate::names::each(e, &mut |part| match &part.kind {
                        K::Name(name) | K::Assign { name, .. } | K::Bound { name } => {
                            named.insert(name.clone());
                        }
                        K::Address(place)
                        | K::Borrow { place, .. }
                        | K::Measure { place, .. }
                        | K::Move { place }
                        | K::Resize { place, .. } => {
                            named.insert(place.root.clone());
                        }
                        _ => {}
                    });
                }
            });
            let clashing: Vec<String> = bound.intersection(&called).cloned().collect();
            if clashing.is_empty() {
                continue;
            }
            let mut taken: BTreeSet<String> = bound.union(&named).cloned().collect();
            for from in clashing {
                let mut to = format!("{from}_");
                while called.contains(&to) || globals.contains(&to) || taken.contains(&to) {
                    to.push('_');
                }
                taken.insert(to.clone());
                let apart = Apart {
                    from: &from,
                    to: &to,
                };
                let mut parameter = false;
                for p in &mut function.parameters {
                    parameter |= p.name == from;
                    apart.named(&mut p.name);
                }
                apart.block(&mut function.body, parameter);
                if let Some(locals) = self.claims.locals.get_mut(&function.name)
                    && let Some(target) = locals.remove(&from)
                {
                    locals.insert(to.clone(), target);
                }
                if parameter
                    && let Some(parameters) = self.claims.text.parameters.get_mut(&function.name)
                    && let Some(encoding) = parameters.remove(&from)
                {
                    parameters.insert(to.clone(), encoding);
                }
            }
        }
        // A method names nothing but its parameters.
        for definition in &mut self.types {
            let TypeDefinition::Interface { methods, .. } = definition else {
                continue;
            };
            for method in methods {
                if !method.parameters.iter().any(|p| called.contains(&p.name)) {
                    continue;
                }
                let mut taken: BTreeSet<String> =
                    method.parameters.iter().map(|p| p.name.clone()).collect();
                for p in &mut method.parameters {
                    if !called.contains(&p.name) {
                        continue;
                    }
                    let mut to = format!("{}_", p.name);
                    while called.contains(&to) || globals.contains(&to) || taken.contains(&to) {
                        to.push('_');
                    }
                    taken.insert(to.clone());
                    p.name = to;
                }
            }
        }
    }
}
