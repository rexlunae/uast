//! Names the input uses but declares nowhere, from a header it does not
//! have (`Unit::externs_from_use`): a function becomes a declaration of the
//! system's, typed from its calls; a value becomes the system's constant,
//! kept by its name. Neither is given a value or a body here; Rust
//! generation reaches them through the system (Erica, 2026-11-14: "left as
//! an opaque untranslated reference in the uast, and then converted in the
//! translation as necessary").
#[allow(unused_imports)]
use super::*;

impl Lowering<'_, '_> {
    /// Says what the value of the expression at `n` is used as: `None` when
    /// it is discarded. Parentheses around it say the same of what they
    /// hold.
    pub(crate) fn demand_at(&mut self, mut n: NodeId, ty: Option<CType>) {
        while self.kind(n) == "parenthesized_expression" {
            match self.children(n).first() {
                Some(&inner) => n = inner,
                None => break,
            }
        }
        self.demand = Some((n, ty));
    }

    /// What the value at `n` is used as, when [`Self::demand_at`] said.
    fn demanded(&mut self, n: NodeId) -> Option<Option<CType>> {
        match self.demand.take() {
            Some((at, ty)) if at == n => Some(ty),
            other => {
                self.demand = other;
                None
            }
        }
    }

    /// The type of the variable a plain name assigned to is, when it is one.
    pub(crate) fn declared_type(&self, n: NodeId) -> Option<CType> {
        if self.kind(n) != "identifier" {
            return None;
        }
        let name = self.text(n);
        match self.lookup(name) {
            Some(variable) => Some(variable.ty.clone()),
            None => self.unit.global_types.get(name).cloned(),
        }
    }

    /// Whether the identifier `n` names nothing the input declares.
    pub(crate) fn undeclared(&self, n: NodeId) -> Result<bool> {
        if self.lookup(self.text(n)).is_some() {
            return Ok(false);
        }
        Ok(self
            .resolve(n, |unit, name| {
                unit.global_types.contains_key(name)
                    || unit.signatures.contains_key(name)
                    || unit.typedefs.contains_key(name)
            })?
            .is_none())
    }

    /// An argument as it is passed to a function whose prototype the input
    /// does not have: an integer widened to 64 bits, keeping its sign, and a
    /// pointer as a pointer. Its parameter may be `int`, `long` or
    /// `size_t`; a 64-bit argument fills the register or slot, which a
    /// 32-bit parameter reads the low half of on the LP64 targets the
    /// lowering is for, where a 32-bit argument would leave a 64-bit
    /// parameter's upper half unset.
    fn promoted(&self, n: NodeId, name: &str, ty: &CType) -> Result<CType> {
        Ok(match ty {
            CType::Int { signed, .. } => CType::Int {
                bits: 64,
                signed: *signed,
            },
            CType::Bool | CType::Truth => CType::Int {
                bits: 64,
                signed: true,
            },
            CType::Pointer(_) | CType::Unsized(_) => CType::Pointer(Box::new(CType::Void)),
            other => {
                return self.unsupported(
                    n,
                    &format!(
                        "passing {} to `{name}`, a function of a header the input does not have",
                        describe(other)
                    ),
                );
            }
        })
    }

