//! Items: functions, types, impls, traits, modules, `use`, constants.

use super::{Lowering, R, State, Target};
use crate::SourceFile;
use crate::class_kind::ClassKind;
use crate::intrinsic::Intrinsic;
use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::ir::*;
use crate::lowering::names::raw;
use crate::source_tree::SourceTree;
use std::collections::HashMap;
use uast_core::{NodeId, Span};
use uast_semantic::{Expression, Function, Parameter, Statement, ValueType};

/// Records the names the module at `path` declares, and its enums'
/// variants, with those of the modules written inside it.
pub(crate) fn declared(t: SourceTree<'_>, n: NodeId, path: &[String], state: &mut State) {
    let mut names = vec![];
    // Whether the attributes before the item mark it `#[track_caller]`.
    let mut tracked = false;
    // The `cfg` predicates of the attributes before the item.
    let mut predicates = vec![];
    // The settings of the crate the module is in, when they are known: a
    // dependency's modules are under its name.
    let cfg = match path
        .first()
        .and_then(|first| state.dependencies.iter().find(|(d, _)| d == first))
    {
        Some((_, own)) => own.clone(),
        None => state.cfg.clone(),
    };
    for item in t.children(n) {
        if t.kind(item) == "attribute_item" {
            let text = t.text(item);
            tracked |= text.contains("track_caller");
            if let Some(inner) = text
                .strip_prefix("#[cfg(")
                .and_then(|r| r.strip_suffix(")]"))
            {
                predicates.push(inner.trim().to_string());
            }
            continue;
        }
        let marked = std::mem::take(&mut tracked);
        // An item configured out is not there.
        if let Some(cfg) = &cfg
            && std::mem::take(&mut predicates)
                .iter()
                .any(|p| !crate::library::cfg_holds(p, cfg))
        {
            continue;
        }
        predicates.clear();
        if t.kind(item) == "use_declaration"
            && t.children(item)
                .iter()
                .any(|c| t.kind(*c) == "visibility_modifier")
            && let Some(argument) = t.field(item, "argument")
        {
            public_uses(t, argument, vec![], path, state);
        }
        let Some(name) = t.field(item, "name").map(|c| raw(t.text(c))) else {
            continue;
        };
        if marked && t.kind(item) == "function_item" {
            let mut at = path.to_vec();
            at.push(name.clone());
            state.track_caller.insert(at);
        }
        if t.kind(item) == "enum_item"
            && let Some(body) = t.field(item, "body")
        {
            let variants = t
                .children(body)
                .into_iter()
                .filter(|v| t.kind(*v) == "enum_variant")
                .filter_map(|v| t.field(v, "name").map(|c| raw(t.text(c))))
                .collect();
            let mut at = path.to_vec();
            at.push(name.clone());
            state.enums.insert(at, variants);
        }
        if t.kind(item) == "mod_item"
            && let Some(body) = t.field(item, "body")
        {
            let mut inner = path.to_vec();
            inner.push(name.clone());
            declared(t, body, &inner, state);
        }
        names.push(name);
    }
    state
        .modules
        .entry(path.to_vec())
        .or_default()
        .extend(names);
}

