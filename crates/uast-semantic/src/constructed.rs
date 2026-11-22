//! Values made by their initializers: a variable bound to the zero of a
//! record and then filled by the record's
//! [`Initializer`](crate::MemberRole::Initializer) is bound to what a
//! function that does both gives, a
//! [`Constructor`](crate::MemberRole::Constructor) of the record.
use crate::initializer::Initializer;
use crate::names::{bodies_mut, each};
use crate::{
    Expression, ExpressionKind as K, Function, Hold, Member, MemberRole, Parameter, ParameterKind,
    Place, Program, Statement, TypeDefinition, ValueType,
};
use std::collections::{HashMap, HashSet};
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

struct Constructed {
    initializers: HashMap<String, Initializer>,
    /// The names of the program's functions, declarations and globals.
    taken: HashSet<String>,
}

impl Constructed {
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

/// See [`Program::construct`].
pub(crate) fn run(program: &mut Program) {
    let mut named: HashMap<&str, usize> = HashMap::new();
    for (at, f) in program.functions.iter().enumerate() {
        named.entry(f.name.as_str()).or_insert(at);
    }
    let stated: Vec<(&Member, usize)> = program
        .members
        .iter()
        .filter(|m| m.role == MemberRole::Initializer)
        .filter_map(|m| Some((m, *named.get(m.function.as_str())?)))
        .collect();
    // The value filled is the constructor's own variable, which ends
    // when the constructor returns: the initializer holds the borrow of
    // it for the call alone, or nothing is made of it.
    let held = crate::confined::held_for_the_call(program, stated.iter().map(|(_, at)| (*at, 0)));
    let initializers: HashMap<String, Initializer> = stated
        .iter()
        .filter(|(_, at)| held.contains(&(*at, 0)))
        .filter_map(|&(m, at)| {
            let f = &program.functions[at];
            let (first, rest) = f.parameters.split_first()?;
            let ValueType::Reference(id) = first.value_type else {
                return None;
            };
            let fills = matches!(
                program.definition(id),
                Some(TypeDefinition::Access {
                    target,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                }) if *target == ValueType::Aggregate(m.of)
            );
            let plain = rest
                .iter()
                .all(|p| p.kind == ParameterKind::Positional && p.default.is_none());
            (fills && plain && f.return_type == ValueType::Unit).then(|| {
                (
                    m.function.clone(),
                    Initializer {
                        of: m.of,
                        borrow: first.value_type,
                        constructor: None,
                    },
                )
            })
        })
        .collect();
    if initializers.is_empty() {
        return;
    }
    let mut made = program.clone();
    let mut constructed = Constructed {
        initializers,
        taken: made
            .functions
            .iter()
            .map(|f| f.name.clone())
            .chain(made.declarations.iter().map(|d| d.name.clone()))
            .chain(made.globals.iter().map(|g| g.name.clone()))
            .collect(),
    };
    for f in &mut made.functions {
        constructed.block(&mut f.body);
    }
    let taken = constructed.taken;
    let mut constructors: Vec<(String, Initializer)> = constructed
        .initializers
        .into_iter()
        .filter(|(_, i)| i.constructor.is_some())
        .collect();
    if constructors.is_empty() {
        return;
    }
    constructors.sort_by(|a, b| a.0.cmp(&b.0));
    for (initializer, made_by) in constructors {
        let Some(f) = made.functions.iter().find(|f| f.name == initializer) else {
            continue;
        };
        let parameters: Vec<Parameter> = f.parameters[1..].to_vec();
        let span = f.span;
        let record = ValueType::Aggregate(made_by.of);
        // A name no parameter has and nothing the program calls or
        // names everywhere has, the constructors among them.
        let mut value = String::from("made");
        while parameters.iter().any(|p| p.name == value) || taken.contains(&value) {
            value.push('_');
        }
        let read = |name: &str| Expression::new(K::Name(name.to_string()), Span::EMPTY);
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
        arguments.extend(parameters.iter().map(|p| read(&p.name)));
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
                        function: initializer,
                        arguments,
                    },
                    Span::EMPTY,
                ),
            },
            // A value with a finalizer is moved out to the caller, whose
            // variable ends it.
            Statement::Return {
                value: if made.finalizer(made_by.of).is_some() {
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
                    read(&value)
                },
            },
        ];
        let function = made_by.constructor.expect("a constructor that is used");
        let mut name = String::from("new");
        let mut n = 1;
        while made
            .members
            .iter()
            .any(|m| m.of == made_by.of && m.name == name)
        {
            n += 1;
            name = format!("new_{n}");
        }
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
    if made.check().is_ok() {
        *program = made;
    }
}
