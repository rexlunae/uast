use super::NumberedBody;
use crate::{
    Claims, Expression, ExpressionKind as K, Function, Literal, Place, Program, Projection,
    Statement, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeMap, BTreeSet};
use uast_core::Span;

/// Shows that each value lent as an interface holds its record's number
/// where it is lent ([`Claims::tagged`]), on a program whose pointers
/// are references already.
///
/// A method written out found the record of a value by the number the
/// value holds, and did what the lowering wrote for a value with no
/// record's number; a reference to an interface finds it by the record
/// the value was borrowed as. The two agree only where the number has
/// been written by then and is not written over after, which is a
/// matter of the program and not of what a frontend states. It is shown
/// here, or the interfaces are not made:
///
/// - A variable of a record that holds a number is bound to the
///   record's zero and, before anything else names it, given its number
///   by a statement of the same list: a write of the number to its
///   field, or a call that passes a borrow of it to a parameter that
///   [fills](Self::fills) what it reaches. From that statement on, to
///   the end of the list, the variable holds its number. So does one
///   bound to the record written out whole, which
///   [`tags_hold`](super::Dispatch::tags_hold) holds to its number.
/// - A parameter fills what it reaches when the first statement of its
///   function that names it writes the number through it, or passes it
///   on to a parameter that fills, and nothing comes before but
///   statements that run on to the next (bindings, assignments, writes
///   and calls). From that statement on what it reaches holds its
///   number.
/// - Any other parameter that is lent as an interface, or passed on
///   where one has to hold its number, [needs](Self::needs) every call
///   of its function to give it a value that does: such a variable, or
///   such a parameter of the caller. Every call of it is then one the
///   program holds.
/// - Nothing writes whole a value that is such a record or has one in
///   it, nothing moves or takes the address of what a reference to one
///   reaches, and nothing the program does not define is given a
///   reference to one: the number, once written, is only written again
///   as itself.
///
/// A value reached any other way (a part of another value, a global,
/// what an owner holds, what a function returned) is not shown to hold
/// its number.
#[derive(Debug)]
pub(crate) struct Numbered<'a> {
    pub(crate) program: &'a Program,
    pub(crate) claims: &'a Claims,
    /// Each parameter, by its function and its place among the
    /// function's parameters, through which the function writes the
    /// number of the value it reaches before it does anything else with
    /// it.
    pub(crate) fills: BTreeSet<(String, usize)>,
    /// Each parameter, of a function or of a method by the name it is
    /// called by, that has to be given a value that holds its number.
    pub(crate) needs: BTreeSet<(String, usize)>,
    /// The names the program's functions and the methods of its
    /// interfaces are called by: a call of any other name is of code
    /// the program does not hold.
    pub(crate) defined: BTreeSet<&'a str>,
}

/// The number `e` is, when it is a constant that is not negative.
fn number(e: &Expression) -> Option<u64> {
    match &e.kind {
        K::Literal(Literal::Fixed { value, .. } | Literal::Integer(value)) => value.parse().ok(),
        _ => None,
    }
}

