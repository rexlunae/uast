//! C++ namespaces. A name declared in a namespace is kept under its
//! qualified name, the namespace path and the name joined by `__` (a
//! separator C++ reserves, so no name in the source can contain it), and a
//! name as written is looked up from the innermost enclosing namespace
//! outward, as C++ does.
#[allow(unused_imports)]
use super::*;

/// What a namespace definition opened, for [`Lowering::leave`].
pub(crate) struct Opened {
    pushed: usize,
    internal: bool,
}

impl Lowering<'_, '_> {
    /// The name a declaration of `name` in the current namespace is kept
    /// under.
    pub(crate) fn qualified(&self, name: &str) -> String {
        join(&self.namespace, &[name])
    }

    /// Opens namespace definition `n`, giving the items of its body.
    pub(crate) fn enter(&mut self, n: NodeId) -> Result<(Vec<NodeId>, Opened)> {
        let opened = Opened {
            pushed: 0,
            internal: self.internal,
        };
        let mut pushed = 0;
        match self.field(n, "name") {
            // Everything in an unnamed namespace is private to its file: it
            // is kept under a namespace of that file's own, whose name has
            // the `__` no source name can.
            None => {
                self.internal = true;
                let unnamed = self.unnamed();
                self.namespace.push(unnamed);
                pushed += 1;
                self.unit.namespaces.insert(self.namespace.join("__"));
            }
            Some(name) => {
                if self.tokens(n).first().map(|&t| self.kind(t)) == Some("inline") {
                    return self.unsupported(n, "an inline namespace");
                }
                for part in self.text(name).split("::") {
                    let part = part.trim();
                    if part.is_empty() || part.contains("__") {
                        return self.unsupported(name, "this namespace name");
                    }
                    self.namespace.push(part.to_string());
                    pushed += 1;
                    self.unit.namespaces.insert(self.namespace.join("__"));
                }
            }
        }
        let body = self.required(n, "body")?;
        Ok((self.children(body), Opened { pushed, ..opened }))
    }

    /// Closes what [`Self::enter`] opened.
    pub(crate) fn leave(&mut self, opened: Opened) {
        self.namespace
            .truncate(self.namespace.len() - opened.pushed);
        self.internal = opened.internal;
    }

    /// The name `n` (an identifier or a qualified identifier) refers to,
    /// among those `known` accepts, searching from the innermost namespace
    /// outward.
    pub(crate) fn resolve(
        &self,
        n: NodeId,
        known: impl Fn(&Unit, &str) -> bool,
    ) -> Result<Option<String>> {
        Ok(self.resolve_path(n, known)?.map(|path| path.join("__")))
    }

    /// As [`Self::resolve`], giving the namespaces and the name as parts.
    pub(crate) fn resolve_path(
        &self,
        n: NodeId,
        known: impl Fn(&Unit, &str) -> bool,
    ) -> Result<Option<Vec<String>>> {
        let (absolute, parts) = self.written(n)?;
        let outermost = if absolute { 0 } else { self.namespace.len() };
        // The members of this file's unnamed namespace in a namespace are
        // found in that namespace too, so each written part may also be
        // looked for inside the unnamed namespace of the part before it.
        let unnamed = self.unnamed();
        let (last, namespaces) = parts.split_last().context("empty name")?;
        Ok((0..=outermost).rev().find_map(|depth| {
            let mut path: Vec<String> = self.namespace[..depth].to_vec();
            for part in namespaces {
                path = [vec![part.clone()], vec![unnamed.clone(), part.clone()]]
                    .into_iter()
                    .map(|tail| [path.clone(), tail].concat())
                    .find(|candidate| self.unit.namespaces.contains(&candidate.join("__")))?;
            }
            [vec![last.clone()], vec![unnamed.clone(), last.clone()]]
                .into_iter()
                .map(|tail| [path.clone(), tail].concat())
                .find(|candidate| known(self.unit, &candidate.join("__")))
        }))
    }

    /// The name this file's unnamed namespaces are kept under.
    fn unnamed(&self) -> String {
        format!("unnamed__{}", self.file_index)
    }

    /// Whether this file is C++, where every namespace-scope declaration
    /// without `extern` defines its variable.
    pub(crate) fn is_cpp(&self) -> bool {
        use uast_core::LanguageBearing;
        self.file
            .tree
            .source_language()
            .ok()
            .flatten()
            .is_some_and(|language| {
                matches!(language, uast_core::SourceLanguage::Grammar(grammar)
                    if grammar.name.to_string() == "c++")
            })
    }

    /// The kept name of the function a function declarator defines. A
    /// qualified name (`int a::f() {}`) must name a function declared
    /// before.
    pub(crate) fn function_name(&self, function: NodeId) -> Result<String> {
        let name_node = self.required(function, "declarator")?;
        match self.kind(name_node) {
            "identifier" => Ok(self.qualified(self.text(name_node))),
            "qualified_identifier" => self
                .resolve(name_node, |unit, name| unit.signatures.contains_key(name))?
                .ok_or_else(|| {
                    self.error_at(
                        name_node,
                        &format!(
                            "defines `{}`, which no earlier declaration in the input names",
                            self.text(name_node)
                        ),
                    )
                }),
            _ => self.unsupported(name_node, "this function name"),
        }
    }

    /// The namespace a function definition's body is in: its own, or for a
    /// qualified name (`int a::f() {}`), the one that name is declared in.
    pub(crate) fn definition_namespace(&self, n: NodeId) -> Result<Option<Vec<String>>> {
        let mut declarator = self.field(n, "declarator");
        while let Some(d) = declarator {
            if self.kind(d) == "function_declarator" {
                break;
            }
            declarator = self.field(d, "declarator");
        }
        let Some(name_node) = declarator.and_then(|d| self.field(d, "declarator")) else {
            return Ok(None);
        };
        if !self.is_qualified(name_node) {
            return Ok(None);
        }
        Ok(self
            .resolve_path(name_node, |unit, name| unit.signatures.contains_key(name))?
            .map(|mut path| {
                path.pop();
                path
            }))
    }

    /// Whether `n` is a qualified name (`a::b`, `::b`).
    pub(crate) fn is_qualified(&self, n: NodeId) -> bool {
        self.kind(n) == "qualified_identifier"
    }

    /// Whether the written name `n` starts with `::`, so C++ lookup begins at
    /// global scope.
    pub(crate) fn is_absolute(&self, n: NodeId) -> Result<bool> {
        Ok(self.written(n)?.0)
    }

    /// The parts of a name as written, and whether it starts with `::`.
    fn written(&self, n: NodeId) -> Result<(bool, Vec<String>)> {
        let text: String = self.text(n).split_whitespace().collect();
        if !matches!(
            self.kind(n),
            "identifier" | "type_identifier" | "qualified_identifier" | "namespace_identifier"
        ) || text.contains('<')
        {
            return self.unsupported(n, "this name");
        }
        let (absolute, rest) = match text.strip_prefix("::") {
            Some(rest) => (true, rest),
            None => (false, text.as_str()),
        };
        let parts: Vec<String> = rest.split("::").map(str::to_string).collect();
        if parts.iter().any(|p| p.is_empty())
            || (parts.len() > 1 && parts.iter().any(|p| p.contains("__")))
        {
            return self.unsupported(n, "this name");
        }
        Ok((absolute, parts))
    }
}

/// `namespace` and `parts` as one kept name.
fn join(namespace: &[String], parts: &[&str]) -> String {
    namespace
        .iter()
        .map(String::as_str)
        .chain(parts.iter().copied())
        .collect::<Vec<_>>()
        .join("__")
}
