use super::{Numbered, NumberedBody};
use crate::{
    BinaryOp, Expression, ExpressionKind as K, Function, Literal, Statement, TypeDefinition,
    TypeId, UnaryOp, ValueType,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Shows that a record that holds a number
/// ([`Claims::tagged`](crate::Claims::tagged)) is reached only as what
/// it is, by its variable or through a reference, and never as bytes at
/// an address.
///
/// [`Numbered`] reads each statement that names the number. An address
/// names nothing: a store through one writes whatever bytes of its block
/// it is computed to reach, the number among them, and what the program
/// does not define may do so with what it is given. So that every write
/// of a number is one `Numbered` reads, no address is made of what
/// holds one, by whatever way the program comes to have references. A
/// value is *guarded* when it is such a record, has one in it, or has
/// in it a reference that reaches a guarded value or a part of one
/// ([`inner`](Self::inner)); a reference to an interface, and one whose
/// target is not known, reach one. Then:
///
/// - the address is taken of no variable that holds a guarded value
///   (of what a reference reaches there is no address: the checker
///   refuses it);
/// - no guarded value is loaded from an address or stored to one;
/// - nothing the program does not define (a function it declares, or
///   one called by its address) is given a guarded value or gives one;
/// - no function called from where the call is not seen (one that is
///   [exported](crate::Claims::exported), or whose address is taken)
///   takes a guarded value or gives one;
/// - no record whose fields overlap has a guarded field, which its
///   other fields would write.
///
/// What is left to write a number is a `Set` of its field, of the
/// record whole or of a value the record is in, each of which
/// `Numbered` reads. An index into a run is none: a run reaches on to
/// the end of the block it starts in and no further back than its
/// start, and the number of a value shown to hold it is the first
/// thing in its block (the value is a variable, the number its first
/// field), where no run starts but one of the variable whole, whose
/// one element is the record.
#[derive(Debug)]
pub(crate) struct Enclosed<'a, 'b> {
    numbered: &'b Numbered<'a>,
    /// Each function read, the top-level body last, with the type of
    /// each of its names.
    read: Vec<(&'b Function, BTreeMap<String, Option<ValueType>>)>,
    /// What a call of each name gives: a function's result, a
    /// declaration's or a method's.
    gives: BTreeMap<&'b str, ValueType>,
    /// The types that a reference to may reach as a part of a guarded
    /// value, or in the block of one: each is the target of a reference
    /// borrowed from a variable that holds a guarded value. Where such
    /// a reference is read as bytes, it is an address in that block.
    inner: HashSet<ValueType>,
}

impl<'a, 'b> Enclosed<'a, 'b> {
    /// Reads the program of `numbered`, whose top-level statements are
    /// those of `body`.
    pub(crate) fn new(numbered: &'b Numbered<'a>, body: &'b Function) -> Self {
        let program = numbered.program;
        let mut gives = BTreeMap::new();
        for declaration in &program.declarations {
            if declaration.kind.is_function() {
                gives.insert(declaration.name.as_str(), declaration.return_type);
            }
        }
        for definition in &program.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    gives.insert(method.function.as_str(), method.return_type);
                }
            }
        }
        for function in &program.functions {
            gives.insert(function.name.as_str(), function.return_type);
        }
        let mut enclosed = Self {
            numbered,
            read: program
                .functions
                .iter()
                .chain([body])
                .map(|function| (function, numbered.types(function)))
                .collect(),
            gives,
            inner: HashSet::new(),
        };
        // What is borrowed from a guarded variable makes its target one
        // more that references reach inside guarded values, which makes
        // more variables guarded: until nothing is added.
        loop {
            let mut found = HashSet::new();
            enclosed.each_expression(&mut |_, types, part| {
                if let K::Borrow { place, value_type } = &part.kind
                    && let Some(target) = numbered.reached(*value_type)
                    && !enclosed.inner.contains(&target)
                    && enclosed.holds(types, &place.root)
                {
                    found.insert(target);
                }
            });
            if found.is_empty() {
                return enclosed;
            }
            enclosed.inner.extend(found);
        }
    }

    /// Calls `visit` with each statement of the program, its function
    /// and the types of that function's names.
    fn each_statement(
        &self,
        visit: &mut impl FnMut(&Function, &BTreeMap<String, Option<ValueType>>, &Statement),
    ) {
        for (function, types) in &self.read {
            crate::names::each_statement(&function.body, &mut |statement| {
                visit(function, types, statement);
            });
        }
    }

    /// Calls `visit` with each expression the program evaluates and
    /// each expression in it, its function and the types of that
    /// function's names: what statements evaluate, what parameters are
    /// given where a call leaves them out, and what globals are bound
    /// to, which the top-level body is taken to evaluate.
    fn each_expression(
        &self,
        visit: &mut impl FnMut(&Function, &BTreeMap<String, Option<ValueType>>, &Expression),
    ) {
        for (function, types) in &self.read {
            for default in function
                .parameters
                .iter()
                .filter_map(|p| p.default.as_ref())
            {
                NumberedBody::each(default, &mut |part| visit(function, types, part));
            }
        }
        self.each_statement(&mut |function, types, statement| {
            for expression in crate::names::expressions(statement) {
                NumberedBody::each(expression, &mut |part| visit(function, types, part));
            }
        });
        if let Some((body, types)) = self.read.last() {
            for global in &self.numbered.program.globals {
                NumberedBody::each(&global.value, &mut |part| visit(body, types, part));
            }
        }
    }

    /// Whether a value of type `ty` is guarded.
    pub(crate) fn guards(&self, ty: ValueType) -> bool {
        self.guards_within(ty, &mut BTreeSet::new())
    }

    /// Whether a value of type `ty` is guarded by what is in it apart
    /// from the types `seen`, which are being read: a type that holds
    /// only itself guards nothing.
    fn guards_within(&self, ty: ValueType, seen: &mut BTreeSet<TypeId>) -> bool {
        let id = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => id,
            // What it holds is not known.
            ValueType::Dynamic => return true,
            _ => return false,
        };
        if self.numbered.claims.tagged.contains_key(&id) {
            return true;
        }
        if !seen.insert(id) {
            return false;
        }
        match self.numbered.program.definition(id) {
            Some(TypeDefinition::Record { fields, .. }) => fields
                .iter()
                .any(|field| self.guards_within(field.value_type, seen)),
            Some(TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. }) => {
                self.guards_within(*element, seen)
            }
            Some(TypeDefinition::Access { target, .. }) => {
                self.inner.contains(target) || self.guards_within(*target, seen)
            }
            // A value lent as an interface holds a number; what else a
            // reference reaches is not read.
            Some(
                TypeDefinition::Interface { .. }
                | TypeDefinition::Object { .. }
                | TypeDefinition::List { .. },
            )
            | None => true,
        }
    }

    /// Whether the variable `name` holds a guarded value, or may: its
    /// type is not known.
    fn holds(&self, types: &BTreeMap<String, Option<ValueType>>, name: &str) -> bool {
        types
            .get(name)
            .copied()
            .flatten()
            .is_none_or(|ty| self.guards(ty))
    }

    /// Whether what `e` gives is guarded, or may be: its type is not
    /// known.
    fn guarded(&self, types: &BTreeMap<String, Option<ValueType>>, e: &Expression) -> bool {
        self.type_of(types, e).is_none_or(|ty| self.guards(ty))
    }

    /// The type of what `e` gives, where it is told without doubt.
    fn type_of(
        &self,
        types: &BTreeMap<String, Option<ValueType>>,
        e: &Expression,
    ) -> Option<ValueType> {
        let program = self.numbered.program;
        match &e.kind {
            K::Literal(literal) => Some(match literal {
                Literal::Fixed {
                    bits, signedness, ..
                } => ValueType::Fixed {
                    bits: *bits,
                    signedness: *signedness,
                },
                Literal::Integer(_) => ValueType::Integer,
                Literal::Float(_) => ValueType::Float,
                Literal::Boolean(_) => ValueType::Boolean,
                Literal::String(_) => ValueType::String,
                Literal::Bytes(_) => ValueType::Bytes,
                Literal::Unit => ValueType::Unit,
            }),
            K::Name(name) => match types.get(name) {
                Some(ty) => *ty,
                // A constant the program declares.
                None => program
                    .declarations
                    .iter()
                    .find(|d| d.name == *name && !d.kind.is_function())
                    .map(|d| d.return_type),
            },
            K::Convert { to, .. } => Some(*to),
            K::Target { reference } => self.numbered.reached(self.type_of(types, reference)?),
            K::Load { value_type, .. }
            | K::Record { value_type, .. }
            | K::Array { value_type, .. }
            | K::Zero(value_type)
            | K::Borrow { value_type, .. }
            | K::Text { value_type, .. }
            | K::Own { value_type, .. }
            | K::Repeat { value_type, .. }
            | K::Measure { value_type, .. } => Some(*value_type),
            K::CallAddress { return_type, .. } => Some(*return_type),
            K::Address(_) | K::FunctionAddress { .. } => Some(ValueType::Pointer),
            K::Resize { .. } => Some(ValueType::Unit),
            K::Move { place } => self.numbered.place_type(types, place),
            K::Call { function, .. } => self.gives.get(function.as_str()).copied(),
            K::Unary { op, operand } => match op {
                UnaryOp::Not => Some(ValueType::Boolean),
                UnaryOp::Negate | UnaryOp::BitNot => self.type_of(types, operand),
            },
            K::Binary { op, left, right } => match op {
                // A Boolean, or a vector of what its lanes compare to:
                // no value with anything in it.
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::And
                | BinaryOp::Or => Some(ValueType::Boolean),
                // A number of the type of either operand, or an
                // address a number is added to.
                _ => self
                    .type_of(types, left)
                    .or_else(|| self.type_of(types, right)),
            },
            K::Field { value, field } => {
                let ValueType::Aggregate(id) = self.type_of(types, value)? else {
                    return None;
                };
                match program.definition(id)? {
                    TypeDefinition::Record { fields, .. } => fields
                        .iter()
                        .find(|f| f.name == *field)
                        .map(|f| f.value_type),
                    _ => None,
                }
            }
            K::Index { value, .. } => match self.type_of(types, value)? {
                ValueType::Aggregate(id) => match program.definition(id)? {
                    TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. } => {
                        Some(*element)
                    }
                    _ => None,
                },
                ValueType::Vector {
                    bits, signedness, ..
                } => Some(ValueType::Fixed { bits, signedness }),
                _ => None,
            },
            _ => None,
        }
    }

    /// The first variable `e` names, to report it by.
    fn named(e: &Expression) -> String {
        let mut named = String::new();
        NumberedBody::each(e, &mut |part| {
            if !named.is_empty() {
                return;
            }
            match &part.kind {
                K::Name(name) => named.clone_from(name),
                K::Borrow { place, .. }
                | K::Address(place)
                | K::Move { place }
                | K::Measure { place, .. }
                | K::Resize { place, .. } => named.clone_from(&place.root),
                _ => {}
            }
        });
        named
    }

    /// A function and a name in it by which a guarded value is, or may
    /// be, reached as bytes at an address; nothing where none is.
    pub(crate) fn held(&self) -> Result<(), (String, String)> {
        let program = self.numbered.program;
        for definition in &program.types {
            if let TypeDefinition::Record {
                name,
                fields,
                overlapping: true,
                ..
            } = definition
                && fields.iter().any(|field| self.guards(field.value_type))
            {
                return Err((String::new(), name.clone()));
            }
        }
        // What the program does not define takes and gives nothing
        // guarded.
        for declaration in &program.declarations {
            if self.guards(declaration.return_type)
                || declaration
                    .parameters
                    .iter()
                    .any(|p| self.guards(p.value_type))
            {
                return Err((String::new(), declaration.name.clone()));
            }
        }
        // Nor does a function that it may call.
        let mut addressed: BTreeSet<String> = BTreeSet::new();
        self.each_expression(&mut |_, _, part| {
            if let K::FunctionAddress { name } = &part.kind {
                addressed.insert(name.clone());
            }
        });
        for function in &program.functions {
            if !self.numbered.claims.exported.contains(&function.name)
                && !addressed.contains(&function.name)
            {
                continue;
            }
            if let Some(parameter) = function
                .parameters
                .iter()
                .find(|p| self.guards(p.value_type))
            {
                return Err((function.name.clone(), parameter.name.clone()));
            }
            if self.guards(function.return_type) {
                return Err((function.name.clone(), String::new()));
            }
        }
        let mut found: Option<(String, String)> = None;
        self.each_statement(&mut |function, types, statement| {
            if let Statement::Store { value, .. } = statement
                && self.guarded(types, value)
            {
                found.get_or_insert_with(|| (function.name.clone(), Self::named(value)));
            }
        });
        self.each_expression(&mut |function, types, part| {
            let named = match &part.kind {
                K::Address(place) => self.holds(types, &place.root).then(|| place.root.clone()),
                K::Load {
                    value_type,
                    address,
                    ..
                } => self.guards(*value_type).then(|| Self::named(address)),
                K::Call {
                    function: callee,
                    arguments,
                } if !self.numbered.defined.contains(callee.as_str()) => arguments
                    .iter()
                    .find(|argument| self.guarded(types, argument))
                    .map(Self::named),
                K::CallAddress {
                    arguments,
                    return_type,
                    ..
                } => {
                    if self.guards(*return_type) {
                        Some(String::new())
                    } else {
                        arguments
                            .iter()
                            .find(|argument| self.guarded(types, argument))
                            .map(Self::named)
                    }
                }
                _ => None,
            };
            if let Some(name) = named {
                found.get_or_insert_with(|| (function.name.clone(), name));
            }
        });
        found.map_or(Ok(()), Err)
    }
}
