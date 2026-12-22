//! Where a program calls its destructors and holds their records.
use crate::names::{each, each_statement, expressions};
use crate::{
    Expression, ExpressionKind as K, Hold, MemberRole, Program, Statement, TypeDefinition, TypeId,
    ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The type of what a `Let` of `value` as `stated` binds, where the
/// statement says it.
pub(crate) fn bound(
    stated: Option<ValueType>,
    value: &Expression,
    returns: &HashMap<String, ValueType>,
) -> Option<ValueType> {
    stated.or(match &value.kind {
        K::Call { function, .. } => returns.get(function).copied(),
        K::CallAddress { return_type, .. } => Some(*return_type),
        K::Record { value_type, .. } | K::Load { value_type, .. } => Some(*value_type),
        K::Zero(ty) => Some(*ty),
        _ => None,
    })
}

/// What of a program says where its destructors are called and its
/// records held, read once: no destructor is then tried against a
/// function that neither calls it nor holds its record.
pub(crate) struct Called {
    /// What a call of each name gives
    /// ([`Program::returns`]): a function's, defined or declared, or an
    /// interface method's.
    pub(crate) returns: HashMap<String, ValueType>,
    /// Where each function is among the program's, the first of a name.
    pub(crate) functions: HashMap<String, usize>,
    /// The records the checker holds no finalizer of: those that are a
    /// part of a type, or the type of a global or a parameter, and those
    /// a value of which is made where no variable of a function is bound
    /// to it and no function returns it.
    pub(crate) refused: HashSet<TypeId>,
    /// The functions with a label, which hold no value with a finalizer.
    pub(crate) labelled: HashSet<usize>,
    /// The functions that bind a variable to each record, in order.
    pub(crate) holds: HashMap<TypeId, BTreeSet<usize>>,
    /// The functions that named each destructor when the index was
    /// made, in order: those that name it now are among them, since
    /// calls are only ever taken out.
    pub(crate) named: HashMap<String, BTreeSet<usize>>,
    /// The destructors the program names outside its functions.
    pub(crate) outside: HashSet<String>,
    /// The records that have a finalizer.
    pub(crate) finalized: HashSet<TypeId>,
    /// For each function, the destructors (by where they are in the
    /// list tried) that it named or whose record it holds: those a
    /// change of the function may change the answer for.
    pub(crate) within: Vec<BTreeSet<usize>>,
}

impl Called {
    /// The index of `program` for `destructors`: each the member that
    /// states it, its record and its function.
    pub(crate) fn new(program: &Program, destructors: &[(usize, TypeId, String)]) -> Self {
        let returns = program.returns();
        let mut functions = HashMap::new();
        for (at, f) in program.functions.iter().enumerate() {
            functions.entry(f.name.clone()).or_insert(at);
        }
        let refused = refused(program, &returns);
        let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut by_record: HashMap<TypeId, Vec<usize>> = HashMap::new();
        for (at, (_, of, destructor)) in destructors.iter().enumerate() {
            by_name.entry(destructor).or_default().push(at);
            by_record.entry(*of).or_default().push(at);
        }
        let mut outside = HashSet::new();
        let note = |e: &Expression, out: &mut HashSet<String>| {
            each(e, &mut |e| {
                if let K::Call { function: name, .. } | K::FunctionAddress { name } = &e.kind
                    && by_name.contains_key(name.as_str())
                {
                    out.insert(name.clone());
                }
            });
        };
        each_statement(&program.body, &mut |statement| {
            for expression in expressions(statement) {
                note(expression, &mut outside);
            }
        });
        for global in &program.globals {
            note(&global.value, &mut outside);
        }
        let mut holds: HashMap<TypeId, BTreeSet<usize>> = HashMap::new();
        let mut named: HashMap<String, BTreeSet<usize>> = HashMap::new();
        let mut within = vec![BTreeSet::new(); program.functions.len()];
        let mut labelled = HashSet::new();
        for (at, f) in program.functions.iter().enumerate() {
            let mut names = HashSet::new();
            each_statement(&f.body, &mut |statement| {
                if matches!(statement, Statement::Label { .. }) {
                    labelled.insert(at);
                }
                if let Statement::Let {
                    value_type, value, ..
                } = statement
                    && let Some(ValueType::Aggregate(id)) = bound(*value_type, value, &returns)
                    && let Some(of) = by_record.get(&id)
                {
                    holds.entry(id).or_default().insert(at);
                    within[at].extend(of);
                }
                for expression in expressions(statement) {
                    note(expression, &mut names);
                }
            });
            for name in names {
                within[at].extend(&by_name[name.as_str()]);
                named.entry(name).or_default().insert(at);
            }
        }
        let finalized = program
            .members
            .iter()
            .filter(|m| m.role == MemberRole::Finalizer)
            .map(|m| m.of)
            .collect();
        Self {
            returns,
            functions,
            refused,
            labelled,
            holds,
            named,
            outside,
            finalized,
            within,
        }
    }

    /// The functions a destructor of the record `of` is tried against:
    /// those that hold the record or named the destructor, in order.
    pub(crate) fn tried(&self, of: TypeId, destructor: &str) -> BTreeSet<usize> {
        let mut tried = self.holds.get(&of).cloned().unwrap_or_default();
        if let Some(named) = self.named.get(destructor) {
            tried.extend(named);
        }
        tried
    }
}

/// The records the checker holds no finalizer of, as far as their types
/// and the values made of them show: those that are a part of another
/// type (a field, an element, what an owner reaches), a global's or a
/// parameter's type, and those a value of which a call, a record written
/// out, a load or a zero makes other than as what a `Let` of a function
/// binds or a `Return` gives. A destructor of one is then declined
/// without a check of the program.
fn refused(program: &Program, returns: &HashMap<String, ValueType>) -> HashSet<TypeId> {
    let mut refused = HashSet::new();
    let mut note = |ty: ValueType| {
        if let ValueType::Aggregate(id) = ty {
            refused.insert(id);
        }
    };
    for definition in &program.types {
        match definition {
            TypeDefinition::Record { fields, .. } | TypeDefinition::Object { fields, .. } => {
                fields.iter().for_each(|f| note(f.value_type));
            }
            TypeDefinition::Enum { variants, .. } => {
                for v in variants {
                    v.fields.iter().for_each(|f| note(f.value_type));
                }
            }
            TypeDefinition::Tuple { elements } => {
                elements.iter().for_each(|e| note(*e));
            }
            TypeDefinition::Mapping { key, value, .. } => {
                note(*key);
                note(*value);
            }
            TypeDefinition::Optional { value } => note(*value),
            TypeDefinition::Cell { inner, .. } => note(*inner),
            TypeDefinition::Array { element, .. }
            | TypeDefinition::Run { element, .. }
            | TypeDefinition::List { element }
            | TypeDefinition::Set { element, .. }
            | TypeDefinition::Channel { element, .. } => note(*element),
            TypeDefinition::Future { output } => note(*output),
            TypeDefinition::Generator { yielded, returned } => {
                note(*yielded);
                note(*returned);
            }
            TypeDefinition::ThreadHandle { result } => note(*result),
            TypeDefinition::Function {
                parameters,
                return_type,
                ..
            } => {
                parameters.iter().for_each(|p| note(*p));
                note(*return_type);
            }
            TypeDefinition::GenericInstance { arguments, .. } => {
                arguments.iter().for_each(|a| note(*a));
            }
            TypeDefinition::Access {
                target,
                hold: Hold::Owned,
                ..
            } => note(*target),
            TypeDefinition::Access { .. } | TypeDefinition::Interface { .. } => {}
        }
    }
    program.globals.iter().for_each(|g| note(g.value_type));
    for f in &program.functions {
        f.parameters.iter().for_each(|p| note(p.value_type));
    }
    let mut made = |e: &Expression| {
        each(e, &mut |e| {
            let ty = match &e.kind {
                K::Call { function, .. } => returns.get(function).copied(),
                K::CallAddress { return_type, .. } => Some(*return_type),
                K::Record { value_type, .. } | K::Load { value_type, .. } | K::Zero(value_type) => {
                    Some(*value_type)
                }
                _ => None,
            };
            if let Some(ValueType::Aggregate(id)) = ty {
                refused.insert(id);
            }
        });
    };
    // What a `Let` of a function binds or a `Return` gives may be made
    // there: only what is inside it is looked at.
    for f in &program.functions {
        each_statement(&f.body, &mut |statement| match statement {
            Statement::Let { value, .. } | Statement::Return { value } => {
                crate::references::children(value)
                    .into_iter()
                    .for_each(&mut made);
            }
            _ => expressions(statement).into_iter().for_each(&mut made),
        });
    }
    each_statement(&program.body, &mut |statement| {
        expressions(statement).into_iter().for_each(&mut made);
    });
    for global in &program.globals {
        made(&global.value);
    }
    refused
}
