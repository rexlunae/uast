use crate::pipeline::{
    expression_uses_type, merge_units_tracked, type_definition_uses, value_type_uses,
};
use crate::unit_ownership::UnitOwnership;
use crate::{LinkedWorkspace, LoweredUnit, TranslateError, WorkspacePlan};
use std::collections::{BTreeSet, HashMap, HashSet};
use uast_core::Span;
use uast_rustgen::{
    ExceptionReport, ExternalCrates, FileContent, RustCrate, compile_program_crate,
    compile_program_crate_report,
};
use uast_semantic::{
    Argument, Expression, ExpressionKind, Function, Hold, Literal, Place, Program, Projection,
    Statement, TypeDefinition, TypeId, ValueType, Visibility,
};

/// Links the lowered units of a workspace: merges their closed internal
/// programs, runs reference inference across the whole workspace with only
/// public or external symbols frozen in `Claims::exported`, and splits the
/// result back into one `uast_rustgen::RustCrate` per planned member.
#[derive(Debug, Clone)]
pub struct ProgramLinker {
    plan: WorkspacePlan,
}

impl ProgramLinker {
    /// A linker for the workspace `plan`.
    pub fn new(plan: WorkspacePlan) -> Self {
        Self { plan }
    }

    /// The workspace plan this linker splits into.
    pub fn plan(&self) -> &WorkspacePlan {
        &self.plan
    }

    /// Merges and links `units`, then splits them back into workspace crates.
    pub fn link(&self, units: &[LoweredUnit]) -> Result<LinkedWorkspace, TranslateError> {
        if units.is_empty() {
            return Ok(LinkedWorkspace { crates: Vec::new() });
        }
        if self.plan.crates.is_empty() {
            return Err(TranslateError::new(
                "the workspace plan has no crates for the lowered units",
            ));
        }
        let unit_crates = self.unit_crates(units)?;
        let unit_dependencies = self.unit_dependencies(&unit_crates);
        let (mut program, exported, entry, owners) =
            merge_units_tracked(units, &unit_dependencies)?;
        // Whole-workspace linking freezes only the public/external entry points
        // the frontends stated; every other function is internal to the
        // workspace and its pointers may narrow.
        program.claims.exported.extend(exported.iter().cloned());
        for entry_name in owners.entries.iter().flatten() {
            program.claims.exported.insert(entry_name.clone());
        }
        if let Some(entry_name) = &entry {
            program.claims.exported.insert(entry_name.clone());
        }
        if let Err(errors) = program.check() {
            let messages: Vec<String> = errors.iter().map(|error| error.message.clone()).collect();
            return Err(TranslateError::new(format!(
                "the linked program does not check: {}",
                messages.join("; ")
            )));
        }
        program.infer_references();
        remove_redundant_count_parameters(&mut program);

        if self.plan.crates.len() == 1 {
            let workspace_crate = &self.plan.crates[0];
            let externals = ExternalCrates::default();
            let crate_entry = crate_entry(&owners, &unit_crates, 0).or(entry);
            let mut krate = compile_program_crate(
                &program,
                &exported,
                crate_entry.as_deref(),
                &workspace_crate.name,
                &externals,
            )
            .map_err(|error| TranslateError::new(format!("{}: {error}", workspace_crate.name)))?;
            add_cargo_dependencies(&mut krate, &workspace_crate.dependencies)?;
            return Ok(LinkedWorkspace {
                crates: vec![krate],
            });
        }
        self.split_crates(&program, &owners, &unit_crates)
    }

    /// For each unit, the units whose crates its crate transitively depends
    /// on, used to move shared-type ownership only along dependency edges.
    fn unit_dependencies(&self, unit_crates: &[usize]) -> Vec<BTreeSet<usize>> {
        let count = self.plan.crates.len();
        let index_of: HashMap<&str, usize> = self
            .plan
            .crates
            .iter()
            .enumerate()
            .map(|(index, krate)| (krate.name.as_str(), index))
            .collect();
        let crate_dependencies: Vec<BTreeSet<usize>> = self
            .plan
            .crates
            .iter()
            .map(|krate| {
                krate
                    .dependencies
                    .iter()
                    .filter_map(|dependency| index_of.get(dependency.as_str()).copied())
                    .collect()
            })
            .collect();
        let reachable: Vec<BTreeSet<usize>> = (0..count)
            .map(|crate_index| {
                let mut seen = BTreeSet::new();
                let mut stack: Vec<usize> =
                    crate_dependencies[crate_index].iter().copied().collect();
                while let Some(next) = stack.pop() {
                    if next == crate_index {
                        continue;
                    }
                    if seen.insert(next) {
                        stack.extend(crate_dependencies[next].iter().copied());
                    }
                }
                seen
            })
            .collect();
        let mut units_by_crate: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (unit, &crate_index) in unit_crates.iter().enumerate() {
            if let Some(units) = units_by_crate.get_mut(crate_index) {
                units.push(unit);
            }
        }
        unit_crates
            .iter()
            .map(|&crate_index| {
                let mut dependencies = BTreeSet::new();
                if let Some(reached) = reachable.get(crate_index) {
                    for &dependency in reached {
                        if let Some(units) = units_by_crate.get(dependency) {
                            dependencies.extend(units.iter().copied());
                        }
                    }
                }
                dependencies
            })
            .collect()
    }

