//! Modules, item paths, and visibility for the lowered crate.
use super::*;
use uast_semantic::{TypeId, Visibility};

/// The path of module names from the crate root for each `Program::modules`.
pub(crate) fn module_paths(
    program: &Program,
    kept: &HashMap<String, String>,
) -> Result<Vec<Vec<String>>> {
    let mut paths: Vec<Vec<String>> = vec![];
    for (index, module) in program.modules.iter().enumerate() {
        let name = spelled(&module.name, kept)?;
        let mut path = vec![name];
        if let Some(parent) = module.parent {
            if parent.0 as usize >= index {
                bail!("module {:?} has a parent after it", module.name);
            }
            let mut parent_path = paths
                .get(parent.0 as usize)
                .cloned()
                .context("a module's parent path")?;
            parent_path.extend(path);
            path = parent_path;
        }
        paths.push(path);
    }
    Ok(paths)
}

fn visibility_modifier(visibility: Visibility, in_module: bool) -> Option<S> {
    let children = match visibility {
        Visibility::Private => return None,
        Visibility::Public => vec![tok("pub")],
        Visibility::Package => vec![tok("pub"), tok("("), S::leaf("crate", "crate"), tok(")")],
        Visibility::Module => {
            if in_module {
                vec![tok("pub"), tok("("), S::leaf("super", "super"), tok(")")]
            } else {
                vec![tok("pub"), tok("("), S::leaf("crate", "crate"), tok(")")]
            }
        }
    };
    Some(S::node("visibility_modifier", children))
}

fn public_visibility() -> S {
    S::node("visibility_modifier", vec![tok("pub")])
}

impl Lowerer<'_> {
    pub(crate) fn function_module(&self, name: &str) -> Option<usize> {
        self.program
            .function_meta
            .get(name)
            .and_then(|meta| meta.module)
            .map(|id| id.0 as usize)
    }

    pub(crate) fn global_module(&self, name: &str) -> Option<usize> {
        self.program
            .global_meta
            .get(name)
            .and_then(|meta| meta.module)
            .map(|id| id.0 as usize)
    }

    pub(crate) fn module_qualified(&self, module: usize, rust_name: &str) -> S {
        let Some(path) = self.module_paths.get(module) else {
            return S::leaf("identifier", rust_name.to_string());
        };
        if path.is_empty() {
            return S::leaf("identifier", rust_name.to_string());
        }
        let mut node = S::leaf("crate", "crate");
        for segment in path.iter().map(String::as_str).chain([rust_name]) {
            node = S::node(
                "scoped_identifier",
                vec![
                    node.at("path"),
                    tok("::"),
                    S::leaf("identifier", segment).at("name"),
                ],
            );
        }
        node
    }

    pub(crate) fn global_reference(&self, name: &str, rust: &str) -> S {
        if let Some(alias) = self
            .externals
            .and_then(|externals| externals.globals.get(name))
        {
            let mut path: Vec<&str> = vec![alias.as_str()];
            if let Some(module) = self.global_module(name)
                && let Some(segments) = self.module_paths.get(module)
            {
                path.extend(segments.iter().map(String::as_str));
            }
            path.push(rust);
            return scoped(&path);
        }
        match self.global_module(name) {
            Some(module) => self.module_qualified(module, rust),
            None => S::leaf("identifier", rust.to_string()),
        }
    }

    pub(crate) fn function_reference(&self, name: &str, rust: &str) -> S {
        match self.function_module(name) {
            Some(module) => self.module_qualified(module, rust),
            None => S::leaf("identifier", rust.to_string()),
        }
    }

    pub(crate) fn global_visibility(&self, name: &str) -> Result<Option<S>> {
        let Some(meta) = self.program.global_meta.get(name) else {
            return Ok(None);
        };
        Ok(visibility_modifier(
            meta.visibility,
            self.global_module(name).is_some(),
        ))
    }

    pub(crate) fn type_module(&self, tid: TypeId) -> Option<usize> {
        self.program
            .type_meta
            .get(&tid)
            .and_then(|meta| meta.module)
            .map(|id| id.0 as usize)
    }

    /// `crate::m::Name` as a type, or `Name` when the type is at the crate root.
    pub(crate) fn type_reference(&self, tid: TypeId, rust_name: &str) -> S {
        if let Some(alias) = self
            .externals
            .and_then(|externals| externals.types.get(&tid))
        {
            let mut path: Vec<&str> = vec![alias.as_str()];
            if let Some(module) = self.type_module(tid)
                && let Some(segments) = self.module_paths.get(module)
            {
                path.extend(segments.iter().map(String::as_str));
            }
            path.push(rust_name);
            return scoped_type(&path);
        }
        let Some(module) = self.type_module(tid) else {
            return S::leaf("type_identifier", rust_name.to_string());
        };
        let Some(path) = self.module_paths.get(module) else {
            return S::leaf("type_identifier", rust_name.to_string());
        };
        if path.is_empty() {
            return S::leaf("type_identifier", rust_name.to_string());
        }
        let mut node = S::leaf("crate", "crate");
        for segment in path.iter().map(String::as_str) {
            node = S::node(
                "scoped_identifier",
                vec![
                    node.at("path"),
                    tok("::"),
                    S::leaf("identifier", segment).at("name"),
                ],
            );
        }
        S::node(
            "scoped_type_identifier",
            vec![
                node.at("path"),
                tok("::"),
                S::leaf("type_identifier", rust_name.to_string()).at("name"),
            ],
        )
    }

    /// `crate::m::Name` as an expression or pattern path, or `Name` at the root.
    pub(crate) fn type_expression_path(&self, tid: TypeId, rust_name: &str) -> S {
        if let Some(alias) = self
            .externals
            .and_then(|externals| externals.types.get(&tid))
        {
            let mut path: Vec<&str> = vec![alias.as_str()];
            if let Some(module) = self.type_module(tid)
                && let Some(segments) = self.module_paths.get(module)
            {
                path.extend(segments.iter().map(String::as_str));
            }
            path.push(rust_name);
            return scoped(&path);
        }
        match self.type_module(tid) {
            Some(module) => self.module_qualified(module, rust_name),
            None => S::leaf("identifier", rust_name.to_string()),
        }
    }

    /// `crate::m::Type::tail` as an expression or pattern path.
    pub(crate) fn type_member_path(&self, tid: TypeId, rust_name: &str, tail: &str) -> S {
        let base = self.type_expression_path(tid, rust_name);
        S::node(
            "scoped_identifier",
            vec![
                base.at("path"),
                tok("::"),
                S::leaf("identifier", tail.to_string()).at("name"),
            ],
        )
    }

    /// `crate::m::Type::tail` as a type path (an enum variant in a struct expression).
    pub(crate) fn type_member_type_path(&self, tid: TypeId, rust_name: &str, tail: &str) -> S {
        let base = self.type_expression_path(tid, rust_name);
        S::node(
            "scoped_type_identifier",
            vec![
                base.at("path"),
                tok("::"),
                S::leaf("type_identifier", tail.to_string()).at("name"),
            ],
        )
    }

    pub(crate) fn type_visibility(&self, tid: TypeId) -> Result<Option<S>> {
        let Some(meta) = self.program.type_meta.get(&tid) else {
            // Preserve the historical public items for types without metadata.
            return Ok(Some(public_visibility()));
        };
        Ok(visibility_modifier(
            meta.visibility,
            self.type_module(tid).is_some(),
        ))
    }

    pub(crate) fn function_visibility(&self, f: &Function, public: bool) -> Result<Option<S>> {
        if public {
            return Ok(Some(public_visibility()));
        }
        let Some(meta) = self.program.function_meta.get(&f.name) else {
            return Ok(None);
        };
        Ok(visibility_modifier(
            meta.visibility,
            self.function_module(&f.name).is_some(),
        ))
    }
}

