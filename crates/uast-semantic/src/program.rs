use crate::simplifier::Simplifier;
use crate::{
    Analysis, Declaration, Diagnostic, Function, Global, Layout, Statement, TypeDefinition, TypeId,
    ValueType,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A deliberately small, typed semantic IR. It does not claim to model every language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub functions: Vec<Function>,
    pub body: Vec<Statement>,
    /// Functions called but defined elsewhere.
    #[serde(default)]
    pub declarations: Vec<Declaration>,
    /// The records and arrays [`ValueType::Aggregate`] names.
    #[serde(default)]
    pub types: Vec<TypeDefinition>,
    /// Variables that exist for the whole run.
    #[serde(default)]
    pub globals: Vec<Global>,
    /// What the source declares of the program's addresses that a
    /// [`Pointer`](ValueType::Pointer) does not say, for
    /// [`infer_references`](Self::infer_references) to check.
    #[serde(default)]
    pub claims: crate::Claims,
    /// The functions that belong to a record, and as what: its methods,
    /// its constructors and its finalizer.
    #[serde(default)]
    pub members: Vec<crate::Member>,
    /// The records that implement an
    /// [`Interface`](TypeDefinition::Interface), each with the function
    /// that is each method for it.
    #[serde(default)]
    pub implementations: Vec<crate::Implementation>,
    /// Target ABI layout parameters (defaults to LP64 little-endian).
    #[serde(default)]
    pub target_layout: crate::TargetLayout,
    /// Hierarchical module/package/namespace definitions.
    #[serde(default)]
    pub modules: Vec<crate::Module>,
    /// Per-function semantic metadata (visibility, linkage, calling convention,
    /// effects, generics, lifetimes, variadic, evaluation order), keyed by function name.
    #[serde(default)]
    pub function_meta: std::collections::BTreeMap<String, crate::FunctionMeta>,
    /// Per-type semantic metadata (visibility, generics, record layout, bitfields,
    /// super-types, object model, text format, thread safety), keyed by `TypeId`.
    #[serde(default)]
    pub type_meta: std::collections::BTreeMap<TypeId, crate::TypeMeta>,
    /// Per-global semantic metadata (visibility, linkage, storage class, init order),
    /// keyed by global name.
    #[serde(default)]
    pub global_meta: std::collections::BTreeMap<String, crate::GlobalMeta>,
    /// Per-declaration semantic metadata (calling convention, linkage, effects),
    /// keyed by declaration name.
    #[serde(default)]
    pub declaration_meta: std::collections::BTreeMap<String, crate::DeclarationMeta>,
}

impl Program {
    /// The interface `ty` is, with its methods.
    pub fn interface(&self, ty: ValueType) -> Option<&[crate::InterfaceMethod]> {
        match ty {
            ValueType::Aggregate(id) => match self.definition(id)? {
                TypeDefinition::Interface { methods, .. } => Some(methods),
                _ => None,
            },
            _ => None,
        }
    }

    /// The interface method called by the name `function`: its
    /// interface, and where it is among the interface's methods.
    pub fn interface_method(&self, function: &str) -> Option<(crate::TypeId, usize)> {
        self.types.iter().enumerate().find_map(|(id, definition)| {
            let TypeDefinition::Interface { methods, .. } = definition else {
                return None;
            };
            let at = methods.iter().position(|m| m.function == function)?;
            Some((crate::TypeId(id as u32), at))
        })
    }

    /// Each interface method by the name it is called by: its interface,
    /// and where it is among the interface's methods
    /// ([`interface_method`](Self::interface_method) of every name, read
    /// once).
    pub fn interface_methods(&self) -> HashMap<&str, (crate::TypeId, usize)> {
        let mut methods = HashMap::new();
        for (id, definition) in self.types.iter().enumerate() {
            if let TypeDefinition::Interface { methods: of, .. } = definition {
                for (at, method) in of.iter().enumerate() {
                    methods
                        .entry(method.function.as_str())
                        .or_insert((crate::TypeId(id as u32), at));
                }
            }
        }
        methods
    }

    /// Where each implementation is among the program's, by its
    /// interface and its record
    /// ([`implementation`](Self::implementation) of every pair, read
    /// once).
    pub fn implementation_index(&self) -> HashMap<(crate::TypeId, crate::TypeId), usize> {
        let mut index = HashMap::new();
        for (at, implementation) in self.implementations.iter().enumerate() {
            index
                .entry((implementation.interface, implementation.of))
                .or_insert(at);
        }
        index
    }

