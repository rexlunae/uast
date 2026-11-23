use super::Numbered;
use crate::{
    Expression, ExpressionKind as K, Function, Place, Projection, Statement, TypeId, ValueType,
};
use std::collections::{BTreeMap, BTreeSet};

/// One function as [`Numbered`] reads it: which of the values it lends
/// as an interface, or passes where one has to hold its number, are
/// shown to hold it there.
#[derive(Debug)]
pub(crate) struct NumberedBody<'a, 'b> {
    numbered: &'b Numbered<'a>,
    function: &'b Function,
    /// The type of each name the function binds.
    types: BTreeMap<String, Option<ValueType>>,
    /// The variables that are the function's own throughout: each is
    /// bound once, never assigned, written whole or moved, and its
    /// address is never taken, in a function with no jump and nothing
    /// this does not read, so that what a statement does to one is
    /// done after every statement before it in its list.
    steady: BTreeSet<String>,
    /// The parameters that reach one value throughout, each bound once
    /// and never assigned, with where it is among the function's.
    fixed: BTreeMap<String, usize>,
    /// The parameters that have to be given a value that holds its
    /// number, by where each is among the function's, with the
    /// interfaces each is asked for.
    pub(crate) asked: BTreeMap<usize, BTreeSet<TypeId>>,
    /// Each name that is lent as an interface, or passed where a value
    /// has to hold its number, and is not shown to hold it there, with
    /// the interfaces it is not shown for.
    pub(crate) unshown: Vec<(String, BTreeSet<TypeId>)>,
}