impl Lowerer<'_> {
    /// Builds the nested `mod` items around the root items, moving items that
    /// belong to modules into their module blocks.
    pub(crate) fn module_tree_items(
        &self,
        root: Vec<S>,
        mut by_module: HashMap<Option<usize>, Vec<S>>,
    ) -> Result<Vec<S>> {
        if self.program.modules.is_empty() {
            let mut items = root;
            if let Some(extra) = by_module.remove(&None) {
                items.extend(extra);
            }
            return Ok(items);
        }
        let mut children: Vec<Vec<usize>> = vec![vec![]; self.program.modules.len()];
        let mut roots = vec![];
        for (index, module) in self.program.modules.iter().enumerate() {
            match module.parent {
                Some(parent) if (parent.0 as usize) < self.program.modules.len() => {
                    children[parent.0 as usize].push(index);
                }
                _ => roots.push(index),
            }
        }
        let mut items = root;
        if let Some(extra) = by_module.remove(&None) {
            items.extend(extra);
        }
        for index in roots {
            items.push(self.module_item(index, &children, &mut by_module)?);
        }
        Ok(items)
    }

    fn module_item(
        &self,
        index: usize,
        children: &[Vec<usize>],
        by_module: &mut HashMap<Option<usize>, Vec<S>>,
    ) -> Result<S> {
        let module = self.program.modules.get(index).context("module index")?;
        let name = self
            .module_paths
            .get(index)
            .and_then(|path| path.last())
            .cloned()
            .context("module name")?;
        let mut body = vec![S::node(
            "use_declaration",
            vec![
                tok("use"),
                S::node(
                    "use_wildcard",
                    vec![S::leaf("crate", "crate"), tok("::"), tok("*")],
                )
                .at("argument"),
                tok(";"),
            ],
        )];
        body.extend(by_module.remove(&Some(index)).unwrap_or_default());
        for &child in &children[index] {
            body.push(self.module_item(child, children, by_module)?);
        }
        let mut block = vec![tok("{")];
        block.extend(body);
        block.push(tok("}"));
        let mut item = vec![];
        if let Some(visibility) = visibility_modifier(module.visibility, module.parent.is_some()) {
            item.push(visibility);
        }
        item.push(tok("mod"));
        item.push(S::leaf("identifier", name).at("name"));
        item.push(S::node("declaration_list", block).at("body"));
        Ok(S::node("mod_item", item))
    }
}
