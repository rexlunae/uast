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
        let existing = self.unit.externs.get(&name).cloned();
        let mut entry = existing.clone().unwrap_or_else(|| ExternUse {
            parameters: types.clone(),
            variadic: false,
            ret: None,
            at,
        });
        // Calls that pass different numbers of arguments share the ones
        // before the first difference; the rest go as C's `...`.
        if entry.parameters.len() != types.len() {
            entry.variadic = true;
        }
        let shared = entry.parameters.len().min(types.len());
        entry.parameters.truncate(shared);
        for (i, t) in types.iter().take(shared).enumerate() {
            entry.parameters[i] = match (&entry.parameters[i], t) {
                (a, b) if a == b => continue,
                (CType::Int { bits: a, signed }, CType::Int { bits: b, .. }) => CType::Int {
                    bits: (*a).max(*b),
                    signed: *signed,
                },
                (a, b) => {
                    return Err(self.error_at(
                        n,
                        &format!(
                            "calls `{name}` with {} for argument {} where another call passes {}",
                            describe(b),
                            i + 1,
                            describe(a)
                        ),
                    ));
                }
            };
        }
        // What the result is used as: where nothing says, `int`, as C took
        // an undeclared function to return.
        let wanted = match use_as {
            Some(ty) => ty,
            None => Some(CType::INT),
        };
        if entry.ret.is_none() {
            entry.ret = wanted;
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

    /// A value named `n` that the input declares nowhere: the system's
    /// constant of that name, read as what it is used as (`int` where
    /// nothing says).
    pub(crate) fn extern_constant(&mut self, n: NodeId) -> Result<(Expression, CType)> {
        let name = self.text(n).to_string();
        let wanted = self.demanded(n).flatten().unwrap_or(CType::INT);
        let wanted = match wanted {
            CType::Int { .. } | CType::Pointer(_) => wanted,
            CType::Bool | CType::Truth => CType::INT,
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
        let ty = match self.unit.extern_constants.get(&name) {
            Some((ty, _)) => ty.clone(),
            None => {
                self.unit
                    .extern_constants
                    .insert(name.clone(), (wanted.clone(), at));
                self.unit.externs_changed = true;
                wanted
            }
        };
        Ok((Expression::new(K::Name(name), self.span(n)), ty))
    }
}
