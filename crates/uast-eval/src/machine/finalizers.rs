use std::collections::HashMap;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Place, Program, Statement, TypeId, ValueType,
};

/// A variable of a scope: where it holds a record with a finalizer, the
/// name of the borrow of it its finalizer is given, which nothing else
/// is named, and the record; and the variable's own name.
type Held = (Option<(String, TypeId)>, String);

/// Writes out the calls of finalizers that a program's types state:
/// each variable of a function that holds a record with a finalizer has
/// it run where the variable's life ends.
struct Finalizers {
    /// The finalizer of each record that has one: the function, and the
    /// type of the borrow it takes.
    of: HashMap<TypeId, (String, ValueType)>,
    /// What a call of each name gives: a function's, defined or
    /// declared, or an interface method's, whose calls are made calls
    /// of functions after this.
    returns: HashMap<String, ValueType>,
    /// The variables, by scope, innermost last: those that hold such
    /// records, and the others, which may hide them.
    scopes: Vec<Vec<Held>>,
    /// The loops around the statement, innermost last: each one's label
    /// and how many scopes are open outside its body.
    loops: Vec<(Option<String>, usize)>,
    /// What the function being rewritten returns.
    returning: ValueType,
    /// How many bindings have been made up, for their names.
    made: usize,
}

/// `program` with the finalizer of each record run where a variable that
/// holds one ends: at the end of its scope, in the reverse of the order
/// the scope's variables were bound, and before a `Return`, `Break` or
/// `Continue` that leaves the scope, after the value returned is
/// computed.
pub(crate) fn run(program: &mut Program) {
    // Each function by its name, the first of each, found once for every
    // finalizer.
    let mut functions = HashMap::with_capacity(program.functions.len());
    for function in &program.functions {
        functions.entry(function.name.as_str()).or_insert(function);
    }
    let of: HashMap<TypeId, (String, ValueType)> = program
        .members
        .iter()
        .filter(|m| m.role == uast_semantic::MemberRole::Finalizer)
        .filter_map(|m| {
            let function = functions.get(m.function.as_str())?;
            Some((
                m.of,
                (m.function.clone(), function.parameters.first()?.value_type),
            ))
        })
        .collect();
    if of.is_empty() {
        return;
    }
    let mut finalizers = Finalizers {
        of,
        returns: program.returns(),
        scopes: vec![],
        loops: vec![],
        returning: ValueType::Unit,
        made: 0,
    };
    for f in &mut program.functions {
        finalizers.returning = f.return_type;
        f.body = finalizers.block(std::mem::take(&mut f.body));
    }
}

impl Finalizers {
    /// The record with a finalizer a `Let` of `value` as `stated` binds.
    /// A record is made by a call, written out, the zero of its type or
    /// read from memory: anything else that gives one reads a variable
    /// or a part of one, which the checker refuses as a copy.
    fn held(&self, stated: Option<ValueType>, value: &Expression) -> Option<TypeId> {
        let ty = stated.or(match &value.kind {
            K::Call { function, .. } => self.returns.get(function).copied(),
            K::CallAddress { return_type, .. } => Some(*return_type),
            K::Record { value_type, .. } | K::Load { value_type, .. } => Some(*value_type),
            K::Zero(ty) => Some(*ty),
            _ => None,
        })?;
        match ty {
            ValueType::Aggregate(id) if self.of.contains_key(&id) => Some(id),
            _ => None,
        }
    }

    /// The finalizers of the variables of the scopes from `from` on, the
    /// last bound first, but for the one whose borrow is `moved`, which
    /// its function gives to its caller.
    fn ends(&self, from: usize, moved: Option<&str>) -> Vec<Statement> {
        self.scopes[from..]
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .filter_map(|(held, _)| held.as_ref())
            .filter(|(borrow, _)| moved != Some(borrow.as_str()))
            .map(|(borrow, id)| Statement::Evaluate {
                value: Expression::new(
                    K::Call {
                        function: self.of[id].0.clone(),
                        arguments: vec![Expression::new(K::Name(borrow.clone()), Span::EMPTY)],
                    },
                    Span::EMPTY,
                ),
            })
            .collect()
    }

