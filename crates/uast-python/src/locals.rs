use crate::lowering::deeper;
use crate::source_tree::SourceTree;
use std::collections::HashSet;
use uast_core::NodeId;

/// What a function, class or module body binds, found before it is lowered
/// so that every name it assigns is bound in its own scope from the start
/// (Python's rule) rather than in the block that first assigns it.
#[derive(Default)]
pub(crate) struct Locals {
    /// Every name the body assigns, in order of first assignment. Python
    /// makes them all the body's own, even where an enclosing scope has the
    /// same name, and the evaluator gives each block a scope of its own, so
    /// they are bound in the body's scope before it runs.
    pub assigned: Vec<String>,
    /// Names declared `global` or `nonlocal`: assigned where they live.
    pub outer: HashSet<String>,
    /// Whether the body yields, making it a generator.
    pub yields: bool,
}

impl Locals {
    pub fn of(tree: SourceTree<'_>, body: &[NodeId]) -> Self {
        let mut locals = Locals::default();
        let mut seen = HashSet::new();
        for &n in body {
            locals.walk(tree, n, 0, &mut seen);
        }
        let outer = locals.outer.clone();
        locals.assigned.retain(|n| !outer.contains(n));
        locals
    }

    /// Every name a `global` statement anywhere in `body`, at any depth of
    /// functions and classes, declares.
    pub fn globals(tree: SourceTree<'_>, body: &[NodeId]) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut pending: Vec<NodeId> = body.to_vec();
        while let Some(n) = pending.pop() {
            if tree.kind(n) == "global_statement" {
                for name in tree.children(n) {
                    let name = tree.text(name).to_string();
                    if !out.contains(&name) {
                        out.push(name);
                    }
                }
                continue;
            }
            pending.extend(tree.children(n));
        }
        out
    }

    fn bind(&mut self, name: &str, _depth: usize, seen: &mut HashSet<String>) {
        if seen.insert(name.to_string()) {
            self.assigned.push(name.to_string());
        }
    }

    fn walk(&mut self, t: SourceTree<'_>, n: NodeId, depth: usize, seen: &mut HashSet<String>) {
        deeper(|| self.walk_on_stack(t, n, depth, seen));
    }

    fn walk_on_stack(
        &mut self,
        t: SourceTree<'_>,
        n: NodeId,
        depth: usize,
        seen: &mut HashSet<String>,
    ) {
        match t.kind(n) {
            "function_definition" | "class_definition" => {
                if let Some(name) = t.field(n, "name") {
                    self.bind(t.text(name), depth, seen);
                }
                // Decorators, defaults and bases run here, but bind nothing.
                return;
            }
            "lambda" => return,
            // A comprehension's own names are its own, but what `:=` in it
            // binds is the enclosing scope's.
            "list_comprehension"
            | "dictionary_comprehension"
            | "set_comprehension"
            | "generator_expression" => {
                let mut pending = t.children(n);
                while let Some(m) = pending.pop() {
                    match t.kind(m) {
                        "lambda" | "function_definition" | "class_definition" => {}
                        "named_expression" => {
                            if let Some(name) = t.field(m, "name") {
                                self.bind(t.text(name), depth, seen);
                            }
                            pending.extend(t.children(m));
                        }
                        _ => pending.extend(t.children(m)),
                    }
                }
                return;
            }
            "assignment" | "augmented_assignment" => {
                if let Some(left) = t.field(n, "left") {
                    self.targets(t, left, depth, seen);
                }
            }
            // A loop's target is assigned inside the loop's own scope.
            "for_statement" => {
                if let Some(left) = t.field(n, "left") {
                    self.targets(t, left, depth + 1, seen);
                }
            }
            "as_pattern_target" => self.targets(t, n, depth, seen),
            // What a `match` statement's patterns capture.
            "case_clause" => {
                let mut pending: Vec<NodeId> = t
                    .children(n)
                    .into_iter()
                    .filter(|&c| t.kind(c) == "case_pattern")
                    .collect();
                while let Some(m) = pending.pop() {
                    match t.kind(m) {
                        "dotted_name" => {
                            let parts = t.children(m);
                            if parts.len() == 1 {
                                self.bind(t.text(parts[0]), depth, seen);
                            }
                        }
                        "class_pattern" => pending.extend(t.children(m).into_iter().skip(1)),
                        "keyword_pattern" => pending.extend(t.children(m).into_iter().skip(1)),
                        "as_pattern" => {
                            let parts = t.children(m);
                            if let Some(&alias) = parts.last() {
                                self.bind(t.text(alias), depth, seen);
                            }
                            pending.extend(parts.into_iter().take(1));
                        }
                        "splat_pattern" => {
                            for c in t.children(m) {
                                if t.kind(c) == "identifier" {
                                    self.bind(t.text(c), depth, seen);
                                }
                            }
                        }
                        "dict_pattern" => {
                            for c in t.children(m) {
                                if t.field_of(c) != Some("key") {
                                    pending.push(c);
                                }
                            }
                        }
                        _ => pending.extend(t.children(m)),
                    }
                }
            }
            "named_expression" => {
                if let Some(name) = t.field(n, "name") {
                    self.bind(t.text(name), depth, seen);
                }
            }
            // Deleting a name makes it this scope's, as assigning it does.
            "delete_statement" => {
                for target in t.children(n) {
                    self.targets(t, target, depth, seen);
                }
            }
            "import_statement" => {
                for name in t.fields(n, "name") {
                    match t.kind(name) {
                        "aliased_import" => {
                            if let Some(alias) = t.field(name, "alias") {
                                self.bind(t.text(alias), depth, seen);
                            }
                        }
                        _ => {
                            if let Some(first) = t.children(name).first() {
                                self.bind(t.text(*first), depth, seen);
                            }
                        }
                    }
                }
                return;
            }
            "import_from_statement" => {
                for name in t.fields(n, "name") {
                    match t.kind(name) {
                        "aliased_import" => {
                            if let Some(alias) = t.field(name, "alias") {
                                self.bind(t.text(alias), depth, seen);
                            }
                        }
                        _ => {
                            if let Some(last) = t.children(name).last() {
                                self.bind(t.text(*last), depth, seen);
                            }
                        }
                    }
                }
                return;
            }
            "global_statement" | "nonlocal_statement" => {
                for name in t.children(n) {
                    self.outer.insert(t.text(name).to_string());
                }
                return;
            }
            "yield" => self.yields = true,
            _ => {}
        }
        let depth = if t.kind(n) == "block" {
            depth + 1
        } else {
            depth
        };
        for c in t.children(n) {
            self.walk(t, c, depth, seen);
        }
    }

    /// The names an assignment target binds.
    fn targets(&mut self, t: SourceTree<'_>, n: NodeId, depth: usize, seen: &mut HashSet<String>) {
        match t.kind(n) {
            "identifier" => self.bind(t.text(n), depth, seen),
            "attribute" | "subscript" => {}
            _ => {
                for c in t.children(n) {
                    self.targets(t, c, depth, seen);
                }
            }
        }
    }
}
