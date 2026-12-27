//! Objects made and ended by hand: `new` and `delete`, over the C
//! library's `malloc` and `free`, which the evaluator's hooks run.

use uast_core::Span;
use uast_semantic::{BinaryOp, Declaration, Expression, ExpressionKind as K, Parameter, Statement};
use uast_semantic::{Literal, ValueType};

use super::body::Result;
use super::conversions::{address_integer, binary, constant, name, offset_integer};
use super::{Body, Init, LowerError, Lvalue, Operand};
use crate::sema::{Builtin, Category, Type};

/// The bytes before an array `new[]` makes that hold its length, when its
/// elements must be destroyed: what `delete[]` reads to destroy them.
const COOKIE: u64 = 8;

impl Body<'_, '_> {
    /// A call of the C library function `function`, declared in the
    /// program once with `parameters` and `returns`.
    pub(crate) fn c_library(
        &mut self,
        function: &str,
        parameters: &[ValueType],
        returns: ValueType,
        arguments: Vec<Expression>,
        at: usize,
    ) -> Expression {
        if !self
            .p
            .program
            .declarations
            .iter()
            .any(|d| d.name == function)
        {
            if !self.p.reserved_externals.contains(function)
                && !self.p.names.insert(function.into())
            {
                self.p.collided_externals.insert(function.into());
            }
            let meta = self
                .p
                .program
                .declaration_meta
                .entry(function.into())
                .or_default();
            meta.linkage = uast_semantic::Linkage::External;
            meta.calling_convention = uast_semantic::CallingConvention::C;
            self.p.program.declarations.push(Declaration {
                name: function.into(),
                parameters: parameters
                    .iter()
                    .enumerate()
                    .map(|(i, vt)| Parameter::new(format!("p{i}"), *vt, Span::EMPTY))
                    .collect(),
                return_type: returns,
                span: Span::EMPTY,
                kind: uast_semantic::DeclarationKind::Function,
            });
        }
        Expression::new(
            K::Call {
                function: function.into(),
                arguments,
            },
            self.span(at),
        )
    }

    /// The end of the type a `new` names from `from`: where its
    /// initializer, array bound or the expression around it begins.
    fn new_type_end(&self, from: usize) -> usize {
        let mut depth = 0i32;
        let mut i = from;
        while i < self.end {
            match self.text(i) {
                "<" => depth += 1,
                ">" if depth > 0 => depth -= 1,
                ">>" if depth > 0 => depth = (depth - 2).max(0),
                "(" | "[" if depth > 0 => {
                    if let Ok(close) = self.matching(i) {
                        i = close;
                    }
                }
                "(" | "[" | "{" | ")" | "]" | "}" | ";" | "," | "=" | "?" | ":" | "+" | "-"
                | "/" | "%" | "|" | "^" | "==" | "!=" | "&&" | "||" | ">" | ">>" | "<<" => {
                    return i;
                }
                _ => {}
            }
            i += 1;
        }
        i
    }

