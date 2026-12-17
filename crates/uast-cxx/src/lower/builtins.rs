//! The compiler's built-in functions a library calls, `__builtin_...`,
//! each lowered as the compiler's build runs it.

use uast_core::{ByteOrder, Span};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind as K, Literal, Signedness, Statement, ValueType,
};

use super::body::Result;
use super::conversions::{address_integer, binary, constant};
use super::{Body, LowerError, Operand};
use crate::sema::{Builtin, Type};
use crate::syntax::Operator;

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
        if let Some(op) = self.source_location(name, args.len(), at)? {
            return Ok(Some(op));
        }
        // `__builtin_invoke(f, args...)`, `std::invoke`: `f(args...)`, a
        // class object by its call operator.
        if name == "__builtin_invoke" && !args.is_empty() {
            let mut args = args;
            let f = args.remove(0);
            if let Operand::Object(_, t, _) | Operand::Value(_, t) = &f {
                let c = self.p.sema.canonical(*t);
                let c = self.p.sema.remove_reference(c);
                let c = self.p.sema.canonical(c);
                if matches!(self.p.sema.ty(c), Type::MemberPointer { .. }) {
                    return Err(self.unsupported(at, "invoking a pointer to a member"));
                }
            }
            if self.is_class_operand(&f) {
                let mut operands = vec![f];
                operands.extend(args);
                return self.overloaded(Operator::Call, operands, at, out).map(Some);
            }
            return self.call(f, args, at, out).map(Some);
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
            // A cache prefetch hint: evaluate arguments for side effects only.
            ("__builtin_prefetch", 1..=3) => {
                self.for_effects(args, at, out)?;
                Operand::Value(unit(), void)
            }
            // A promise that two objects do not overlap: nothing runs.
            ("__builtin_assume_separate_storage", 2) => {
                for a in args {
                    self.value(a, at)?;
                }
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
            // A frame's return or frame address: the program runs as no
            // machine code, so there is none to name. Null, as the compiler
            // gives for a frame it cannot find; code that records one
            // (base::Location's program counter) only keeps it.
            ("__builtin_return_address" | "__builtin_frame_address", 1) => {
                let level = args.into_iter().next().expect("one argument");
                self.value(level, at)?;
                Operand::Value(constant(0, ValueType::Pointer, at)?, void_pointer)
            }
            // A return address as written: the address itself here.
            ("__builtin_extract_return_addr" | "__builtin_frob_return_addr", 1) => {
                let a = args.into_iter().next().expect("one argument");
                let p = self.value_as(a, void_pointer, at, out)?;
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
            ("__builtin_strchr" | "__builtin_strrchr", 2) => {
                let char_t = self.builtin(Builtin::Char);
                let char_ptr = self.p.sema.intern(Type::Pointer(char_t));
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let s = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let c = self.value_as(a.next().expect("two"), int, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, int_vt],
                    ValueType::Pointer,
                    vec![s, c],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), char_ptr)
            }
            ("__builtin_memchr", 3) => {
                let void = self.builtin(Builtin::Void);
                let const_void = self.p.sema.qualify(void, true, false);
                let const_void_ptr = self.p.sema.intern(Type::Pointer(const_void));
                let mut a = args.into_iter();
                let s = self.value_as(a.next().expect("three"), const_void_ptr, at, out)?;
                let c = self.value_as(a.next().expect("three"), int, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let call = self.c_library(
                    "memchr",
                    &[ValueType::Pointer, int_vt, address_integer()],
                    ValueType::Pointer,
                    vec![s, c, n],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), void_pointer)
            }
            ("__builtin_strcmp", 2) => {
                let char_t = self.builtin(Builtin::Char);
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let call = self.c_library(
                    "strcmp",
                    &[ValueType::Pointer, ValueType::Pointer],
                    int_vt,
                    vec![x, y],
                    at,
                );
                Operand::Value(self.kept(call, int_vt, out), int)
            }
            ("__builtin_strncmp", 3) => {
                let char_t = self.builtin(Builtin::Char);
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("three"), const_char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("three"), const_char_ptr, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let int_vt = self.scalar_of(int, at)?;
                let call = self.c_library(
                    "strncmp",
                    &[ValueType::Pointer, ValueType::Pointer, address_integer()],
                    int_vt,
                    vec![x, y, n],
                    at,
                );
                Operand::Value(self.kept(call, int_vt, out), int)
            }
            ("__builtin_strstr" | "__builtin_strpbrk", 2) => {
                let char_t = self.builtin(Builtin::Char);
                let char_ptr = self.p.sema.intern(Type::Pointer(char_t));
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, ValueType::Pointer],
                    ValueType::Pointer,
                    vec![x, y],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), char_ptr)
            }
            ("__builtin_strcpy" | "__builtin_strcat", 2) => {
                let char_t = self.builtin(Builtin::Char);
                let char_ptr = self.p.sema.intern(Type::Pointer(char_t));
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("two"), char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, ValueType::Pointer],
                    ValueType::Pointer,
                    vec![x, y],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), char_ptr)
            }
            ("__builtin_strncpy" | "__builtin_strncat", 3) => {
                let char_t = self.builtin(Builtin::Char);
                let char_ptr = self.p.sema.intern(Type::Pointer(char_t));
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("three"), char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("three"), const_char_ptr, at, out)?;
                let n = self.value_as(a.next().expect("three"), size_t, at, out)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, ValueType::Pointer, address_integer()],
                    ValueType::Pointer,
                    vec![x, y, n],
                    at,
                );
                Operand::Value(self.kept(call, ValueType::Pointer, out), char_ptr)
            }
            ("__builtin_strspn" | "__builtin_strcspn", 2) => {
                let char_t = self.builtin(Builtin::Char);
                let const_char = self.p.sema.qualify(char_t, true, false);
                let const_char_ptr = self.p.sema.intern(Type::Pointer(const_char));
                let mut a = args.into_iter();
                let x = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let y = self.value_as(a.next().expect("two"), const_char_ptr, at, out)?;
                let function = name.trim_start_matches("__builtin_");
                let call = self.c_library(
                    function,
                    &[ValueType::Pointer, ValueType::Pointer],
                    address_integer(),
                    vec![x, y],
                    at,
                );
                Operand::Value(self.kept(call, address_integer(), out), size_t)
            }
            // Integer addition and subtraction that stop at the type's
            // bounds rather than wrap.
            ("__builtin_elementwise_add_sat" | "__builtin_elementwise_sub_sat", 2) => {
                let mut a = args.into_iter();
                let (x, t) = self.value(a.next().expect("two"), at)?;
                let vt = self.scalar_of(t, at)?;
                let x = self.kept(x, vt, out);
                let y = self.value_as(a.next().expect("two"), t, at, out)?;
                let y = self.kept(y, vt, out);
                let ValueType::Fixed { bits, signedness } = vt else {
                    return Err(self.unsupported(at, &format!("`{name}` of a vector")));
                };
                let add = name.contains("add");
                let op = if add {
                    BinaryOp::Add
                } else {
                    BinaryOp::Subtract
                };
                let r = self.temporary();
                out.push(Statement::Let {
                    name: r.clone(),
                    value_type: Some(vt),
                    value: binary(op, x.clone(), y.clone()),
                    span: self.span(at),
                });
                let result = super::conversions::name(&r);
                let c = |i: i128| constant(i, vt, at);
                let (overflow, bound) = match signedness {
                    // Unsigned: a sum below an operand wrapped past the
                    // top; a difference with the subtrahend larger, past 0.
                    Signedness::Unsigned if add => (
                        binary(BinaryOp::Less, result.clone(), x.clone()),
                        // The top, every bit set, as wide as 128 bits.
                        Expression::new(
                            K::Literal(Literal::Fixed {
                                value: (u128::MAX >> (128 - u32::from(bits))).to_string(),
                                bits,
                                signedness,
                            }),
                            Span::EMPTY,
                        ),
                    ),
                    Signedness::Unsigned => (binary(BinaryOp::Less, x.clone(), y.clone()), c(0)?),
                    // Signed: the result's sign differs from what both
                    // operands' signs (for a sum) or the minuend's (for a
                    // difference, when the operands differ in sign) say;
                    // it stops at the bound on the minuend's side.
                    Signedness::Signed => {
                        let xr = binary(BinaryOp::BitXor, x.clone(), result.clone());
                        let other = if add {
                            binary(BinaryOp::BitXor, y.clone(), result.clone())
                        } else {
                            binary(BinaryOp::BitXor, x.clone(), y.clone())
                        };
                        let overflow =
                            binary(BinaryOp::Less, binary(BinaryOp::BitAnd, xr, other), c(0)?);
                        let max = ((1u128 << (bits - 1)) - 1) as i128;
                        // MIN is MAX + 1 wrapped, and MAX + (x < 0) picks it.
                        let negative = Expression::new(
                            K::Convert {
                                to: vt,
                                value: Box::new(binary(BinaryOp::Less, x.clone(), c(0)?)),
                            },
                            Span::EMPTY,
                        );
                        (overflow, binary(BinaryOp::Add, c(max)?, negative))
                    }
                };
                out.push(Statement::If {
                    condition: overflow,
                    then_body: vec![Statement::Assign {
                        name: r.clone(),
                        value: bound,
                        span: self.span(at),
                    }],
                    else_body: vec![],
                });
                Operand::Value(result, t)
            }
            (
                "__builtin_clz"
                | "__builtin_clzl"
                | "__builtin_clzll"
                | "__builtin_ctz"
                | "__builtin_ctzl"
                | "__builtin_ctzll"
                | "__builtin_popcount"
                | "__builtin_popcountl"
                | "__builtin_popcountll",
                1,
            )
            | ("__builtin_clzg" | "__builtin_ctzg", 1 | 2)
            | ("__builtin_popcountg", 1) => {
                let mut iter = args.into_iter();
                let first = iter.next().expect("at least one argument");
                let zero_fallback = iter.next();
                let int_vt = self.scalar_of(int, at)?;
                let (x, width, arg_vt) = if name.ends_with('g') {
                    let (x, arg_ty) = self.value(first, at)?;
                    let arg_vt = self.scalar_of(arg_ty, at)?;
                    let ValueType::Fixed { bits, .. } = arg_vt else {
                        return Err(self.unsupported(at, &format!("`{name}` of a non-integer")));
                    };
                    (x, bits, arg_vt)
                } else {
                    let (width, arg_ty) = if name.ends_with("ll") {
                        (64u16, self.builtin(Builtin::UnsignedLongLong))
                    } else if name.ends_with('l') {
                        (64u16, self.builtin(Builtin::UnsignedLong))
                    } else {
                        (32u16, self.builtin(Builtin::UnsignedInt))
                    };
                    let arg_vt = self.scalar_of(arg_ty, at)?;
                    let x = self.value_as(first, arg_ty, at, out)?;
                    (x, width, arg_vt)
                };
                let v_name = self.temporary();
                out.push(Statement::Let {
                    name: v_name.clone(),
                    value_type: Some(arg_vt),
                    value: x,
                    span: self.span(at),
                });
                let n_name = self.temporary();
                out.push(Statement::Let {
                    name: n_name.clone(),
                    value_type: Some(int_vt),
                    value: constant(0, int_vt, at)?,
                    span: self.span(at),
                });
                let v = super::conversions::name(&v_name);
                let n = super::conversions::name(&n_name);
                let one_v = constant(1, arg_vt, at)?;
                let zero_v = constant(0, arg_vt, at)?;
                let one_i = constant(1, int_vt, at)?;
                let bits_i = constant(i128::from(width), int_vt, at)?;
                if name.starts_with("__builtin_popcount") {
                    out.push(Statement::While {
                        label: None,
                        condition: binary(BinaryOp::NotEqual, v.clone(), zero_v),
                        body: vec![
                            Statement::Assign {
                                name: n_name.clone(),
                                value: binary(BinaryOp::Add, n.clone(), one_i),
                                span: self.span(at),
                            },
                            Statement::Assign {
                                name: v_name.clone(),
                                value: binary(
                                    BinaryOp::BitAnd,
                                    v.clone(),
                                    binary(BinaryOp::Subtract, v, one_v),
                                ),
                                span: self.span(at),
                            },
                        ],
                    });
                } else {
                    let is_clz = name.starts_with("__builtin_clz");
                    let mask = if is_clz {
                        let ValueType::Fixed { bits, signedness } = arg_vt else {
                            unreachable!();
                        };
                        Expression::new(
                            K::Literal(Literal::Fixed {
                                value: (1u128 << (u32::from(width) - 1)).to_string(),
                                bits,
                                signedness,
                            }),
                            Span::EMPTY,
                        )
                    } else {
                        one_v.clone()
                    };
                    let shift_op = if is_clz {
                        BinaryOp::ShiftLeft
                    } else {
                        BinaryOp::ShiftRight
                    };
                    let loop_stmt = Statement::While {
                        label: None,
                        condition: binary(
                            BinaryOp::And,
                            binary(BinaryOp::Less, n.clone(), bits_i),
                            binary(
                                BinaryOp::Equal,
                                binary(BinaryOp::BitAnd, v.clone(), mask),
                                zero_v.clone(),
                            ),
                        ),
                        body: vec![
                            Statement::Assign {
                                name: n_name.clone(),
                                value: binary(BinaryOp::Add, n.clone(), one_i),
                                span: self.span(at),
                            },
                            Statement::Assign {
                                name: v_name.clone(),
                                value: binary(shift_op, v.clone(), one_v),
                                span: self.span(at),
                            },
                        ],
                    };
                    if let Some(fallback) = zero_fallback {
                        let fb = self.value_as(fallback, int, at, out)?;
                        // Evaluate the fallback unconditionally so its side
                        // effects run even when the input is nonzero.
                        let fb = self.kept(fb, int_vt, out);
                        out.push(Statement::If {
                            condition: binary(BinaryOp::Equal, v, zero_v),
                            then_body: vec![Statement::Assign {
                                name: n_name.clone(),
                                value: fb,
                                span: self.span(at),
                            }],
                            else_body: vec![loop_stmt],
                        });
                    } else {
                        out.push(loop_stmt);
                    }
                }
                Operand::Value(n, int)
            }
            ("__builtin_bswap16" | "__builtin_bswap32" | "__builtin_bswap64", 1) => {
                let (bytes, ty) = match name {
                    "__builtin_bswap16" => (2usize, self.builtin(Builtin::UnsignedShort)),
                    "__builtin_bswap32" => (4usize, self.builtin(Builtin::UnsignedInt)),
                    _ => (8usize, self.builtin(Builtin::UnsignedLongLong)),
                };
                let vt = self.scalar_of(ty, at)?;
                let x = self.value_as(args.into_iter().next().expect("one"), ty, at, out)?;
                let x = self.kept(x, vt, out);
                let mut acc: Option<Expression> = None;
                let byte_mask = constant(0xff, vt, at)?;
                for i in 0..bytes {
                    let src_shift = i * 8;
                    let dst_shift = (bytes - 1 - i) * 8;
                    let shifted = if src_shift == 0 {
                        x.clone()
                    } else {
                        binary(
                            BinaryOp::ShiftRight,
                            x.clone(),
                            constant(src_shift as i128, vt, at)?,
                        )
                    };
                    let masked = binary(BinaryOp::BitAnd, shifted, byte_mask.clone());
                    let placed = if dst_shift == 0 {
                        masked
                    } else {
                        binary(
                            BinaryOp::ShiftLeft,
                            masked,
                            constant(dst_shift as i128, vt, at)?,
                        )
                    };
                    acc = Some(match acc {
                        None => placed,
                        Some(prev) => binary(BinaryOp::BitOr, prev, placed),
                    });
                }
                Operand::Value(acc.expect("at least 2 bytes"), ty)
            }
            // Zeroes the padding bits of the object: a scalar has none.
            ("__builtin_clear_padding", 1) => {
                let (p, t) = self.value(args.into_iter().next().expect("one"), at)?;
                let c = self.p.sema.canonical(t);
                let pointee = match self.p.sema.ty(c).clone() {
                    Type::Pointer(e) => e,
                    _ => {
                        return Err(LowerError::at(
                            at,
                            "`__builtin_clear_padding` of a non-pointer",
                        ));
                    }
                };
                if self.p.scalar(pointee).is_none() {
                    return Err(self.unsupported(at, "clearing the padding of a class"));
                }
                out.push(Statement::Evaluate { value: p });
                Operand::Value(unit(), void)
            }
            _ if name.starts_with("__c11_atomic_") => {
                return self.c11_atomic(&name["__c11_atomic_".len()..], false, args, at, out);
            }
            // GCC's atomic builtins, which libc++abi uses: the same
            // operations, named apart. `_n` passes values; the generic
            // forms (`__atomic_load`, `__atomic_store`, `__atomic_exchange`,
            // `__atomic_compare_exchange`) pass them, and take results,
            // through pointers. A compare-exchange's extra `weak` operand
            // is evaluated like the orders.
            _ if name.starts_with("__atomic_") => {
                let (op, generic) = match &name["__atomic_".len()..] {
                    "load_n" => ("load", false),
                    "store_n" => ("store", false),
                    "exchange_n" => ("exchange", false),
                    "compare_exchange_n" => ("compare_exchange_strong", false),
                    "load" => ("load", true),
                    "store" => ("store", true),
                    "exchange" => ("exchange", true),
                    "compare_exchange" => ("compare_exchange_strong", true),
                    "always_lock_free" | "is_lock_free" => ("is_lock_free", false),
                    other => (other, false),
                };
                return self.c11_atomic(op, generic, args, at, out);
            }
            _ => return Ok(None),
        };
        Ok(Some(op))
    }

    /// Evaluates `operands` in order for their side effects only, such
    /// as an atomic operation's memory orders.
    /// Clang's source-location builtins: the file, line, column and
    /// function of where they are read for, which in a default argument
    /// is the call using it ([support.srcloc.cons]), else where they are
    /// written. A token a macro made is where the macro was used.
    fn source_location(&mut self, name: &str, args: usize, at: usize) -> Result<Option<Operand>> {
        if args != 0
            || !matches!(
                name,
                "__builtin_FILE"
                    | "__builtin_FILE_NAME"
                    | "__builtin_LINE"
                    | "__builtin_COLUMN"
                    | "__builtin_FUNCTION"
            )
        {
            return Ok(None);
        }
        // Written here: where the call begins, the builtin's name.
        let begin = self.call_begin.filter(|b| *b <= at).unwrap_or(at);
        let (site, scope) = self.call_site.unwrap_or((begin, self.ctx.scope));
        let text = |s: &str| s.as_bytes().to_vec();
        let bytes = match name {
            "__builtin_FUNCTION" => {
                // The function the expression is in; nothing outside one.
                let f = self.p.sema.past_local_aliases(scope);
                match self.p.sema.entity(f).kind {
                    crate::sema::EntityKind::Function(_) => text(&self.p.sema.entity(f).name),
                    _ => vec![],
                }
            }
            _ => {
                let (path, line, column) = self.p.sema.source_position(site).ok_or_else(|| {
                    self.unsupported(at, &format!("`{name}` without the unit's files"))
                })?;
                match name {
                    "__builtin_LINE" | "__builtin_COLUMN" => {
                        let n = if name == "__builtin_LINE" {
                            line
                        } else {
                            column
                        };
                        let t = self.builtin(Builtin::UnsignedInt);
                        let vt = self.scalar_of(t, at)?;
                        return Ok(Some(Operand::Value(constant(n as i128, vt, at)?, t)));
                    }
                    "__builtin_FILE_NAME" => text(path.rsplit(['/', '\\']).next().unwrap_or(&path)),
                    _ => text(&path),
                }
            }
        };
        let string = self.string_object(bytes, at)?;
        let (address, t) = self.value(string, at)?;
        Ok(Some(Operand::Value(address, t)))
    }

    fn for_effects(
        &mut self,
        operands: impl IntoIterator<Item = Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<()> {
        for o in operands {
            let (value, _) = self.value(o, at)?;
            if !matches!(value.kind, K::Literal(_) | K::Zero(_) | K::Name(_)) {
                out.push(Statement::Evaluate { value });
            }
        }
        Ok(())
    }

    /// A C11 atomic operation, `__c11_atomic_<op>`, as libc++ runs
    /// `std::atomic` on. The program runs on one thread, so each is its
    /// plain reads and writes, and the memory orders change nothing.
    fn c11_atomic(
        &mut self,
        op: &str,
        generic: bool,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let void = self.void_type();
        let bool_t = self.builtin(Builtin::Bool);
        let unit = || Expression::new(K::Literal(Literal::Unit), Span::EMPTY);
        let mut a = args.into_iter();
        match op {
            // Fences order nothing on one thread; the order is evaluated.
            "thread_fence" | "signal_fence" => {
                self.for_effects(a, at, out)?;
                return Ok(Some(Operand::Value(unit(), void)));
            }
            "is_lock_free" => {
                self.for_effects(a, at, out)?;
                return Ok(Some(Operand::Value(
                    Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY),
                    bool_t,
                )));
            }
            _ => {}
        }
        // The atomic object, through its pointer, and the scalar type it
        // holds.
        let Some(object) = a.next() else {
            return Err(LowerError::at(at, "an atomic operation without its object"));
        };
        let (pointer, pt) = self.value(object, at)?;
        let pointer = self.kept(pointer, ValueType::Pointer, out);
        let c = self.p.sema.canonical(pt);
        let Type::Pointer(pointee) = self.p.sema.ty(c).clone() else {
            return Err(LowerError::at(at, "an atomic operation on a non-pointer"));
        };
        let pointee = self.bare(pointee);
        let t = match self.p.sema.ty(pointee).clone() {
            Type::Atomic(inner) => self.bare(inner),
            _ => pointee,
        };
        let vt = self.scalar_of(t, at)?;
        let place = super::Lvalue::Memory(pointer.clone());
        let rest: Vec<Operand> = a.collect();
        let arg = |this: &mut Self, i: usize, to, out: &mut Vec<Statement>| -> Result<Expression> {
            let Some(o) = rest.get(i).cloned() else {
                return Err(LowerError::at(
                    at,
                    format!("`__c11_atomic_{op}` without its operands"),
                ));
            };
            this.value_as(o, to, at, out)
        };
        let pointer_t = self.p.sema.intern(Type::Pointer(t));
        // An operand that passes the object's value: GCC's generic forms
        // pass a pointer to it, read here.
        let input = |this: &mut Self, i: usize, out: &mut Vec<Statement>| -> Result<Expression> {
            if !generic {
                let v = arg(this, i, t, out)?;
                return Ok(this.kept(v, vt, out));
            }
            let from = arg(this, i, pointer_t, out)?;
            let from = this.kept(from, ValueType::Pointer, out);
            let v = this.load(&super::Lvalue::Memory(from), t, at)?;
            Ok(this.kept(v, vt, out))
        };
        // How many operands come before the orders: the generic forms of
        // load and exchange take a pointer the result is written to.
        let outputs = usize::from(generic && matches!(op, "load" | "exchange"));
        let result = match op {
            "init" | "store" => {
                let v = input(self, 0, out)?;
                self.for_effects(rest.iter().skip(1).cloned(), at, out)?;
                self.store(&place, t, v, at, out)?;
                Operand::Value(unit(), void)
            }
            "load" => {
                // The result pointer is read before the orders, as written.
                let to = if generic {
                    let to = arg(self, 0, pointer_t, out)?;
                    Some(self.kept(to, ValueType::Pointer, out))
                } else {
                    None
                };
                self.for_effects(rest.iter().skip(outputs).cloned(), at, out)?;
                let v = self.load(&place, t, at)?;
                let v = self.kept(v, vt, out);
                match to {
                    Some(to) => {
                        self.store(&super::Lvalue::Memory(to), t, v, at, out)?;
                        Operand::Value(unit(), void)
                    }
                    None => Operand::Value(v, t),
                }
            }
            "exchange" => {
                let v = input(self, 0, out)?;
                let to = if generic {
                    let to = arg(self, 1, pointer_t, out)?;
                    Some(self.kept(to, ValueType::Pointer, out))
                } else {
                    None
                };
                self.for_effects(rest.iter().skip(1 + outputs).cloned(), at, out)?;
                let old = self.load(&place, t, at)?;
                let old = self.kept(old, vt, out);
                self.store(&place, t, v, at, out)?;
                match to {
                    Some(to) => {
                        self.store(&super::Lvalue::Memory(to), t, old, at, out)?;
                        Operand::Value(unit(), void)
                    }
                    None => Operand::Value(old, t),
                }
            }
            "compare_exchange_strong" | "compare_exchange_weak" => {
                let expected = arg(self, 0, pointer_t, out)?;
                let expected = self.kept(expected, ValueType::Pointer, out);
                let desired = input(self, 1, out)?;
                self.for_effects(rest.iter().skip(2).cloned(), at, out)?;
                let expected_place = super::Lvalue::Memory(expected.clone());
                let current = self.load(&place, t, at)?;
                let current = self.kept(current, vt, out);
                // The object's bytes are compared, as the hardware does:
                // a floating `-0.0` is not `0.0`, and a NaN may equal
                // itself.
                let same = if matches!(vt, ValueType::Float | ValueType::Float32) {
                    let bits = ValueType::Fixed {
                        bits: if vt == ValueType::Float { 64 } else { 32 },
                        signedness: Signedness::Unsigned,
                    };
                    let read = |address: Expression| {
                        Expression::new(
                            K::Load {
                                value_type: bits,
                                address: Box::new(address),
                                order: Some(ByteOrder::Little),
                            },
                            Span::EMPTY,
                        )
                    };
                    binary(
                        BinaryOp::Equal,
                        read(pointer.clone()),
                        read(expected.clone()),
                    )
                } else {
                    let wanted = self.load(&expected_place, t, at)?;
                    binary(BinaryOp::Equal, current.clone(), wanted)
                };
                let equal = self.kept(same, ValueType::Boolean, out);
                let mut then_body = vec![];
                self.store(&place, t, desired, at, &mut then_body)?;
                let mut else_body = vec![];
                self.store(&expected_place, t, current, at, &mut else_body)?;
                out.push(Statement::If {
                    condition: equal.clone(),
                    then_body,
                    else_body,
                });
                Operand::Value(equal, bool_t)
            }
            "fetch_add" | "fetch_sub" | "fetch_and" | "fetch_or" | "fetch_xor" | "fetch_max"
            | "fetch_min" | "add_fetch" | "sub_fetch" | "and_fetch" | "or_fetch" | "xor_fetch" => {
                // `fetch_add` gives the value before; GCC's `add_fetch`,
                // the value after.
                let after = op.ends_with("_fetch");
                let op = match op {
                    "add_fetch" => "fetch_add",
                    "sub_fetch" => "fetch_sub",
                    "and_fetch" => "fetch_and",
                    "or_fetch" => "fetch_or",
                    "xor_fetch" => "fetch_xor",
                    other => other,
                };
                if !matches!(vt, ValueType::Fixed { .. }) {
                    return Err(
                        self.unsupported(at, &format!("`__c11_atomic_{op}` of a non-integer"))
                    );
                }
                let v = arg(self, 0, t, out)?;
                let v = self.kept(v, vt, out);
                self.for_effects(rest.iter().skip(1).cloned(), at, out)?;
                let old = self.load(&place, t, at)?;
                let old = self.kept(old, vt, out);
                let new = match op {
                    "fetch_add" => binary(BinaryOp::Add, old.clone(), v),
                    "fetch_sub" => binary(BinaryOp::Subtract, old.clone(), v),
                    "fetch_and" => binary(BinaryOp::BitAnd, old.clone(), v),
                    "fetch_or" => binary(BinaryOp::BitOr, old.clone(), v),
                    "fetch_xor" => binary(BinaryOp::BitXor, old.clone(), v),
                    _ => {
                        let r = self.temporary();
                        out.push(Statement::Let {
                            name: r.clone(),
                            value_type: Some(vt),
                            value: old.clone(),
                            span: self.span(at),
                        });
                        let replace = if op == "fetch_max" {
                            binary(BinaryOp::Less, old.clone(), v.clone())
                        } else {
                            binary(BinaryOp::Less, v.clone(), old.clone())
                        };
                        out.push(Statement::If {
                            condition: replace,
                            then_body: vec![Statement::Assign {
                                name: r.clone(),
                                value: v,
                                span: self.span(at),
                            }],
                            else_body: vec![],
                        });
                        super::conversions::name(&r)
                    }
                };
                if after {
                    let new = self.kept(new, vt, out);
                    self.store(&place, t, new.clone(), at, out)?;
                    Operand::Value(new, t)
                } else {
                    self.store(&place, t, new, at, out)?;
                    Operand::Value(old, t)
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}
