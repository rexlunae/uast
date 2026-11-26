//! Values made by their initializers: a variable bound to the zero of a
//! record and then filled by the record's
//! [`Initializer`](crate::MemberRole::Initializer) is bound to what a
//! function that does both gives, a
//! [`Constructor`](crate::MemberRole::Constructor) of the record.
use crate::filling::Filling;
use crate::initializer::Initializer;
use crate::names::{bodies_mut, each, each_statement};
use crate::{
    Expression, ExpressionKind as K, Fallback, FallbackReason, Function, Hold, Member, MemberRole,
    Owners, Parameter, ParameterKind, Place, Program, Statement, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use uast_core::Span;

/// Whether `e` names the variable `name` or reaches into it.
fn uses(e: &Expression, name: &str) -> bool {
    let mut found = false;
    each(e, &mut |e| {
        found |= match &e.kind {
            K::Name(n) => n == name,
            K::Address(place)
            | K::Borrow { place, .. }
            | K::Move { place }
            | K::Measure { place, .. }
            | K::Resize { place, .. } => place.root == name,
            _ => false,
        };
    });
    found
}

struct Constructed<'a> {
    initializers: &'a mut HashMap<String, Initializer>,
    /// The initializers constructors are made of this time.
    enabled: &'a BTreeSet<String>,
    /// The names nothing of the program has: no function, declaration,
    /// global, parameter or variable.
    taken: HashSet<String>,
    /// The initializers that are declined where a variable is filled by
    /// one: what is reported.
    seen: BTreeSet<String>,
}

impl Constructed<'_> {
    /// The initializer `second` runs on the variable `first` binds to
    /// the zero of its record, with nothing else of the variable used.
    fn site(&self, first: &Statement, second: &Statement) -> Option<String> {
        let Statement::Let {
            name,
            value_type,
            value,
            ..
        } = first
        else {
            return None;
        };
        let K::Zero(ty) = value.kind else {
            return None;
        };
        let Statement::Evaluate { value: call } = second else {
            return None;
        };
        let K::Call {
            function,
            arguments,
        } = &call.kind
        else {
            return None;
        };
        let initializer = self.initializers.get(function)?;
        let (object, rest) = arguments.split_first()?;
        let whole = matches!(
            &object.kind,
            K::Borrow { place, value_type }
                if place.root == *name
                    && place.path.is_empty()
                    && *value_type == initializer.borrow
        );
        (ty == ValueType::Aggregate(initializer.of)
            && value_type.is_none_or(|stated| stated == ty)
            && whole
            && !rest.iter().any(|argument| uses(argument, name)))
        .then(|| function.clone())
    }

    fn block(&mut self, body: &mut Vec<Statement>) {
        let mut out: Vec<Statement> = Vec::with_capacity(body.len());
        for mut statement in std::mem::take(body) {
            for inner in bodies_mut(&mut statement) {
                self.block(inner);
            }
            let made = out.last().and_then(|before| self.site(before, &statement));
            let Some(initializer) = made else {
                out.push(statement);
                continue;
            };
            if self.initializers[&initializer].declined.is_some() {
                self.seen.insert(initializer.clone());
            }
            if !self.enabled.contains(&initializer) {
                out.push(statement);
                continue;
            }
            let constructor = self.constructor(&initializer);
            let (
                Some(Statement::Let { value, .. }),
                Statement::Evaluate {
                    value:
                        Expression {
                            kind: K::Call { mut arguments, .. },
                            span,
                        },
                },
            ) = (out.last_mut(), statement)
            else {
                unreachable!("a site is a binding and a call");
            };
            arguments.remove(0);
            *value = Expression::new(
                K::Call {
                    function: constructor,
                    arguments,
                },
                span,
            );
        }
        *body = out;
    }

    /// The name of the constructor made of `initializer`.
    fn constructor(&mut self, initializer: &str) -> String {
        if let Some(name) = &self.initializers[initializer].constructor {
            return name.clone();
        }
        let mut name = format!("{initializer}_new");
        while !self.taken.insert(name.clone()) {
            name.push('_');
        }
        self.initializers
            .get_mut(initializer)
            .expect("an initializer")
            .constructor = Some(name.clone());
        name
    }
}

