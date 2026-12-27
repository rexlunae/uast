#[allow(unused_imports)]
use super::*;

/// Resolves which `static` declarations one translation unit reaches through
/// its quoted includes, in the namespace each include expands in, respecting
/// include guards.
pub(crate) struct StaticLinkage<'a> {
    root: usize,
    includes: &'a HashMap<usize, Vec<(usize, Vec<String>)>>,
    guards: &'a HashMap<usize, Vec<String>>,
    static_functions: &'a HashMap<usize, Vec<StaticFunction>>,
    defined_guards: HashSet<String>,
    visited: HashSet<(usize, Vec<String>)>,
    path: Vec<usize>,
    found: Vec<(String, Signature)>,
    /// Every visit attempted, so a regression can check the search stays
    /// linear without a timing threshold.
    visits: usize,
}

impl<'a> StaticLinkage<'a> {
    /// A search rooted at the translation unit of `root`.
    pub(crate) fn new(
        root: usize,
        includes: &'a HashMap<usize, Vec<(usize, Vec<String>)>>,
        guards: &'a HashMap<usize, Vec<String>>,
        static_functions: &'a HashMap<usize, Vec<StaticFunction>>,
    ) -> Self {
        let defined_guards = guards.get(&root).into_iter().flatten().cloned().collect();
        Self {
            root,
            includes,
            guards,
            static_functions,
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
            for (target, namespace) in edges {
                self.visit(*target, namespace);
            }
        }
        std::mem::take(&mut self.found)
    }

    fn visit(&mut self, target: usize, namespace: &[String]) {
        self.visits += 1;
        let includes = self.includes;
        let guards = self.guards;
        let static_functions = self.static_functions;
        if self.path.contains(&target) {
            return;
        }
        // A guarded header expands at most once in a translation unit; a
        // later include is skipped, so its declarations do not apply in
        // another namespace.
        if let Some(declared) = guards.get(&target)
            && !declared.is_empty()
            && declared
                .iter()
                .all(|guard| self.defined_guards.contains(guard))
        {
            return;
        }
        // Reaching the same file in the same namespace again cannot find a
        // declaration the first expansion missed: guards only accumulate, so
        // the first visit expands at least everything a later one would.
        if !self.visited.insert((target, namespace.to_vec())) {
            return;
        }
        if let Some(declared) = guards.get(&target) {
            self.defined_guards.extend(declared.iter().cloned());
        }
        if let Some(functions) = static_functions.get(&target) {
            for function in functions {
                self.found.push((
                    qualify(namespace, &function.name),
                    function.signature.clone(),
                ));
            }
        }
        self.path.push(target);
        if let Some(edges) = includes.get(&target) {
            for (next, inner) in edges {
                let mut child = namespace.to_vec();
                child.extend(inner.iter().cloned());
                self.visit(*next, &child);
            }
        }
        self.path.pop();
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

    type Edges = HashMap<usize, Vec<(usize, Vec<String>)>>;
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
                (header(0, false), Vec::new()),
                (header(0, true), Vec::new()),
            ],
        );
        for level in 0..DEPTH {
            for second in [false, true] {
                let current = header(level, second);
                includes.insert(
                    current,
                    vec![
                        (header(level + 1, false), Vec::new()),
                        (header(level + 1, true), Vec::new()),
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
            let static_functions = HashMap::new();
            let mut search = StaticLinkage::new(0, &includes, &guards, &static_functions);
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
