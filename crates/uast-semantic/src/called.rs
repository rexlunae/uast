//! Where a program calls its destructors and holds their records.
use crate::names::{each, each_statement, expressions};
use crate::{Expression, ExpressionKind as K, MemberRole, Program, Statement, TypeId, ValueType};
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
    /// What each function, defined or declared, returns.
    pub(crate) returns: HashMap<String, ValueType>,
    /// Where each function is among the program's, the first of a name.
    pub(crate) functions: HashMap<String, usize>,
    /// Where the first member of each function is among the program's.
    pub(crate) members: HashMap<String, usize>,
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
    pub(crate) fn new(program: &Program, destructors: &[(TypeId, String)]) -> Self {
        let returns: HashMap<String, ValueType> = program
            .functions
            .iter()
            .map(|f| (f.name.clone(), f.return_type))
            .chain(
                program
                    .declarations
                    .iter()
                    .map(|d| (d.name.clone(), d.return_type)),
            )
            .collect();
        let mut functions = HashMap::new();
        for (at, f) in program.functions.iter().enumerate() {
            functions.entry(f.name.clone()).or_insert(at);
        }
        let mut members = HashMap::new();
        for (at, m) in program.members.iter().enumerate() {
            members.entry(m.function.clone()).or_insert(at);
        }
        let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut by_record: HashMap<TypeId, Vec<usize>> = HashMap::new();
        for (at, (of, destructor)) in destructors.iter().enumerate() {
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
        for (at, f) in program.functions.iter().enumerate() {
            let mut names = HashSet::new();
            each_statement(&f.body, &mut |statement| {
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
            members,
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