    /// A call to `name`, a function the input declares nowhere: a call to
    /// the system's function of that name, whose parameters are what its
    /// calls pass and whose result is what they use it as.
    pub(crate) fn extern_call(
        &mut self,
        n: NodeId,
        name: String,
        out: &mut Vec<Statement>,
        hoist: bool,
    ) -> Result<(Expression, CType)> {
        let span = self.span(n);
        let use_as = self.demanded(n);
        let arguments_node = self.required(n, "arguments")?;
        let mut passed = vec![];
        for argument in self.children(arguments_node) {
            let (e, t) = self.expression(argument, out, hoist)?;
            let promoted = self.promoted(argument, &name, &t)?;
            passed.push((argument, e, t, promoted));
        }
        let types: Vec<CType> = passed.iter().map(|(_, _, _, p)| p.clone()).collect();
        let at = (self.file_index, self.file.tree.node(n).span);
        if let Some(prototype) = runtime_prototypes::runtime_prototype(&name, at) {
            return self.runtime_call(n, name, passed, prototype);
        }
        let existing = self.unit.externs.get(&name).cloned();
        let mut entry = existing.clone().unwrap_or_else(|| ExternUse {
            parameters: types.clone(),
            variadic: false,
            ret: None,
            mixed: false,
            at,
        });
        // Calls that pass different numbers of arguments share the ones
        // before the first difference; the rest go as C's `...`.
        if entry.parameters.len() != types.len() {
            entry.variadic = true;
        }
        // Where calls pass an argument of a different kind at the same
        // place, as `printf("%d", 1)` and `printf("%s", s)` do, the
        // arguments from there on go as C's `...`, each as its own type.
        let mut shared = entry.parameters.len().min(types.len());
        for (i, t) in types.iter().take(shared).enumerate() {
            let merged = match (&entry.parameters[i], t) {
                (a, b) if a == b => continue,
                (CType::Int { bits: a, signed }, CType::Int { bits: b, .. }) => CType::Int {
                    bits: (*a).max(*b),
                    signed: *signed,
                },
                _ => {
                    entry.variadic = true;
                    shared = i;
                    break;
                }
            };
            entry.parameters[i] = merged;
        }
        entry.parameters.truncate(shared);
        // What the result is: `int`, as C takes an undeclared function to
        // return, unless a use takes it as a pointer. The destination's own
        // integer type is not the function's: `long r = atoi(s)` reads an
        // `int` and widens it, keeping its sign, where reading a `long`
        // would take a half of the register the function never set. A use
        // that takes it as a pointer makes it one for every call;
        // where another call takes that as an integer, converting it there
        // says whether C would.
        match use_as {
            Some(None) => {}
            Some(Some(ty)) => match self.extern_result(n, &name, ty)? {
                // What it points to is what the uses that say agree on;
                // where they differ (`char *c = malloc(n); int *v =
                // malloc(m);`) it is `void *`, which every use converts
                // to its own, and a use that needs to know (`f()[0]`) is
                // refused, as it is before any use has said. A cast says it
                // is a pointer, not to what.
                // Each pass only moves it on (unsaid, `int`, a pointer, the
                // pointer to what uses agree on, `void *` for good), so
                // the passes settle.
                Some(CType::Pointer(to)) => {
                    let to = *to;
                    if !entry.mixed {
                        match &entry.ret {
                            Some(CType::Pointer(had)) if **had == CType::Void => {
                                entry.ret = Some(CType::Pointer(Box::new(to)));
                            }
                            Some(CType::Pointer(had)) => {
                                if to != CType::Void && **had != to {
                                    entry.ret = Some(CType::Pointer(Box::new(CType::Void)));
                                    entry.mixed = true;
                                }
                            }
                            _ => entry.ret = Some(CType::Pointer(Box::new(to))),
                        }
                    }
                }
                Some(other) => entry.ret = Some(other),
                None => {
                    entry.ret.get_or_insert(CType::INT);
                }
            },
            None => {
                entry.ret.get_or_insert(CType::INT);
            }
        }
        let ret = entry.ret.clone().unwrap_or(CType::Void);
        let parameters = entry.parameters.clone();
        if existing.as_ref() != Some(&entry) {
            self.unit.externs.insert(name.clone(), entry);
            self.unit.externs_changed = true;
        }
        let mut lowered = vec![];
        for (i, (argument, e, t, promoted)) in passed.into_iter().enumerate() {
            let to = parameters.get(i).cloned().unwrap_or(promoted);
            lowered.push(self.convert(argument, e, &t, &to, true)?);
        }
        Ok((
            Expression::new(
                K::Call {
                    function: name,
                    arguments: lowered,
                },
                span,
            ),
            ret,
        ))
    }