/// `program` with constructors made of the initializers in `enabled`
/// and each variable they fill bound to what one gives; and the
/// declined initializers that fill a variable.
fn attempt(
    program: &Program,
    read: &Filling,
    initializers: &mut HashMap<String, Initializer>,
    enabled: &BTreeSet<String>,
) -> (Program, BTreeSet<String>, BTreeSet<String>) {
    for initializer in initializers.values_mut() {
        initializer.constructor = None;
    }
    let mut made = program.clone();
    let mut constructed = Constructed {
        initializers,
        enabled,
        taken: read.taken.clone(),
        seen: BTreeSet::new(),
    };
    for f in &mut made.functions {
        constructed.block(&mut f.body);
    }
    let Constructed { taken, seen, .. } = constructed;
    let mut constructors: Vec<(&String, &Initializer)> = initializers
        .iter()
        .filter(|(_, i)| i.constructor.is_some())
        .collect();
    constructors.sort_by(|a, b| a.0.cmp(b.0));
    let used: BTreeSet<String> = constructors.iter().map(|(n, _)| (*n).clone()).collect();
    let mut members = read.members.clone();
    for (initializer, made_by) in constructors {
        let Some(&at) = read.named.get(initializer) else {
            continue;
        };
        let f = &made.functions[at];
        let parameters: Vec<Parameter> = f.parameters[1..].to_vec();
        let span = f.span;
        let record = ValueType::Aggregate(made_by.of);
        // A name no parameter has and nothing the program calls or
        // names everywhere has, the constructors among them.
        let mut value = String::from("made");
        while parameters.iter().any(|p| p.name == value) || taken.contains(&value) {
            value.push('_');
        }
        let read_name = |name: &str| Expression::new(K::Name(name.to_string()), Span::EMPTY);
        let mut arguments = vec![Expression::new(
            K::Borrow {
                place: Place {
                    root: value.clone(),
                    path: vec![],
                },
                value_type: made_by.borrow,
            },
            Span::EMPTY,
        )];
        arguments.extend(parameters.iter().map(|p| read_name(&p.name)));
        let body = vec![
            Statement::Let {
                name: value.clone(),
                value_type: Some(record),
                value: Expression::new(K::Zero(record), Span::EMPTY),
                span: Span::EMPTY,
            },
            Statement::Evaluate {
                value: Expression::new(
                    K::Call {
                        function: initializer.clone(),
                        arguments,
                    },
                    Span::EMPTY,
                ),
            },
            // A value with a finalizer is moved out to the caller, whose
            // variable ends it.
            Statement::Return {
                value: if read.finalized.contains(&made_by.of) {
                    Expression::new(
                        K::Move {
                            place: Place {
                                root: value.clone(),
                                path: vec![],
                            },
                        },
                        Span::EMPTY,
                    )
                } else {
                    read_name(&value)
                },
            },
        ];
        let function = made_by
            .constructor
            .clone()
            .expect("a constructor that is used");
        let names = members.entry(made_by.of).or_default();
        let mut name = String::from("new");
        let mut n = 1;
        while names.contains(&name) {
            n += 1;
            name = format!("new_{n}");
        }
        names.insert(name.clone());
        made.members.push(Member {
            of: made_by.of,
            function: function.clone(),
            name,
            role: MemberRole::Constructor,
        });
        made.functions.push(Function {
            name: function,
            parameters,
            return_type: record,
            body,
            span,
        });
    }
    (made, used, seen)
}

/// Why no constructor is made of the initializer `at`, a function of
/// `program`, of `of` whose first parameter is `first`, where one is not.
/// What holds an owner is read from `owners`, found once for the
/// program, at any depth.
fn declined(
    program: &Program,
    read: &Filling,
    owners: &Owners,
    held: &HashSet<(usize, usize)>,
    at: usize,
    of: TypeId,
    first: ValueType,
) -> Option<FallbackReason> {
    let f = &program.functions[at];
    let fills = matches!(
        first,
        ValueType::Reference(id) if matches!(
            program.definition(id),
            Some(TypeDefinition::Access {
                target,
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            }) if *target == ValueType::Aggregate(of)
        )
    );
    let plain = f.parameters[1..]
        .iter()
        .all(|p| p.kind == ParameterKind::Positional && p.default.is_none());
    let owner = |ty: ValueType| owners.holds_owner(ty);
    if !fills || !plain || f.return_type != ValueType::Unit {
        Some(FallbackReason::InitializerShape)
    } else if !held.contains(&(at, 0)) {
        // The value filled is the constructor's own variable, which
        // ends when the constructor returns.
        Some(FallbackReason::BorrowKept)
    } else if owner(ValueType::Aggregate(of)) && !read.finalized.contains(&of) {
        // What holds an owner is moved, and only what has a finalizer
        // is moved out of the variable a function returns.
        Some(FallbackReason::OwnerHeld)
    } else if f.parameters[1..].iter().any(|p| owner(p.value_type)) {
        Some(FallbackReason::OwnerTaken)
    } else {
        None
    }
}

