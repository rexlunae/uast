use super::{Declined, Numbered, NumberedBody};
use crate::{
    BinaryOp, Expression, ExpressionKind as K, FallbackReason, Function, Literal, Statement,
    TypeDefinition, TypeId, UnaryOp, ValueType,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The interfaces of a value that is not guarded.
static NONE: BTreeSet<TypeId> = BTreeSet::new();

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
/// ([`inner`](Self::inner)); a reference to an interface reaches the
/// records that implement it, and one whose target is not known may
/// reach any. It is guarded for the interfaces of the records it holds
/// or reaches so ([`guards`](Self::guards)), and what is found here is
/// found for those interfaces: the others are made. Then:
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
    gives: HashMap<&'b str, ValueType>,
    /// What each constant the program declares holds.
    constants: HashMap<&'b str, ValueType>,
    /// The records each interface is implemented by.
    implemented: HashMap<TypeId, Vec<TypeId>>,
    /// The types that a reference to may reach as a part of a guarded
    /// value, or in the block of one, with the interfaces that value is
    /// guarded for: each is the target of a reference borrowed from a
    /// variable that holds a guarded value. Where such a reference is
    /// read as bytes, it is an address in that block.
    inner: HashMap<ValueType, BTreeSet<TypeId>>,
    /// For each type, by its place among the program's, the interfaces
    /// a value of it is guarded for.
    guard: Vec<BTreeSet<TypeId>>,
}

