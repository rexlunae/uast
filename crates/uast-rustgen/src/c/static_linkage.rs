#[allow(unused_imports)]
use super::*;

/// One expansion state of a header: the file, the namespace it expands in,
/// and the record tags visible at that include site.
type VisitState = (usize, Vec<String>, Vec<(String, TypeId)>);

/// Resolves which `static` declarations one translation unit reaches through
/// its quoted includes, in the namespace each include expands in, respecting
/// include guards.
pub(crate) struct StaticLinkage<'a> {
    root: usize,
    includes: &'a IncludeEdges,
    unit: &'a Unit,
    /// Records defined without a tag, whose emitted names are not C++ tags
    /// and must not be rebound to a same-named tag.
    anonymous: HashSet<TypeId>,
    defined_guards: HashSet<String>,
    visited: HashSet<VisitState>,
    path: Vec<usize>,
    found: Vec<(String, Signature)>,
    /// Every visit attempted, so a regression can check the search stays
    /// linear without a timing threshold.
    visits: usize,
}

impl<'a> StaticLinkage<'a> {
    /// A search rooted at the translation unit of `root`.
    pub(crate) fn new(root: usize, includes: &'a IncludeEdges, unit: &'a Unit) -> Self {
        let defined_guards = unit
            .file_guards
            .get(&root)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        Self {
            root,
            includes,
            unit,
            anonymous: unit.anonymous_records.values().copied().collect(),
            defined_guards,
            visited: HashSet::new(),
            path: vec![root],
            found: Vec::new(),
            visits: 0,
        }
    }

    /// Every `static` function the unit expands through included headers,
    /// as its kept name and signature in the expansion's namespace.
    pub(crate) fn resolve(&mut self) -> Vec<(String, Signature)> {
        let root = self.root;
        let includes = self.includes;
        if let Some(edges) = includes.get(&root) {
            for (target, namespace, order) in edges {
                self.visit(*target, namespace, *order);
            }
        }
        std::mem::take(&mut self.found)
    }

    fn visit(&mut self, target: usize, namespace: &[String], order: usize) {
        self.visits += 1;
        let includes = self.includes;
        let unit = self.unit;
        if self.path.contains(&target) {
            return;
        }
        // A guarded header expands at most once in a translation unit; a
        // later include is skipped, so its declarations do not apply in
        // another namespace.
        if let Some(declared) = unit.file_guards.get(&target)
            && !declared.is_empty()
            && declared
                .iter()
                .all(|guard| self.defined_guards.contains(guard))
        {
            return;
        }
        // Reaching the same file in the same namespace again only repeats the
        // expansion when the declarations visible at the include are the
        // same: a later include after a namespace declares its own tag binds
        // the header's prototypes to that tag instead.
        if !self
            .visited
            .insert((target, namespace.to_vec(), self.visible_tags(order)))
        {
            return;
        }
        if let Some(declared) = unit.file_guards.get(&target) {
            self.defined_guards.extend(declared.iter().cloned());
        }
        if let Some(functions) = unit.static_functions.get(&target) {
            for function in functions {
                let signature = self.rebind_signature(function, namespace, order);
                self.found
                    .push((qualify(namespace, &function.name), signature));
            }
        }
        self.path.push(target);
        if let Some(edges) = includes.get(&target) {
            for (next, inner, inner_order) in edges {
                let mut child = namespace.to_vec();
                child.extend(inner.iter().cloned());
                self.visit(*next, &child, *inner_order);
            }
        }
        self.path.pop();
    }

    /// `signature` with each record tag resolved in the namespace the header
    /// is included in, followed by the namespace the type's name binds in —
    /// the declaration's own namespace for a tag, or the declaration
    /// namespace of a movable typedef — outward, against the tags visible at
    /// the include's declaration order: a header type binds differently
    /// inside the including namespace, but a type written with `::` or
    /// through a fixed typedef keeps the record it was bound to where it was
    /// written.
    fn rebind_signature(
        &self,
        function: &StaticFunction,
        include: &[String],
        include_order: usize,
    ) -> Signature {
        let direct = TypeBinding::Rebind {
            namespace: function.namespace.clone(),
        };
        Signature {
            parameters: function
                .signature
                .parameters
                .iter()
                .enumerate()
                .map(|(i, ty)| {
                    let binding = function.bindings.parameters.get(i).unwrap_or(&direct);
                    self.rebind_type(ty, include, binding, include_order)
                })
                .collect(),
            ret: self.rebind_type(
                &function.signature.ret,
                include,
                &function.bindings.ret,
                include_order,
            ),
        }
    }