/// Records what each name a `pub use` tree of the module at `module`
/// brings in stands for, as a path from the crate root (or through the
/// standard library or a dependency), so that a path through the module
/// can be followed to it.
fn public_uses(
    t: SourceTree<'_>,
    n: NodeId,
    prefix: Vec<String>,
    module: &[String],
    state: &mut State,
) {
    let segments = |node: NodeId| -> Vec<String> {
        t.text(node)
            .split("::")
            .map(|s| raw(s.trim()))
            .filter(|s| !s.is_empty())
            .collect()
    };
    let (path, alias) = match t.kind(n) {
        "use_as_clause" => {
            let (Some(path), Some(alias)) = (t.field(n, "path"), t.field(n, "alias")) else {
                return;
            };
            (segments(path), Some(raw(t.text(alias))))
        }
        "scoped_use_list" => {
            let mut inner = prefix;
            if let Some(path) = t.field(n, "path") {
                inner.extend(segments(path));
            }
            if let Some(list) = t.field(n, "list") {
                for item in t.children(list) {
                    public_uses(t, item, inner.clone(), module, state);
                }
            }
            return;
        }
        "use_list" => {
            for item in t.children(n) {
                public_uses(t, item, prefix.clone(), module, state);
            }
            return;
        }
        "identifier" | "scoped_identifier" | "self" | "super" | "crate" => (segments(n), None),
        _ => return,
    };
    let mut written = prefix;
    written.extend(path);
    let Some(last) = written.last().cloned() else {
        return;
    };
    let name = alias.unwrap_or(last);
    if name == "_" || name == "self" {
        return;
    }
    // The crate the module is in: a dependency's modules are under its
    // name.
    let krate: Vec<String> = module
        .first()
        .filter(|first| state.dependencies.iter().any(|(d, _)| d == *first))
        .into_iter()
        .cloned()
        .collect();
    let mut target = vec![];
    let mut rest = written.as_slice();
    match written.first().map(String::as_str) {
        Some("crate") => {
            target = krate;
            rest = &written[1..];
        }
        Some("self") => {
            target = module.to_vec();
            rest = &written[1..];
        }
        Some("super") => {
            target = module.to_vec();
            while let Some(("super", inner)) = rest.split_first().map(|(a, b)| (a.as_str(), b)) {
                target.pop();
                rest = inner;
            }
        }
        Some("std" | "core" | "alloc") => {}
        Some(first) if state.dependencies.iter().any(|(d, _)| d == first) => {}
        _ => target = module.to_vec(),
    }
    target.extend(rest.iter().cloned());
    let mut at = module.to_vec();
    at.push(name);
    state.public_uses.insert(at, target);
}