    /// The planned crate index each unit belongs to.
    fn unit_crates(&self, units: &[LoweredUnit]) -> Result<Vec<usize>, TranslateError> {
        let single = self.plan.crates.len() == 1;
        let mut unit_crates = Vec::with_capacity(units.len());
        for unit in units {
            let index = self
                .plan
                .crate_for_source(&unit.path)
                .and_then(|name| self.plan.crates.iter().position(|krate| krate.name == name));
            match index {
                Some(index) => unit_crates.push(index),
                None if single => unit_crates.push(0),
                None => {
                    return Err(TranslateError::new(format!(
                        "lowered unit {} belongs to no planned workspace crate",
                        unit.path.display()
                    )));
                }
            }
        }
        Ok(unit_crates)
    }

    fn split_crates(
        &self,
        program: &Program,
        owners: &UnitOwnership,
        unit_crates: &[usize],
    ) -> Result<LinkedWorkspace, TranslateError> {
        let names: Vec<String> = self
            .plan
            .crates
            .iter()
            .map(|krate| krate.name.clone())
            .collect();
        let count = names.len();
        let type_crate: Vec<Option<usize>> = (0..program.types.len())
            .map(|index| {
                owners
                    .types
                    .get(index)
                    .copied()
                    .flatten()
                    .and_then(|unit| unit_crates.get(unit).copied())
            })
            .collect();
        let mut function_crate: HashMap<String, usize> = HashMap::new();
        for (name, unit) in &owners.functions {
            if let Some(&crate_index) = unit_crates.get(*unit) {
                function_crate.insert(name.clone(), crate_index);
            }
        }
        for member in &program.members {
            if let Some(Some(crate_index)) = type_crate.get(member.of.0 as usize).copied() {
                function_crate.insert(member.function.clone(), crate_index);
            }
        }
        for (name, (interface, _)) in program.interface_methods() {
            if let Some(Some(crate_index)) = type_crate.get(interface.0 as usize).copied() {
                function_crate.insert(name.to_string(), crate_index);
            }
        }
        let mut missing: Vec<String> = program
            .functions
            .iter()
            .filter(|function| !function_crate.contains_key(&function.name))
            .map(|function| function.name.clone())
            .collect();
        missing.sort();
        missing.dedup();
        for name in missing {
            let crate_index = type_prefix_crate(&name, program, owners, unit_crates).unwrap_or(0);
            function_crate.insert(name, crate_index);
        }
        let mut global_crate: HashMap<String, usize> = HashMap::new();
        for (name, unit) in &owners.globals {
            if let Some(&crate_index) = unit_crates.get(*unit) {
                global_crate.insert(name.clone(), crate_index);
            }
        }
        for global in &program.globals {
            global_crate.entry(global.name.clone()).or_insert(0);
        }
        let body_crate: Vec<Option<usize>> = if owners.body.len() == program.body.len() {
            owners
                .body
                .iter()
                .map(|unit| unit_crates.get(*unit).copied())
                .collect()
        } else {
            program.body.iter().map(|_| Some(0)).collect()
        };
        let entries: Vec<Option<String>> = (0..count)
            .map(|crate_index| crate_entry(owners, unit_crates, crate_index))
            .collect();

        let mut prepared = Vec::with_capacity(count);
        for crate_index in 0..count {
            let crate_name = &names[crate_index];
            let mut sub = program.clone();
            let body = std::mem::take(&mut sub.body);
            sub.body = body
                .into_iter()
                .enumerate()
                .filter_map(|(index, statement)| {
                    (body_crate.get(index).copied().flatten() == Some(crate_index))
                        .then_some(statement)
                })
                .collect();
            // Other crates reach module-scoped items through
            // `alias::module::item`, so the modules of a member crate are
            // public wherever they are emitted.
            for module in &mut sub.modules {
                module.visibility = Visibility::Public;
            }
            let mut externals = ExternalCrates {
                crate_name: Some(crate_name.clone()),
                dependencies: self.plan.crates[crate_index]
                    .dependencies
                    .iter()
                    .cloned()
                    .collect(),
                ..ExternalCrates::default()
            };
            // A type owned by a crate this crate does not depend on cannot be
            // reached as `owner::Type`. When this crate's emitted items use
            // it, emit a local copy instead of an unavailable foreign path.
            let dependencies: HashSet<&str> = self.plan.crates[crate_index]
                .dependencies
                .iter()
                .map(String::as_str)
                .collect();
            let mut local_types: HashSet<TypeId> = (0..program.types.len())
                .filter(|&index| type_crate.get(index).copied().flatten() == Some(crate_index))
                .map(|index| TypeId(index as u32))
                .collect();
            let candidates: Vec<TypeId> = (0..program.types.len())
                .filter_map(|index| match type_crate.get(index).copied().flatten() {
                    Some(owner)
                        if owner != crate_index
                            && !dependencies.contains(names[owner].as_str()) =>
                    {
                        Some(TypeId(index as u32))
                    }
                    _ => None,
                })
                .collect();
            if !candidates.is_empty() {
                let mut scratch = Program {
                    functions: program
                        .functions
                        .iter()
                        .filter(|function| {
                            function_crate.get(&function.name).copied() == Some(crate_index)
                        })
                        .cloned()
                        .collect(),
                    globals: program
                        .globals
                        .iter()
                        .filter(|global| {
                            global_crate.get(&global.name).copied() == Some(crate_index)
                        })
                        .cloned()
                        .collect(),
                    body: sub.body.clone(),
                    ..Program::default()
                };
                loop {
                    let mut added = false;
                    for &candidate in &candidates {
                        if local_types.contains(&candidate) {
                            continue;
                        }
                        if crate_references_type(program, &mut scratch, &local_types, candidate) {
                            local_types.insert(candidate);
                            added = true;
                        }
                    }
                    if !added {
                        break;
                    }
                }
            }
            for (index, owner) in type_crate.iter().enumerate() {
                let tid = TypeId(index as u32);
                match owner {
                    Some(owner) if *owner != crate_index => {
                        if local_types.contains(&tid) {
                            if let Some(meta) = sub.type_meta.get_mut(&tid) {
                                meta.visibility = Visibility::Public;
                            }
                        } else {
                            externals.types.insert(tid, names[*owner].clone());
                        }
                    }
                    Some(_) => {
                        if let Some(meta) = sub.type_meta.get_mut(&tid) {
                            meta.visibility = Visibility::Public;
                        }
                    }
                    None => {}
                }
            }
            for global in &program.globals {
                let owner = global_crate.get(&global.name).copied().unwrap_or(0);
                if owner != crate_index {
                    externals
                        .globals
                        .insert(global.name.clone(), names[owner].clone());
                } else {
                    let meta = sub.global_meta.entry(global.name.clone()).or_default();
                    meta.visibility = Visibility::Public;
                }
            }
            let mut owned_functions: HashSet<String> = HashSet::new();
            for function in &program.functions {
                let owner = function_crate.get(&function.name).copied().unwrap_or(0);
                if owner != crate_index {
                    externals
                        .functions
                        .insert(function.name.clone(), names[owner].clone());
                } else {
                    owned_functions.insert(function.name.clone());
                }
            }
            // An implementation belongs to the crate that owns the record
            // (`of`), wherever the interface is defined: a local record may
            // implement an interface of another crate through its external
            // type path. Member metadata stays in every crate so calls of a
            // foreign member resolve through its owning type.
            sub.implementations.retain(|implementation| {
                match type_crate
                    .get(implementation.of.0 as usize)
                    .copied()
                    .flatten()
                {
                    Some(owner) => owner == crate_index,
                    None => {
                        type_crate
                            .get(implementation.interface.0 as usize)
                            .copied()
                            .flatten()
                            == Some(crate_index)
                    }
                }
            });
            prepared.push((sub, owned_functions, externals));
        }

        // First pass: learn each crate's implicit exception payloads and the
        // foreign exception enums it nests, so every crate can describe the
        // others when it is lowered for real.
        let mut reports: Vec<ExceptionReport> = Vec::with_capacity(count);
        for crate_index in 0..count {
            let crate_name = &names[crate_index];
            let (sub, owned_functions, externals) = &prepared[crate_index];
            let entry = entries[crate_index].as_deref();
            let (_, report) =
                compile_program_crate_report(sub, owned_functions, entry, crate_name, externals)
                    .map_err(|error| TranslateError::new(format!("{crate_name}: {error}")))?;
            reports.push(report);
        }
        let exception_types: HashMap<String, Vec<uast_semantic::ValueType>> = reports
            .iter()
            .enumerate()
            .map(|(index, report)| (names[index].clone(), report.types.clone()))
            .collect();
        let exception_children: HashMap<String, BTreeSet<String>> = reports
            .iter()
            .enumerate()
            .map(|(index, report)| (names[index].clone(), report.foreign.clone()))
            .collect();

        let mut crates = Vec::with_capacity(count);
        for crate_index in 0..count {
            let crate_name = &names[crate_index];
            let (sub, owned_functions, externals) = &mut prepared[crate_index];
            externals.exception_types = exception_types.clone();
            externals.exception_children = exception_children.clone();
            let entry = entries[crate_index].as_deref();
            let mut krate =
                compile_program_crate(sub, owned_functions, entry, crate_name, externals)
                    .map_err(|error| TranslateError::new(format!("{crate_name}: {error}")))?;
            add_cargo_dependencies(&mut krate, &self.plan.crates[crate_index].dependencies)?;
            crates.push(krate);
        }
        Ok(LinkedWorkspace { crates })
    }
}