    fn rebind_type(
        &self,
        ty: &CType,
        include: &[String],
        binding: &TypeBinding,
        include_order: usize,
    ) -> CType {
        match ty {
            CType::Pointer(inner) => CType::Pointer(Box::new(self.rebind_type(
                inner,
                include,
                binding,
                include_order,
            ))),
            CType::Record(id) => match binding {
                TypeBinding::Pinned => ty.clone(),
                TypeBinding::Rebind { namespace } => {
                    let mut scope = include.to_vec();
                    scope.extend(namespace.iter().cloned());
                    CType::Record(self.rebind_record(*id, &scope, namespace, include_order))
                }
            },
            other => other.clone(),
        }
    }

    fn rebind_record(
        &self,
        id: TypeId,
        scope: &[String],
        declared: &[String],
        include_order: usize,
    ) -> TypeId {
        let Some(TypeDefinition::Record { name, .. }) = self.unit.types.get(id.0 as usize) else {
            return id;
        };
        // An anonymous record named after its typedef is not a tag: its
        // spelling must not capture a same-named tag visible at the include.
        if self.anonymous.contains(&id) || name.starts_with("__") || name.starts_with("unnamed__") {
            return id;
        }
        let name_parts: Vec<&str> = name.split("__").collect();
        let declared_parts: Vec<&str> = declared.iter().map(String::as_str).collect();
        // A tag bound inside the declaration's namespace carries that
        // prefix; the written path omits it.
        let bound_inside = (1..=declared_parts.len().min(name_parts.len().saturating_sub(1)))
            .rev()
            .find(|&depth| name_parts[..depth] == declared_parts[..depth]);
        let relative: &[&str] = match bound_inside {
            Some(depth) => &name_parts[depth..],
            None => &name_parts[..],
        };
        for depth in (0..=scope.len()).rev() {
            let mut candidate: Vec<&str> = scope[..depth].iter().map(String::as_str).collect();
            candidate.extend(relative.iter().copied());
            let candidate = candidate.join("__");
            let Some(&found) = self.unit.tags.get(&candidate) else {
                continue;
            };
            // Only a tag declared before the include is visible there; a
            // later namespace-local declaration cannot capture an earlier
            // prototype's outer tag.
            if self
                .unit
                .tag_order
                .get(&candidate)
                .is_none_or(|&declared| declared <= include_order)
            {
                return found;
            }
        }
        id
    }

    /// The record tags visible at declaration `order`, by name and type, so
    /// two includes of the same file into the same namespace are one state
    /// only when they see the same declarations.
    fn visible_tags(&self, order: usize) -> Vec<(String, TypeId)> {
        let mut visible: Vec<(String, TypeId)> = self
            .unit
            .tags
            .iter()
            .filter(|(name, _)| {
                self.unit
                    .tag_order
                    .get(*name)
                    .is_none_or(|&declared| declared <= order)
            })
            .map(|(name, &id)| (name.clone(), id))
            .collect();
        visible.sort();
        visible
    }
}

/// `name` under the C++ namespace `path`, as a kept name.
fn qualify(path: &[String], name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{}__{name}", path.join("__"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPTH: usize = 25;

    type Edges = IncludeEdges;
    type Guards = HashMap<usize, Vec<String>>;

    fn header(level: usize, second: bool) -> usize {
        1 + level * 2 + usize::from(second)
    }

    /// A root including two headers, each including the same two headers at
    /// the next level, down `DEPTH` levels.
    fn diamond(guarded: bool) -> (Edges, Guards) {
        let mut includes = HashMap::new();
        let mut guards = HashMap::new();
        includes.insert(
            0,
            vec![
                (header(0, false), Vec::new(), 0),
                (header(0, true), Vec::new(), 0),
            ],
        );
        for level in 0..DEPTH {
            for second in [false, true] {
                let current = header(level, second);
                includes.insert(
                    current,
                    vec![
                        (header(level + 1, false), Vec::new(), 0),
                        (header(level + 1, true), Vec::new(), 0),
                    ],
                );
            }
        }
        includes.insert(header(DEPTH, false), Vec::new());
        includes.insert(header(DEPTH, true), Vec::new());
        if guarded {
            for level in 0..=DEPTH {
                for (second, prefix) in [(false, "A"), (true, "B")] {
                    guards.insert(header(level, second), vec![format!("{prefix}{level}_H")]);
                }
            }
        }
        (includes, guards)
    }

    #[test]
    fn chained_diamond_visits_each_file_namespace_once() {
        let headers = 2 * (DEPTH + 1);
        let edges = 2 + 4 * DEPTH;
        for guarded in [false, true] {
            let (includes, guards) = diamond(guarded);
            let unit = Unit {
                file_guards: guards,
                ..Unit::default()
            };
            let mut search = StaticLinkage::new(0, &includes, &unit);
            let found = search.resolve();
            assert!(found.is_empty(), "guarded={guarded}");
            assert_eq!(
                search.visited.len(),
                headers,
                "guarded={guarded}: distinct visited states"
            );
            assert_eq!(search.visits, edges, "guarded={guarded}: attempted visits");
        }
    }
}
