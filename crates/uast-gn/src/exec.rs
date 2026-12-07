//! Running statements and evaluating expressions of a GN syntax tree.
use crate::{
    AssignOp, BinaryOp, Error, NodeKind, frame::Frame, loader::Loader, parsed_file::ParsedFile,
    scope::Scope, syntax::kind_of, value::Value,
};
use std::rc::Rc;
use uast_core::NodeId;

/// The kind of node `id` of `file`.
pub(crate) fn kind(file: &ParsedFile, id: NodeId) -> NodeKind {
    kind_of(&file.tree, id).expect("every node of a GN tree has a kind")
}

/// The children of `id` that are neither comments nor punctuation.
pub(crate) fn parts(file: &ParsedFile, id: NodeId) -> Vec<NodeId> {
    file.tree
        .node(id)
        .children
        .iter()
        .copied()
        .filter(|&k| !matches!(kind(file, k), NodeKind::Comment | NodeKind::Punctuation))
        .collect()
}

/// The source text of node `id`.
pub(crate) fn text(file: &ParsedFile, id: NodeId) -> &str {
    let span = file.tree.node(id).span;
    &file.source[span.start as usize..span.end as usize]
}

/// One step from a variable into its value, on the left of an assignment.
enum Step {
    Member(String),
    Index(usize),
}

