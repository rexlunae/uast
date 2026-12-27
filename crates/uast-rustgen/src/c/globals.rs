//! Global variables and static locals.
#[allow(unused_imports)]
use super::*;

impl Lowering<'_, '_> {
    /// A file-scope variable declaration. Without `extern` or with an
    /// initializer it defines the variable; a definition without an
    /// initializer starts it at zero.
    pub(crate) fn global(
        &mut self,
        d: NodeId,
        base: CType,
        is_extern: bool,
        is_static: bool,
    ) -> Result<()> {
        let (declarator, value) = if self.kind(d) == "init_declarator" {
            (
                self.required(d, "declarator")?,
                Some(self.required(d, "value")?),
            )
        } else {
            (d, None)
        };
        let (name, ty) = self.declarator(declarator, base)?;
        let name = name.ok_or_else(|| self.error_at(d, "declaration without a name"))?;
        self.reserved(d, &name)?;
        let name = self.qualified(&name);
        if ty == CType::Void {
            return Err(self.error_at(d, "a variable cannot have type void"));
        }
        if self.unit.signatures.contains_key(&name) {
            return Err(self.error_at(
                d,
                &format!("`{name}` is declared as a function and a variable"),
            ));
        }
        let ty = match value {
            Some(_) => self.complete(d, ty, value)?,
            None => ty,
        };
        self.displace_constant(&name);
        let ty = match self.unit.global_types.get(&name) {
            None => ty,
            Some(existing) if *existing == ty => ty,
            // `extern int a[];` and `int a[4];` declare one array.
            Some(CType::Unsized(element)) if matches!(&ty, CType::Array { element: e, .. } if e == element) => {
                ty
            }
            Some(existing @ CType::Array { element, .. }) if matches!(&ty, CType::Unsized(e) if e == element) => {
                existing.clone()
            }
            Some(_) => {
                return Err(self.error_at(
                    d,
                    &format!("`{name}` is declared again with a different type"),
                ));
            }
        };
        self.unit.global_types.insert(name.clone(), ty.clone());
        if is_extern && value.is_none() {
            return Ok(());
        }
        if self.unit.global_index.contains_key(&name) {
            if self.is_cpp() && !is_extern {
                return Err(self.error_at(
                    d,
                    &format!("`{name}` is defined more than once in the input"),
                ));
            }
            if value.is_none() {
                // A tentative definition after the variable is defined.
                return Ok(());
            }
            if self.unit.initialized.contains(&name) {
                return Err(self.error_at(
                    d,
                    &format!(
                        "`{name}` is defined more than once in the input; files are compiled as one crate, \
                         so `static` variables in different files must have different names"
                    ),
                ));
            }
        }
        if let CType::Unsized(_) = ty {
            // Completed by a later definition, or zero-length and refused there.
            return Err(self.error_at(d, "an array without a length or an initializer"));
        }
        if ty.is_aggregate() && self.unit.layout(&ty).is_none() {
            return Err(self.error_at(d, "a variable of a struct or union type not yet defined"));
        }
        let initialized = value.is_some();
        let value = self.constant_initializer(d, &ty, value)?;
        if initialized {
            self.unit.initialized.insert(name.clone());
        }
        if !is_static && !self.internal {
            self.unit.external_globals.insert(name.clone());
        }
        self.unit.set_global(Global {
            name,
            value_type: ty.value_type(),
            value,
            span: self.span(d),
            constant: false,
        });
        Ok(())
    }

    /// A `static` variable inside a function: a global under a name of its own.
    pub(crate) fn static_local(
        &mut self,
        d: NodeId,
        name: &str,
        ty: CType,
        value: Option<NodeId>,
    ) -> Result<()> {
        self.statics += 1;
        let global = format!("__v{}_{}_{name}", self.statics, self.function_name);
        let value = self.constant_initializer(d, &ty, value)?;
        self.unit.set_global(Global {
            name: global.clone(),
            value_type: ty.value_type(),
            value,
            span: self.span(d),
            constant: false,
        });
        self.reserved(d, name)?;
        let scope = self.scopes.last_mut().context("no scope")?;
        if scope
            .insert(
                name.into(),
                Variable {
                    ty,
                    storage: Storage::Global(global),
                },
            )
            .is_some()
        {
            return Err(self.error_at(d, &format!("`{name}` is declared twice in one scope")));
        }
        Ok(())
    }

    /// The initial value of a variable that lasts the whole run: a constant.
    fn constant_initializer(
        &mut self,
        d: NodeId,
        ty: &CType,
        value: Option<NodeId>,
    ) -> Result<Expression> {
        let Some(value) = value else {
            return zero(ty, self.span(d));
        };
        let mut out = vec![];
        let e = self.initializer(value, ty, &mut out, false)?;
        if !out.is_empty() || !self.constant(&e) {
            return self.unsupported(
                value,
                "an initializer of a global or static variable that is not a constant",
            );
        }
        Ok(e)
    }

    /// Whether `e` is built only from literals, zeros, records and arrays of
    /// them, conversions, operators, and addresses of globals.
    fn constant(&self, e: &Expression) -> bool {
        match &e.kind {
            K::Literal(_) | K::Zero(_) => true,
            K::Record { fields, .. } => fields.iter().all(|(_, f)| self.constant(f)),
            K::Array { elements, .. } => elements.iter().all(|(_, x)| self.constant(x)),
            K::Address(place) => {
                self.unit.global_index.contains_key(&place.root)
                    || (self.unit.global_types.contains_key(&place.root)
                        && self.lookup(&place.root).is_none())
            }
            K::Convert { value, .. } => self.constant(value),
            K::Unary { operand, .. } => self.constant(operand),
            K::Binary { left, right, .. } => self.constant(left) && self.constant(right),
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => self.constant(condition) && self.constant(then_value) && self.constant(else_value),
            // A named constant: the input's kept one, or the system's.
            K::Name(name) => {
                self.is_program_constant(name) || self.unit.extern_constants.contains_key(name)
            }
            _ => false,
        }
    }
}