/// Whether the items `scratch` holds for one crate reference `target` through
/// a type, signature, global, exception payload or body expression.
fn crate_references_type(
    program: &Program,
    scratch: &mut Program,
    local_types: &HashSet<TypeId>,
    target: TypeId,
) -> bool {
    for function in &scratch.functions {
        if function.parameters.iter().any(|parameter| {
            value_type_uses(program, target, parameter.value_type, &mut HashSet::new())
        }) {
            return true;
        }
        if value_type_uses(program, target, function.return_type, &mut HashSet::new()) {
            return true;
        }
        if let Some(throws) = program
            .function_meta
            .get(&function.name)
            .and_then(|meta| meta.effects.throws)
            && value_type_uses(program, target, throws, &mut HashSet::new())
        {
            return true;
        }
    }
    for global in &scratch.globals {
        if value_type_uses(program, target, global.value_type, &mut HashSet::new()) {
            return true;
        }
    }
    for &local in local_types {
        if local == target {
            continue;
        }
        if let Some(definition) = program.types.get(local.0 as usize)
            && type_definition_uses(program, target, definition, &mut HashSet::new())
        {
            return true;
        }
    }
    let mut found = false;
    walk_program_expressions(scratch, &mut |expression| {
        if !found && expression_uses_type(expression, program, target) {
            found = true;
        }
    });
    if found {
        return true;
    }
    walk_program_statements(scratch, &mut |statement| {
        if found {
            return;
        }
        match statement {
            Statement::Let {
                value_type: Some(ty),
                ..
            } if value_type_uses(program, target, *ty, &mut HashSet::new()) => found = true,
            Statement::TypedTry { handlers, .. }
                if handlers.iter().any(|handler| {
                    handler
                        .exception_type
                        .is_some_and(|ty| value_type_uses(program, target, ty, &mut HashSet::new()))
                }) =>
            {
                found = true;
            }
            _ => {}
        }
    });
    found
}

