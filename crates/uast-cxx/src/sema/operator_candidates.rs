//! Built-in operator candidates ([over.built]) and the eligibility of
//! non-member operator candidates ([over.match.oper]/3.2).

use std::collections::HashMap;
use std::rc::Rc;

use super::{Builtin, Category, Context, EntityId, EntityKind, Env, Sema, Type, TypeId};
use crate::syntax::{AssignOperator, BinaryOperator, Operator, TypeName};

const ARITHMETIC: &[Builtin] = &[
    Builtin::Bool,
    Builtin::Char,
    Builtin::SignedChar,
    Builtin::UnsignedChar,
    Builtin::WChar,
    Builtin::Char8,
    Builtin::Char16,
    Builtin::Char32,
    Builtin::Short,
    Builtin::UnsignedShort,
    Builtin::Int,
    Builtin::UnsignedInt,
    Builtin::Long,
    Builtin::UnsignedLong,
    Builtin::LongLong,
    Builtin::UnsignedLongLong,
    Builtin::Int128,
    Builtin::UnsignedInt128,
    Builtin::Float,
    Builtin::Double,
    Builtin::LongDouble,
    Builtin::Float128,
];

const INTEGRAL: &[Builtin] = &[
    Builtin::Bool,
    Builtin::Char,
    Builtin::SignedChar,
    Builtin::UnsignedChar,
    Builtin::WChar,
    Builtin::Char8,
    Builtin::Char16,
    Builtin::Char32,
    Builtin::Short,
    Builtin::UnsignedShort,
    Builtin::Int,
    Builtin::UnsignedInt,
    Builtin::Long,
    Builtin::UnsignedLong,
    Builtin::LongLong,
    Builtin::UnsignedLongLong,
    Builtin::Int128,
    Builtin::UnsignedInt128,
];

impl Sema {
    /// Whether a non-member operator candidate `f`, with template
    /// arguments `env`, is eligible for operands `args`: when no operand
    /// has class type, some parameter corresponding to an operand of
    /// enumeration type must be that enumeration type (cv-qualified or
    /// not) or a reference to it ([over.match.oper]/3.2).
    pub(crate) fn nonmember_operator_eligible(
        &mut self,
        f: EntityId,
        env: Option<Rc<Env>>,
        args: &[(TypeId, Category)],
    ) -> bool {
        let mut enum_operands = vec![];
        for (i, &(t, _)) in args.iter().enumerate() {
            let c = self.canonical(t);
            let c = self.remove_reference(c);
            let c = self.canonical(c);
            let u = self.unqualified(c);
            match *self.ty(u) {
                Type::Record(_) => return true,
                Type::Enum(_) => enum_operands.push((i, u)),
                _ => {}
            }
        }
        if enum_operands.is_empty() {
            return true;
        }
        let EntityKind::Function(func) = self.entity(f).kind.clone() else {
            return true;
        };
        let TypeName::Function(ft) = &*func.ty else {
            return true;
        };
        let env = env.or_else(|| self.env_of(f));
        let ctx = Context::new(f, env);
        for (i, enum_ty) in enum_operands {
            let Some(param) = ft.parameters.get(i) else {
                continue;
            };
            let p = self.resolve_type(&param.ty, &ctx);
            let c = self.canonical(p);
            let c = self.remove_reference(c);
            let c = self.canonical(c);
            let u = self.unqualified(c);
            if u == enum_ty {
                return true;
            }
        }
        false
    }
}

impl Sema {
    /// The built-in candidates of [over.built] for `function` that take
    /// `args`, with their conversion ranks and result types.
    pub(crate) fn builtin_operator_candidates(
        &mut self,
        function: Operator,
        args: &[(TypeId, Category)],
    ) -> Vec<(Vec<u8>, TypeId)> {
        if args.len() != 2 {
            return vec![];
        }
        let mut candidates: Vec<(TypeId, TypeId, TypeId)> = vec![];
        if let Some(op) = function.binary() {
            self.binary_builtin_candidates(op, args, &mut candidates);
        } else if let Some(op) = function.assignment()
            && op != AssignOperator::Assign
        {
            self.assign_builtin_candidates(op, args, &mut candidates);
        }
        let mut cache: HashMap<(usize, TypeId), Option<u8>> = HashMap::new();
        let mut out = vec![];
        for (p0, p1, result) in candidates {
            let r0 = rank_cached(self, &mut cache, args[0], 0, p0);
            let r1 = rank_cached(self, &mut cache, args[1], 1, p1);
            if let (Some(r0), Some(r1)) = (r0, r1) {
                out.push((vec![r0, r1], result));
            }
        }
        out
    }