impl Loader<'_> {
    /// What reading `name` at `id`, which is not defined, gives. For
    /// another platform it is unknown, with a note, as a value only that
    /// platform's machine could give is: Chromium reads
    /// `chrome_32_version_code` for every 64-bit Android, though riscv64's
    /// version file never defines it. On this machine it is an error.
    pub(crate) fn undefined_read(
        &mut self,
        frame: &Frame,
        id: NodeId,
        name: &str,
    ) -> Result<Value, Error> {
        if !self.settings.elsewhere {
            return Err(self.error_at(frame, id, format!("{name} is not defined")));
        }
        self.note_unknown(
            frame,
            id,
            &format!("{name} is not defined for this platform: going on without it"),
        );
        Ok(Value::unknown(
            &format!("{name}, which no build file defines for this platform"),
            None,
        ))
    }

    /// That `name`, changed at `id`, is not defined. For another platform
    /// the `BUILD.gn` is left out as one whose assert fails is.
    pub(crate) fn undefined(&mut self, frame: &Frame, id: NodeId, message: String) -> Error {
        let error = self.error_at(frame, id, message);
        if self.settings.elsewhere {
            self.left_out = Some(format!("stops at {error}"));
        }
        error
    }

    pub(crate) fn error_at(&self, frame: &Frame, id: NodeId, message: impl Into<String>) -> Error {
        let start = frame.file.tree.node(id).span.start as usize;
        Error::at(&frame.file.name, &frame.file.source, start, message)
    }

    /// Runs the statements of a file or block node.
    pub(crate) fn exec_statements(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
    ) -> Result<(), Error> {
        for statement in parts(&frame.file, id) {
            self.exec_statement(frame, scope, statement)?;
        }
        Ok(())
    }

    fn exec_statement(&mut self, frame: &Frame, scope: &Scope, id: NodeId) -> Result<(), Error> {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || match kind(&frame.file, id) {
            NodeKind::Assignment => self.assign(frame, scope, id),
            NodeKind::Call => self.call(frame, scope, id).map(|_| ()),
            NodeKind::Condition => self.condition(frame, scope, id),
            other => {
                Err(self.error_at(frame, id, format!("a {} is not a statement", other.name())))
            }
        })
    }

    fn condition(&mut self, frame: &Frame, scope: &Scope, id: NodeId) -> Result<(), Error> {
        let parts = parts(&frame.file, id);
        // if, test, then, [else, otherwise]
        let test = parts[1];
        // Why the condition is not known, when neither it nor the machine
        // says which way it goes.
        let mut unanswered = None;
        let truth = match self.eval(frame, scope, test)? {
            Value::Bool(b) => b,
            // What the machine could not say goes the way the machine
            // would, or, with no answer, the way a "no" would.
            Value::Unknown(u) => {
                let machine = matches!(u.machine, Some(Value::Bool(true)));
                if u.machine.is_none() {
                    self.note_unknown(frame, test, &format!("a condition on it: {}", u.why));
                    unanswered = Some(u.why.clone());
                }
                machine
            }
            other => {
                return Err(self.error_at(
                    frame,
                    test,
                    format!("a condition must be a boolean, not a {}", other.type_name()),
                ));
            }
        };
        if truth {
            self.exec_statements(frame, scope, parts[2])
        } else {
            if let Some(&otherwise) = parts.get(4) {
                match kind(&frame.file, otherwise) {
                    NodeKind::Condition => self.condition(frame, scope, otherwise)?,
                    _ => self.exec_statements(frame, scope, otherwise)?,
                }
            }
            // What the branch not taken would have defined, and nothing
            // did, is unknown rather than missing: Apple's modules.gni
            // sets `bucket` where the SDK's Xcode version is at least one
            // it names, and reads it after.
            if let Some(why) = unanswered {
                let mut names = vec![];
                assigned_names(&frame.file, parts[2], &mut names);
                for name in names {
                    if scope.get(&name).is_none() {
                        let why = format!("{name}, set only where a condition holds: {why}");
                        self.note_unknown(frame, test, &why);
                        scope.set(&name, Value::unknown(&why, None));
                    }
                }
            }
            Ok(())
        }
    }

    fn assign(&mut self, frame: &Frame, scope: &Scope, id: NodeId) -> Result<(), Error> {
        let parts = parts(&frame.file, id);
        let (target, value) = (parts[0], parts[2]);
        let Some(op) = AssignOp::from_text(text(&frame.file, parts[1])) else {
            return Err(self.error_at(frame, parts[1], "this is not an assignment operator"));
        };
        let value = self.eval(frame, scope, value)?;
        // The variable and the steps into it.
        let mut steps = vec![];
        let mut node = target;
        loop {
            match kind(&frame.file, node) {
                NodeKind::Identifier => break,
                NodeKind::ScopeAccess => {
                    let p = self::parts(&frame.file, node);
                    steps.push(Step::Member(text(&frame.file, p[1]).to_string()));
                    node = p[0];
                }
                NodeKind::ArrayAccess => {
                    let p = self::parts(&frame.file, node);
                    let index = match self.eval(frame, scope, p[1])? {
                        Value::Int(i) if i >= 0 => i as usize,
                        other => {
                            return Err(self.error_at(
                                frame,
                                p[1],
                                format!("an index must be a nonnegative integer, not {other}"),
                            ));
                        }
                    };
                    steps.push(Step::Index(index));
                    node = p[0];
                }
                _ => return Err(self.error_at(frame, node, "this cannot be assigned to")),
            }
        }
        steps.reverse();
        let name = text(&frame.file, node).to_string();
        if steps.is_empty() && op == AssignOp::Set {
            scope.set(&name, value);
            return Ok(());
        }
        let mut current = match scope.get_own(&name).or_else(|| scope.get(&name)) {
            Some(v) => v,
            None if steps.is_empty() => {
                return Err(self.undefined(
                    frame,
                    node,
                    format!("{name} is not defined, so {op} cannot change it"),
                ));
            }
            None => return Err(self.undefined(frame, node, format!("{name} is not defined"))),
        };
        let mut slot = &mut current;
        for step in &steps {
            slot = match (step, slot) {
                (Step::Member(m), Value::Scope(members, _)) => {
                    let members = Rc::make_mut(members);
                    if !members.contains_key(m.as_str()) {
                        if op != AssignOp::Set {
                            return Err(self.error_at(
                                frame,
                                target,
                                format!("{name} has no {m} for {op} to change"),
                            ));
                        }
                        members.insert(Rc::from(m.as_str()), Value::None);
                    }
                    members.get_mut(m.as_str()).expect("inserted")
                }
                (Step::Index(i), Value::List(items)) => {
                    let len = items.len();
                    Rc::make_mut(items).get_mut(*i).ok_or_else(|| {
                        self.error_at(frame, target, format!("index {i} is past the end ({len})"))
                    })?
                }
                (_, other) => {
                    return Err(self.error_at(
                        frame,
                        target,
                        format!("a {} has no members or items", other.type_name()),
                    ));
                }
            };
        }
        *slot = match op {
            AssignOp::Set => value,
            AssignOp::Add => self.add(frame, id, std::mem::take(slot), value)?,
            AssignOp::Sub => self.subtract(frame, id, std::mem::take(slot), value)?,
        };
        scope.set(&name, current);
        Ok(())
    }

    pub(crate) fn add(
        &self,
        frame: &Frame,
        id: NodeId,
        a: Value,
        b: Value,
    ) -> Result<Value, Error> {
        Ok(match (a, b) {
            // An unknown added to a list: when the machine's answer is a
            // list, its items, each unknown; otherwise one more item. The
            // target settles each to the machine's answer or leaves it
            // out. Anything else made from an unknown is unknown.
            (Value::List(mut a), Value::Unknown(u)) => {
                let items = Rc::make_mut(&mut a);
                match &u.machine {
                    Some(Value::List(answer)) => items.extend(
                        answer
                            .iter()
                            .map(|i| Value::unknown(&u.why, Some(i.clone()))),
                    ),
                    _ => items.push(Value::Unknown(u)),
                }
                Value::List(a)
            }
            (a, b) if matches!(a, Value::Unknown(_)) || matches!(b, Value::Unknown(_)) => {
                return Ok(self.unknown_of(&[&a, &b], |this, m| {
                    this.add(frame, id, m[0].clone(), m[1].clone())
                }));
            }
            (Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_add(b)),
            (Value::Str(a), Value::Str(b)) => Value::str(&format!("{a}{b}")),
            (Value::Str(a), Value::Int(b)) => Value::str(&format!("{a}{b}")),
            (Value::Int(a), Value::Str(b)) => Value::str(&format!("{a}{b}")),
            (Value::List(mut a), Value::List(b)) => {
                Rc::make_mut(&mut a).extend(b.iter().cloned());
                Value::List(a)
            }
            (
                Value::List(mut a),
                b @ (Value::Str(_) | Value::Int(_) | Value::Bool(_) | Value::Scope(..)),
            ) => {
                Rc::make_mut(&mut a).push(b);
                Value::List(a)
            }
            (a, b) => {
                return Err(self.error_at(
                    frame,
                    id,
                    format!(
                        "a {} and a {} cannot be added",
                        a.type_name(),
                        b.type_name()
                    ),
                ));
            }
        })
    }

    /// Takes every `item` out of `items`: an unknown item goes when the
    /// machine's answer is `item`. That `item` is in none of them is an
    /// error, unless one is unknown with no answer, which might be it.
    fn remove_item(
        &self,
        frame: &Frame,
        id: NodeId,
        items: &mut Vec<Value>,
        item: &Value,
    ) -> Result<(), Error> {
        let before = items.len();
        items.retain(|i| match i {
            Value::Unknown(u) => u.machine.as_ref() != Some(item),
            i => i != item,
        });
        if items.len() < before {
            return Ok(());
        }
        match items.iter().find_map(|i| match i {
            Value::Unknown(u) if u.machine.is_none() => Some(u.why.clone()),
            _ => None,
        }) {
            Some(why) => {
                self.note_unknown(
                    frame,
                    id,
                    &format!("{item} not found to take away, beside {why}"),
                );
                Ok(())
            }
            None => Err(self.error_at(
                frame,
                id,
                format!("{item} is not in the list it is removed from"),
            )),
        }
    }

    pub(crate) fn subtract(
        &self,
        frame: &Frame,
        id: NodeId,
        a: Value,
        b: Value,
    ) -> Result<Value, Error> {
        Ok(match (a, b) {
            // What cannot be known cannot be taken away: the list stays.
            (a @ Value::List(_), Value::Unknown(u)) => {
                self.note_unknown(frame, id, &format!("nothing taken away for {}", u.why));
                a
            }
            (a, b) if matches!(a, Value::Unknown(_)) || matches!(b, Value::Unknown(_)) => {
                return Ok(self.unknown_of(&[&a, &b], |this, m| {
                    this.subtract(frame, id, m[0].clone(), m[1].clone())
                }));
            }
            (Value::Int(a), Value::Int(b)) => Value::Int(a.wrapping_sub(b)),
            (Value::List(mut a), Value::List(b)) => {
                let items = Rc::make_mut(&mut a);
                for item in b.iter() {
                    if let Value::Unknown(u) = item {
                        self.note_unknown(frame, id, &format!("nothing taken away for {}", u.why));
                        continue;
                    }
                    self.remove_item(frame, id, items, item)?;
                }
                Value::List(a)
            }
            (Value::List(mut a), item @ (Value::Str(_) | Value::Int(_) | Value::Bool(_))) => {
                self.remove_item(frame, id, Rc::make_mut(&mut a), &item)?;
                Value::List(a)
            }
            (a, b) => {
                return Err(self.error_at(
                    frame,
                    id,
                    format!(
                        "a {} cannot be taken from a {}",
                        b.type_name(),
                        a.type_name()
                    ),
                ));
            }
        })
    }

    /// The value of the variable `name`: from the scope chain, else one of
    /// the per-directory built-ins.
    pub(crate) fn lookup(&self, frame: &Frame, scope: &Scope, name: &str) -> Option<Value> {
        if let Some(v) = scope.get(name) {
            return Some(v);
        }
        let out = &self.toolchains[frame.toolchain].out_dir;
        let rel = frame.dir.trim_start_matches('/').trim_end_matches('/');
        let join = |base: String| {
            if rel.is_empty() {
                base
            } else {
                format!("{base}/{rel}")
            }
        };
        match name {
            "target_gen_dir" => Some(Value::str(&join(format!("{out}/gen")))),
            "target_out_dir" => Some(Value::str(&join(format!("{out}/obj")))),
            _ => None,
        }
    }

    pub(crate) fn eval(
        &mut self,
        frame: &Frame,
        scope: &Scope,
        id: NodeId,
    ) -> Result<Value, Error> {
        if let Some(value) = self.given.remove(&(Rc::as_ptr(&frame.file) as usize, id)) {
            return Ok(value);
        }
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.eval_inner(frame, scope, id))
    }

    fn eval_inner(&mut self, frame: &Frame, scope: &Scope, id: NodeId) -> Result<Value, Error> {
        let file = frame.file.clone();
        match kind(&file, id) {
            NodeKind::Identifier => {
                let name = text(&file, id);
                match self.lookup(frame, scope, name) {
                    Some(value) => Ok(value),
                    None => self.undefined_read(frame, id, name),
                }
            }
            NodeKind::Integer => text(&file, id)
                .parse()
                .map(Value::Int)
                .map_err(|e| self.error_at(frame, id, format!("not an integer: {e}"))),
            NodeKind::Boolean => Ok(Value::Bool(text(&file, id) == "true")),
            NodeKind::String => self.expand(frame, scope, id),
            NodeKind::List => {
                let mut items = vec![];
                for item in parts(&file, id) {
                    items.push(self.eval(frame, scope, item)?);
                }
                Ok(Value::list(items))
            }
            NodeKind::Block => {
                let inner = scope.child();
                self.exec_statements(frame, &inner, id)?;
                Ok(Value::scope(inner.members()))
            }
            NodeKind::Parenthesized => {
                let p = parts(&file, id);
                self.eval(frame, scope, p[0])
            }
            NodeKind::Unary => {
                let p = parts(&file, id);
                match self.eval(frame, scope, p[1])? {
                    Value::Bool(b) => Ok(Value::Bool(!b)),
                    // With no answer from the machine, a condition takes it
                    // as false; its negation is then true, so that `if (!x)`
                    // and the `else` of `if (x)` agree, as Chromium's
                    // mac_sdk.gni needs of `use_system_xcode`.
                    Value::Unknown(u) => Ok(Value::unknown(
                        &u.why,
                        match u.machine {
                            Some(Value::Bool(b)) => Some(Value::Bool(!b)),
                            None => Some(Value::Bool(true)),
                            _ => None,
                        },
                    )),
                    other => Err(self.error_at(
                        frame,
                        id,
                        format!("! needs a boolean, not a {}", other.type_name()),
                    )),
                }
            }
            NodeKind::Binary => self.binary(frame, scope, id),
            NodeKind::ScopeAccess => {
                let p = parts(&file, id);
                let member = text(&file, p[1]);
                match self.eval(frame, scope, p[0])? {
                    Value::Scope(members, caller) => {
                        self.member(&members, caller, member).ok_or_else(|| {
                            self.error_at(frame, p[1], format!("the scope has no {member}"))
                        })
                    }
                    Value::Unknown(u) => Ok(Value::unknown(
                        &u.why,
                        match &u.machine {
                            Some(Value::Scope(members, caller)) => {
                                self.member(members, *caller, member)
                            }
                            _ => None,
                        },
                    )),
                    other => Err(self.error_at(
                        frame,
                        id,
                        format!("a {} has no members", other.type_name()),
                    )),
                }
            }
            NodeKind::ArrayAccess => {
                let p = parts(&file, id);
                let list = self.eval(frame, scope, p[0])?;
                let index = self.eval(frame, scope, p[1])?;
                if matches!(list, Value::Unknown(_)) || matches!(index, Value::Unknown(_)) {
                    return Ok(self.unknown_of(&[&list, &index], |this, m| {
                        this.index(frame, p[1], &m[0], &m[1])
                    }));
                }
                self.index(frame, p[1], &list, &index)
            }
            NodeKind::Call => self.call(frame, scope, id),
            other => Err(self.error_at(
                frame,
                id,
                format!("a {} is not an expression", other.name()),
            )),
        }
    }

    /// `list[index]`, or a scope's member named `index`.
    fn index(
        &self,
        frame: &Frame,
        at: NodeId,
        list: &Value,
        index: &Value,
    ) -> Result<Value, Error> {
        match (list, index) {
            (Value::List(items), Value::Int(i)) => usize::try_from(*i)
                .ok()
                .and_then(|i| items.get(i).cloned())
                .ok_or_else(|| {
                    self.error_at(
                        frame,
                        at,
                        format!("index {i} is outside a list of {}", items.len()),
                    )
                }),
            (Value::Scope(members, caller), Value::Str(name)) => self
                .member(members, *caller, name)
                .ok_or_else(|| self.error_at(frame, at, format!("the scope has no {name}"))),
            (list, index) => Err(self.error_at(
                frame,
                at,
                format!(
                    "a {} cannot be indexed by a {}",
                    list.type_name(),
                    index.type_name()
                ),
            )),
        }
    }

    fn binary(&mut self, frame: &Frame, scope: &Scope, id: NodeId) -> Result<Value, Error> {
        let file = frame.file.clone();
        let p = parts(&file, id);
        let Some(op) = BinaryOp::from_text(text(&file, p[1])) else {
            return Err(self.error_at(frame, p[1], "this is not a binary operator"));
        };
        let boolean = |this: &Self, v: Value, at: NodeId| match v {
            Value::Bool(b) => Ok(b),
            other => Err(this.error_at(
                frame,
                at,
                format!("{op} needs booleans, not a {}", other.type_name()),
            )),
        };
        match op {
            BinaryOp::And | BinaryOp::Or => {
                // `&&` stops at a false, `||` at a true; an unknown side
                // that does not settle it makes the result unknown, with
                // the machine's answer where both sides have one.
                let stop = op == BinaryOp::Or;
                let left = self.eval(frame, scope, p[0])?;
                let left = match left {
                    Value::Unknown(u) => Err(u),
                    v => Ok(boolean(self, v, p[0])?),
                };
                if left == Ok(stop) {
                    return Ok(Value::Bool(stop));
                }
                // An unknown left side stops it as the machine's answer
                // would, as a condition follows that answer: the right side
                // may be written only for when the left holds. With no
                // answer, `&&` cannot be known to hold, and stops too.
                if let Err(u) = &left {
                    let answer = match u.machine {
                        Some(Value::Bool(b)) => Some(b),
                        _ => None,
                    };
                    if answer == Some(stop) || (answer.is_none() && !stop) {
                        return Ok(Value::unknown(&u.why, answer.map(|_| Value::Bool(stop))));
                    }
                }
                let right = match self.eval(frame, scope, p[2])? {
                    Value::Unknown(u) => Err(u),
                    v => Ok(boolean(self, v, p[2])?),
                };
                return Ok(match (left, right) {
                    (_, Ok(r)) if r == stop => Value::Bool(stop),
                    (Ok(_), Ok(r)) => Value::Bool(r),
                    (l, r) => {
                        let why = l.as_ref().err().or(r.as_ref().err()).map(|u| u.why.clone());
                        let side = |s: &Result<bool, Rc<crate::Unknown>>| match s {
                            Ok(b) => Some(*b),
                            Err(u) => match u.machine {
                                Some(Value::Bool(b)) => Some(b),
                                _ => None,
                            },
                        };
                        let machine = match (side(&l), side(&r)) {
                            (Some(a), Some(b)) => {
                                Some(Value::Bool(if stop { a || b } else { a && b }))
                            }
                            _ => None,
                        };
                        Value::unknown(why.as_deref().unwrap_or("unknown"), machine)
                    }
                });
            }
            _ => {}
        }
        let left = self.eval(frame, scope, p[0])?;
        let right = self.eval(frame, scope, p[2])?;
        // `+` and `-` keep the known items of a list, as `+=` and `-=` do;
        // they handle an unknown operand themselves.
        if matches!(op, BinaryOp::Add | BinaryOp::Sub) {
            return self.operate(frame, id, op, left, right);
        }
        if left.unknown_in().is_some() || right.unknown_in().is_some() {
            return Ok(self.unknown_of(&[&left, &right], |this, m| {
                this.operate(frame, id, op, m[0].clone(), m[1].clone())
            }));
        }
        self.operate(frame, id, op, left, right)
    }

    /// `left op right`, for an operator other than `&&` and `||`.
    fn operate(
        &self,
        frame: &Frame,
        id: NodeId,
        op: BinaryOp,
        left: Value,
        right: Value,
    ) -> Result<Value, Error> {
        let ints = |compare: fn(&i64, &i64) -> bool| match (&left, &right) {
            (Value::Int(a), Value::Int(b)) => Ok(Value::Bool(compare(a, b))),
            _ => Err(self.error_at(
                frame,
                id,
                format!(
                    "{op} compares integers, not a {} and a {}",
                    left.type_name(),
                    right.type_name()
                ),
            )),
        };
        match op {
            BinaryOp::Add => self.add(frame, id, left, right),
            BinaryOp::Sub => self.subtract(frame, id, left, right),
            BinaryOp::Eq => Ok(Value::Bool(left == right)),
            BinaryOp::Ne => Ok(Value::Bool(left != right)),
            BinaryOp::Lt => ints(i64::lt),
            BinaryOp::Le => ints(i64::le),
            BinaryOp::Gt => ints(i64::gt),
            BinaryOp::Ge => ints(i64::ge),
            BinaryOp::And | BinaryOp::Or => Err(self.error_at(
                frame,
                id,
                format!("{op} is evaluated with its operands, not applied to values"),
            )),
        }
    }
}