fn crate_entry(
    owners: &UnitOwnership,
    unit_crates: &[usize],
    crate_index: usize,
) -> Option<String> {
    owners.entries.iter().enumerate().find_map(|(unit, entry)| {
        (unit_crates.get(unit).copied() == Some(crate_index))
            .then_some(entry.clone())
            .flatten()
    })
}

fn type_prefix_crate(
    function: &str,
    program: &Program,
    owners: &UnitOwnership,
    unit_crates: &[usize],
) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (index, definition) in program.types.iter().enumerate() {
        let name = match definition {
            TypeDefinition::Record { name, .. }
            | TypeDefinition::Enum { name, .. }
            | TypeDefinition::Interface { name, .. }
            | TypeDefinition::Object { name, .. } => name,
            _ => continue,
        };
        let matches = function == name
            || function
                .strip_prefix(name.as_str())
                .is_some_and(|rest| rest.starts_with('_'));
        if !matches || best.is_some_and(|(length, _)| name.len() <= length) {
            continue;
        }
        if let Some(unit) = owners.types.get(index).copied().flatten()
            && let Some(&crate_index) = unit_crates.get(unit)
        {
            best = Some((name.len(), crate_index));
        }
    }
    best.map(|(_, crate_index)| crate_index)
}

fn add_cargo_dependencies(
    krate: &mut RustCrate,
    dependencies: &[String],
) -> Result<(), TranslateError> {
    if dependencies.is_empty() {
        return Ok(());
    }
    for (path, content) in &mut krate.files {
        if path == "Cargo.toml"
            && let FileContent::Text(manifest) = content
        {
            for dependency in dependencies {
                manifest.push_str(&format!(
                    "{dependency} = {{ path = \"../{dependency}\" }}\n"
                ));
            }
            return Ok(());
        }
    }
    Err(TranslateError::new(format!(
        "crate {} has no Cargo.toml to add dependencies to",
        krate.name
    )))
}

/// Removes count parameters that whole-workspace evidence shows repeat the
/// length of the view beside them.
///
/// A parameter is removed only when the function is internal to the workspace
/// (not exported, its address never taken, not a member), every call in the
/// program passes the same constant for it, and every call lends the view
/// parameter an array whose length is that same constant. The function gets a
/// local binding of the old parameter name to that constant, so every use in
/// its body keeps the value the caller gave. The rewrite is kept only if the
/// program still passes `check`.
fn remove_redundant_count_parameters(program: &mut Program) {
    let mut attempted: HashSet<(String, String)> = HashSet::new();
    while let Some((function, index, parameter, constant)) =
        find_redundant_count(program, &attempted)
    {
        attempted.insert((function.clone(), parameter.clone()));
        if !apply_count_removal(program, &function, index, &parameter, constant) {
            continue;
        }
    }
}