impl<'a, 'b> Enclosed<'a, 'b> {
    /// Reads the program of `numbered`, whose top-level statements are
    /// those of `body`.
    pub(crate) fn new(numbered: &'b Numbered<'a>, body: &'b Function) -> Self {
        let program = numbered.program;
        let mut gives = HashMap::new();
        let mut constants = HashMap::new();
        for declaration in &program.declarations {
            if declaration.kind.is_function() {
                gives.insert(declaration.name.as_str(), declaration.return_type);
            } else {
                constants
                    .entry(declaration.name.as_str())
                    .or_insert(declaration.return_type);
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
        // What implements an interface is stated, by the number each
        // record holds or by the functions that are its methods.
        let mut implemented: HashMap<TypeId, Vec<TypeId>> = HashMap::new();
        for (record, stated) in &numbered.claims.tagged {
            implemented
                .entry(stated.interface)
                .or_default()
                .push(*record);
        }
        for implementation in &program.implementations {
            implemented
                .entry(implementation.interface)
                .or_default()
                .push(implementation.of);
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
            constants,
            implemented,
            inner: HashMap::new(),
            guard: vec![BTreeSet::new(); program.types.len()],
        };
        enclosed.settle();
        // What is borrowed from a guarded variable makes its target one
        // more that references reach inside guarded values, which makes
        // more variables guarded: until nothing is added.
        loop {
            let mut found: HashMap<ValueType, BTreeSet<TypeId>> = HashMap::new();
            enclosed.each_expression(&mut |_, types, part| {
                if let K::Borrow { place, value_type } = &part.kind
                    && let Some(target) = numbered.reached(*value_type)
                {
                    let held = enclosed.holds(types, &place.root);
                    let known = enclosed.inner.get(&target).unwrap_or(&NONE);
                    if !held.is_subset(known) {
                        found
                            .entry(target)
                            .or_default()
                            .extend(held.iter().copied());
                    }
                }
            });
            if found.is_empty() {
                return enclosed;
            }
            for (target, of) in found {
                enclosed.inner.entry(target).or_default().extend(of);
            }
            enclosed.settle();
        }
    }

    /// Settles what each type is guarded for by what its parts are,
    /// with the types references reach inside guarded values as they
    /// are known so far: until nothing is added. A type that holds only
    /// itself adds nothing to itself.
    fn settle(&mut self) {
        let numbered = self.numbered;
        loop {
            let mut grown = false;
            for (at, definition) in numbered.program.types.iter().enumerate() {
                let id = TypeId(at as u32);
                let mut of = std::mem::take(&mut self.guard[at]);
                let before = of.len();
                if let Some(stated) = numbered.tagged.get(&id) {
                    of.insert(stated.interface);
                }
                match definition {
                    TypeDefinition::Record { fields, .. } => {
                        for field in fields {
                            of.extend(self.guards(field.value_type).iter().copied());
                        }
                    }
                    TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. } => {
                        of.extend(self.guards(*element).iter().copied());
                    }
                    TypeDefinition::Access { target, .. } => {
                        of.extend(self.guards(*target).iter().copied());
                        if let Some(inner) = self.inner.get(target) {
                            of.extend(inner.iter().copied());
                        }
                    }
                    // What is lent as an interface is one of the
                    // records that implement it.
                    TypeDefinition::Interface { .. } => {
                        if numbered.interfaces.contains(&id) {
                            of.insert(id);
                        }
                        for record in self.implemented.get(&id).into_iter().flatten() {
                            of.extend(self.guards(ValueType::Aggregate(*record)).iter().copied());
                        }
                    }
                    // What else a reference reaches is not read.
                    TypeDefinition::Object { .. } | TypeDefinition::List { .. } => {
                        of.extend(numbered.interfaces.iter().copied());
                    }
                }
                grown |= of.len() != before;
                self.guard[at] = of;
            }
            if !grown {
                return;
            }
        }
    }

    /// What a variable of each type the program's variables have is
    /// guarded for, where it is guarded at all: its parameters, what
    /// its functions and its top-level body bind with a type, and its
    /// globals. Each type once.
    pub(crate) fn variables(&self) -> Vec<BTreeSet<TypeId>> {
        let mut types: HashSet<ValueType> = HashSet::new();
        for (function, _) in &self.read {
            types.extend(function.parameters.iter().map(|p| p.value_type));
            crate::names::each_statement(&function.body, &mut |statement| {
                if let Statement::Let {
                    value_type: Some(ty),
                    ..
                } = statement
                {
                    types.insert(*ty);
                }
            });
        }
        types.extend(self.numbered.program.globals.iter().map(|g| g.value_type));
        types
            .into_iter()
            .map(|ty| self.guards(ty))
            .filter(|of| !of.is_empty())
            .cloned()
            .collect()
    }

    /// The interfaces `declined`, with each that a variable guarded for
    /// one of those is guarded for, and so on; `guard` is what each
    /// type of a variable is guarded for, as
    /// [`variables`](Self::variables) gives it. Where an interface is not
    /// made its methods take an address, and a variable lent as it, or
    /// that holds what is, is passed as one; then the variable's bytes
    /// are reached, and the number of each record it holds or reaches,
    /// so that the interfaces of those are not made either. Each type is
    /// read once.
    pub(crate) fn closed(
        guard: &[BTreeSet<TypeId>],
        declined: &BTreeSet<TypeId>,
    ) -> BTreeSet<TypeId> {
        // The types guarded for each interface.
        let mut guarded: HashMap<TypeId, Vec<usize>> = HashMap::new();
        for (at, of) in guard.iter().enumerate() {
            for interface in of {
                guarded.entry(*interface).or_default().push(at);
            }
        }
        let mut closed = declined.clone();
        let mut read = vec![false; guard.len()];
        let mut waiting: Vec<TypeId> = declined.iter().copied().collect();
        while let Some(interface) = waiting.pop() {
            for &at in guarded.get(&interface).into_iter().flatten() {
                if std::mem::replace(&mut read[at], true) {
                    continue;
                }
                for other in &guard[at] {
                    if closed.insert(*other) {
                        waiting.push(*other);
                    }
                }
            }
        }
        closed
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

    /// The interfaces a value of type `ty` is guarded for: those of the
    /// records with a number that it holds or reaches. None where it is
    /// not guarded; all where what it holds is not known.
    pub(crate) fn guards(&self, ty: ValueType) -> &BTreeSet<TypeId> {
        match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => self
                .guard
                .get(id.0 as usize)
                .unwrap_or(&self.numbered.interfaces),
            ValueType::Dynamic => &self.numbered.interfaces,
            _ => &NONE,
        }
    }

    /// The interfaces the variable `name` holds a guarded value for:
    /// all where its type is not known.
    fn holds(&self, types: &BTreeMap<String, Option<ValueType>>, name: &str) -> &BTreeSet<TypeId> {
        match self.numbered.named(types, name) {
            Some(ty) => self.guards(ty),
            None => &self.numbered.interfaces,
        }
    }

    /// The interfaces what `e` gives is guarded for: all where its type
    /// is not known.
    fn guarded(
        &self,
        types: &BTreeMap<String, Option<ValueType>>,
        e: &Expression,
    ) -> &BTreeSet<TypeId> {
        match self.type_of(types, e) {
            Some(ty) => self.guards(ty),
            None => &self.numbered.interfaces,
        }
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
            // A variable, or a constant the program declares.
            K::Name(name) => match types.get(name) {
                Some(ty) => *ty,
                None => self
                    .numbered
                    .globals
                    .get(name.as_str())
                    .or_else(|| self.constants.get(name.as_str()))
                    .copied(),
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

    /// Each name by which a guarded value is, or may be, reached as
    /// bytes at an address, with its function and the interfaces the
    /// value is guarded for; nothing where none is.
    pub(crate) fn held(&self) -> Vec<Declined> {
        let program = self.numbered.program;
        let mut declined: Vec<Declined> = vec![];
        let mut exposed = |function: &str, name: &str, of: &BTreeSet<TypeId>| {
            if !of.is_empty() {
                declined.push(Numbered::declined(
                    function,
                    name,
                    FallbackReason::Exposed,
                    of.clone(),
                ));
            }
        };
        for definition in &program.types {
            if let TypeDefinition::Record {
                name,
                fields,
                overlapping: true,
                ..
            } = definition
            {
                for field in fields {
                    exposed("", name, self.guards(field.value_type));
                }
            }
        }
        // What the program does not define takes and gives nothing
        // guarded.
        for declaration in &program.declarations {
            exposed("", &declaration.name, self.guards(declaration.return_type));
            for parameter in &declaration.parameters {
                exposed("", &declaration.name, self.guards(parameter.value_type));
            }
        }
        // Nor does a function that it may call.
        let mut addressed: HashSet<String> = HashSet::new();
        self.each_expression(&mut |_, _, part| {
            if let K::FunctionAddress { name } = &part.kind
                && !addressed.contains(name)
            {
                addressed.insert(name.clone());
            }
        });
        for function in &program.functions {
            if !self.numbered.claims.exported.contains(&function.name)
                && !addressed.contains(&function.name)
            {
                continue;
            }
            for parameter in &function.parameters {
                exposed(
                    &function.name,
                    &parameter.name,
                    self.guards(parameter.value_type),
                );
            }
            // What it returns, by the function.
            exposed(
                &function.name,
                &function.name,
                self.guards(function.return_type),
            );
        }
        self.each_statement(&mut |function, types, statement| {
            if let Statement::Store { address, value, .. } = statement {
                let of = self.guarded(types, value);
                if !of.is_empty() {
                    // A value that names nothing by the address, and one
                    // that names nothing either by the function, or as
                    // the top level.
                    let by = NumberedBody::named_or(address, NumberedBody::reported(function));
                    exposed(&function.name, &NumberedBody::named_or(value, &by), of);
                }
            }
        });
        self.each_expression(&mut |function, types, part| match &part.kind {
            K::Address(place) => {
                exposed(&function.name, &place.root, self.holds(types, &place.root))
            }
            K::Load {
                value_type,
                address,
                ..
            } => {
                let of = self.guards(*value_type);
                if !of.is_empty() {
                    exposed(
                        &function.name,
                        &NumberedBody::named_or(address, NumberedBody::reported(function)),
                        of,
                    );
                }
            }
            K::Call {
                function: callee,
                arguments,
            } if !self.numbered.defined.contains(callee.as_str()) => {
                for argument in arguments {
                    let of = self.guarded(types, argument);
                    if !of.is_empty() {
                        exposed(
                            &function.name,
                            &NumberedBody::named_or(argument, callee),
                            of,
                        );
                    }
                }
            }
            K::CallAddress {
                address,
                arguments,
                return_type,
            } => {
                // What it returns, by the address it calls, and an
                // argument that names nothing by it too.
                let called = NumberedBody::named_or(address, NumberedBody::reported(function));
                exposed(&function.name, &called, self.guards(*return_type));
                for argument in arguments {
                    let of = self.guarded(types, argument);
                    if !of.is_empty() {
                        exposed(
                            &function.name,
                            &NumberedBody::named_or(argument, &called),
                            of,
                        );
                    }
                }
            }
            _ => {}
        });
        declined
    }
}
