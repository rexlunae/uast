//! Names the preprocessor kept for the input's constant macros
//! ([`CConstant`]): each becomes a named constant of the program (a Rust
//! `const`), defined from its value where it is first read, and read by
//! its name.
#[allow(unused_imports)]
use super::*;
use uast_treesitter::{CFamilyLanguage, parse_with};

impl Lowering<'_, '_> {
    /// Whether the identifier `n` reads one of the input's kept constants:
    /// no local binding hides it.
    pub(crate) fn is_named_constant(&self, n: NodeId) -> bool {
        let name = self.text(n);
        self.lookup(name).is_none() && self.file.constants.iter().any(|c| c.name == name)
    }

    /// A read of the kept constant `n` names, defining it first if it is
    /// not yet.
    pub(crate) fn named_constant(&mut self, n: NodeId) -> Result<(Expression, CType)> {
        let name = self.text(n).to_string();
        let constant = self
            .file
            .constants
            .iter()
            .find(|c| c.name == name)
            .context("a kept constant read with no value")?;
        let defined = self
            .unit
            .constants
            .get(&name)
            .and_then(|values| values.iter().find(|v| v.value == constant.value))
            .cloned();
        let defined = match defined {
            Some(defined) => defined,
            None => self.define_constant(n, constant)?,
        };
        // A local or parameter of the constant's program name (its `_2`,
        // say) would take the name here: the value is read as it is.
        if self.lookup(&defined.name).is_some() {
            let index = self.unit.global_index[&defined.name];
            let mut value = self.unit.globals[index].value.clone();
            value.span = self.span(n);
            return Ok((value, defined.ty));
        }
        Ok((
            Expression::new(K::Name(defined.name), self.span(n)),
            defined.ty,
        ))
    }

    /// Defines the kept constant `constant`, read at `n`: the program's
    /// named constant of its value's own C type. A macro that another unit
    /// defines to another value is another constant, with a name of its
    /// own.
    fn define_constant(&mut self, n: NodeId, constant: &CConstant) -> Result<NamedConstant> {
        let name = constant.name.as_str();
        let source = format!("int constant = ({});\n", constant.value);
        let language = CFamilyLanguage::C;
        let dialect = language.source_language();
        let tree = parse_with(language.grammar(), &dialect, &Lossless, &source).map_err(|e| {
            self.error_at(
                n,
                &format!("the value of `{name}`, `{}`, is not C: {e}", constant.value),
            )
        })?;
        let file = SourceFile {
            path: self.file.path,
            source: &source,
            tree: &tree,
            constants: self.file.constants,
        };
        let span = self.span(n);
        let mut lowering = Lowering::new(&file, self.base, &mut *self.unit);
        let value = lowering.kept_value()?;
        let mut out = vec![];
        let (value, ty) = lowering.expression(value, &mut out, false)?;
        if !out.is_empty() {
            return self.unsupported(
                n,
                &format!("`{name}`, whose value `{}` is no constant", constant.value),
            );
        }
        let program_name = self.free_global_name(name, None);
        let index = self.unit.globals.len();
        self.unit.globals.push(Global {
            name: program_name.clone(),
            value_type: ty.value_type(),
            value,
            span,
            constant: true,
        });
        self.unit.global_index.insert(program_name.clone(), index);
        let defined = NamedConstant {
            value: constant.value.clone(),
            name: program_name,
            ty,
        };
        self.unit
            .constants
            .entry(name.to_string())
            .or_default()
            .push(defined.clone());
        Ok(defined)
    }

    /// `name`, or, when a global or function of the program has it (or
    /// it is `taken`), `name` with `_2`, `_3` and so on.
    fn free_global_name(&self, name: &str, taken: Option<&str>) -> String {
        let mut program_name = name.to_string();
        let mut second = 1;
        while Some(program_name.as_str()) == taken
            || self.unit.global_index.contains_key(&program_name)
            || self.unit.global_types.contains_key(&program_name)
            || self.unit.signatures.contains_key(&program_name)
            || self.unit.extern_constants.contains_key(&program_name)
        {
            second += 1;
            program_name = format!("{name}_{second}");
        }
        program_name
    }