/// The variables the statements of `block` assign by name, in it and in
/// the conditions and `foreach` loops within it (which run in the same
/// scope), in order.
fn assigned_names(file: &ParsedFile, block: NodeId, names: &mut Vec<String>) {
    for statement in parts(file, block) {
        match kind(file, statement) {
            NodeKind::Assignment => {
                let target = parts(file, statement)[0];
                if kind(file, target) == NodeKind::Identifier {
                    let name = text(file, target).to_string();
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            NodeKind::Condition => condition_names(file, statement, names),
            NodeKind::Call => {
                let p = parts(file, statement);
                if text(file, p[0]) == "foreach"
                    && let Some(&body) = p.iter().find(|&&n| kind(file, n) == NodeKind::Block)
                {
                    // The loop's own variable is set back after it, so it
                    // is not one the loop leaves set (Devin on #260).
                    let iterator = p
                        .iter()
                        .find(|&&n| kind(file, n) == NodeKind::Arguments)
                        .and_then(|&a| parts(file, a).first().copied())
                        .filter(|&n| kind(file, n) == NodeKind::Identifier)
                        .map(|n| text(file, n).to_string());
                    let mut inner = vec![];
                    assigned_names(file, body, &mut inner);
                    for name in inner {
                        if Some(&name) != iterator.as_ref() && !names.contains(&name) {
                            names.push(name);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// [`assigned_names`] of each branch of the condition `id`.
fn condition_names(file: &ParsedFile, id: NodeId, names: &mut Vec<String>) {
    let p = parts(file, id);
    assigned_names(file, p[2], names);
    if let Some(&otherwise) = p.get(4) {
        match kind(file, otherwise) {
            NodeKind::Condition => condition_names(file, otherwise, names),
            _ => assigned_names(file, otherwise, names),
        }
    }
}