/// See [`Program::construct`].
pub(crate) fn run(program: &mut Program) -> Vec<Fallback> {
    let mut read = Filling {
        named: HashMap::new(),
        finalized: HashSet::new(),
        members: HashMap::new(),
        taken: HashSet::new(),
    };
    for (at, f) in program.functions.iter().enumerate() {
        read.named.entry(f.name.clone()).or_insert(at);
        read.taken.insert(f.name.clone());
        read.taken
            .extend(f.parameters.iter().map(|p| p.name.clone()));
        each_statement(&f.body, &mut |statement| {
            if let Statement::Let { name, .. } | Statement::ForEach { name, .. } = statement {
                read.taken.insert(name.clone());
            }
        });
    }
    each_statement(&program.body, &mut |statement| {
        if let Statement::Let { name, .. } | Statement::ForEach { name, .. } = statement {
            read.taken.insert(name.clone());
        }
    });
    read.taken
        .extend(program.declarations.iter().map(|d| d.name.clone()));
    read.taken
        .extend(program.globals.iter().map(|g| g.name.clone()));
    for m in &program.members {
        if m.role == MemberRole::Finalizer {
            read.finalized.insert(m.of);
        }
        read.members.entry(m.of).or_default().insert(m.name.clone());
    }
    // The initializers that take a borrow first, which a variable they
    // fill is passed: the others fill none.
    let stated: Vec<(&Member, usize, ValueType)> = program
        .members
        .iter()
        .filter(|m| m.role == MemberRole::Initializer)
        .filter_map(|m| {
            let at = *read.named.get(&m.function)?;
            let first = program.functions[at].parameters.first()?.value_type;
            matches!(first, ValueType::Reference(_)).then_some((m, at, first))
        })
        .collect();
    let held =
        crate::confined::held_for_the_call(program, stated.iter().map(|(_, at, _)| (*at, 0)));
    let owners = Owners::new(program);
    let mut initializers: HashMap<String, Initializer> = HashMap::new();
    for &(m, at, first) in &stated {
        initializers
            .entry(m.function.clone())
            .or_insert_with(|| Initializer {
                of: m.of,
                borrow: first,
                name: m.name.clone(),
                declined: declined(program, &read, &owners, &held, at, m.of, first),
                constructor: None,
            });
    }
    if initializers.is_empty() {
        return vec![];
    }
    let fallback = |initializer: &str, by: &Initializer, reason| Fallback {
        function: initializer.to_string(),
        name: by.name.clone(),
        reason,
    };
    let enabled: BTreeSet<String> = initializers
        .iter()
        .filter(|(_, i)| i.declined.is_none())
        .map(|(n, _)| n.clone())
        .collect();
    let (made, used, seen) = attempt(program, &read, &mut initializers, &enabled);
    let mut fallbacks: Vec<Fallback> = seen
        .iter()
        .map(|n| {
            let by = &initializers[n];
            fallback(n, by, by.declined.expect("declined"))
        })
        .collect();
    if used.is_empty() {
        return fallbacks;
    }
    if made.check().is_ok() {
        *program = made;
        return fallbacks;
    }
    // Otherwise each is kept only if the program checks with it and
    // those kept before, in the order of their names.
    let mut kept = BTreeSet::new();
    let mut last: Option<Program> = None;
    let mut unchecked = BTreeSet::new();
    for initializer in used {
        let mut trial = kept.clone();
        trial.insert(initializer.clone());
        let (made, _, _) = attempt(program, &read, &mut initializers, &trial);
        if made.check().is_ok() {
            kept = trial;
            last = Some(made);
        } else {
            unchecked.insert(initializer);
        }
    }
    // No program is known to reach this: what `declined` asks of an
    // initializer and of the variables it would make is meant to be all
    // the checker holds the made program to. The check stays as a guard,
    // so that a gap between the two leaves the initializer called, and
    // says so, rather than giving a program that does not check.
    for initializer in &unchecked {
        fallbacks.push(fallback(
            initializer,
            &initializers[initializer],
            FallbackReason::ConstructorUnchecked,
        ));
    }
    if let Some(made) = last {
        *program = made;
    }
    fallbacks
}