    /// Makes way for a file-scope variable or function `name` a later
    /// file declares, when one of the program's named constants has that
    /// name: the constant takes another, and the values of the globals
    /// read so far name it so. (Only globals' values are lowered before
    /// every file's declarations are known.)
    pub(crate) fn displace_constant(&mut self, name: &str) {
        if !self.is_program_constant(name) {
            return;
        }
        let index = self.unit.global_index[name];
        let new = self.free_global_name(name, Some(name));
        self.unit.global_index.remove(name);
        self.unit.global_index.insert(new.clone(), index);
        self.unit.globals[index].name = new.clone();
        for global in &mut self.unit.globals {
            rename(&mut global.value, name, &new);
        }
        for defined in self.unit.constants.values_mut().flatten() {
            if defined.name == name {
                defined.name = new.clone();
            }
        }
    }

    /// Whether `name` is one of the program's named constants.
    pub(crate) fn is_program_constant(&self, name: &str) -> bool {
        self.unit
            .global_index
            .get(name)
            .is_some_and(|&i| self.unit.globals[i].constant)
    }

    /// The initializer of the one declaration a constant's value was
    /// parsed in.
    fn kept_value(&self) -> Result<NodeId> {
        let (items, _) = self.top_level()?;
        let declaration = items
            .iter()
            .copied()
            .find(|&i| self.kind(i) == "declaration")
            .context("a kept constant's value parsed to no declaration")?;
        let declarator = self.required(declaration, "declarator")?;
        self.required(declarator, "value")
    }

    /// The integer `e` evaluates to, as [`fold`] finds it, with the
    /// input's named constants read as their values: an array's length
    /// or a designator may be written with one.
    pub(crate) fn fold_named(&self, e: &Expression) -> Option<i128> {
        fold(&self.with_constant_values(e)?)
    }

    /// Whether `e` is a null pointer constant: an integer constant
    /// expression of value 0, which may be a kept constant's name.
    pub(crate) fn is_null_constant(&self, e: &Expression) -> bool {
        literal_value(e) == Some(0) || self.fold_named(e) == Some(0)
    }

    /// `e` with each named constant it reads replaced by its value; `None`
    /// for an expression [`fold`] does not take.
    fn with_constant_values(&self, e: &Expression) -> Option<Expression> {
        let kind = match &e.kind {
            // Not a local of that name.
            K::Name(name) if self.lookup(name).is_none() && self.is_program_constant(name) => {
                let index = self.unit.global_index[name];
                return self.with_constant_values(&self.unit.globals[index].value);
            }
            K::Literal(_) => return Some(e.clone()),
            K::Convert { to, value } => K::Convert {
                to: *to,
                value: Box::new(self.with_constant_values(value)?),
            },
            K::Unary { op, operand } => K::Unary {
                op: *op,
                operand: Box::new(self.with_constant_values(operand)?),
            },
            K::Binary { op, left, right } => K::Binary {
                op: *op,
                left: Box::new(self.with_constant_values(left)?),
                right: Box::new(self.with_constant_values(right)?),
            },
            _ => return None,
        };
        Some(Expression::new(kind, e.span))
    }
}

/// `e` with each read of the global `old`, in the constant expressions a
/// global's value is made of, a read of `new`.
fn rename(e: &mut Expression, old: &str, new: &str) {
    match &mut e.kind {
        K::Name(name) if name == old => *name = new.to_string(),
        K::Convert { value, .. } => rename(value, old, new),
        K::Unary { operand, .. } => rename(operand, old, new),
        K::Binary { left, right, .. } => {
            rename(left, old, new);
            rename(right, old, new);
        }
        K::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            rename(condition, old, new);
            rename(then_value, old, new);
            rename(else_value, old, new);
        }
        K::Record { fields, .. } => {
            for (_, value) in fields {
                rename(value, old, new);
            }
        }
        K::Array { elements, .. } => {
            for (_, value) in elements {
                rename(value, old, new);
            }
        }
        K::Address(place) => {
            for projection in &mut place.path {
                if let uast_semantic::Projection::Index(index) = projection {
                    rename(index, old, new);
                }
            }
        }
        _ => {}
    }
}