    /// A call to `name`, one of the functions of
    /// [`runtime_prototypes`], declared by its standard prototype: each
    /// argument converted to its parameter's type, and those past them (to
    /// C's `...`) passed as promoted.
    fn runtime_call(
        &mut self,
        n: NodeId,
        name: String,
        passed: Vec<(NodeId, Expression, CType, CType)>,
        prototype: ExternUse,
    ) -> Result<(Expression, CType)> {
        let span = self.span(n);
        let wanted = prototype.parameters.len();
        if passed.len() < wanted || (passed.len() > wanted && !prototype.variadic) {
            return self.unsupported(
                n,
                &format!(
                    "calling `{name}` with {} arguments, where it takes {wanted}",
                    passed.len()
                ),
            );
        }
        let ret = prototype.ret.clone().unwrap_or(CType::Void);
        let parameters = prototype.parameters.clone();
        if !self.unit.externs.contains_key(&name) {
            self.unit.externs.insert(name.clone(), prototype);
            self.unit.externs_changed = true;
        }
        let mut lowered = vec![];
        for (i, (argument, e, t, promoted)) in passed.into_iter().enumerate() {
            let to = parameters.get(i).cloned().unwrap_or(promoted);
            lowered.push(self.convert(argument, e, &t, &to, true)?);
        }
        Ok((
            Expression::new(
                K::Call {
                    function: name,
                    arguments: lowered,
                },
                span,
            ),
            ret,
        ))
    }

    /// What a use of the result of `name` as `ty` says the function
    /// returns: `None` where it says no more than C's `int` (an integer of
    /// any width or a truth value, which the `int` converts to), and the
    /// pointer for a pointer.
    fn extern_result(&self, n: NodeId, name: &str, ty: CType) -> Result<Option<CType>> {
        Ok(match ty {
            CType::Int { .. } | CType::Bool | CType::Truth | CType::Void => None,
            CType::Pointer(_) => Some(ty),
            CType::Unsized(element) => Some(CType::Pointer(element)),
            other => {
                return self.unsupported(
                    n,
                    &format!(
                        "using the result of `{name}`, a function of a header the input does not have, as {}",
                        describe(&other)
                    ),
                );
            }
        })
    }

    /// A value named `n` that the input declares nowhere: the system's
    /// constant of that name, kept whole (a 64-bit integer, or a pointer
    /// where a use takes it as one) and converted at each use to what that
    /// use takes it as (`int` where nothing says), as C converts a macro's
    /// value where it is written.
    pub(crate) fn extern_constant(&mut self, n: NodeId) -> Result<(Expression, CType)> {
        let name = self.text(n).to_string();
        let wanted = self.demanded(n).flatten().unwrap_or(CType::INT);
        let (kept, wanted) = match wanted {
            CType::Int { .. } => (
                CType::Int {
                    bits: 64,
                    signed: true,
                },
                wanted,
            ),
            CType::Bool | CType::Truth => (
                CType::Int {
                    bits: 64,
                    signed: true,
                },
                CType::INT,
            ),
            CType::Pointer(_) | CType::Unsized(_) => {
                (CType::Pointer(Box::new(CType::Void)), wanted)
            }
            other => {
                return self.unsupported(
                    n,
                    &format!(
                        "`{name}`, of a header the input does not have, used as {}",
                        describe(&other)
                    ),
                );
            }
        };
        let at = (self.file_index, self.file.tree.node(n).span);
        // A pointer use makes it a pointer for every use; the others read
        // it as an integer, as C does a pointer cast to one.
        let ty = match self.unit.extern_constants.get(&name) {
            Some((ty, _)) if *ty == kept || matches!(ty, CType::Pointer(_)) => ty.clone(),
            Some((_, first)) => {
                let first = *first;
                self.unit
                    .extern_constants
                    .insert(name.clone(), (kept.clone(), first));
                self.unit.externs_changed = true;
                kept
            }
            None => {
                // The system's constant of a name the input keeps for its
                // own in another file: the input's takes another name.
                self.displace_constant(&name);
                self.unit
                    .extern_constants
                    .insert(name.clone(), (kept.clone(), at));
                self.unit.externs_changed = true;
                kept
            }
        };
        let read = Expression::new(K::Name(name), self.span(n));
        let explicit = matches!(ty, CType::Pointer(_)) != matches!(wanted, CType::Pointer(_));
        Ok((self.convert(n, read, &ty, &wanted, explicit)?, wanted))
    }
}