fn find_redundant_count(
    program: &mut Program,
    attempted: &HashSet<(String, String)>,
) -> Option<(String, usize, String, i128)> {
    let arrays: HashMap<TypeId, u64> = program
        .types
        .iter()
        .enumerate()
        .filter_map(|(index, definition)| match definition {
            TypeDefinition::Array { length, .. } => Some((TypeId(index as u32), *length)),
            _ => None,
        })
        .collect();
    let mut taken: HashSet<String> = HashSet::new();
    {
        let mut visit = |expression: &mut Expression| match &expression.kind {
            ExpressionKind::FunctionAddress { name }
            | ExpressionKind::Function { name }
            | ExpressionKind::Closure { function: name, .. } => {
                taken.insert(name.clone());
            }
            _ => {}
        };
        walk_program_expressions(program, &mut visit);
    }
    let function_names: Vec<String> = program
        .functions
        .iter()
        .map(|function| function.name.clone())
        .collect();
    for (function_index, function_name) in function_names.iter().enumerate() {
        let (eligible, view_indices, candidates) = {
            let function = &program.functions[function_index];
            let eligible = !program.claims.exported.contains(function_name)
                && !taken.contains(function_name)
                && !program
                    .declarations
                    .iter()
                    .any(|declaration| &declaration.name == function_name)
                && !program
                    .members
                    .iter()
                    .any(|member| &member.function == function_name)
                && !program
                    .interface_methods()
                    .contains_key(function_name.as_str());
            let view_indices: Vec<usize> = (0..function.parameters.len())
                .filter(|&index| view_parameter(program, function, index))
                .collect();
            let candidates: Vec<(usize, String)> = function
                .parameters
                .iter()
                .enumerate()
                .filter(|(index, parameter)| {
                    !view_indices.contains(index)
                        && is_integer_type(parameter.value_type)
                        && parameter.default.is_none()
                })
                .map(|(index, parameter)| (index, parameter.name.clone()))
                .collect();
            (eligible, view_indices, candidates)
        };
        if !eligible || view_indices.is_empty() {
            continue;
        }
        let params_len = program.functions[function_index].parameters.len();
        for (parameter_index, parameter_name) in candidates {
            if attempted.contains(&(function_name.clone(), parameter_name.clone())) {
                continue;
            }
            if parameter_reassigned(&program.functions[function_index].body, &parameter_name) {
                continue;
            }
            let mut parameter_placed = false;
            {
                let mut visit = |expression: &mut Expression| {
                    let root = match &expression.kind {
                        ExpressionKind::Address(place)
                        | ExpressionKind::Measure { place, .. }
                        | ExpressionKind::Count { place, .. }
                        | ExpressionKind::Duplicate { place, .. }
                        | ExpressionKind::Move { place }
                        | ExpressionKind::Borrow { place, .. }
                        | ExpressionKind::Resize { place, .. } => Some(place.root.as_str()),
                        _ => None,
                    };
                    if root == Some(parameter_name.as_str()) {
                        parameter_placed = true;
                    }
                };
                walk_statements_expressions(
                    &mut program.functions[function_index].body,
                    &mut visit,
                );
            }
            if parameter_placed {
                continue;
            }
            let mut in_unseen_context = false;
            {
                let mut visit = |expression: &mut Expression| {
                    if let ExpressionKind::Call { function, .. } = &expression.kind
                        && function == function_name
                    {
                        in_unseen_context = true;
                    }
                };
                walk_program_non_function_expressions(program, &mut visit);
            }
            if in_unseen_context {
                continue;
            }
            let mut ok = true;
            let mut calls = 0usize;
            let mut constant: Option<i128> = None;
            for caller in &mut program.functions {
                if !ok {
                    break;
                }
                let locals: HashMap<String, ValueType> = {
                    let mut locals: HashMap<String, ValueType> = caller
                        .parameters
                        .iter()
                        .map(|parameter| (parameter.name.clone(), parameter.value_type))
                        .collect();
                    collect_local_types(&caller.body, &mut locals);
                    locals
                };
                let mut visit = |expression: &mut Expression| {
                    if !ok {
                        return;
                    }
                    let ExpressionKind::Call {
                        function,
                        arguments,
                    } = &expression.kind
                    else {
                        return;
                    };
                    if function != function_name {
                        return;
                    }
                    calls += 1;
                    if arguments.len() != params_len {
                        ok = false;
                        return;
                    }
                    let Some(value) = literal_constant(&arguments[parameter_index]) else {
                        ok = false;
                        return;
                    };
                    match constant {
                        None => constant = Some(value),
                        Some(existing) if existing == value => {}
                        Some(_) => {
                            ok = false;
                            return;
                        }
                    }
                    if !view_indices.iter().all(|&view_index| {
                        view_argument_is_length(&arguments[view_index], value, &locals, &arrays)
                    }) {
                        ok = false;
                    }
                };
                walk_statements_expressions(&mut caller.body, &mut visit);
            }
            if !ok || calls == 0 {
                continue;
            }
            let Some(constant) = constant else {
                continue;
            };
            if constant < 0 {
                continue;
            }
            return Some((
                function_name.clone(),
                parameter_index,
                parameter_name,
                constant,
            ));
        }
    }
    None
}

fn view_parameter(program: &Program, function: &Function, index: usize) -> bool {
    let ValueType::Reference(access) = function.parameters[index].value_type else {
        return false;
    };
    let Some(TypeDefinition::Access {
        target: ValueType::Aggregate(run),
        hold: Hold::Borrowed { .. },
        ..
    }) = program.definition(access)
    else {
        return false;
    };
    matches!(program.definition(*run), Some(TypeDefinition::Run { .. }))
}

fn is_integer_type(value_type: ValueType) -> bool {
    matches!(
        value_type,
        ValueType::Fixed { bits: 1.., .. } | ValueType::Integer
    )
}

fn literal_constant(expression: &Expression) -> Option<i128> {
    match &expression.kind {
        ExpressionKind::Literal(Literal::Fixed { value, .. })
        | ExpressionKind::Literal(Literal::Integer(value)) => value.parse::<i128>().ok(),
        _ => None,
    }
}

fn view_argument_is_length(
    argument: &Expression,
    constant: i128,
    locals: &HashMap<String, ValueType>,
    arrays: &HashMap<TypeId, u64>,
) -> bool {
    if constant < 0 {
        return false;
    }
    let ExpressionKind::Borrow { place, .. } = &argument.kind else {
        return false;
    };
    if !place.path.is_empty() {
        return false;
    }
    let Some(ValueType::Aggregate(id)) = locals.get(&place.root).copied() else {
        return false;
    };
    arrays.get(&id).copied() == Some(constant as u64)
}

fn apply_count_removal(
    program: &mut Program,
    function_name: &str,
    parameter_index: usize,
    parameter_name: &str,
    constant: i128,
) -> bool {
    let mut trial = program.clone();
    let Some(function_index) = trial
        .functions
        .iter()
        .position(|function| function.name == function_name)
    else {
        return false;
    };
    if parameter_index >= trial.functions[function_index].parameters.len() {
        return false;
    }
    let parameter = trial.functions[function_index]
        .parameters
        .remove(parameter_index);
    if parameter.name != parameter_name {
        return false;
    }
    let Some(value) = integer_literal(parameter.value_type, constant) else {
        return false;
    };
    trial.functions[function_index].body.insert(
        0,
        Statement::Let {
            name: parameter.name.clone(),
            value_type: Some(parameter.value_type),
            value,
            span: Span::EMPTY,
        },
    );
    let mut visit = |expression: &mut Expression| {
        if let ExpressionKind::Call {
            function,
            arguments,
        } = &mut expression.kind
            && function == function_name
            && parameter_index < arguments.len()
        {
            arguments.remove(parameter_index);
        }
    };
    walk_program_expressions(&mut trial, &mut visit);
    trial.claims.targets.remove(function_name);
    trial.claims.text.parameters.remove(function_name);
    if trial.check().is_ok() {
        *program = trial;
        true
    } else {
        false
    }
}