    fn binary_builtin_candidates(
        &mut self,
        op: BinaryOperator,
        args: &[(TypeId, Category)],
        out: &mut Vec<(TypeId, TypeId, TypeId)>,
    ) {
        use BinaryOperator as B;
        let bool_ty = self.intern(Type::Builtin(Builtin::Bool));
        match op {
            B::Add | B::Sub | B::Mul | B::Div | B::Rem | B::BitAnd | B::BitXor | B::BitOr => {
                let integral_only = matches!(op, B::Rem | B::BitAnd | B::BitXor | B::BitOr);
                let types = promoted_arithmetic(self, integral_only);
                for &l in &types {
                    for &r in &types {
                        let result = self.arithmetic(l, r);
                        out.push((l, r, result));
                    }
                }
                if matches!(op, B::Add | B::Sub) {
                    self.pointer_arithmetic_candidates(op, args, out);
                }
            }
            B::Shl | B::Shr => {
                let types = promoted_arithmetic(self, true);
                for &l in &types {
                    for &r in &types {
                        out.push((l, r, l));
                    }
                }
            }
            B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge => {
                let types = promoted_arithmetic(self, false);
                for &l in &types {
                    for &r in &types {
                        out.push((l, r, bool_ty));
                    }
                }
                self.pointer_comparison_candidates(args, bool_ty, out);
            }
            B::LogicalAnd | B::LogicalOr => {
                let types = promoted_arithmetic(self, false);
                for &l in &types {
                    for &r in &types {
                        out.push((l, r, bool_ty));
                    }
                }
                out.push((bool_ty, bool_ty, bool_ty));
                for p in observed_pointers(self, args) {
                    out.push((p, p, bool_ty));
                }
            }
            B::ThreeWay | B::PtrMemDot | B::PtrMemArrow => {}
        }
    }
}

impl Sema {
    fn pointer_arithmetic_candidates(
        &mut self,
        op: BinaryOperator,
        args: &[(TypeId, Category)],
        out: &mut Vec<(TypeId, TypeId, TypeId)>,
    ) {
        let points = observed_pointers(self, args);
        if points.is_empty() {
            return;
        }
        let ints = promoted_arithmetic(self, true);
        let ptrdiff = self.intern(Type::Builtin(Builtin::Long));
        for &p in &points {
            for &i in &ints {
                out.push((p, i, p));
                if op == BinaryOperator::Add {
                    out.push((i, p, p));
                }
            }
            if op == BinaryOperator::Sub {
                out.push((p, p, ptrdiff));
            }
        }
        if op == BinaryOperator::Sub {
            for &a in &points {
                for &b in &points {
                    if a != b {
                        out.push((a, b, ptrdiff));
                    }
                }
            }
        }
    }

    fn pointer_comparison_candidates(
        &mut self,
        args: &[(TypeId, Category)],
        bool_ty: TypeId,
        out: &mut Vec<(TypeId, TypeId, TypeId)>,
    ) {
        let points = observed_pointers(self, args);
        if points.is_empty() {
            return;
        }
        let null_ty = self.intern(Type::Builtin(Builtin::NullPtr));
        for &p in &points {
            out.push((p, p, bool_ty));
            out.push((p, null_ty, bool_ty));
            out.push((null_ty, p, bool_ty));
        }
        for &a in &points {
            for &b in &points {
                if a != b {
                    out.push((a, b, bool_ty));
                    out.push((b, a, bool_ty));
                }
            }
        }
    }

    fn assign_builtin_candidates(
        &mut self,
        op: AssignOperator,
        args: &[(TypeId, Category)],
        out: &mut Vec<(TypeId, TypeId, TypeId)>,
    ) {
        use AssignOperator as A;
        let integral_only = matches!(
            op,
            A::Rem | A::BitAnd | A::BitXor | A::BitOr | A::Shl | A::Shr
        );
        let lefts = if integral_only {
            all_integral(self)
        } else {
            all_arithmetic(self)
        };
        let rhs = promoted_arithmetic(self, integral_only);
        for &l in &lefts {
            let lref = self.intern(Type::LValueReference(l));
            for &r in &rhs {
                out.push((lref, r, lref));
            }
        }
        if matches!(op, A::Add | A::Sub)
            && let Some(p) = observed_pointer(self, args[0].0)
        {
            let pref = self.intern(Type::LValueReference(p));
            for &r in &promoted_arithmetic(self, true) {
                out.push((pref, r, pref));
            }
        }
    }
}

fn rank_cached(
    s: &mut Sema,
    cache: &mut HashMap<(usize, TypeId), Option<u8>>,
    arg: (TypeId, Category),
    index: usize,
    param: TypeId,
) -> Option<u8> {
    if let Some(r) = cache.get(&(index, param)) {
        return *r;
    }
    let r = s.rank(param, arg);
    cache.insert((index, param), r);
    r
}

fn promoted_arithmetic(s: &mut Sema, integral_only: bool) -> Vec<TypeId> {
    let source = if integral_only { INTEGRAL } else { ARITHMETIC };
    let mut out = vec![];
    for &b in source {
        let t = s.intern(Type::Builtin(b));
        let p = s.promote(t);
        let c = s.canonical(p);
        let u = s.unqualified(c);
        if !out.contains(&u) {
            out.push(u);
        }
    }
    out
}

fn all_arithmetic(s: &mut Sema) -> Vec<TypeId> {
    ARITHMETIC
        .iter()
        .map(|&b| s.intern(Type::Builtin(b)))
        .collect()
}

fn all_integral(s: &mut Sema) -> Vec<TypeId> {
    INTEGRAL
        .iter()
        .map(|&b| s.intern(Type::Builtin(b)))
        .collect()
}

fn observed_pointer(s: &mut Sema, t: TypeId) -> Option<TypeId> {
    let d = s.decay(t);
    let c = s.canonical(d);
    let u = s.unqualified(c);
    matches!(s.ty(u), Type::Pointer(_)).then_some(u)
}

fn observed_pointers(s: &mut Sema, args: &[(TypeId, Category)]) -> Vec<TypeId> {
    let mut out = vec![];
    for &(t, _) in args {
        if let Some(p) = observed_pointer(s, t)
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}
