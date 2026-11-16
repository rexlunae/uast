use super::*;

/// Lowers one tree with the crate's [`State`].
pub(crate) struct Lowering<'a> {
    pub t: SourceTree<'a>,
    pub s: State,
}

impl Lowering<'_> {
    /// Where `n` is written, as `file:line:column`, for messages the
    /// program shows when it runs.
    pub fn place(&self, n: NodeId) -> String {
        let e = self.t.error(n, "");
        let (line, column) = self.s.origin.unwrap_or((e.line, e.column));
        format!("{}:{line}:{column}", self.s.file)
    }

    pub fn fresh(&mut self, stem: &str) -> String {
        self.s.counter += 1;
        format!("${stem}{}", self.s.counter)
    }

    /// An error at `n`, as a place in its file.
    pub fn error(&self, n: NodeId, message: &str) -> Error {
        let mut error = self.t.error(n, message);
        if let Some((line, column)) = self.s.origin {
            error.message = format!("{} (in a macro at {line}:{column})", error.message);
            error.line = line;
            error.column = column;
        }
        if !self.s.file.is_empty() {
            error.message = format!("{}: {}", self.s.file, error.message);
        }
        error
    }

    pub fn unsupported<T>(&self, n: NodeId, what: &str) -> R<T> {
        Err(self.error(
            n,
            &format!("cannot translate {what} `{}`", short(self.t.text(n))),
        ))
    }

    /// Runs `f`, giving the statements it hoisted apart from those hoisted
    /// before.
    pub fn isolated<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<(Vec<Statement>, T)> {
        let before = std::mem::take(&mut self.s.pre);
        let result = f(self);
        let hoisted = std::mem::replace(&mut self.s.pre, before);
        Ok((hoisted, result?))
    }

    /// Lowers `text`, read again as Rust (a macro's arguments), with `f`
    /// given the tree's root.
    pub fn reread<T>(
        &mut self,
        at: NodeId,
        text: &str,
        f: impl FnOnce(&mut Lowering<'_>, NodeId) -> R<T>,
    ) -> R<T> {
        let tree = crate::parse(text).map_err(|e| self.error(at, &e.message))?;
        let state = std::mem::take(&mut self.s);
        let origin = state.origin;
        let place = self.t.error(at, "");
        let mut inner = Lowering {
            t: SourceTree {
                tree: &tree,
                source: text,
            },
            s: state,
        };
        inner.s.origin = origin.or(Some((place.line, place.column)));
        let root = tree.body().unwrap_or(tree.root());
        let result = f(&mut inner, root);
        inner.s.origin = origin;
        self.s = inner.s;
        result
    }
}

impl Lowering<'_> {
    /// The statements lowering `n` (a module or file root) gives, the
    /// module declarations among them bound from `files`.
    pub fn module_items(
        &mut self,
        n: NodeId,
        files: &HashMap<Vec<String>, SourceFile>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        self.s.scopes.push(HashMap::new());
        self.s.types.push(HashMap::new());
        let outer = std::mem::take(&mut self.s.statics);
        let result = self.items(n, Some(files), body);
        // The names a function's statics are kept under are the module's,
        // bound before anything of the module runs.
        let statics = std::mem::replace(&mut self.s.statics, outer);
        body.splice(0..0, statics);
        self.s.scopes.pop();
        self.s.types.pop();
        result
    }
}