fn integer_literal(value_type: ValueType, constant: i128) -> Option<Expression> {
    let kind = match value_type {
        ValueType::Fixed { bits, signedness } => ExpressionKind::Literal(Literal::Fixed {
            value: constant.to_string(),
            bits,
            signedness,
        }),
        ValueType::Integer => ExpressionKind::Literal(Literal::Integer(constant.to_string())),
        _ => return None,
    };
    Some(Expression::new(kind, Span::EMPTY))
}

fn collect_local_types(statements: &[Statement], locals: &mut HashMap<String, ValueType>) {
    for statement in statements {
        match statement {
            Statement::Let {
                name,
                value_type: Some(value_type),
                ..
            } => {
                locals.entry(name.clone()).or_insert(*value_type);
            }
            Statement::If {
                then_body,
                else_body,
                ..
            } => {
                collect_local_types(then_body, locals);
                collect_local_types(else_body, locals);
            }
            Statement::While { body, .. }
            | Statement::ForEach { body, .. }
            | Statement::Defer { body } => collect_local_types(body, locals),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                collect_local_types(body, locals);
                for handler in handlers {
                    collect_local_types(&handler.body, locals);
                }
                collect_local_types(else_body, locals);
                collect_local_types(finally_body, locals);
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                collect_local_types(body, locals);
                for handler in handlers {
                    collect_local_types(&handler.body, locals);
                }
                collect_local_types(finally_body, locals);
            }
            Statement::Match { arms, .. } => {
                for arm in arms {
                    collect_local_types(&arm.body, locals);
                }
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    collect_local_types(&arm.body, locals);
                }
                if let Some(default_body) = default_body {
                    collect_local_types(default_body, locals);
                }
            }
            _ => {}
        }
    }
}

fn parameter_reassigned(statements: &[Statement], name: &str) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Assign { name: bound, .. }
        | Statement::Unbind { name: bound }
        | Statement::ForEach { name: bound, .. } => bound == name,
        Statement::Set { place, .. } => place.root == name,
        Statement::If {
            then_body,
            else_body,
            ..
        } => parameter_reassigned(then_body, name) || parameter_reassigned(else_body, name),
        Statement::While { body, .. } | Statement::Defer { body } => {
            parameter_reassigned(body, name)
        }
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            parameter_reassigned(body, name)
                || handlers
                    .iter()
                    .any(|handler| parameter_reassigned(&handler.body, name))
                || parameter_reassigned(else_body, name)
                || parameter_reassigned(finally_body, name)
        }
        Statement::TypedTry {
            body,
            handlers,
            finally_body,
        } => {
            parameter_reassigned(body, name)
                || handlers
                    .iter()
                    .any(|handler| parameter_reassigned(&handler.body, name))
                || parameter_reassigned(finally_body, name)
        }
        Statement::Match { arms, .. } => {
            arms.iter().any(|arm| parameter_reassigned(&arm.body, name))
        }
        Statement::Select { arms, default_body } => {
            arms.iter().any(|arm| parameter_reassigned(&arm.body, name))
                || default_body
                    .as_deref()
                    .is_some_and(|body| parameter_reassigned(body, name))
        }
        _ => false,
    })
}

pub(crate) fn walk_program_statements(program: &mut Program, visit: &mut impl FnMut(&Statement)) {
    walk_statements(&mut program.body, visit);
    for function in &mut program.functions {
        walk_statements(&mut function.body, visit);
    }
}