impl<'a, 'b> NumberedBody<'a, 'b> {
    /// Reads what `function` binds. Where it is `open`, the top-level
    /// body, its variables are reached by the functions too, and none
    /// is its own.
    pub(crate) fn new(numbered: &'b Numbered<'a>, function: &'b Function, open: bool) -> Self {
        let mut bound: BTreeMap<String, usize> = BTreeMap::new();
        let mut unfit: BTreeSet<String> = BTreeSet::new();
        let mut jumps = false;
        // The first construct the function holds that this does not
        // read, by its name.
        let mut unread: Option<&'static str> = None;
        for parameter in &function.parameters {
            *bound.entry(parameter.name.clone()).or_default() += 1;
        }
        crate::names::each_statement(&function.body, &mut |statement| {
            match statement {
                Statement::Let { name, .. } | Statement::ForEach { name, .. } => {
                    *bound.entry(name.clone()).or_default() += 1;
                }
                Statement::Assign { name, .. } | Statement::Unbind { name } => {
                    unfit.insert(name.clone());
                }
                Statement::Set { place, .. } if place.path.is_empty() => {
                    unfit.insert(place.root.clone());
                }
                Statement::Goto { .. } | Statement::Label { .. } => jumps = true,
                Statement::Try { .. } => unread = unread.or(Some("try")),
                Statement::Spread { .. } => unread = unread.or(Some("spread")),
                _ => {}
            }
            for expression in crate::names::expressions(statement) {
                Self::each(expression, &mut |part| match &part.kind {
                    K::Assign { name, .. } => {
                        unfit.insert(name.clone());
                    }
                    K::Address(place) | K::Move { place } | K::Resize { place, .. } => {
                        unfit.insert(place.root.clone());
                    }
                    kind => unread = unread.or(Self::unread(kind)),
                });
            }
        });
        let once = |name: &String| bound.get(name) == Some(&1) && !unfit.contains(name);
        let fixed: BTreeMap<String, usize> = function
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, parameter)| unread.is_none() && once(&parameter.name))
            .map(|(index, parameter)| (parameter.name.clone(), index))
            .collect();
        let steady = if jumps || unread.is_some() || open {
            BTreeSet::new()
        } else {
            bound
                .keys()
                .filter(|name| once(name) && !function.parameters.iter().any(|p| p.name == **name))
                .cloned()
                .collect()
        };
        Self {
            numbered,
            function,
            types: numbered.types(function),
            steady,
            fixed,
            asked: BTreeMap::new(),
            // What is not read may lend anything. A program that
            // checks holds none of it, and only such a program is read
            // here as references are inferred; it is declined whole,
            // by the construct's name, wherever else one is read.
            unshown: match unread {
                Some(construct) => vec![(construct.to_string(), numbered.interfaces.clone())],
                None => vec![],
            },
        }
    }

    /// Calls `visit` with `e` and each expression in it, those that
    /// index the place a [`Resize`](K::Resize) is of among them.
    pub(crate) fn each<'e>(e: &'e Expression, visit: &mut impl FnMut(&'e Expression)) {
        crate::names::each(e, &mut |part| {
            visit(part);
            if let K::Resize { place, .. } = &part.kind {
                for index in crate::names::indices(place) {
                    Self::each(index, visit);
                }
            }
        });
    }

    /// The name to report `e` by: the first variable it names or
    /// reaches into, or else the first function it calls or takes the
    /// address of.
    pub(crate) fn named(e: &Expression) -> String {
        let mut variable = String::new();
        let mut called = String::new();
        Self::each(e, &mut |part| match &part.kind {
            K::Name(name) if variable.is_empty() => variable.clone_from(name),
            K::Borrow { place, .. }
            | K::Address(place)
            | K::Move { place }
            | K::Measure { place, .. }
            | K::Resize { place, .. }
                if variable.is_empty() =>
            {
                variable.clone_from(&place.root);
            }
            K::Call { function: name, .. } | K::FunctionAddress { name } if called.is_empty() => {
                called.clone_from(name);
            }
            _ => {}
        });
        if variable.is_empty() {
            called
        } else {
            variable
        }
    }

    /// What a value of the top-level body is reported by where it names
    /// nothing and goes nowhere that has a name: no program names
    /// anything so.
    pub(crate) const TOP_LEVEL: &'static str = "top level";

    /// The name to report what is in `function` by, where nothing nearer
    /// names it: the function's, or [`TOP_LEVEL`](Self::TOP_LEVEL) for
    /// the top-level body, which has none.
    pub(crate) fn reported(function: &Function) -> &str {
        if function.name.is_empty() {
            Self::TOP_LEVEL
        } else {
            &function.name
        }
    }

    /// The name to report `e` by ([`NumberedBody::named`]), or `by`, the
    /// name of where it goes, where it names no variable and calls
    /// nothing, as a record written whole or an owner made of one.
    pub(crate) fn named_or(e: &Expression, by: &str) -> String {
        let named = Self::named(e);
        if named.is_empty() {
            by.to_string()
        } else {
            named
        }
    }

    /// Whether an expression of this kind holds code, or reaches
    /// names, that this does not read.
    /// Its name where it does.
    fn unread(kind: &K) -> Option<&'static str> {
        Some(match kind {
            K::Function { .. } => "function",
            K::Namespace { .. } => "namespace",
            K::Class { .. } => "class",
            K::Invoke { .. } => "invoke",
            K::Bound { .. } => "bound",
            K::Import { .. } => "import",
            _ => return None,
        })
    }

    /// How many times `statement`, with the statements it holds, names
    /// the variable `name`: reads it, binds or assigns it, or reaches
    /// it or into it as a place. What may name any variable, in a way
    /// this does not read, counts as naming it more than once.
    pub(crate) fn uses(statement: &Statement, name: &str) -> usize {
        let mut uses = match statement {
            Statement::Let { name: bound, .. }
            | Statement::Assign { name: bound, .. }
            | Statement::ForEach { name: bound, .. }
            | Statement::Unbind { name: bound } => usize::from(bound == name),
            Statement::Set { place, .. } => usize::from(place.root == name),
            Statement::Try { .. } | Statement::Spread { .. } => 2,
            _ => 0,
        };
        for expression in crate::names::expressions(statement) {
            Self::each(expression, &mut |part| {
                uses += match &part.kind {
                    K::Name(other) | K::Assign { name: other, .. } => usize::from(other == name),
                    K::Address(place)
                    | K::Borrow { place, .. }
                    | K::Measure { place, .. }
                    | K::Move { place }
                    | K::Resize { place, .. } => usize::from(place.root == name),
                    kind if Self::unread(kind).is_some() => 2,
                    _ => 0,
                };
            });
        }
        uses + crate::names::bodies(statement)
            .into_iter()
            .flatten()
            .map(|inner| Self::uses(inner, name))
            .sum::<usize>()
    }

    /// Reads the function: what it [asks](Self::asked) of its callers,
    /// and a name that is [not shown](Self::unshown) where it has to
    /// be.
    pub(crate) fn run(&mut self) {
        let function = self.function;
        // What a parameter that fills reaches holds its number from
        // the statement that writes it.
        let waiting = self
            .fixed
            .iter()
            .filter(|(_, index)| self.numbered.filling(&function.name, **index))
            .map(|(name, _)| name.clone())
            .collect();
        self.list(&function.body, &BTreeSet::new(), waiting);
    }

    /// Reads the statements of one list in order, where the names in
    /// `shown` hold their numbers and those in `waiting` are given
    /// theirs by the first statement that names them, or by none.
    fn list(
        &mut self,
        body: &[Statement],
        shown: &BTreeSet<String>,
        mut waiting: BTreeSet<String>,
    ) {
        let mut shown = shown.clone();
        for statement in body {
            let mut filled = vec![];
            waiting.retain(|name| {
                if Self::uses(statement, name) == 0 {
                    return true;
                }
                if self.fills(statement, name) {
                    filled.push(name.clone());
                }
                false
            });
            for expression in crate::names::expressions(statement) {
                self.expression(expression, &shown);
            }
            for inner in crate::names::bodies(statement) {
                self.list(inner, &shown, BTreeSet::new());
            }
            shown.extend(filled);
            if let Statement::Let {
                name,
                value_type: Some(ty),
                value,
                ..
            } = statement
                && self.steady.contains(name)
                && self.numbered.record(*ty).is_some()
            {
                match &value.kind {
                    K::Zero(of) if of == ty => {
                        waiting.insert(name.clone());
                    }
                    K::Record { value_type, .. } if value_type == ty => {
                        shown.insert(name.clone());
                    }
                    _ => {}
                }
            }
        }
    }

    /// Whether `statement` gives the variable `name`, or what the
    /// parameter `name` reaches, its number.
    fn fills(&self, statement: &Statement, name: &str) -> bool {
        let through = self.fixed.contains_key(name);
        let Some(ty) = self.numbered.named(&self.types, name) else {
            return false;
        };
        let of = if through {
            self.numbered.reached(ty)
        } else {
            Some(ty)
        };
        of.and_then(|of| self.numbered.record(of))
            .is_some_and(|(_, tagged)| self.numbered.fills_here(statement, name, through, tagged))
    }

    /// Reads what `e` lends and passes, where the names in `shown`
    /// hold their numbers.
    pub(crate) fn expression(&mut self, e: &Expression, shown: &BTreeSet<String>) {
        let numbered = self.numbered;
        Self::each(e, &mut |part| match &part.kind {
            K::Borrow { place, value_type } => {
                let Some(interface) = numbered.lent_as(*value_type) else {
                    return;
                };
                let of = match numbered.place_type(&self.types, place) {
                    // An interface lent on.
                    Some(ty) if numbered.program.interface(ty).is_some() => return,
                    Some(ValueType::Aggregate(record)) => match numbered.tagged.get(&record) {
                        Some(stated) => stated.interface,
                        // A record that holds no number the program
                        // goes by, which no number found.
                        None => return,
                    },
                    // What is lent is not known: any record of the
                    // interface it is lent as.
                    _ => interface,
                };
                if numbered.interfaces.contains(&of) {
                    self.demand(place, shown, &BTreeSet::from([of]));
                }
            }
            K::Call {
                function,
                arguments,
            } => {
                let Some(needed) = numbered.needs.get(function.as_str()) else {
                    return;
                };
                for (index, of) in needed {
                    if let Some(argument) = arguments.get(*index) {
                        self.given(function, argument, shown, of);
                    }
                }
            }
            _ => {}
        });
    }

    /// Holds `argument`, given to a parameter of `callee` that needs a
    /// value that holds its number for the interfaces `of`, to be one.
    fn given(
        &mut self,
        callee: &str,
        argument: &Expression,
        shown: &BTreeSet<String>,
        of: &BTreeSet<TypeId>,
    ) {
        match &argument.kind {
            K::Borrow { place, .. } => self.demand(place, shown, of),
            K::Name(name) => self.demand(
                &Place {
                    root: name.clone(),
                    path: vec![Projection::Target],
                },
                shown,
                of,
            ),
            // No value at all.
            K::Zero(_) => {}
            _ => self
                .unshown
                .push((Self::named_or(argument, callee), of.clone())),
        }
    }

    /// Holds the value at `place` to hold its number, for the
    /// interfaces `of`: a variable shown to, or what a parameter
    /// reaches, which is shown to or is asked of every caller.
    fn demand(&mut self, place: &Place, shown: &BTreeSet<String>, of: &BTreeSet<TypeId>) {
        let parameter = self.fixed.get(&place.root).copied();
        match (place.path.as_slice(), parameter) {
            ([], None) if shown.contains(&place.root) => {}
            ([Projection::Target], Some(index)) => {
                if !shown.contains(&place.root) {
                    self.asked
                        .entry(index)
                        .or_default()
                        .extend(of.iter().copied());
                }
            }
            _ => self.unshown.push((place.root.clone(), of.clone())),
        }
    }
}