    /// `throw e` and `throw`, from the `throw`. The exception object is
    /// made, a copy of `e` of `e`'s type decayed, as the throw makes it; no
    /// `try` lowers yet, so no handler takes it, and the program ends as
    /// `std::terminate` ends it, by `abort`, the stack left without
    /// unwinding it, as [except.terminate] allows. `throw` alone, with no
    /// exception being handled, terminates too.
    pub(crate) fn throw_expression(
        &mut self,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.pos += 1;
        if !matches!(self.peek(), ")" | "," | ":" | ";" | "]" | "}" | "") {
            // The operand's statements after the exception object's
            // storage, so that a class prvalue built in it (the copy
            // elided) is built after the storage is there.
            let mut made = vec![];
            let movable = self.implicitly_movable(self.pos);
            let op = self.assignment(&mut made)?;
            // An automatic local or parameter thrown is moved from, as an
            // rvalue would be ([class.copy.elision]/3).
            let op = match op {
                Operand::Object(place, t, Category::LValue) if movable => {
                    Operand::Object(place, t, Category::XValue)
                }
                op => op,
            };
            let t = match &op {
                Operand::Value(_, t) | Operand::Object(_, t, _) => *t,
                _ => return Err(self.unsupported(at, "`throw` of this operand")),
            };
            let t = self.p.sema.decay(t);
            if self.p.is_void(t) {
                return Err(self.error("`throw` of a `void` expression"));
            }
            let size = self.p.size_of(t, at)?;
            let call = self.c_library(
                "malloc",
                &[address_integer()],
                ValueType::Pointer,
                vec![constant(i128::from(size.max(1)), address_integer(), at)?],
                at,
            );
            let address = self.kept(call, ValueType::Pointer, out);
            out.extend(made);
            self.initialize(&Lvalue::Memory(address), t, Init::Operand(op, at), at, out)?;
        }
        let abort = self.c_library("abort", &[], ValueType::Unit, vec![], at);
        out.push(Statement::Evaluate { value: abort });
        self.last_throw = Some((at, self.pos));
        let void = self.void_type();
        Ok(Operand::Value(
            Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
            void,
        ))
    }

    /// Whether the operand at `pos` is a (possibly parenthesized) name of
    /// an implicitly movable entity: a local or parameter of automatic
    /// storage that is an object or an rvalue reference to one.
    fn implicitly_movable(&mut self, pos: usize) -> bool {
        let mut p = pos;
        while self.text(p) == "(" {
            p += 1;
        }
        let mut close = p + 1;
        for _ in pos..p {
            if self.text(close) != ")" {
                return false;
            }
            close += 1;
        }
        if !matches!(self.text(close), ")" | "," | ":" | ";" | "]" | "}" | "")
            || !self.p.sema.tokens[p].is_identifier()
        {
            return false;
        }
        let name = self.text(p).to_string();
        let Some(local) = self.local(&name) else {
            return false;
        };
        if matches!(local.storage, super::Storage::Global) {
            return false;
        }
        let declared = local.declared;
        let c = self.p.sema.canonical(declared);
        !matches!(self.p.sema.ty(c), Type::LValueReference(_))
    }