fn walk_statements(statements: &mut [Statement], visit: &mut impl FnMut(&Statement)) {
    for statement in statements {
        visit(statement);
        match statement {
            Statement::If {
                then_body,
                else_body,
                ..
            } => {
                walk_statements(then_body, visit);
                walk_statements(else_body, visit);
            }
            Statement::While { body, .. }
            | Statement::ForEach { body, .. }
            | Statement::Defer { body } => walk_statements(body, visit),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                walk_statements(body, visit);
                for handler in handlers {
                    walk_statements(&mut handler.body, visit);
                }
                walk_statements(else_body, visit);
                walk_statements(finally_body, visit);
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                walk_statements(body, visit);
                for handler in handlers {
                    walk_statements(&mut handler.body, visit);
                }
                walk_statements(finally_body, visit);
            }
            Statement::Match { arms, .. } => {
                for arm in arms {
                    walk_statements(&mut arm.body, visit);
                }
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    walk_statements(&mut arm.body, visit);
                }
                if let Some(default_body) = default_body {
                    walk_statements(default_body, visit);
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn walk_program_expressions(
    program: &mut Program,
    visit: &mut impl FnMut(&mut Expression),
) {
    walk_statements_expressions(&mut program.body, visit);
    for global in &mut program.globals {
        walk_expression(&mut global.value, visit);
    }
    for function in &mut program.functions {
        for parameter in &mut function.parameters {
            if let Some(default) = &mut parameter.default {
                walk_expression(default, visit);
            }
        }
        walk_statements_expressions(&mut function.body, visit);
    }
    for definition in &mut program.types {
        if let TypeDefinition::Interface { methods, .. } = definition {
            for method in methods {
                for parameter in &mut method.parameters {
                    if let Some(default) = &mut parameter.default {
                        walk_expression(default, visit);
                    }
                }
            }
        }
    }
}

fn walk_program_non_function_expressions(
    program: &mut Program,
    visit: &mut impl FnMut(&mut Expression),
) {
    walk_statements_expressions(&mut program.body, visit);
    for global in &mut program.globals {
        walk_expression(&mut global.value, visit);
    }
    for function in &mut program.functions {
        for parameter in &mut function.parameters {
            if let Some(default) = &mut parameter.default {
                walk_expression(default, visit);
            }
        }
    }
    for definition in &mut program.types {
        if let TypeDefinition::Interface { methods, .. } = definition {
            for method in methods {
                for parameter in &mut method.parameters {
                    if let Some(default) = &mut parameter.default {
                        walk_expression(default, visit);
                    }
                }
            }
        }
    }
}

fn walk_statements_expressions(
    statements: &mut [Statement],
    visit: &mut impl FnMut(&mut Expression),
) {
    for statement in statements {
        walk_statement(statement, visit);
    }
}

fn walk_statement(statement: &mut Statement, visit: &mut impl FnMut(&mut Expression)) {
    match statement {
        Statement::Let { value, .. } | Statement::Assign { value, .. } => {
            walk_expression(value, visit);
        }
        Statement::Set { place, value, .. } => {
            walk_place(place, visit);
            walk_expression(value, visit);
        }
        Statement::Push { list, value } => {
            walk_expression(list, visit);
            walk_expression(value, visit);
        }
        Statement::If {
            condition,
            then_body,
            else_body,
        } => {
            walk_expression(condition, visit);
            walk_statements_expressions(then_body, visit);
            walk_statements_expressions(else_body, visit);
        }
        Statement::While {
            condition, body, ..
        } => {
            walk_expression(condition, visit);
            walk_statements_expressions(body, visit);
        }
        Statement::Return { value }
        | Statement::Assert { condition: value }
        | Statement::Evaluate { value }
        | Statement::TypedRaise { value } => walk_expression(value, visit),
        Statement::Print { values } => {
            for value in values {
                walk_expression(value, visit);
            }
        }
        Statement::Store { address, value, .. }
        | Statement::VolatileStore { address, value, .. } => {
            walk_expression(address, visit);
            walk_expression(value, visit);
        }
        Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. }
        | Statement::Unbind { .. }
        | Statement::Fence { .. } => {}
        Statement::ForEach { iterable, body, .. } => {
            walk_expression(iterable, visit);
            walk_statements_expressions(body, visit);
        }
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            walk_statements_expressions(body, visit);
            for handler in handlers {
                if let Some(matches) = &mut handler.matches {
                    walk_expression(matches, visit);
                }
                walk_statements_expressions(&mut handler.body, visit);
            }
            walk_statements_expressions(else_body, visit);
            walk_statements_expressions(finally_body, visit);
        }
        Statement::Raise { value } => {
            if let Some(value) = value {
                walk_expression(value, visit);
            }
        }
        Statement::Remove { container, key } | Statement::ContainerRemove { container, key } => {
            walk_expression(container, visit);
            walk_expression(key, visit);
        }
        Statement::Spread { from: source, .. } => walk_expression(source, visit),
        Statement::Match { scrutinee, arms } => {
            walk_expression(scrutinee, visit);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    walk_expression(guard, visit);
                }
                walk_statements_expressions(&mut arm.body, visit);
            }
        }
        Statement::Defer { body } => walk_statements_expressions(body, visit),
        Statement::TypedTry {
            body,
            handlers,
            finally_body,
        } => {
            walk_statements_expressions(body, visit);
            for handler in handlers {
                walk_statements_expressions(&mut handler.body, visit);
            }
            walk_statements_expressions(finally_body, visit);
        }
        Statement::MapInsert { map, key, value } => {
            walk_expression(map, visit);
            walk_expression(key, visit);
            walk_expression(value, visit);
        }
        Statement::SetInsert { set, value } => {
            walk_expression(set, visit);
            walk_expression(value, visit);
        }
        Statement::Select { arms, default_body } => {
            for arm in arms {
                walk_expression(&mut arm.channel, visit);
                if let Some(send_value) = &mut arm.send_value {
                    walk_expression(send_value, visit);
                }
                walk_statements_expressions(&mut arm.body, visit);
            }
            if let Some(default_body) = default_body {
                walk_statements_expressions(default_body, visit);
            }
        }
    }
}

fn walk_place(place: &mut Place, visit: &mut impl FnMut(&mut Expression)) {
    for projection in &mut place.path {
        if let Projection::Index(index) = projection {
            walk_expression(index, visit);
        }
    }
}

