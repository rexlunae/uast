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
        let ty = match self.unit.constants.get(&name) {
            Some(ty) => ty.clone(),
            None => self.define_constant(n, &name)?,
        };
        Ok((Expression::new(K::Name(name), self.span(n)), ty))
    }

    /// Defines the kept constant `name`, read at `n`, from its value: the
    /// program's named constant of the value's own C type.
    fn define_constant(&mut self, n: NodeId, name: &str) -> Result<CType> {
        let constant = self
            .file
            .constants
            .iter()
            .find(|c| c.name == name)
            .context("a kept constant read with no value")?;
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
        let index = self.unit.globals.len();
        self.unit.globals.push(Global {
            name: name.to_string(),
            value_type: ty.value_type(),
            value,
            span,
            constant: true,
        });
        self.unit.global_index.insert(name.to_string(), index);
        self.unit.constants.insert(name.to_string(), ty.clone());
        Ok(ty)
    }

    /// The initializer of the one declaration a constant's value was
    /// parsed in.
    fn kept_value(&self) -> Result<NodeId> {
        let items = self.top_level()?;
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

    /// `e` with each named constant it reads replaced by its value; `None`
    /// for an expression [`fold`] does not take.
    fn with_constant_values(&self, e: &Expression) -> Option<Expression> {
        let kind = match &e.kind {
            K::Name(name) if self.unit.constants.contains_key(name) => {
                let index = *self.unit.global_index.get(name)?;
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
