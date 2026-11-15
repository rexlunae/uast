//! Canonical types: what a type is, its sugar taken away.

use std::rc::Rc;

use super::{Arg, Sema, Type, TypeId, Value};

impl Sema {
    /// The canonical type: aliases, written qualifiers and substituted
    /// parameters looked through.
    pub fn canonical(&mut self, t: TypeId) -> TypeId {
        if let Some(c) = self.canonical[t.index()] {
            return c;
        }
        let c = match self.ty(t).clone() {
            Type::Builtin(_)
            | Type::Record(_)
            | Type::Enum(_)
            | Type::Parameter(_)
            | Type::Unknown(_)
            | Type::Decltype(_)
            | Type::InitList(_)
            | Type::Overloaded(_) => t,
            Type::Qualified {
                inner,
                constant,
                volatile,
            } => {
                let i = self.canonical(inner);
                // An array's qualifiers are its elements'.
                match self.ty(i).clone() {
                    Type::ConstantArray { element, size } => {
                        let e = self.qualify(element, constant, volatile);
                        let e = self.canonical(e);
                        self.intern(Type::ConstantArray { element: e, size })
                    }
                    _ => {
                        let q = self.qualify(i, constant, volatile);
                        if q == t { t } else { self.canonical_shallow(q) }
                    }
                }
            }
            Type::Pointer(i) => {
                let i = self.canonical(i);
                self.intern(Type::Pointer(i))
            }
            Type::LValueReference(i) => {
                let i = self.canonical(i);
                self.intern(Type::LValueReference(i))
            }
            Type::RValueReference(i) => {
                let i = self.canonical(i);
                self.intern(Type::RValueReference(i))
            }
            Type::MemberPointer { class, pointee } => {
                let class = self.canonical(class);
                let pointee = self.canonical(pointee);
                self.intern(Type::MemberPointer { class, pointee })
            }
            Type::ConstantArray { element, size } => {
                let element = self.canonical(element);
                self.intern(Type::ConstantArray { element, size })
            }
            Type::IncompleteArray(i) => {
                let i = self.canonical(i);
                self.intern(Type::IncompleteArray(i))
            }
            Type::DependentArray { element, size } => {
                let element = self.canonical(element);
                self.intern(Type::DependentArray { element, size })
            }
            Type::Typedef { underlying, .. } => self.canonical(underlying),
            Type::Elaborated { named, .. } => self.canonical(named),
            Type::Substituted { replacement, .. } => self.canonical(replacement),
            Type::Specialization {
                template,
                arguments,
                aliased,
            } => match aliased {
                Some(a) => self.canonical(a),
                None => {
                    let args: Vec<Arg> = arguments.iter().map(|a| self.canonical_arg(a)).collect();
                    self.intern(Type::Specialization {
                        template,
                        arguments: Rc::from(args),
                        aliased: None,
                    })
                }
            },
            Type::DependentName {
                qualifier,
                name,
                arguments,
            } => {
                let qualifier = self.canonical(qualifier);
                self.intern(Type::DependentName {
                    qualifier,
                    name,
                    arguments,
                })
            }
            Type::Function {
                result,
                parameters,
                variadic,
            } => {
                let result = self.canonical(result);
                let parameters: Vec<TypeId> =
                    parameters.iter().map(|p| self.canonical(*p)).collect();
                self.intern(Type::Function {
                    result,
                    parameters: Rc::from(parameters),
                    variadic,
                })
            }
            Type::Atomic(i) => {
                let i = self.canonical(i);
                self.intern(Type::Atomic(i))
            }
            Type::Vector { element, bytes } => {
                let element = self.canonical(element);
                self.intern(Type::Vector { element, bytes })
            }
        };
        self.canonical[t.index()] = Some(c);
        c
    }

    /// A qualified type over a canonical one is canonical.
    fn canonical_shallow(&mut self, q: TypeId) -> TypeId {
        self.canonical[q.index()] = Some(q);
        q
    }

    /// A template argument with its types canonical and its value's
    /// spelling dropped.
    pub fn canonical_arg(&mut self, a: &Arg) -> Arg {
        match a {
            Arg::Type(t) => Arg::Type(self.canonical(*t)),
            Arg::Value(v) | Arg::Written(v, _) => Arg::Value(self.canonical_value(*v)),
            Arg::Pack(items) => {
                let items: Vec<Arg> = items.iter().map(|i| self.canonical_arg(i)).collect();
                Arg::Pack(Rc::from(items))
            }
            other => other.clone(),
        }
    }

    pub(crate) fn canonical_value(&mut self, v: Value) -> Value {
        match v {
            Value::Integer(i, t) => {
                let t = self.canonical(t);
                Value::Integer(i, t)
            }
            v => v,
        }
    }
}