    /// `new T`, `new T(args)`, `new T{args}`, `new T[n]` and placement
    /// `new (p) T(args)`, from the `new`.
    pub(crate) fn new_expression(
        &mut self,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.pos += 1;
        let mut placement = None;
        if self.at("(") {
            let open = self.pos;
            let close = self.matching(open)?;
            let next = self.text(close + 1).to_string();
            let parenthesized_type = matches!(next.as_str(), "[" | ";" | ")" | "," | "")
                || !(super::declarations::starts_type(&next)
                    || next.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == ':'));
            if parenthesized_type {
                return Err(self.unsupported(at, "`new` of a parenthesized type"));
            }
            let items = self.items(open + 1, close);
            if items.len() != 1 {
                return Err(self.unsupported(at, "a placement `new` with other arguments"));
            }
            let place = self.operand_in(items[0].clone(), out)?;
            let (address, _) = self.value(place, at)?;
            placement = Some(self.kept(address, ValueType::Pointer, out));
            self.pos = close + 1;
        }
        let start = self.pos;
        let end = self.new_type_end(start);
        if end == start {
            return Err(self.error("expected a type after `new`"));
        }
        let t = self.type_in(start..end)?;
        self.pos = end;
        // An array's length, and its element's type.
        let mut length = None;
        let mut element = t;
        if self.at("[") {
            let open = self.pos;
            let close = self.matching(open)?;
            let count = self.operand_in(open + 1..close, out)?;
            let size_t = self.builtin(Builtin::UnsignedLong);
            let n = self.value_as(count, size_t, at, out)?;
            length = Some(self.kept(n, address_integer(), out));
            self.pos = close + 1;
            // `new T[n][k]`: the elements are arrays of k.
            let mut bounds = vec![];
            while self.at("[") {
                let open = self.pos;
                let close = self.matching(open)?;
                let bound = self.text(open + 1).to_string();
                let size = bound
                    .trim_end_matches(['u', 'U', 'l', 'L'])
                    .parse::<u64>()
                    .ok()
                    .filter(|_| close == open + 2)
                    .ok_or_else(|| self.unsupported(open, "an array bound that is not a number"))?;
                bounds.push(size);
                self.pos = close + 1;
            }
            for size in bounds.into_iter().rev() {
                element = self.p.sema.intern(Type::ConstantArray { element, size });
            }
        }
        let init = if self.at("(") {
            let open = self.pos;
            let close = self.matching(open)?;
            self.pos = close + 1;
            Init::Parenthesized(self.items(open + 1, close))
        } else if self.at("{") {
            Init::Braced(self.braced_items()?)
        } else {
            Init::Default
        };
        let pointer = self.p.sema.intern(Type::Pointer(element));
        match length {
            None => {
                let address = match placement {
                    Some(p) => p,
                    None => {
                        let size = self.p.size_of(element, at)?;
                        let call = self.c_library(
                            "malloc",
                            &[address_integer()],
                            ValueType::Pointer,
                            vec![constant(i128::from(size.max(1)), address_integer(), at)?],
                            at,
                        );
                        self.kept(call, ValueType::Pointer, out)
                    }
                };
                self.initialize(&Lvalue::Memory(address.clone()), element, init, at, out)?;
                Ok(Operand::Value(address, pointer))
            }
            Some(n) => {
                if placement.is_some() {
                    return Err(self.unsupported(at, "a placement `new[]`"));
                }
                let element_init = match init {
                    Init::Default => Init::Default,
                    Init::Parenthesized(items) | Init::Braced(items) if items.is_empty() => {
                        Init::Parenthesized(vec![])
                    }
                    _ => {
                        return Err(self.unsupported(at, "an array `new` with initializers"));
                    }
                };
                let size = self.p.size_of(element, at)?;
                let cookie = if self.needs_cleanup(element) {
                    COOKIE
                } else {
                    0
                };
                let bytes = binary(
                    BinaryOp::Add,
                    binary(
                        BinaryOp::Multiply,
                        n.clone(),
                        constant(i128::from(size), address_integer(), at)?,
                    ),
                    constant(i128::from(cookie.max(1)), address_integer(), at)?,
                );
                let call = self.c_library(
                    "malloc",
                    &[address_integer()],
                    ValueType::Pointer,
                    vec![bytes],
                    at,
                );
                let block = self.kept(call, ValueType::Pointer, out);
                let first = if cookie > 0 {
                    let size_t = self.builtin(Builtin::UnsignedLong);
                    self.store(&Lvalue::Memory(block.clone()), size_t, n.clone(), at, out)?;
                    let first = self.at_offset(block, cookie, at)?;
                    self.kept(first, ValueType::Pointer, out)
                } else {
                    block
                };
                // Each element initialized, first to last.
                let i = self.temporary();
                let place = binary(
                    BinaryOp::Add,
                    first.clone(),
                    binary(
                        BinaryOp::Multiply,
                        name(&i),
                        constant(i128::from(size), address_integer(), at)?,
                    ),
                );
                let mut body = vec![];
                self.initialize(&Lvalue::Memory(place), element, element_init, at, &mut body)?;
                if !body.is_empty() {
                    self.counted(&i, n, body, false, at, out)?;
                }
                Ok(Operand::Value(first, pointer))
            }
        }
    }

    /// A loop running `body` with `i` (a size) from 0 up to `n`, or from
    /// `n` down to 0 (`body` seeing `n - 1` first) when `down`.
    fn counted(
        &mut self,
        i: &str,
        n: Expression,
        mut body: Vec<Statement>,
        down: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        let one = constant(1, address_integer(), at)?;
        let zero = constant(0, address_integer(), at)?;
        let span = self.span(at);
        let step = |op| Statement::Assign {
            name: i.into(),
            value: binary(op, name(i), one.clone()),
            span,
        };
        if down {
            body.insert(0, step(BinaryOp::Subtract));
        } else {
            body.push(step(BinaryOp::Add));
        }
        out.push(Statement::Let {
            name: i.into(),
            value_type: Some(address_integer()),
            value: if down { n.clone() } else { zero.clone() },
            span,
        });
        out.push(Statement::While {
            condition: if down {
                binary(BinaryOp::Greater, name(i), zero)
            } else {
                binary(BinaryOp::Less, name(i), n)
            },
            body,
            label: None,
        });
        Ok(())
    }

    /// `delete p` and `delete[] p`, from the `delete`.
    pub(crate) fn delete_expression(
        &mut self,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.pos += 1;
        let array = self.at("[");
        if array {
            if self.text(self.pos + 1) != "]" {
                return Err(self.error("expected `]`"));
            }
            self.pos += 2;
        }
        let operand = self.unary(out)?;
        let (p, pt) = self.value(operand, at)?;
        let c = self.p.sema.canonical(pt);
        let Type::Pointer(t) = self.p.sema.ty(c).clone() else {
            return Err(LowerError::at(
                at,
                "`delete` of a value that is not a pointer",
            ));
        };
        let p = self.kept(p, ValueType::Pointer, out);
        let mut ended = vec![];
        let class = self.p.is_class(t);
        let block =
            if !array && class && self.destroy_virtually(p.clone(), t, true, at, &mut ended)? {
                // The dispatcher destroys and frees the complete object.
                out.push(Statement::If {
                    condition: binary(
                        BinaryOp::NotEqual,
                        p,
                        Expression::new(K::Zero(ValueType::Pointer), Span::EMPTY),
                    ),
                    then_body: ended,
                    else_body: vec![],
                });
                let void = self.void_type();
                return Ok(Operand::Value(
                    Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
                    void,
                ));
            } else if !self.needs_cleanup(t) {
                p.clone()
            } else if array {
                // The elements, last first, then the block with the length
                // before them.
                let size_t = self.builtin(Builtin::UnsignedLong);
                let block = binary(
                    BinaryOp::Subtract,
                    p.clone(),
                    constant(i128::from(COOKIE), offset_integer(), at)?,
                );
                let block = self.kept(block, ValueType::Pointer, &mut ended);
                let n = self.load(&Lvalue::Memory(block.clone()), size_t, at)?;
                let n = self.kept(n, address_integer(), &mut ended);
                let size = self.p.size_of(t, at)?;
                let i = self.temporary();
                let place = binary(
                    BinaryOp::Add,
                    p.clone(),
                    binary(
                        BinaryOp::Multiply,
                        name(&i),
                        constant(i128::from(size), address_integer(), at)?,
                    ),
                );
                let mut body = vec![];
                self.destroy(place, t, at, &mut body)?;
                self.counted(&i, n, body, true, at, &mut ended)?;
                block
            } else {
                self.destroy(p.clone(), t, at, &mut ended)?;
                p.clone()
            };
        let free = self.c_library(
            "free",
            &[ValueType::Pointer],
            ValueType::Unit,
            vec![block],
            at,
        );
        ended.push(Statement::Evaluate { value: free });
        // Deleting null does nothing.
        out.push(Statement::If {
            condition: binary(
                BinaryOp::NotEqual,
                p,
                Expression::new(K::Zero(ValueType::Pointer), Span::EMPTY),
            ),
            then_body: ended,
            else_body: vec![],
        });
        let void = self.void_type();
        Ok(Operand::Value(
            Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
            void,
        ))
    }
}