    /// The implementation of the interface `interface` for the record
    /// `of`, and where it is among the program's implementations.
    pub fn implementation(
        &self,
        interface: crate::TypeId,
        of: crate::TypeId,
    ) -> Option<(usize, &crate::Implementation)> {
        self.implementations
            .iter()
            .enumerate()
            .find(|(_, i)| i.interface == interface && i.of == of)
    }

    /// What a call of each name gives: each function's, declaration's
    /// and interface method's return type. A `Let` with no type stated
    /// binds what its call gives.
    pub fn returns(&self) -> HashMap<String, ValueType> {
        let mut returns: HashMap<String, ValueType> = self
            .functions
            .iter()
            .map(|f| (f.name.clone(), f.return_type))
            .chain(
                self.declarations
                    .iter()
                    .map(|d| (d.name.clone(), d.return_type)),
            )
            .collect();
        for definition in &self.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    returns
                        .entry(method.function.clone())
                        .or_insert(method.return_type);
                }
            }
        }
        returns
    }

    /// The finalizer of the record `of`, when it has one.
    pub fn finalizer(&self, of: crate::TypeId) -> Option<&crate::Member> {
        self.members
            .iter()
            .find(|m| m.of == of && m.role == crate::MemberRole::Finalizer)
    }

    /// Whether a value of type `ty` is a record with a finalizer.
    pub fn finalized(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if self.finalizer(id).is_some())
    }

    /// Whether a value of type `ty` is, or has as a part, a reference
    /// that owns what it reaches or a record with a finalizer: such a
    /// value has one holder and is moved, never copied. However deep in
    /// it the owner is: the program's types and members are read once
    /// for the answer ([`Owners`](crate::Owners)), which a reader that
    /// asks of many types keeps instead.
    pub fn holds_owner(&self, ty: ValueType) -> bool {
        crate::Owners::new(self).holds_owner(ty)
    }

    /// The definition of a type this program defines.
    pub fn definition(&self, id: TypeId) -> Option<&TypeDefinition> {
        self.types.get(id.0 as usize)
    }

    /// Where a value of type `ty` sits in memory, or `None` for a type memory does
    /// not hold (`Unit`, unbounded `Integer`, `String`, a `Fixed` integer whose bits
    /// are not 8, 16, 32, 64 or 128) or one defined in terms of itself.
    ///
    /// A `Fixed` integer takes its bytes and is aligned to them; a `Boolean` takes
    /// one byte; a `Pointer` and a `Float` take eight. A reference to an access
    /// takes eight, the address of what it reaches; one to an interface sixteen,
    /// aligned to eight: that address, and beside it which implementation the
    /// value was lent as, as Rust's `&dyn` is. A record puts each field at the
    /// next multiple of its alignment, or every field at 0 when it overlaps, and is
    /// aligned to its most aligned field, its size rounded up to that alignment. An
    /// array is its elements end to end, aligned as one element. This is the C
    /// layout of the LP64 targets, and Rust's `#[repr(C)]`. A record or an
    /// array is laid out by a walk that keeps what it is laying out on the
    /// heap, each once, so a record nested in many others takes no more
    /// of the stack than one alone. Each call lays out again what it
    /// reaches: a reader that asks of many types keeps a
    /// [`ProgramLayouts`](crate::ProgramLayouts) of the program instead.
    pub fn layout(&self, ty: ValueType) -> Option<Layout> {
        crate::ProgramLayouts::new(self).layout(ty)
    }

    /// The offset in bytes of `field` within record `id`, and its type.
    pub fn field_offset(&self, id: TypeId, field: &str) -> Option<(u64, ValueType)> {
        let TypeDefinition::Record {
            fields,
            overlapping,
            ..
        } = self.definition(id)?
        else {
            return None;
        };
        let mut offset = 0u64;
        for f in fields {
            let layout = self.layout(f.value_type)?;
            if !overlapping {
                offset = offset.checked_next_multiple_of(layout.align)?;
            }
            if f.name == field {
                return Some((if *overlapping { 0 } else { offset }, f.value_type));
            }
            if !overlapping {
                offset = offset.checked_add(layout.size)?;
            }
        }
        None
    }

    /// The offset in bytes of each field of record `id`, in order, and its
    /// type: [`Program::field_offset`] of each, found in one walk of the
    /// fields, each record or array they nest laid out once for the walk
    /// ([`ProgramLayouts::field_offsets`](crate::ProgramLayouts::field_offsets),
    /// which a reader that asks of many records keeps instead).
    pub fn field_offsets(&self, id: TypeId) -> Option<Vec<(u64, ValueType)>> {
        crate::ProgramLayouts::new(self).field_offsets(id)
    }

    /// The layout of `ty` where it is no record or array, which are laid
    /// out from their parts ([`Program::layout`]): none for those.
    pub(crate) fn unit_layout(&self, ty: ValueType) -> Option<Layout> {
        let scalar = |size| Some(Layout { size, align: size });
        let ptr_size = u64::from(self.target_layout.pointer_bytes);
        let ptr_align = u64::from(self.target_layout.pointer_align);
        let ptr_layout = Layout {
            size: ptr_size,
            align: ptr_align,
        };
        match ty {
            ValueType::Fixed { bits, .. } => match bits {
                8 | 16 | 32 | 64 | 128 => scalar(u64::from(bits) / 8),
                _ => None,
            },
            // A vector of whole-byte lanes is its lanes side by side: as wide as
            // they are together and aligned as one lane is, the layout of an
            // array of them. A field that must sit at a wider boundary (C's
            // `__m128i`) is placed there by its record.
            ValueType::Vector { lanes, bits, .. } => match bits {
                8 | 16 | 32 | 64 | 128 if lanes.is_power_of_two() => Some(Layout {
                    size: u64::from(lanes) * u64::from(bits) / 8,
                    align: u64::from(bits) / 8,
                }),
                _ => None,
            },
            ValueType::FloatVector { lanes, format } if lanes.is_power_of_two() => Some(Layout {
                size: u64::from(lanes) * format.bytes(),
                align: format.bytes(),
            }),
            ValueType::FloatVector { .. } => None,
            ValueType::Boolean => scalar(1),
            ValueType::Char => scalar(4),
            ValueType::Never => Some(Layout { size: 0, align: 1 }),
            ValueType::Float16 => scalar(2),
            ValueType::Float32 => scalar(4),
            ValueType::Float => scalar(8),
            ValueType::Float128 => scalar(16),
            ValueType::Complex { format } => Some(Layout {
                size: format.bytes() * 2,
                align: format.bytes(),
            }),
            ValueType::Pointer => Some(ptr_layout),
            // A reference to an access is held as the address of what it
            // reaches; one to an interface or unsized run carries metadata
            // (vtable pointer / length) beside it (fat pointer: 2 * ptr_size).
            ValueType::Reference(id) => match self.definition(id)? {
                TypeDefinition::Access { target, .. } if self.interface(*target).is_some() => {
                    Some(Layout {
                        size: ptr_size * 2,
                        align: ptr_align,
                    })
                }
                TypeDefinition::Access { .. } => Some(ptr_layout),
                TypeDefinition::Function {
                    capture: crate::CaptureKind::None,
                    ..
                } => Some(ptr_layout),
                _ => None,
            },
            ValueType::Unit
            | ValueType::Integer
            | ValueType::String
            | ValueType::Bytes
            | ValueType::Decimal { .. }
            | ValueType::TypeParam(_)
            | ValueType::Dynamic
            | ValueType::Aggregate(_) => None,
        }
    }

    /// Resolves names, infers local types, checks calls/operators/returns and lexical scope.
    /// No target code should be emitted when this returns diagnostics.
    pub fn check(&self) -> Result<Analysis, Vec<Diagnostic>> {
        crate::checker::check(self)
    }

    /// Folds each function, and the top-level body, into fewer and larger statements,
    /// keeping what they compute (plan step L5c):
    ///
    /// - a definition read once, by the next statement to name its variable in the
    ///   same body, folds into that read, when the variable is dead after it and
    ///   nothing between jumps, changes what the definition reads, or, when the
    ///   definition reads memory, stores or calls;
    /// - a write no path reads is dropped, keeping any call it makes, and so are
    ///   bindings nothing names, code after a jump up to the next label a `Goto`
    ///   names, empty conditionals and labels no `Goto` names;
    /// - a binding whose value is never read moves to the first assignment to it,
    ///   and one read only by the next assignment to it folds into that;
    /// - conversions to a value's own type, between Booleans and bits and back, and
    ///   through wider bits fall away, as do operations with an identity operand;
    ///   `a - b == 0` becomes `a == b`; the low bits of a sum, difference, product
    ///   or bitwise result are worked out from its operands' low bits; adding a
    ///   constant above half its range becomes subtracting its negation.
    ///
    /// A body that binds one name twice, or reuses a parameter's name, is left as
    /// it is, and so is one that uses records, arrays, addresses or globals. Reading memory is taken to have no effect of its own, so a load whose
    /// value is not used is dropped.
    pub fn simplify(&mut self) {
        self.simplify_bodies();
    }

    /// Gives variables, and the parameters of the functions the program defines, the
    /// types their uses show (plan step L5d), then simplifies:
    ///
    /// - a `Fixed` variable read only through conversions to fewer bits becomes as
    ///   wide as the widest of them, unsigned;
    /// - an unsigned one read only through conversions to signed at its own width
    ///   becomes signed;
    /// - a `Fixed` one of at least 64 bits read only as the base of an address (converted to a pointer,
    ///   directly or with offsets added to it or taken from it first, or copied into
    ///   another such variable) becomes a pointer.
    ///
    /// Each write to a retyped variable converts its value, and each call converts
    /// what it passes to a retyped parameter. A narrower variable stays `Fixed`, since
    /// its address arithmetic wraps at its own width. A step that would leave a
    /// checked program failing its check is not taken. A body that binds one name
    /// twice, or leaves a binding's type unstated, keeps its types.
    pub fn infer_types(&mut self) {
        crate::retyper::Retyper::program(self);
    }

    /// How many times, on this thread, [`infer_references`](Self::infer_references)
    /// has made the references of a program and checked it: once for
    /// each program, once more where fields were made owners that the
    /// uses or the check refute, and once more where interfaces stated
    /// are not made. Its cost is a number of these.
    pub fn inferences() -> usize {
        crate::references::inferences()
    }

    /// Makes references of the pointers the program uses as references to
    /// one value, and says which pointers it left as addresses and why.
    ///
    /// A pointer parameter that `claims` gives a target, and a variable
    /// bound once to the address of another variable of its function (or of
    /// a part of one at constant indices), becomes a reference when all of
    /// this holds:
    ///
    /// - it is never assigned, and its name is bound once in its function;
    /// - every use of it loads or stores, at a constant offset, bytes that
    ///   are exactly one part of its target (a field, an element, or the
    ///   whole), compares it with null, or passes it (or the address of
    ///   such a part) to a parameter that itself becomes a reference;
    /// - every call of its function in the program passes it the address
    ///   of a variable so used, a reference parameter of the caller, or
    ///   null, and the function's own address is never taken;
    /// - no call passes the variable it reaches twice, or uses that
    ///   variable in another argument of the same call.
    ///
    /// A variable whose address is used only by such references is then
    /// read and written in place, and the variables that held its address
    /// are gone. A parameter's reference writes
    /// ([`Hold::Borrowed`](crate::Hold::Borrowed) `mutable`) exactly when a
    /// store goes through it or it is passed on to one that writes. It is
    /// `nullable` when it is compared with null, when a call passes it
    /// null or a nullable reference, or when its function is in
    /// `claims.exported` and does not read or write through it on every
    /// path before anything a caller could observe; otherwise a call with
    /// null had no defined meaning, and the reference reaches a value.
    ///
    /// The program must pass [`check`](Self::check) before, and passes it
    /// after: were the result not to, nothing is changed.
    pub fn infer_references(&mut self) -> Vec<crate::Fallback> {
        let claims = self.claims.clone();
        let fallbacks = crate::references::infer(self, &claims);
        self.finalize();
        let mut fallbacks = fallbacks;
        fallbacks.extend(self.construct());
        fallbacks
    }

    /// Makes finalizers of the program's destructors
    /// ([`MemberRole::Destructor`](crate::MemberRole::Destructor)). A
    /// destructor becomes its record's
    /// [`Finalizer`](crate::MemberRole::Finalizer), and its calls are no
    /// longer written, when they are exactly the calls a finalizer
    /// runs: it takes one borrow of the record that always reaches
    /// one and gives nothing; every variable that holds the
    /// record is ended by a call of it at the end of the variable's
    /// scope, the last bound first, and before each `Return`, `Break`
    /// or `Continue` that leaves the scope, where the `Return` gives a
    /// literal, a zero or a variable of the function, in a scope open
    /// there, that is not addressed or borrowed; no variable whose
    /// address the function takes is bound after a variable of the
    /// record while that one's scope is open; no variable with a finalizer already that
    /// was bound later ends in the same place; it is called and named nowhere else; no
    /// function that holds the record binds a name twice; and the
    /// program then passes [`check`](Self::check), which holds a value
    /// with a finalizer to a variable of a function. Otherwise the
    /// destructor stays a method the program calls. A program that does
    /// not check is left as it is. What of the check the records' types
    /// and the values made of them show declines a destructor before the
    /// program is checked, which is then checked once with every
    /// finalizer made, and each with a check of its own only where that
    /// fails.
    /// [`infer_references`](Self::infer_references) runs this once the
    /// pointers are references, before [`construct`](Self::construct).
    pub fn finalize(&mut self) {
        crate::ended::run(self);
    }

    /// Makes constructors of the program's initializers
    /// ([`MemberRole::Initializer`](crate::MemberRole::Initializer)): for
    /// an initializer whose first parameter is a borrow of its record
    /// that writes and always reaches one, each variable of a function
    /// bound to the record's zero and filled by the initializer in the
    /// next statement, with nothing else of the variable used there, is
    /// bound to what a new function gives (a variable of the top-level
    /// body is filled where it is bound, and nothing is said of it). That function takes the
    /// initializer's other parameters, binds a variable to the zero,
    /// runs the initializer on it and returns it, and is a
    /// [`Constructor`](crate::MemberRole::Constructor) of the record
    /// named `new` (`new_2`, ... where the record has more). The
    /// initializer stays a method, which is what fills a value where it
    /// stands: a field of another record, or a place the caller gives.
    ///
    /// The function's variable ends when it returns, so an initializer
    /// makes one only where it holds the borrow it is given for the call
    /// alone: it reads and writes through it, and passes it on only to
    /// a parameter of a function of the program that holds it so too.
    /// The value filled is then the same wherever it stands. The
    /// function moves the
    /// variable out where the record has a finalizer, which then runs
    /// for the caller's variable only.
    ///
    /// Each initializer that fills a variable and of which no
    /// constructor is made is given back, by its function and its
    /// member's name, with why: it does not take such a borrow first,
    /// takes its other parameters otherwise than plainly by position,
    /// or gives a value
    /// ([`InitializerShape`](crate::FallbackReason::InitializerShape));
    /// it may keep the borrow
    /// ([`BorrowKept`](crate::FallbackReason::BorrowKept)); its record
    /// holds an owner and has no finalizer, so no function gives a value
    /// of it back ([`OwnerHeld`](crate::FallbackReason::OwnerHeld)); it
    /// takes an owner, which the function would have to hand on
    /// ([`OwnerTaken`](crate::FallbackReason::OwnerTaken)). The others
    /// make theirs, each function named apart from every name of the
    /// program. The program is checked once with them all; only where
    /// that fails is each kept with a check of its own, and the rest
    /// given back
    /// ([`ConstructorUnchecked`](crate::FallbackReason::ConstructorUnchecked)).
    /// [`infer_references`](Self::infer_references) runs this once the
    /// pointers are references, and gives these with its own. The
    /// program must pass [`check`](Self::check) before, and passes it
    /// after.
    pub fn construct(&mut self) -> Vec<crate::Fallback> {
        crate::constructed::run(self)
    }

    fn simplify_bodies(&mut self) {
        let returns = self.returns();
        let globals: std::collections::HashSet<&str> =
            self.globals.iter().map(|g| g.name.as_str()).collect();
        // What makes a value with a finalizer binds a variable whose end
        // runs it, stated or not: such a body is left as it is. Which
        // records have one is read once.
        let owners = crate::Owners::new(self);
        let finalized = |ty: ValueType| owners.finalized(ty);
        let makes = |body: &[Statement]| {
            let mut makes = false;
            crate::names::each_statement(body, &mut |statement| {
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |e| {
                        makes |= match &e.kind {
                            crate::ExpressionKind::Call { function, .. } => {
                                returns.get(function).is_some_and(|ty| finalized(*ty))
                            }
                            crate::ExpressionKind::CallAddress { return_type, .. } => {
                                finalized(*return_type)
                            }
                            crate::ExpressionKind::Load { value_type, .. } => {
                                finalized(*value_type)
                            }
                            _ => false,
                        };
                    });
                }
            });
            makes
        };
        let kept: std::collections::HashSet<String> = self
            .functions
            .iter()
            .filter(|f| makes(&f.body))
            .map(|f| f.name.clone())
            .collect();
        for function in &mut self.functions {
            let constant_time = self
                .function_meta
                .get(&function.name)
                .is_some_and(|m| m.effects.constant_time);
            if !constant_time
                && crate::names::plain(&function.body, &globals)
                && !kept.contains(&function.name)
                && !function.parameters.iter().any(|p| {
                    matches!(
                        p.value_type,
                        ValueType::Aggregate(_) | ValueType::Reference(_)
                    )
                })
            {
                Simplifier::body(&returns, &function.parameters, &mut function.body);
            }
        }
        if crate::names::plain(&self.body, &globals) {
            Simplifier::body(&returns, &[], &mut self.body);
        }
    }
}