/// The modules declared `mod name;` in `file`, each with the files it may
/// be in, in the order Rust looks.
pub(crate) fn external_modules(
    t: SourceTree<'_>,
    n: NodeId,
    file: &SourceFile,
    cfg: Option<&[(String, Option<String>)]>,
    out: &mut Vec<(String, Vec<String>)>,
) {
    let dir = match file.path.rfind('/') {
        Some(at) => &file.path[..at],
        None => ".",
    };
    let stem = file
        .path
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_end_matches(".rs");
    let base = if file.owns_directory {
        dir.to_string()
    } else {
        format!("{dir}/{stem}")
    };
    let mut path_attribute: Option<String> = None;
    // Whether the `#[cfg]`s before the item hold, when the settings are
    // known; a module configured out is not looked for.
    let mut enabled = true;
    for item in t.children(n) {
        match t.kind(item) {
            "attribute_item" => {
                let text = t.text(item);
                if let Some(rest) = text.strip_prefix("#[path") {
                    path_attribute = rest.split('"').nth(1).map(|p| format!("{dir}/{p}"));
                }
                if let (Some(cfg), Some(predicate)) = (
                    cfg,
                    text.strip_prefix("#[cfg(")
                        .and_then(|r| r.strip_suffix(")]")),
                ) && !crate::library::cfg_holds(predicate, cfg)
                {
                    enabled = false;
                }
                continue;
            }
            "mod_item" if !enabled => {}
            "mod_item" if t.field(item, "body").is_none() => {
                if let Some(name) = t.field(item, "name").map(|c| raw(t.text(c))) {
                    let candidates = match path_attribute.take() {
                        Some(p) => vec![p],
                        None => vec![format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")],
                    };
                    out.push((name, candidates));
                }
            }
            _ => {}
        }
        path_attribute = None;
        enabled = true;
    }
}

/// What the attributes before an item say about it.
#[derive(Default)]
struct Attributes {
    /// `#[cfg(...)]` predicates, as written.
    cfg: Vec<String>,
    /// Whether it is only for tests.
    test: bool,
}

impl Lowering<'_> {
    /// Lowers the items of `n` into `body`: the types first, then the
    /// modules, functions, impls and constants, so every item can name
    /// any other.
    pub fn items(
        &mut self,
        n: NodeId,
        files: Option<&HashMap<Vec<String>, SourceFile>>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        let children = self.t.children(n);
        self.items_of(&children, files, body)
    }

    /// Lowers the items among `children` into `body`, as [`items`] does.
    pub fn items_of(
        &mut self,
        children: &[NodeId],
        files: Option<&HashMap<Vec<String>, SourceFile>>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        let t = self.t;
        let mut attributes = Attributes::default();
        let mut ordered: Vec<(u8, NodeId, Attributes)> = vec![];
        for &item in children {
            match t.kind(item) {
                "attribute_item" => {
                    let text = t.text(item);
                    let inner = text
                        .strip_prefix("#[")
                        .and_then(|r| r.strip_suffix(']'))
                        .unwrap_or(text)
                        .trim();
                    // `cfg(...)`, its parentheses taken off once: those of
                    // `not(...)` inside are the predicate's.
                    if let Some(predicate) = inner
                        .strip_prefix("cfg")
                        .map(str::trim)
                        .and_then(|r| r.strip_prefix('('))
                        .and_then(|r| r.strip_suffix(')'))
                    {
                        if predicate.trim() == "test" {
                            attributes.test = true;
                        }
                        attributes.cfg.push(predicate.to_string());
                    } else if inner == "test" {
                        attributes.test = true;
                    }
                    continue;
                }
                "inner_attribute_item" | "empty_statement" => continue,
                _ => {}
            }
            let rank = match t.kind(item) {
                "use_declaration" | "extern_crate_declaration" | "type_item" => 0,
                "struct_item" | "enum_item" | "union_item" => 1,
                "trait_item" => 2,
                "mod_item" => 3,
                "function_item" | "function_signature_item" | "foreign_mod_item" => 4,
                "impl_item" => 5,
                "const_item" | "static_item" => 6,
                "macro_definition" => 7,
                _ => 8,
            };
            ordered.push((rank, item, std::mem::take(&mut attributes)));
        }
        // Items configured out, where the settings are known, are left out
        // before anything binds their names: a `use` or macro of theirs
        // never shadows an active one.
        ordered.retain(|(_, _, attributes)| !self.configured_out(&attributes.cfg));
        // The names the statics of a function are kept under, by item.
        let mut static_names = HashMap::new();
        // Names first, so items lowered later resolve them.
        for (_, item, attributes) in &ordered {
            if attributes.test {
                continue;
            }
            match t.kind(*item) {
                "macro_definition" => self.define_macro(*item)?,
                "use_declaration" => self.use_declaration(*item)?,
                // Chromium's `use` of a crate by its build target.
                "macro_invocation" if self.chromium_import(*item)? => {}
                "type_item" => {
                    let name = raw(t.text(t.required(*item, "name")?));
                    let ty = t.required(*item, "type")?;
                    if let Ok(segments) = self.segments(ty) {
                        self.bind_alias(&name, segments);
                    }
                }
                "static_item" if !self.s.returns.is_empty() => {
                    // A static in a function is one object for every call,
                    // kept by the module under a name of its own, which
                    // its name stands for from here on: in the function's
                    // other items too.
                    let name = raw(t.text(t.required(*item, "name")?));
                    let unique = self.fresh(&format!("{name}$static$"));
                    static_names.insert(*item, unique.clone());
                    self.bind_alias(&name, vec![unique]);
                }
                _ => {
                    if let Some(name) = t.field(*item, "name") {
                        self.bind_item(&raw(t.text(name)));
                    }
                }
            }
        }
        ordered.sort_by_key(|(rank, ..)| *rank);
        let reexported = std::mem::take(&mut self.s.reexported);
        for (rank, item, attributes) in ordered {
            if attributes.test || rank == 0 {
                continue;
            }
            let mut statements = vec![];
            self.s.static_name = static_names.get(&item).cloned();
            self.item(item, files, &mut statements)?;
            if attributes.cfg.is_empty() {
                body.extend(statements);
            } else {
                let span = t.span(item);
                let mut condition = None;
                for predicate in attributes.cfg {
                    let holds = self.cfg_value(&predicate, span);
                    condition = Some(match condition {
                        Some(c) => and(c, holds, span),
                        None => holds,
                    });
                }
                // An item's name is bound where the module's are, not in a
                // scope of the condition's own.
                let names = item_names(&statements);
                let mut guarded = vec![];
                for name in &names {
                    body.push(let_(name, none(span), span));
                }
                for statement in statements {
                    guarded.push(match statement {
                        Statement::Let {
                            name, value, span, ..
                        } if names.contains(&name) => assign(&name, value, span),
                        other => other,
                    });
                }
                body.push(if_(condition.unwrap_or(bool_(true, span)), guarded, vec![]));
            }
        }
        // Re-exports once what they name is bound.
        let span = Span::EMPTY;
        for (name, path) in reexported {
            let value = self.reexported_value(&path, span);
            body.push(let_(&name, value, span));
        }
        Ok(())
    }

    /// The value a `pub use` of `path` makes a member of its module: what
    /// the path names, or nothing when it names no value (a macro, which
    /// `use` brings in among macros only: `pub(crate) use m;`, or
    /// `log`'s `pub use std::format_args;`).
    fn reexported_value(&mut self, path: &[String], span: Span) -> Expression {
        // `use std as rust_std; pub use rust_std::string::String;`: the
        // path through the module's own `use`s first.
        // A `use` that names itself is reported where a call goes through
        // it; here the path is read as written.
        let path = &self.through_uses(path).unwrap_or_else(|_| path.to_vec());
        if matches!(
            path.first().map(String::as_str),
            Some("std" | "core" | "alloc")
        ) {
            let segments = path[1..].iter().map(|s| string(s, span)).collect();
            return call(Intrinsic::StdItem, vec![tuple(segments, span)], span);
        }
        let mut value = self.path(path, span);
        let mut fields = vec![];
        let root = loop {
            match value.kind {
                uast_semantic::ExpressionKind::Field {
                    value: inner,
                    field,
                } => {
                    fields.push(string(&field, span));
                    value = *inner;
                }
                uast_semantic::ExpressionKind::Name(root) => break root,
                _ => return value,
            }
        };
        fields.reverse();
        let marker = self.scope_marker(span);
        call(
            Intrinsic::MembersOrNone,
            vec![
                call(Intrinsic::Previous, vec![string(&root, span), marker], span),
                tuple(fields, span),
            ],
            span,
        )
    }

    /// Binds the module whose items `inner` lowers as `name`.
    fn bind_module(
        &mut self,
        name: &str,
        mut inner: Vec<Statement>,
        span: Span,
        body: &mut Vec<Statement>,
    ) {
        // A module's body runs as a function's, so that the
        // functions it declares see its other items; what it binds
        // is the module's value.
        let marker = self.scope_marker(span);
        inner.push(uast_semantic::Statement::Return {
            value: call(Intrinsic::ModuleItems, vec![marker], span),
        });
        let unique = self.fresh(&format!("module_{name}"));
        self.s.functions.push(uast_semantic::Function {
            name: unique.clone(),
            parameters: vec![],
            return_type: uast_semantic::ValueType::Dynamic,
            body: inner,
            span,
        });
        body.push(let_(
            name,
            invoke(function(&unique, span), vec![], span),
            span,
        ));
        // Also by a name no variable can take: a path through the
        // module (`rustc::parse`) is no variable's (`let rustc`).
        body.push(let_(
            &format!("$mod${name}"),
            crate::ir::name(name, span),
            span,
        ));
    }

    /// Binds each crate the crate depends on, as a module of its name,
    /// lowered with its own `cfg` settings.
    pub(crate) fn dependency_modules(
        &mut self,
        files: &HashMap<Vec<String>, SourceFile>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        let span = Span::EMPTY;
        for (name, cfg) in self.s.dependencies.clone() {
            let mut inner = vec![];
            let file = self.s.file.clone();
            let module = self.s.module.clone();
            let mut state = std::mem::take(&mut self.s);
            let outer_cfg = std::mem::replace(&mut state.cfg, cfg);
            let outer_crate = state.krate.replace(name.clone());
            let result = super::lower_module(files, vec![name.clone()], &mut state, &mut inner);
            state.cfg = outer_cfg;
            state.krate = outer_crate;
            self.s = state;
            self.s.file = file;
            self.s.module = module;
            result?;
            self.bind_module(&name, inner, span, body);
        }
        Ok(())
    }

    fn item(
        &mut self,
        item: NodeId,
        files: Option<&HashMap<Vec<String>, SourceFile>>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        let t = self.t;
        let span = t.span(item);
        match t.kind(item) {
            "function_item" => {
                let name = raw(t.text(t.required(item, "name")?));
                let mut at = self.s.module.clone();
                at.push(name.clone());
                self.s.tracked_next = self.s.track_caller.contains(&at);
                let function = self.function(item, &name)?;
                body.push(let_(&name, function_value(&function, span), span));
            }
            "function_signature_item" | "foreign_mod_item" | "extern_crate_declaration" => {}
            "const_item" | "static_item" => {
                // Taken before the value is lowered, which may hold statics
                // of its own.
                let kept = self.s.static_name.take();
                let name = raw(t.text(t.required(item, "name")?));
                let hint = t.field(item, "type").map(|ty| t.text(ty).to_string());
                if let Some(value) = t.field(item, "value") {
                    let (pre, value) = self.isolated(|l| l.expr_hinted(value, hint.as_deref()))?;
                    if t.kind(item) == "static_item"
                        && let Some(unique) = kept
                    {
                        // The module binds it, unmade; the function makes
                        // it the first time it runs, where the function's
                        // own items are bound for its value to name.
                        let made = format!("{unique}made");
                        self.s.statics.push(let_(&unique, none(span), span));
                        self.s.statics.push(let_(&made, bool_(false, span), span));
                        let mut make = pre;
                        make.push(assign(&unique, value, span));
                        make.push(assign(&made, bool_(true, span), span));
                        body.push(if_(not(crate::ir::name(&made, span), span), make, vec![]));
                    } else {
                        body.extend(pre);
                        body.push(let_(&name, value, span));
                    }
                }
            }
            "struct_item" | "union_item" => {
                let name = raw(t.text(t.required(item, "name")?));
                let (kind, fields, types) = self.fields(t.field(item, "body"))?;
                body.push(let_(
                    &name,
                    call(
                        Intrinsic::StructType,
                        vec![
                            string(&name, span),
                            string(kind.as_str(), span),
                            fields,
                            types,
                        ],
                        span,
                    ),
                    span,
                ));
            }
            "enum_item" => {
                let name = raw(t.text(t.required(item, "name")?));
                let mut variants = vec![];
                if let Some(list) = t.field(item, "body") {
                    for variant in t.children(list) {
                        if t.kind(variant) != "enum_variant" {
                            continue;
                        }
                        let vname = raw(t.text(t.required(variant, "name")?));
                        let (kind, fields, types) = self.fields(t.field(variant, "body"))?;
                        let discriminant = match t.field(variant, "value") {
                            Some(v) => {
                                let (pre, value) = self.isolated(|l| l.expr(v))?;
                                body.extend(pre);
                                value
                            }
                            None => none(span),
                        };
                        variants.push(tuple(
                            vec![
                                string(&vname, span),
                                string(kind.as_str(), span),
                                fields,
                                types,
                                discriminant,
                            ],
                            span,
                        ));
                    }
                }
                body.push(let_(
                    &name,
                    call(
                        Intrinsic::EnumType,
                        vec![string(&name, span), tuple(variants, span)],
                        span,
                    ),
                    span,
                ));
            }
            "trait_item" => {
                let name = raw(t.text(t.required(item, "name")?));
                let members = match t.field(item, "body") {
                    Some(list) => {
                        let (mut functions, consts) = self.members(list, None)?;
                        functions.extend(consts);
                        functions
                    }
                    None => vec![],
                };
                body.push(let_(
                    &name,
                    call(
                        Intrinsic::Trait,
                        vec![
                            string(&name, span),
                            e(
                                uast_semantic::ExpressionKind::Namespace { body: members },
                                span,
                            ),
                        ],
                        span,
                    ),
                    span,
                ));
            }
            "impl_item" => {
                let ty = t.required(item, "type")?;
                let generics: Vec<String> = t
                    .field(item, "type_parameters")
                    .map(|p| {
                        t.children(p)
                            .into_iter()
                            .filter_map(|c| match t.kind(c) {
                                "type_parameter" => {
                                    t.field(c, "name").map(|n| t.text(n).to_string())
                                }
                                "type_identifier" => Some(t.text(c).to_string()),
                                "constrained_type_parameter" => {
                                    t.field(c, "left").map(|n| t.text(n).to_string())
                                }
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let segments = self.segments(ty).ok();
                let blanket =
                    matches!(&segments, Some(s) if s.len() == 1 && generics.contains(&s[0]));
                let type_text = if blanket {
                    "*".to_string()
                } else {
                    t.text(ty).to_string()
                };
                let target = match (&segments, blanket) {
                    (Some(s), false) => self.path(s, span),
                    _ => none(span),
                };
                let trait_name = match t.field(item, "trait") {
                    Some(tr) => string(t.text(tr), span),
                    None => none(span),
                };
                self.s.self_type.push(if blanket { None } else { segments });
                let members = match t.field(item, "body") {
                    Some(list) => self.members(list, Some(&type_text)),
                    None => Ok((vec![], vec![])),
                };
                self.s.self_type.pop();
                let (functions, consts) = members?;
                // The functions first, then the constants, whose values may
                // call them (`const LATEST: Self = Self::new(1)`).
                for (part, members) in [(0, functions), (1, consts)] {
                    if part == 1 && members.is_empty() {
                        continue;
                    }
                    body.push(evaluate(call(
                        Intrinsic::Impl,
                        vec![
                            target.clone(),
                            string(&type_text, span),
                            if part == 0 {
                                trait_name.clone()
                            } else {
                                none(span)
                            },
                            e(
                                uast_semantic::ExpressionKind::Namespace { body: members },
                                span,
                            ),
                        ],
                        span,
                    )));
                }
            }
            "mod_item" => {
                let name = raw(t.text(t.required(item, "name")?));
                let mut inner = vec![];
                let mut path = self.s.module.clone();
                path.push(name.clone());
                match t.field(item, "body") {
                    Some(list) => {
                        let outer = std::mem::replace(&mut self.s.module, path);
                        let result = self.scoped(|l| l.items(list, files, &mut inner));
                        self.s.module = outer;
                        result?;
                    }
                    None => {
                        let Some(files) = files.filter(|f| f.contains_key(&path)) else {
                            return Err(self.error(item, &format!("module {name} was not read")));
                        };
                        let file = self.s.file.clone();
                        let module = self.s.module.clone();
                        let mut state = std::mem::take(&mut self.s);
                        let result = super::lower_module(files, path, &mut state, &mut inner);
                        self.s = state;
                        self.s.file = file;
                        self.s.module = module;
                        result?;
                    }
                }
                self.bind_module(&name, inner, span, body);
            }
            // Defined before the other items were lowered.
            "macro_definition" => {}
            "macro_invocation" if self.is_chromium_import(item) => {}
            "macro_invocation" => self.item_macro(item, files, body)?,
            "expression_statement" => {
                return self.unsupported(item, "the item");
            }
            "use_declaration" | "type_item" => {}
            _ => return self.unsupported(item, "the item"),
        }
        Ok(())
    }

    /// The members of an impl or trait body: functions, constants.
    fn members(
        &mut self,
        list: NodeId,
        _type_text: Option<&str>,
    ) -> R<(Vec<Statement>, Vec<Statement>)> {
        let t = self.t;
        let mut out = vec![];
        // Constants after the functions, which they may call.
        let mut consts = vec![];
        let mut skip = false;
        for member in t.children(list) {
            let span = t.span(member);
            match t.kind(member) {
                "attribute_item" => {
                    if t.text(member).contains("cfg(test)") {
                        skip = true;
                    }
                    continue;
                }
                _ if skip => {
                    skip = false;
                    continue;
                }
                "function_item" => {
                    let name = raw(t.text(t.required(member, "name")?));
                    let function = self.function(member, &name)?;
                    out.push(let_(&name, function_value(&function, span), span));
                }
                "const_item" => {
                    let name = raw(t.text(t.required(member, "name")?));
                    if let Some(value) = t.field(member, "value") {
                        let (pre, value) = self.isolated(|l| l.expr(value))?;
                        consts.extend(pre);
                        consts.push(let_(&name, value, span));
                    }
                }
                "function_signature_item" | "associated_type" | "type_item" => {}
                _ => return self.unsupported(member, "the member"),
            }
        }
        Ok((out, consts))
    }

    /// A struct's or variant's fields: its kind (`named`, `tuple` or
    /// `unit`), their names and their types as written.
    fn fields(&mut self, body: Option<NodeId>) -> R<(ClassKind, Expression, Expression)> {
        let t = self.t;
        let span = body.map(|b| t.span(b)).unwrap_or(Span::EMPTY);
        let Some(body) = body else {
            return Ok((ClassKind::Unit, tuple(vec![], span), tuple(vec![], span)));
        };
        let mut names = vec![];
        let mut types = vec![];
        let kind = match t.kind(body) {
            "field_declaration_list" => {
                for f in t.children(body) {
                    if t.kind(f) != "field_declaration" {
                        continue;
                    }
                    names.push(string(&raw(t.text(t.required(f, "name")?)), span));
                    types.push(string(
                        t.field(f, "type").map(|ty| t.text(ty)).unwrap_or(""),
                        span,
                    ));
                }
                ClassKind::Named
            }
            "ordered_field_declaration_list" => {
                for (i, ty) in t.fields(body, "type").into_iter().enumerate() {
                    names.push(string(&i.to_string(), span));
                    types.push(string(t.text(ty), span));
                }
                ClassKind::Tuple
            }
            _ => return self.unsupported(body, "the fields"),
        };
        Ok((kind, tuple(names, span), tuple(types, span)))
    }

    /// Lowers the function `n` into a function of the program and gives
    /// that function's name.
    pub fn function(&mut self, n: NodeId, function_name: &str) -> R<String> {
        let t = self.t;
        let span = t.span(n);
        let unique = format!("{}${}", function_name, {
            self.s.counter += 1;
            self.s.counter
        });
        let returns = t.field(n, "return_type").map(|r| t.text(r).to_string());
        let Some(body) = t.field(n, "body") else {
            return Ok(unique);
        };
        let parameters_node = t.required(n, "parameters")?;
        let tracked = std::mem::take(&mut self.s.tracked_next);
        let outer_tracking = std::mem::replace(&mut self.s.tracking, tracked);
        self.s.returns.push(returns);
        let loops = std::mem::take(&mut self.s.loops);
        let result = self.scoped(|l| {
            let mut parameters = vec![];
            if tracked {
                // Where it was called from, which a caller that knows it
                // is `#[track_caller]` passes; else its own place.
                let mut caller =
                    Parameter::new(IntrinsicKeyword::Caller.as_str(), ValueType::Dynamic, span);
                caller.default = Some(l.location_at(n));
                caller.kind = uast_semantic::ParameterKind::KeywordOnly;
                parameters.push(caller);
            }
            let mut prologue = vec![];
            for p in t.children(parameters_node) {
                let pspan = t.span(p);
                match t.kind(p) {
                    "self_parameter" => {
                        l.bind_local("self");
                        parameters.push(Parameter::new("self", ValueType::Dynamic, pspan));
                    }
                    "parameter" => {
                        let pattern = t.required(p, "pattern")?;
                        match l.simple_binding(pattern) {
                            Some(simple) => {
                                l.bind_local(&simple);
                                parameters.push(Parameter::new(simple, ValueType::Dynamic, pspan));
                            }
                            None => {
                                let temp = l.fresh("arg");
                                parameters.push(Parameter::new(
                                    temp.clone(),
                                    ValueType::Dynamic,
                                    pspan,
                                ));
                                l.bind_pattern(pattern, name(&temp, pspan), &mut prologue, false)?;
                            }
                        }
                    }
                    "attribute_item" => {}
                    "variadic_parameter" => return l.unsupported(p, "the variadic parameter"),
                    _ => {
                        // A parameter written as its type alone (in a trait).
                        let temp = l.fresh("arg");
                        parameters.push(Parameter::new(temp, ValueType::Dynamic, pspan));
                    }
                }
            }
            let mut statements = prologue;
            statements.extend(l.block_into(body, Target::Return, false)?);
            Ok(Function {
                name: unique.clone(),
                parameters,
                return_type: ValueType::Dynamic,
                body: statements,
                span,
            })
        });
        self.s.loops = loops;
        self.s.returns.pop();
        self.s.tracking = outer_tracking;
        self.s.functions.push(result?);
        Ok(unique)
    }

    /// Binds what a `use` declaration brings in, as the paths its names
    /// stand for.
    fn use_declaration(&mut self, n: NodeId) -> R<()> {
        let t = self.t;
        let argument = t.required(n, "argument")?;
        // What a `pub use` brings in is the module's too, as a member
        // read through it (`log::Level` for `pub use imp::Level`).
        let public = t
            .children(n)
            .iter()
            .any(|c| t.kind(*c) == "visibility_modifier");
        let outer = std::mem::replace(&mut self.s.reexports, public.then(Vec::new));
        let result = self.use_tree(argument, vec![]);
        let reexported = std::mem::replace(&mut self.s.reexports, outer);
        if let Some(reexported) = reexported {
            self.s.reexported.extend(reexported);
        }
        result
    }

    fn use_tree(&mut self, n: NodeId, prefix: Vec<String>) -> R<()> {
        let t = self.t;
        match t.kind(n) {
            "identifier" | "scoped_identifier" | "crate" | "self" | "super" | "metavariable" => {
                let mut path = prefix;
                path.extend(self.segments(n)?);
                let Some(last) = path.last().cloned() else {
                    return Ok(());
                };
                if last == "self" {
                    path.pop();
                    if let Some(module) = path.last().cloned() {
                        self.bind_alias(&module, path);
                    }
                } else if matches!(last.as_str(), "crate" | "super") {
                } else {
                    self.bind_alias(&last, path);
                }
            }
            "use_as_clause" => {
                let mut path = prefix;
                path.extend(self.segments(t.required(n, "path")?)?);
                let alias = raw(t.text(t.required(n, "alias")?));
                if path.last().map(String::as_str) == Some("self") {
                    path.pop();
                }
                if alias != "_" {
                    self.bind_alias(&alias, path);
                }
            }
            "scoped_use_list" => {
                let mut path = prefix;
                if let Some(p) = t.field(n, "path") {
                    path.extend(self.segments(p)?);
                }
                let list = t.required(n, "list")?;
                for item in t.children(list) {
                    self.use_tree(item, path.clone())?;
                }
            }
            "use_list" => {
                for item in t.children(n) {
                    self.use_tree(item, prefix.clone())?;
                }
            }
            "use_wildcard" => {
                let mut path = prefix;
                if let Some(inner) = t.children(n).first() {
                    path.extend(self.segments(*inner)?);
                }
                self.glob(path);
            }
            _ => return self.unsupported(n, "the use"),
        }
        Ok(())
    }

    /// Binds the names `use path::*` brings in, when the crate declares
    /// them: a module's items or an enum's variants. A glob of the
    /// standard library brings traits, which a dynamic program does not
    /// need.
    fn glob(&mut self, path: Vec<String>) {
        let through = self.through_uses(&path).unwrap_or_else(|_| path.clone());
        if matches!(
            through.first().map(String::as_str),
            Some("std" | "core" | "alloc")
        ) {
            // What a glob of the standard library brings in is known only
            // to the program; the glob is kept for paths the lowering
            // reads itself (`Location::caller`).
            if let Some(scope) = self.s.scopes.last_mut() {
                scope.insert(
                    format!("*{}", through.join("::")),
                    super::Binding::Alias(through),
                );
            }
            return;
        }
        let absolute = self.absolute(&path);
        if let Some(variants) = self.s.enums.get(&absolute).cloned() {
            for v in variants {
                let mut p = path.clone();
                p.push(v.clone());
                self.bind_alias(&v, p);
            }
        } else if let Some(names) = self.s.modules.get(&absolute).cloned() {
            for v in names {
                let mut p = path.clone();
                p.push(v.clone());
                self.bind_alias(&v, p);
            }
        } else if path.len() == 1 {
            // `use Enum::*` where the enum is this module's (`use self::E::*`
            // gives one segment once `self` is gone).
        }
    }

    /// `path` from the crate root.
    pub(crate) fn absolute(&self, path: &[String]) -> Vec<String> {
        let mut out = vec![];
        let mut rest = path;
        match path.first().map(String::as_str) {
            Some("crate") => {
                // A dependency's items are under its name.
                out.extend(self.s.krate.iter().cloned());
                rest = &path[1..];
            }
            Some("self") => {
                out = self.s.module.clone();
                rest = &path[1..];
            }
            Some("super") => {
                out = self.s.module.clone();
                while let Some(("super", inner)) = rest.split_first().map(|(a, b)| (a.as_str(), b))
                {
                    out.pop();
                    rest = inner;
                }
            }
            _ => {
                // Relative to this module, or (in edition 2015) the root.
                let mut here = self.s.module.clone();
                here.extend(path.iter().cloned());
                if self.s.enums.contains_key(&here) || self.s.modules.contains_key(&here) {
                    return here;
                }
            }
        }
        out.extend(rest.iter().cloned());
        out
    }
}

pub(crate) fn function_value(function: &str, span: Span) -> Expression {
    crate::ir::function(function, span)
}

/// The names `statements` bind at their own level.
fn item_names(statements: &[Statement]) -> Vec<String> {
    statements
        .iter()
        .filter_map(|s| match s {
            Statement::Let { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}
