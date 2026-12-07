use super::*;
use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::ir::*;
use uast_semantic::{Argument, Expression};

/// Lowers one tree with the crate's [`State`].
pub(crate) struct Lowering<'a> {
    pub t: SourceTree<'a>,
    pub s: State,
}

impl Lowering<'_> {
    /// Where `n` is written, as `file:line:column`, for messages the
    /// program shows when it runs.
    pub fn place(&self, n: NodeId) -> String {
        let (line, column) = self.line_and_column(n);
        format!("{}:{line}:{column}", self.s.file)
    }

    /// The line and column `n` is written at.
    pub fn line_and_column(&self, n: NodeId) -> (usize, usize) {
        let e = self.t.error(n, "");
        self.s.origin.unwrap_or((e.line, e.column))
    }

    /// A `std::panic::Location` of where `n` is written.
    pub fn location_at(&self, n: NodeId) -> Expression {
        let span = self.t.span(n);
        let (line, column) = self.line_and_column(n);
        let at = ["std", "panic", "Location", "__at"].map(String::from);
        invoke(
            self.path(&at, span),
            vec![
                Argument::Positional(string(&self.s.file, span)),
                Argument::Positional(int(line as i128, span)),
                Argument::Positional(int(column as i128, span)),
            ],
            span,
        )
    }

    /// The place `Location::caller()` gives where `n` is written: the
    /// caller's in a `#[track_caller]` function, else `n`'s own.
    pub fn caller_location(&self, n: NodeId) -> Expression {
        if self.s.tracking {
            name(IntrinsicKeyword::Caller.as_str(), self.t.span(n))
        } else {
            self.location_at(n)
        }
    }

    /// `segments` with the `use`s its first segment stands for followed:
    /// `loc` for `use log::__private_api::loc` is the path it brings in.
    /// Each `use` is followed once: one met again names itself through
    /// others (`use b::q as a; use a::q as b;`), which rustc refuses, and
    /// is the error.
    pub fn through_uses(&self, segments: &[String]) -> Result<Vec<String>, String> {
        let mut path = segments.to_vec();
        let mut followed = std::collections::HashSet::new();
        while let Some(first) = path.first().cloned()
            && let Some(super::Binding::Alias(alias)) = self.binding(&first)
            && alias.first() != Some(&first)
        {
            if !followed.insert(first.clone()) {
                return Err(format!("the `use` of `{first}` names itself"));
            }
            let mut whole = alias.clone();
            whole.extend(path[1..].iter().cloned());
            path = whole;
        }
        Ok(path)
    }

    /// `path` with the modules' `pub use`s it goes through followed:
    /// `facade::Location` for `mod facade { pub use std::panic::Location; }`
    /// is `std::panic::Location`. A name the path starts with is what the
    /// scope makes it (a `use` there is followed by [`Self::through_uses`]),
    /// so a re-export is followed only where the path goes through the
    /// module that makes it. Each re-export is followed once: one met
    /// again names itself (`mod a { pub use crate::a::X::Y as X; }`), which
    /// rustc refuses, and is the error.
    pub fn through_reexports(&self, path: Vec<String>) -> Result<Vec<String>, String> {
        let mut path = path;
        // Whether the path is from the crate root, as a re-export's target is.
        let mut rooted = false;
        let mut followed = std::collections::HashSet::new();
        'follow: loop {
            let plain = !matches!(
                path.first().map(String::as_str),
                Some("crate" | "self" | "super")
            );
            let mut forms = vec![];
            if rooted {
                forms.push((path.clone(), 1));
            } else {
                let absolute = self.absolute(&path);
                // The shortest prefix that goes through a module: past the
                // first written segment when that is a name of the scope's.
                let least = if plain {
                    (absolute.len() + 2).saturating_sub(path.len())
                } else {
                    1
                };
                forms.push((absolute, least));
                if plain {
                    forms.push((path.clone(), 2));
                }
            }
            for (from, least) in forms {
                for k in (least.max(1)..=from.len()).rev() {
                    let at = &from[..k];
                    if let Some(target) = self.s.public_uses.get(at)
                        && target.as_slice() != at
                    {
                        if !followed.insert(at.to_vec()) {
                            return Err(format!(
                                "the `pub use` of `{}` names itself",
                                at.join("::")
                            ));
                        }
                        let mut whole = target.clone();
                        whole.extend(from[k..].iter().cloned());
                        path = whole;
                        rooted = true;
                        continue 'follow;
                    }
                }
            }
            return Ok(path);
        }
    }

    /// Whether `segments` name `std::panic::Location::caller`: through the
    /// `use`s in scope, the modules' `pub use`s, and, for a name nothing
    /// in scope binds, a glob of the standard library's.
    pub fn names_location_caller(&self, segments: &[String]) -> Result<bool, String> {
        let is_caller = |path: &[String]| {
            matches!(
                path.iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .as_slice(),
                ["std" | "core", "panic", "Location", "caller"]
            )
        };
        let path = self.through_reexports(self.through_uses(segments)?)?;
        if is_caller(&path) {
            return Ok(true);
        }
        let Some(first) = segments.first() else {
            return Ok(false);
        };
        if self.binding(first).is_some() {
            return Ok(false);
        }
        Ok(self
            .s
            .scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.iter())
            .any(|(key, binding)| {
                let (true, super::Binding::Alias(glob)) = (key.starts_with('*'), binding) else {
                    return false;
                };
                let mut whole = glob.clone();
                whole.extend(segments.iter().cloned());
                is_caller(&whole)
            }))
    }

    /// Whether the function a call names by `segments` is marked
    /// `#[track_caller]`: the path read from the module being lowered, as
    /// a path in Rust is.
    pub fn calls_tracked(&self, segments: &[String]) -> Result<bool, String> {
        if self.s.track_caller.is_empty() {
            return Ok(false);
        }
        let segments = self.through_uses(segments)?;
        let segments = segments.as_slice();
        let Some(first) = segments.first() else {
            return Ok(false);
        };
        match first.as_str() {
            "crate" => {
                let mut at: Vec<String> = self.s.krate.iter().cloned().collect();
                at.extend(segments[1..].iter().cloned());
                return Ok(self.s.track_caller.contains(&at));
            }
            "self" | "super" => {
                let mut at = self.s.module.clone();
                let mut rest = segments;
                while let Some((head, tail)) = rest.split_first() {
                    match head.as_str() {
                        "self" => {}
                        "super" => {
                            at.pop();
                        }
                        _ => break,
                    }
                    rest = tail;
                }
                at.extend(rest.iter().cloned());
                return Ok(self.s.track_caller.contains(&at));
            }
            _ => {}
        }
        if self.s.dependencies.iter().any(|(name, _)| name == first) {
            return Ok(self.s.track_caller.contains(segments));
        }
        let mut module = self.s.module.clone();
        loop {
            let mut at = module.clone();
            at.extend(segments.iter().cloned());
            if self.s.track_caller.contains(&at) {
                return Ok(true);
            }
            if module.pop().is_none() {
                return Ok(false);
            }
        }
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
        // The crates the crate depends on are bound before its own items.
        let result = if self.s.module.is_empty() && self.s.krate.is_none() {
            self.dependency_modules(files, body)
        } else {
            Ok(())
        };
        let result = result.and_then(|()| self.items(n, Some(files), body));
        // The names a function's statics are kept under are the module's,
        // bound before anything of the module runs.
        let statics = std::mem::replace(&mut self.s.statics, outer);
        body.splice(0..0, statics);
        self.s.scopes.pop();
        self.s.types.pop();
        result
    }
}
