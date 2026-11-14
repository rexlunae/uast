//! The compiler's built-in functions a library calls, `__builtin_...`,
//! each lowered as the compiler's build runs it.

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Literal, Statement, ValueType};

use super::body::Result;
use super::conversions::address_integer;
use super::{Body, LowerError, Operand};
use crate::sema::{Builtin, Type};

impl Body<'_, '_> {
    /// A call of the built-in function `name`, or none when it is not one
    /// that has a lowering.
    pub(crate) fn builtin_call(
        &mut self,
        name: &str,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let void = self.void_type();
        let void_pointer = self.p.sema.intern(Type::Pointer(void));
        let size_t = self.builtin(Builtin::UnsignedLong);
        let int = self.builtin(Builtin::Int);
        let unit = || Expression::new(K::Literal(Literal::Unit), Span::EMPTY);
        // `__builtin_operator_new(size, ...)`, `__builtin_operator_delete(
        // pointer, ...)`: the global allocation functions.
        if matches!(name, "__builtin_operator_new" | "__builtin_operator_delete")
            && !args.is_empty()
        {
            let new = name == "__builtin_operator_new";
            return self.allocation_call(new, args, at, out).map(Some);
        }
        let op = match (name, args.len()) {
            // What runs is not a constant evaluation.
            ("__builtin_is_constant_evaluated", 0) => {
                let t = self.builtin(Builtin::Bool);
                Operand::Value(
                    Expression::new(K::Literal(Literal::Boolean(false)), Span::EMPTY),
                    t,
                )
            }
            // Nothing that runs is known to be a constant: 0, as an
            // unoptimized build gives for anything but a literal. A call
            // written is answered before its operand is lowered; this is
            // for one reached otherwise.
            ("__builtin_constant_p", 1) => {
                let vt = self.scalar_of(int, at)?;
                Operand::Value(super::conversions::constant(0, vt, at)?, int)
            }
            // A hint: the value is the first argument's.
            ("__builtin_expect", 2) | ("__builtin_launder", 1) => {
                args.into_iter().next().expect("one argument")
            }
            ("__builtin_assume", 1) => {
                let a = args.into_iter().next().expect("one argument");
                self.value(a, at)?;
                Operand::Value(unit(), void)
            }
            // The pointer, which the alignment is only a promise about.
            ("__builtin_assume_aligned", 2 | 3) => {
                let mut a = args.into_iter();
                let p = self.value_as(a.next().expect("a pointer"), void_pointer, at, out)?;
                let p = self.kept(p, ValueType::Pointer, out);
                for rest in a {
                    self.value(rest, at)?;
                }
                Operand::Value(p, void_pointer)
            }
            ("__builtin_addressof", 1) => match args.into_iter().next() {
                Some(Operand::Object(place, t, _)) => {
                    let p = self.p.sema.intern(Type::Pointer(t));
                    Operand::Value(self.address(&place), p)
                }
                _ => return Err(LowerError::at(at, "`__builtin_addressof` of a value")),
            },
            // Reaching one ends the program as a trap does.
            ("__builtin_unreachable" | "__builtin_trap", 0) | ("__builtin_verbose_trap", 2) => {
                let call = self.c_library("abort", &[], ValueType::Unit, vec![], at);
                out.push(Statement::Evaluate { value: call });
                Operand::Value(unit(), void)
            }
            ("__builtin_memcpy" | "__builtin_memmove", 3) => {
                let mut a = args.into_iter();
                let dst = self.value_as(a.next().expect("three"), void_pointer, at, out)?;
                let src = self.value_as(a.next().expect("three"), void_pointer, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, ValueType::Pointer, address_integer()],
                    ValueType::Pointer,
                    vec![dst, src, n],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), void_pointer)
            }
            ("__builtin_memset", 3) => {
                let mut a = args.into_iter();
                let dst = self.value_as(a.next().expect("three"), void_pointer, at, out)?;
                let c = self.value_as(a.next().expect("three"), int, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let call = self.c_library(
                    "memset",
                    &[ValueType::Pointer, int_vt, address_integer()],
                    ValueType::Pointer,
                    vec![dst, c, n],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), void_pointer)
            }
            ("__builtin_memcmp", 3) => {
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("three"), void_pointer, at, out)?;
                let y = self.value_as(a.next().expect("three"), void_pointer, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let call = self.c_library(
                    "memcmp",
                    &[ValueType::Pointer, ValueType::Pointer, address_integer()],
                    int_vt,
                    vec![x, y, n],
                    at,
                );
                Operand::Value(self.kept(call, int_vt, out), int)
            }
            ("__builtin_strlen", 1) => {
                let char_t = self.builtin(Builtin::Char);
                let const_char = self.p.sema.qualify(char_t, true, false);
                let pointer = self.p.sema.intern(Type::Pointer(const_char));
                let s = self.value_as(args.into_iter().next().expect("one"), pointer, at, out)?;
                let call = self.c_library(
                    "strlen",
                    &[ValueType::Pointer],
                    address_integer(),
                    vec![s],
                    at,
                );
                Operand::Value(self.kept(call, address_integer(), out), size_t)
            }
            _ => return Ok(None),
        };
        Ok(Some(op))
    }
}