    fn block(&mut self, body: Vec<Statement>) -> Vec<Statement> {
        use Statement as S;
        self.scopes.push(vec![]);
        let depth = self.scopes.len() - 1;
        let mut out = vec![];
        let mut left = false;
        for statement in body {
            left = matches!(
                statement,
                S::Return { .. } | S::Break { .. } | S::Continue { .. }
            );
            match statement {
                S::Let {
                    name,
                    value_type,
                    value,
                    span,
                } => {
                    let held = self.held(value_type, &value);
                    out.push(S::Let {
                        name: name.clone(),
                        value_type,
                        value,
                        span,
                    });
                    if let Some(id) = held {
                        // The variable is ended by a borrow of it taken
                        // here, where its name is its own: a variable
                        // bound later in a scope inside may have the
                        // same name.
                        self.made += 1;
                        let borrow = format!("$ended.{}", self.made);
                        let value_type = self.of[&id].1;
                        out.push(S::Let {
                            name: borrow.clone(),
                            value_type: Some(value_type),
                            value: Expression::new(
                                K::Borrow {
                                    place: Place {
                                        root: name.clone(),
                                        path: vec![],
                                    },
                                    value_type,
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        });
                        self.scopes[depth].push((Some((borrow, id)), name));
                    } else {
                        self.scopes[depth].push((None, name));
                    }
                }
                S::If {
                    condition,
                    then_body,
                    else_body,
                } => out.push(S::If {
                    condition,
                    then_body: self.block(then_body),
                    else_body: self.block(else_body),
                }),
                S::While {
                    condition,
                    body,
                    label,
                } => {
                    self.loops.push((label.clone(), self.scopes.len()));
                    let body = self.block(body);
                    self.loops.pop();
                    out.push(S::While {
                        condition,
                        body,
                        label,
                    });
                }
                S::Return { value } => {
                    // A variable moved out of is the caller's to end:
                    // the innermost of its name, which may be one that
                    // holds no such record and hides one that does.
                    let moved = match &value.kind {
                        K::Move { place } if place.path.is_empty() => self
                            .scopes
                            .iter()
                            .rev()
                            .flat_map(|scope| scope.iter().rev())
                            .find(|(_, name)| *name == place.root)
                            .and_then(|(held, _)| held.as_ref())
                            .map(|(borrow, _)| borrow.clone()),
                        _ => None,
                    };
                    let ends = self.ends(0, moved.as_deref());
                    if ends.is_empty() {
                        out.push(S::Return { value });
                        continue;
                    }
                    // The value is computed while the variables live.
                    self.made += 1;
                    let kept = format!("$returned.{}", self.made);
                    let span = value.span;
                    out.push(S::Let {
                        name: kept.clone(),
                        value_type: (self.returning != ValueType::Unit).then_some(self.returning),
                        value,
                        span,
                    });
                    out.extend(ends);
                    out.push(S::Return {
                        value: Expression::new(K::Name(kept), span),
                    });
                }
                S::Break { ref label } | S::Continue { ref label } => {
                    let from = self
                        .loops
                        .iter()
                        .rev()
                        .find(|(of, _)| label.is_none() || of == label)
                        .map_or(depth, |(_, from)| *from);
                    out.extend(self.ends(from, None));
                    out.push(statement);
                }
                other => out.push(other),
            }
        }
        if !left {
            out.extend(self.ends(depth, None));
        }
        self.scopes.pop();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uast_semantic::{
        Declaration, DeclarationKind, Field, Function, Hold, Member, MemberRole, Parameter,
        TypeDefinition,
    };

    /// A variable whose type is not stated, bound to what a function the
    /// program only declares gives, is ended as one bound to what a
    /// function it defines gives.
    #[test]
    fn what_a_declared_function_gives_is_ended() {
        let tag = ValueType::Aggregate(TypeId(0));
        let writing = ValueType::Reference(TypeId(1));
        let mut program = Program {
            types: vec![
                TypeDefinition::Record {
                    name: "tag".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: ValueType::Boolean,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: tag,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
            ],
            declarations: vec![Declaration {
                name: "tag_make".into(),
                parameters: vec![],
                return_type: tag,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            }],
            functions: vec![
                Function {
                    name: "tag_end".into(),
                    parameters: vec![Parameter::new("t", writing, Span::EMPTY)],
                    return_type: ValueType::Unit,
                    body: vec![],
                    span: Span::EMPTY,
                },
                Function {
                    name: "body".into(),
                    parameters: vec![],
                    return_type: ValueType::Unit,
                    body: vec![Statement::Let {
                        name: "t".into(),
                        value_type: None,
                        value: Expression::new(
                            K::Call {
                                function: "tag_make".into(),
                                arguments: vec![],
                            },
                            Span::EMPTY,
                        ),
                        span: Span::EMPTY,
                    }],
                    span: Span::EMPTY,
                },
            ],
            members: vec![Member {
                of: TypeId(0),
                function: "tag_end".into(),
                name: "end".into(),
                role: MemberRole::Finalizer,
            }],
            ..Program::default()
        };
        program.check().expect("checks");
        run(&mut program);
        let body = &program.functions[1].body;
        assert_eq!(body.len(), 3, "{body:?}");
        assert!(
            matches!(
                &body[2],
                Statement::Evaluate { value }
                    if matches!(&value.kind, K::Call { function, .. } if function == "tag_end")
            ),
            "{body:?}"
        );
    }

    /// `count` records, each with a finalizer, the function of each
    /// after `count` others, and `last`, which binds a value of the last
    /// record.
    fn finalized_after_many(count: u32) -> Program {
        let mut program = Program::default();
        for i in 0..count {
            program.types.push(TypeDefinition::Record {
                name: format!("r{i}"),
                fields: vec![Field {
                    name: "id".into(),
                    value_type: ValueType::Boolean,
                }],
                overlapping: false,
                span: Span::EMPTY,
            });
            program.types.push(TypeDefinition::Access {
                target: ValueType::Aggregate(TypeId(2 * i)),
                hold: Hold::Borrowed { mutable: true },
                nullable: false,
            });
            program.functions.push(Function {
                name: format!("f_{i:06}"),
                parameters: vec![],
                return_type: ValueType::Unit,
                body: vec![],
                span: Span::EMPTY,
            });
            program.members.push(Member {
                of: TypeId(2 * i),
                function: format!("e_{i:06}"),
                name: "end".into(),
                role: MemberRole::Finalizer,
            });
        }
        for i in 0..count {
            program.functions.push(Function {
                name: format!("e_{i:06}"),
                parameters: vec![Parameter::new(
                    "t",
                    ValueType::Reference(TypeId(2 * i + 1)),
                    Span::EMPTY,
                )],
                return_type: ValueType::Unit,
                body: vec![],
                span: Span::EMPTY,
            });
        }
        let last = ValueType::Aggregate(TypeId(2 * (count - 1)));
        program.functions.push(Function {
            name: "last".into(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: vec![Statement::Let {
                name: "t".into(),
                value_type: Some(last),
                value: Expression::new(K::Zero(last), Span::EMPTY),
                span: Span::EMPTY,
            }],
            span: Span::EMPTY,
        });
        program
    }

    /// The function of each finalizer is found by its name in an index of
    /// the functions made once, not by a scan of the functions for each
    /// finalizer: with 1000 and with 4000 records, each with a finalizer
    /// whose function follows as many others, the finalizers of four
    /// times as many are written out in less than eight times as long,
    /// where a scan for each would take sixteen. Each size is timed as
    /// the least of three runs, the two sizes in turn.
    #[test]
    fn the_function_of_each_of_many_finalizers_is_found_in_time_near_linear_in_them() {
        let small = finalized_after_many(3);
        small.check().expect("checks");
        let mut ended = small.clone();
        run(&mut ended);
        let body = &ended.functions.last().expect("last").body;
        assert!(
            matches!(
                body.last(),
                Some(Statement::Evaluate { value })
                    if matches!(&value.kind, K::Call { function, .. } if function == "e_000002")
            ),
            "{body:?}"
        );
        let running = |program: &Program| {
            let mut program = program.clone();
            let started = std::time::Instant::now();
            run(&mut program);
            started.elapsed()
        };
        let (few, many) = (finalized_after_many(1000), finalized_after_many(4000));
        let (mut least_few, mut least_many) = (std::time::Duration::MAX, std::time::Duration::MAX);
        for _ in 0..3 {
            least_few = least_few.min(running(&few));
            least_many = least_many.min(running(&many));
        }
        assert!(
            least_many < least_few * 8,
            "4000 finalizers took {least_many:?}, 1000 {least_few:?}"
        );
    }
}