impl<'a> Numbered<'a> {
    /// Whether each value `program` lends as an interface is shown to
    /// hold its record's number; if not, a function and a name in it
    /// that is not shown to. `direct` pairs each method written out for
    /// one record with the function it called: where that method is no
    /// longer in the program, a call of the function stands for a call
    /// of it, which found the record by its number.
    pub(crate) fn shown(
        program: &'a Program,
        claims: &'a Claims,
        direct: &[(String, String)],
    ) -> Result<(), (String, String)> {
        if claims.tagged.is_empty() {
            return Ok(());
        }
        let mut numbered = Self {
            program,
            claims,
            fills: BTreeSet::new(),
            needs: BTreeSet::new(),
            defined: program
                .functions
                .iter()
                .map(|f| f.name.as_str())
                .chain(program.types.iter().flat_map(|definition| {
                    let methods = match definition {
                        TypeDefinition::Interface { methods, .. } => methods.as_slice(),
                        _ => &[],
                    };
                    methods.iter().map(|m| m.function.as_str())
                }))
                .collect(),
        };
        // The top-level body is read as a function with no parameters,
        // whose variables are not its own alone.
        let body = Function {
            name: String::new(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: program.body.clone(),
            span: Span::EMPTY,
        };
        numbered.written_over(&body)?;
        numbered.find_fills();
        for (written, called) in direct {
            if !program.functions.iter().any(|f| f.name == *written) {
                numbered.needs.insert((called.clone(), 0));
            }
        }
        // What is needed of a parameter is needed of each parameter
        // passed on to it, and of a method's where it is needed of a
        // function that is the method for some record: until nothing is
        // added.
        loop {
            let before = numbered.needs.len();
            for function in program.functions.iter().chain([&body]) {
                let mut read = NumberedBody::new(&numbered, function, function.name.is_empty());
                read.run();
                for index in read.asked {
                    numbered.needs.insert((function.name.clone(), index));
                }
            }
            for implementation in &program.implementations {
                let Some(methods) =
                    program.interface(ValueType::Aggregate(implementation.interface))
                else {
                    continue;
                };
                for (method, function) in methods.iter().zip(&implementation.functions) {
                    // The value a method is called on was lent as the
                    // interface, and held its number there.
                    for index in 1..method.parameters.len() {
                        if numbered.needs.contains(&(function.clone(), index)) {
                            numbered.needs.insert((method.function.clone(), index));
                        }
                    }
                }
            }
            if numbered.needs.len() == before {
                break;
            }
        }
        // Each call is then seen to give what is needed.
        for function in program.functions.iter().chain([&body]) {
            let mut read = NumberedBody::new(&numbered, function, function.name.is_empty());
            read.run();
            if let Some(name) = read.unshown {
                return Err((function.name.clone(), name));
            }
        }
        // What a global is bound to lends nothing that is shown.
        let mut read = NumberedBody::new(&numbered, &body, true);
        for global in &program.globals {
            read.expression(&global.value, &BTreeSet::new());
        }
        if let Some(name) = read.unshown {
            return Err((String::new(), name));
        }
        // And every call of a function that needs is one of these.
        let mut addressed: BTreeSet<String> = BTreeSet::new();
        let mut note = |e: &Expression| {
            NumberedBody::each(e, &mut |part| {
                if let K::FunctionAddress { name } = &part.kind {
                    addressed.insert(name.clone());
                }
            });
        };
        for global in &program.globals {
            note(&global.value);
        }
        for function in program.functions.iter().chain([&body]) {
            crate::names::each_statement(&function.body, &mut |statement| {
                crate::names::expressions(statement)
                    .into_iter()
                    .for_each(&mut note);
            });
        }
        for (name, index) in &numbered.needs {
            let Some(function) = program.functions.iter().find(|f| f.name == *name) else {
                continue;
            };
            if claims.exported.contains(name) || addressed.contains(name) {
                let parameter = function.parameters.get(*index);
                return Err((
                    name.clone(),
                    parameter.map(|p| p.name.clone()).unwrap_or_default(),
                ));
            }
        }
        Ok(())
    }

    /// The record that holds a number which `ty` is, with what is
    /// stated of it.
    pub(crate) fn record(&self, ty: ValueType) -> Option<(TypeId, &'a crate::Tagged)> {
        match ty {
            ValueType::Aggregate(id) => Some((id, self.claims.tagged.get(&id)?)),
            _ => None,
        }
    }

    /// What a reference of type `ty` reaches.
    pub(crate) fn reached(&self, ty: ValueType) -> Option<ValueType> {
        match ty {
            ValueType::Reference(id) => match self.program.definition(id)? {
                TypeDefinition::Access { target, .. } => Some(*target),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether a value of type `ty` is, or has in it, a record that
    /// holds a number.
    pub(crate) fn holds(&self, ty: ValueType) -> bool {
        self.holds_within(ty, self.program.types.len())
    }

    fn holds_within(&self, ty: ValueType, depth: usize) -> bool {
        let ValueType::Aggregate(id) = ty else {
            return false;
        };
        if self.claims.tagged.contains_key(&id) {
            return true;
        }
        // A type defined in terms of itself has no values.
        let Some(depth) = depth.checked_sub(1) else {
            return false;
        };
        match self.program.definition(id) {
            Some(TypeDefinition::Record { fields, .. }) => fields
                .iter()
                .any(|field| self.holds_within(field.value_type, depth)),
            Some(TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. }) => {
                self.holds_within(*element, depth)
            }
            _ => false,
        }
    }

    /// Whether `ty` is a reference to a value that is, or has in it, a
    /// record that holds a number, or may be: what it reaches is not
    /// known.
    pub(crate) fn reaches(&self, ty: ValueType) -> bool {
        match ty {
            ValueType::Reference(_) => self.reached(ty).is_none_or(|target| self.holds(target)),
            _ => false,
        }
    }

    /// Whether `ty` is a reference to an interface.
    pub(crate) fn lends(&self, ty: ValueType) -> bool {
        self.reached(ty)
            .is_some_and(|target| self.program.interface(target).is_some())
    }

    /// The type of `place` where each name has the type `types` gives
    /// it; nothing where it is not known.
    pub(crate) fn place_type(
        &self,
        types: &BTreeMap<String, Option<ValueType>>,
        place: &Place,
    ) -> Option<ValueType> {
        let mut ty = types.get(&place.root).copied().flatten()?;
        for step in &place.path {
            let definition = match (step, ty) {
                (Projection::Target, _) => {
                    ty = self.reached(ty)?;
                    continue;
                }
                (_, ValueType::Aggregate(id)) => self.program.definition(id)?,
                _ => return None,
            };
            ty = match (definition, step) {
                (TypeDefinition::Record { fields, .. }, Projection::Field(name)) => {
                    fields.iter().find(|f| f.name == *name)?.value_type
                }
                (
                    TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. },
                    Projection::Index(_),
                ) => *element,
                _ => return None,
            };
        }
        Some(ty)
    }

    /// The types of the names of `function`: a name bound to values of
    /// two types has none.
    pub(crate) fn types(&self, function: &Function) -> BTreeMap<String, Option<ValueType>> {
        let mut types: BTreeMap<String, Option<ValueType>> = BTreeMap::new();
        let mut bind = |name: &str, ty: Option<ValueType>| {
            types
                .entry(name.to_string())
                .and_modify(|known| {
                    if *known != ty {
                        *known = None;
                    }
                })
                .or_insert(ty);
        };
        for global in &self.program.globals {
            bind(&global.name, Some(global.value_type));
        }
        for parameter in &function.parameters {
            bind(&parameter.name, Some(parameter.value_type));
        }
        crate::names::each_statement(&function.body, &mut |statement| match statement {
            Statement::Let {
                name, value_type, ..
            } => bind(name, *value_type),
            Statement::ForEach { name, .. } => bind(name, None),
            Statement::Try { handlers, .. } => {
                for handler in handlers {
                    if let Some(name) = &handler.name {
                        bind(name, None);
                    }
                }
            }
            _ => {}
        });
        types
    }

    /// A function and a name in it through which a value that is, or
    /// has in it, a record that holds a number is written whole, or
    /// what a reference to one reaches is moved or has its address
    /// taken: the number is then not known to stay.
    fn written_over(&self, body: &Function) -> Result<(), (String, String)> {
        for function in self.program.functions.iter().chain([body]) {
            let types = self.types(function);
            // A place whose type is not known may be such a value.
            let whole = |place: &Place| {
                self.place_type(&types, place)
                    .is_none_or(|ty| self.holds(ty))
            };
            let named = |name: &String| {
                whole(&Place {
                    root: name.clone(),
                    path: vec![],
                })
            };
            let mut found = None;
            crate::names::each_statement(&function.body, &mut |statement| {
                let over = match statement {
                    Statement::Set { place, .. } if whole(place) => Some(&place.root),
                    Statement::Assign { name, .. } if named(name) => Some(name),
                    _ => None,
                };
                if let Some(name) = over {
                    found.get_or_insert_with(|| name.clone());
                }
                for expression in crate::names::expressions(statement) {
                    NumberedBody::each(expression, &mut |part| match &part.kind {
                        K::Assign { name, .. } if named(name) => {
                            found.get_or_insert_with(|| name.clone());
                        }
                        K::Address(place) | K::Move { place } | K::Resize { place, .. } => {
                            let through = types
                                .get(&place.root)
                                .copied()
                                .flatten()
                                .is_none_or(|ty| self.reaches(ty));
                            if through {
                                found.get_or_insert_with(|| place.root.clone());
                            }
                        }
                        _ => {}
                    });
                }
            });
            if let Some(name) = found {
                return Err((function.name.clone(), name));
            }
        }
        Ok(())
    }

    /// Finds the parameters that fill what they reach: the least set
    /// in which each is seen to, by its own write or by a call of one
    /// already in it.
    fn find_fills(&mut self) {
        loop {
            let before = self.fills.len();
            for function in &self.program.functions {
                for index in 0..function.parameters.len() {
                    if !self.fills.contains(&(function.name.clone(), index))
                        && self.fills_through(function, index)
                    {
                        self.fills.insert((function.name.clone(), index));
                    }
                }
            }
            if self.fills.len() == before {
                return;
            }
        }
    }

    /// Whether the first statement of `function` that names its
    /// parameter at `index` writes the number of the record the
    /// parameter reaches through it, or passes it on to a parameter
    /// that fills, with only statements that run on to the next
    /// before it: bindings, assignments, writes and calls.
    fn fills_through(&self, function: &Function, index: usize) -> bool {
        let parameter = &function.parameters[index];
        let Some((_, tagged)) = self
            .reached(parameter.value_type)
            .and_then(|target| self.record(target))
        else {
            return false;
        };
        for statement in &function.body {
            if NumberedBody::uses(statement, &parameter.name) == 0 {
                // What runs on to the next statement, or not at all.
                if matches!(
                    statement,
                    Statement::Let { .. }
                        | Statement::Assign { .. }
                        | Statement::Set { .. }
                        | Statement::Store { .. }
                        | Statement::Evaluate { .. }
                ) {
                    continue;
                }
                return false;
            }
            return self.fills_here(statement, &parameter.name, true, tagged);
        }
        false
    }

    /// Whether `statement` gives the value `name` is (or, `through` a
    /// reference, reaches) its number, `tagged`, and names it for
    /// nothing else.
    pub(crate) fn fills_here(
        &self,
        statement: &Statement,
        name: &str,
        through: bool,
        tagged: &crate::Tagged,
    ) -> bool {
        match statement {
            Statement::Set { place, value, .. } => {
                let field = match (through, place.path.as_slice()) {
                    (true, [Projection::Target, Projection::Field(field)])
                    | (false, [Projection::Field(field)]) => field,
                    _ => return false,
                };
                place.root == name
                    && *field == tagged.field
                    && number(value) == Some(tagged.tag)
                    && NumberedBody::uses(statement, name) == 1
            }
            Statement::Evaluate { value } => {
                let K::Call {
                    function: callee,
                    arguments,
                } = &value.kind
                else {
                    return false;
                };
                NumberedBody::uses(statement, name) == 1
                    && arguments.iter().enumerate().any(|(at, argument)| {
                        let passed = match &argument.kind {
                            K::Name(other) => through && other == name,
                            K::Borrow { place, .. } => {
                                place.root == name
                                    && match place.path.as_slice() {
                                        [] => !through,
                                        [Projection::Target] => through,
                                        _ => false,
                                    }
                            }
                            _ => false,
                        };
                        passed && self.fills.contains(&(callee.clone(), at))
                    })
            }
            _ => false,
        }
    }
}