fn walk_expression(expression: &mut Expression, visit: &mut impl FnMut(&mut Expression)) {
    visit(expression);
    match &mut expression.kind {
        ExpressionKind::Literal(_)
        | ExpressionKind::Name(_)
        | ExpressionKind::Zero(_)
        | ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Bound { .. }
        | ExpressionKind::FunctionAddress { .. }
        | ExpressionKind::Text { .. }
        | ExpressionKind::None { .. }
        | ExpressionKind::ChannelNew { .. } => {}
        ExpressionKind::Closure { .. } => {}
        ExpressionKind::Binary { left, right, .. } => {
            walk_expression(left, visit);
            walk_expression(right, visit);
        }
        ExpressionKind::Unary { operand, .. } => walk_expression(operand, visit),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                walk_expression(argument, visit);
            }
        }
        ExpressionKind::Convert { value, .. } => walk_expression(value, visit),
        ExpressionKind::Load { address, .. } => walk_expression(address, visit),
        ExpressionKind::Field { value, .. } => walk_expression(value, visit),
        ExpressionKind::Index { value, index } => {
            walk_expression(value, visit);
            walk_expression(index, visit);
        }
        ExpressionKind::Record { fields, .. } | ExpressionKind::Variant { fields, .. } => {
            for (_, field) in fields {
                walk_expression(field, visit);
            }
        }
        ExpressionKind::Array { elements, .. } => {
            for (_, element) in elements {
                walk_expression(element, visit);
            }
        }
        ExpressionKind::Address(place)
        | ExpressionKind::Measure { place, .. }
        | ExpressionKind::Count { place, .. }
        | ExpressionKind::Duplicate { place, .. }
        | ExpressionKind::Move { place }
        | ExpressionKind::Borrow { place, .. } => walk_place(place, visit),
        ExpressionKind::New { fields, .. } => {
            for (_, field) in fields {
                walk_expression(field, visit);
            }
        }
        ExpressionKind::Sequence { elements, .. } => {
            for element in elements {
                walk_expression(element, visit);
            }
        }
        ExpressionKind::Length { value, .. }
        | ExpressionKind::Own { value, .. }
        | ExpressionKind::Share { value, .. }
        | ExpressionKind::Some { value, .. }
        | ExpressionKind::CellNew { value, .. }
        | ExpressionKind::IsInstance { value, .. }
        | ExpressionKind::Await { future: value }
        | ExpressionKind::Yield { value } => walk_expression(value, visit),
        ExpressionKind::Map { entries } => {
            for (key, value) in entries {
                walk_expression(key, visit);
                walk_expression(value, visit);
            }
        }
        ExpressionKind::Tuple { elements } => {
            for element in elements {
                walk_expression(element, visit);
            }
        }
        ExpressionKind::Invoke { callee, arguments } => {
            walk_expression(callee, visit);
            for argument in arguments {
                match argument {
                    Argument::Positional(expression)
                    | Argument::Keyword(_, expression)
                    | Argument::Spread(expression)
                    | Argument::SpreadKeywords(expression) => {
                        walk_expression(expression, visit);
                    }
                }
            }
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            walk_expression(condition, visit);
            walk_expression(then_value, visit);
            walk_expression(else_value, visit);
        }
        ExpressionKind::Slice {
            value,
            start,
            stop,
            step,
        } => {
            walk_expression(value, visit);
            for bound in [start, stop, step].into_iter().flatten() {
                walk_expression(bound, visit);
            }
        }
        ExpressionKind::Namespace { body } => walk_statements_expressions(body, visit),
        ExpressionKind::Class { bases, members, .. } => {
            for base in bases {
                walk_expression(base, visit);
            }
            walk_expression(members, visit);
        }
        ExpressionKind::Assign { value, .. } => walk_expression(value, visit),
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            walk_expression(address, visit);
            for argument in arguments {
                walk_expression(argument, visit);
            }
        }
        ExpressionKind::Target { reference }
        | ExpressionKind::CloneRef { reference }
        | ExpressionKind::Downgrade { reference, .. }
        | ExpressionKind::Upgrade { reference, .. } => {
            walk_expression(reference, visit);
        }
        ExpressionKind::Repeat { value, count, .. } => {
            walk_expression(value, visit);
            walk_expression(count, visit);
        }
        ExpressionKind::Resize {
            place,
            count,
            value,
        } => {
            walk_place(place, visit);
            walk_expression(count, visit);
            walk_expression(value, visit);
        }
        ExpressionKind::CheckedBinary { left, right, .. } => {
            walk_expression(left, visit);
            walk_expression(right, visit);
        }
        ExpressionKind::CheckedUnary { operand, .. } => walk_expression(operand, visit),
        ExpressionKind::CallValue { callee, arguments } => {
            walk_expression(callee, visit);
            for argument in arguments {
                walk_expression(argument, visit);
            }
        }
        ExpressionKind::CellGet { cell } => walk_expression(cell, visit),
        ExpressionKind::CellSet { cell, value } => {
            walk_expression(cell, visit);
            walk_expression(value, visit);
        }
        ExpressionKind::Downcast { value, .. } => walk_expression(value, visit),
        ExpressionKind::Atomic {
            address,
            value,
            expected,
            ..
        } => {
            walk_expression(address, visit);
            if let Some(value) = value {
                walk_expression(value, visit);
            }
            if let Some(expected) = expected {
                walk_expression(expected, visit);
            }
        }
        ExpressionKind::VolatileLoad { address, .. } => walk_expression(address, visit),
        ExpressionKind::Spawn {
            callee, arguments, ..
        } => {
            walk_expression(callee, visit);
            for argument in arguments {
                walk_expression(argument, visit);
            }
        }
        ExpressionKind::Join { handle } => walk_expression(handle, visit),
        ExpressionKind::Send { channel, value } => {
            walk_expression(channel, visit);
            walk_expression(value, visit);
        }
        ExpressionKind::Receive { channel, .. } => walk_expression(channel, visit),
        ExpressionKind::TypedTuple { elements, .. }
        | ExpressionKind::SetLiteral { elements, .. } => {
            for element in elements {
                walk_expression(element, visit);
            }
        }
        ExpressionKind::TypedMap { entries, .. } => {
            for (key, value) in entries {
                walk_expression(key, visit);
                walk_expression(value, visit);
            }
        }
        ExpressionKind::MapGet { map, key, .. } => {
            walk_expression(map, visit);
            walk_expression(key, visit);
        }
        ExpressionKind::MapContains { container, key } => {
            walk_expression(container, visit);
            walk_expression(key, visit);
        }
        ExpressionKind::ContainerLen { container, .. } => walk_expression(container, visit),
    }
}
