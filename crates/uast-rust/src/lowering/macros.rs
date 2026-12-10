//! The standard library's macros. Their arguments are tokens to the
//! grammar, so each argument is read again as an expression.

use super::{Lowering, R};
use crate::intrinsic::Intrinsic;
use crate::ir::*;
use uast_core::{NodeId, Span};
use uast_semantic::{Argument, Expression, Statement};

/// One argument of a macro, as written.
struct MacroArgument {
    text: String,
    /// The name before `=`, for a named format argument.
    named: Option<String>,
}

impl Lowering<'_> {
    pub fn macro_value(&mut self, n: NodeId, hint: Option<&str>) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let macro_node = t.required(n, "macro")?;
        let segments = self.segments(macro_node)?;
        let name_ = segments.last().cloned().unwrap_or_default();
        let tokens = t
            .children(n)
            .into_iter()
            .find(|c| t.kind(*c) == "token_tree")
            .ok_or_else(|| self.error(n, "a macro without arguments"))?;
        let inner = {
            let text = t.text(tokens);
            text[1..text.len() - 1].to_string()
        };
        let arguments = self.macro_arguments(tokens);
        Ok(match name_.as_str() {
            "println" | "print" | "eprintln" | "eprint" => {
                let newline = name_.ends_with("ln");
                let stream = if name_.starts_with('e') {
                    "stderr"
                } else {
                    "stdout"
                };
                let text = if arguments.is_empty() {
                    string("", span)
                } else {
                    self.format(n, &arguments)?
                };
                call(
                    Intrinsic::Print,
                    vec![string(stream, span), text, bool_(newline, span)],
                    span,
                )
            }
            "format" | "format_args" => self.format(n, &arguments)?,
            "write" | "writeln" => {
                let Some((destination, rest)) = arguments.split_first() else {
                    return self.unsupported(n, "the write");
                };
                let destination = self.reread_expr(n, &destination.text, None)?;
                let mut text = if rest.is_empty() {
                    string("", span)
                } else {
                    self.format(n, rest)?
                };
                if name_ == "writeln" {
                    text = call(Intrinsic::Add, vec![text, string("\n", span)], span);
                }
                invoke(
                    field(destination, "write_str", span),
                    vec![Argument::Positional(call(
                        Intrinsic::AsStr,
                        vec![text],
                        span,
                    ))],
                    span,
                )
            }
            "panic" | "unreachable" | "todo" | "unimplemented" => {
                let prefix = match name_.as_str() {
                    "unreachable" => "internal error: entered unreachable code",
                    "todo" => "not yet implemented",
                    "unimplemented" => "not implemented",
                    _ => "",
                };
                let message = if arguments.is_empty() {
                    string(
                        if prefix.is_empty() {
                            "explicit panic"
                        } else {
                            prefix
                        },
                        span,
                    )
                } else {
                    let formatted = self.format(n, &arguments)?;
                    if prefix.is_empty() {
                        formatted
                    } else {
                        call(
                            Intrinsic::Add,
                            vec![string(&format!("{prefix}: "), span), formatted],
                            span,
                        )
                    }
                };
                call(
                    Intrinsic::Panic,
                    vec![message, string(&self.place(n), span)],
                    span,
                )
            }
            "assert" | "debug_assert" => {
                let Some((condition, rest)) = arguments.split_first() else {
                    return self.unsupported(n, "the assertion");
                };
                let test = self.reread_expr(n, &condition.text, None)?;
                let message = if rest.is_empty() {
                    string(
                        &format!("assertion failed: {}", condition.text.trim()),
                        span,
                    )
                } else {
                    self.format(n, rest)?
                };
                self.s.pre.push(if_(
                    not(test, span),
                    vec![Statement::Evaluate {
                        value: call(
                            Intrinsic::Panic,
                            vec![message, string(&self.place(n), span)],
                            span,
                        ),
                    }],
                    vec![],
                ));
                none(span)
            }
            "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => {
                if arguments.len() < 2 {
                    return self.unsupported(n, "the assertion");
                }
                let left = self.reread_expr(n, &arguments[0].text, None)?;
                let right = self.reread_expr(n, &arguments[1].text, None)?;
                let message = if arguments.len() > 2 {
                    self.format(n, &arguments[2..])?
                } else {
                    none(span)
                };
                call(
                    Intrinsic::AssertEqual,
                    vec![left, right, bool_(name_.ends_with("eq"), span), message],
                    span,
                )
            }
            "vec" => {
                let text = format!("[{inner}]");
                self.reread_expr(n, &text, hint)?
            }
            "matches" => {
                let Some((value, pattern)) = arguments.split_first() else {
                    return self.unsupported(n, "the matches!");
                };
                let pattern = pattern
                    .iter()
                    .map(|a| a.text.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let text = format!("match {} {{ {} => true, _ => false }}", value.text, pattern);
                self.reread_expr(n, &text, None)?
            }
            "cfg" => self.cfg_value(inner.trim(), span),
            "env" => {
                let Some(first) = arguments.first() else {
                    return self.unsupported(n, "the env!");
                };
                let key = self.reread_expr(n, &first.text, None)?;
                call(Intrinsic::CompileEnv, vec![key, bool_(true, span)], span)
            }
            "option_env" => {
                let Some(first) = arguments.first() else {
                    return self.unsupported(n, "the option_env!");
                };
                let key = self.reread_expr(n, &first.text, None)?;
                call(Intrinsic::CompileEnv, vec![key, bool_(false, span)], span)
            }
            "concat" => {
                let parts = arguments
                    .iter()
                    .map(|a| self.reread_expr(n, &a.text, None))
                    .collect::<R<Vec<_>>>()?;
                call(Intrinsic::Concat, parts, span)
            }
            "stringify" => string(inner.trim(), span),
            "include_str" | "include_bytes" => {
                let Some(first) = arguments.first() else {
                    return self.unsupported(n, "the include");
                };
                let path = self.reread_expr(n, &first.text, None)?;
                call(
                    Intrinsic::Include,
                    vec![
                        path,
                        string(&self.s.file, span),
                        bool_(name_ == "include_bytes", span),
                    ],
                    span,
                )
            }
            "line" => {
                let place = self.t.error(n, "");
                int(place.line as i128, span)
            }
            "column" => {
                let place = self.t.error(n, "");
                int(place.column as i128, span)
            }
            "file" => string(&self.s.file, span),
            "module_path" => string(&self.s.module.join("::"), span),
            "dbg" => match arguments.first() {
                Some(first) => {
                    let value = self.reread_expr(n, &first.text, hint)?;
                    call(
                        Intrinsic::Dbg,
                        vec![value, string(first.text.trim(), span)],
                        span,
                    )
                }
                None => none(span),
            },
            "try" => {
                let text = format!("({inner})?");
                self.reread_expr(n, &text, hint)?
            }
            _ => match self.find_macro(&segments, 0) {
                Some(rules) => {
                    let expansion = rules
                        .expand(&inner)
                        .map_err(|e| self.error(n, &format!("{name_}!: {e}")))?;
                    self.reread_expr(n, &format!("{{ {expansion} }}"), hint)?
                }
                None => return self.unsupported(n, "the macro"),
            },
        })
    }

    /// A format string and its arguments, as a call to `$format`, the
    /// names it captures from where it is written passed by name.
    fn format(&mut self, n: NodeId, arguments: &[MacroArgument]) -> R<Expression> {
        let span = self.t.span(n);
        let Some((template, rest)) = arguments.split_first() else {
            return self.unsupported(n, "the format");
        };
        let template_value = self.reread_expr(n, &template.text, None)?;
        let uast_semantic::ExpressionKind::Literal(uast_semantic::Literal::String(text)) =
            &template_value.kind
        else {
            return self.unsupported(n, "the format string");
        };
        let text = text.clone();
        let mut lowered = vec![Argument::Positional(string(&text, span))];
        let mut named = vec![];
        for argument in rest {
            let value = self.reread_expr(n, &argument.text, None)?;
            match &argument.named {
                Some(name_) => {
                    named.push(name_.clone());
                    lowered.push(Argument::Keyword(name_.clone(), value));
                }
                None => lowered.push(Argument::Positional(value)),
            }
        }
        for captured in captured_names(&text) {
            if !named.contains(&captured) {
                named.push(captured.clone());
                lowered.push(Argument::Keyword(
                    captured.clone(),
                    self.path(&[captured], span),
                ));
            }
        }
        Ok(invoke(intrinsic(Intrinsic::Format, span), lowered, span))
    }

    /// The arguments of a macro: its tokens split at the commas outside
    /// any brackets.
    fn macro_arguments(&self, tokens: NodeId) -> Vec<MacroArgument> {
        let t = self.t;
        let text = t.text(tokens);
        let start = t.span(tokens).start as usize;
        let mut cuts = vec![1usize];
        for c in t.all_children(tokens) {
            if t.kind(c) == "," {
                let at = t.span(c).start as usize - start;
                cuts.push(at);
            }
        }
        cuts.push(text.len() - 1);
        let mut out = vec![];
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let from = if a == 1 { 1 } else { a + 1 };
            if from > b {
                continue;
            }
            let piece = text[from..b].trim();
            if piece.is_empty() {
                continue;
            }
            let named = named_argument(piece);
            let text = match &named {
                Some(_) => piece[piece.find('=').unwrap_or(0) + 1..].trim().to_string(),
                None => piece.to_string(),
            };
            let _ = &named.as_ref().map(|n: &String| n.len());
            out.push(MacroArgument { text, named });
        }
        out
    }

    /// `text`, read again as an expression and lowered.
    pub fn reread_expr(&mut self, at: NodeId, text: &str, hint: Option<&str>) -> R<Expression> {
        let wrapped = format!("fn __macro() {{ __argument({text}); }}");
        let hint = hint.map(str::to_string);
        self.reread(at, &wrapped, |l, root| {
            let t = l.t;
            let function = t.children(root)[0];
            let body = t.required(function, "body")?;
            let statement = t.children(body)[0];
            let call_node = t.children(statement)[0];
            let arguments = t.required(call_node, "arguments")?;
            let argument = t.children(arguments)[0];
            l.expr_hinted(argument, hint.as_deref())
        })
    }
}

/// The name of a named format argument, `name = value`.
fn named_argument(piece: &str) -> Option<String> {
    let end = piece.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    if end == 0 {
        return None;
    }
    let rest = piece[end..].trim_start();
    (rest.starts_with('=') && !rest.starts_with("==")).then(|| piece[..end].to_string())
}

/// The names a format string takes from where it is written: `{name}`,
/// and the `name$` of a width or precision.
pub(crate) fn captured_names(template: &str) -> Vec<String> {
    let mut out = vec![];
    let mut chars = template.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '{' if chars.peek().map(|(_, c)| *c) == Some('{') => {
                chars.next();
            }
            '{' => {
                let end = template[at..]
                    .find('}')
                    .map(|e| at + e)
                    .unwrap_or(template.len());
                let inside = &template[at + 1..end];
                let (argument, spec) = match inside.find(':') {
                    Some(colon) => (&inside[..colon], &inside[colon + 1..]),
                    None => (inside, ""),
                };
                let argument = argument.trim();
                if is_identifier(argument) {
                    out.push(argument.to_string());
                }
                for piece in spec.split('$').take(spec.matches('$').count()) {
                    let name: String = piece
                        .chars()
                        .rev()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    if is_identifier(&name) {
                        out.push(name);
                    }
                }
                while chars.peek().is_some_and(|(i, _)| *i <= end) {
                    chars.next();
                }
            }
            _ => {}
        }
    }
    out
}

fn is_identifier(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[allow(dead_code)]
fn unused(_: Span) {}

impl Lowering<'_> {
    /// Takes in `macro_rules! name { ... }`.
    pub fn define_macro(&mut self, n: NodeId) -> R<()> {
        let t = self.t;
        let name = t
            .field(n, "name")
            .map(|c| t.text(c).to_string())
            .ok_or_else(|| self.error(n, "a macro definition without a name"))?;
        let text = t.text(n);
        let body = text
            .find(['{', '(', '['])
            .map(|at| &text[at..])
            .ok_or_else(|| self.error(n, "a macro definition without rules"))?;
        let rules = super::macro_rules::MacroRules::parse(body.trim_end_matches(';'))
            .map_err(|e| self.error(n, &format!("macro {name}: {e}")))?;
        let rules = rules.made_in(self.s.krate.as_deref());
        self.s
            .macros
            .insert((self.s.krate.clone(), name), std::rc::Rc::new(rules));
        Ok(())
    }

    /// The `macro_rules!` macro a path names (`m`, `crate::m`, `log::m`,
    /// or `m` brought in by `use log::m`): the crate's own, or a
    /// dependency's when the path goes through it. Unqualified and not
    /// the crate's, the crate's root's, then the first dependency's
    /// (`#[macro_use]`). `depth` counts the `use`s followed.
    pub fn find_macro(
        &self,
        segments: &[String],
        depth: usize,
    ) -> Option<std::rc::Rc<super::macro_rules::MacroRules>> {
        let name = segments.last()?;
        let krate = match segments.first().map(String::as_str) {
            _ if segments.len() == 1 => {
                if depth < 16
                    && let Some(super::Binding::Alias(path)) = self.binding(name)
                    && path.as_slice() != segments
                    && let Some(found) = self.find_macro(path, depth + 1)
                {
                    return Some(found);
                }
                None
            }
            Some("crate" | "self" | "super") => Some(self.s.krate.clone()),
            Some(first) if self.s.dependencies.iter().any(|(d, _)| d == first) => {
                Some(Some(first.to_string()))
            }
            _ => None,
        };
        let get = |krate: Option<String>| self.s.macros.get(&(krate, name.clone())).cloned();
        match krate {
            Some(krate) => get(krate),
            None => get(self.s.krate.clone()).or_else(|| get(None)).or_else(|| {
                self.s
                    .dependencies
                    .iter()
                    .find_map(|(d, _)| get(Some(d.clone())))
            }),
        }
    }

    /// Whether `n` invokes Chromium's `chromium::import!`.
    pub fn is_chromium_import(&self, n: NodeId) -> bool {
        let t = self.t;
        t.required(n, "macro")
            .ok()
            .and_then(|m| self.segments(m).ok())
            .is_some_and(|s| s == ["chromium", "import"])
    }

    /// Binds what `chromium::import! { "//dir:target" as name; ... }`
    /// brings in, when `n` is one; whether it was. Chromium's prelude
    /// macro names a crate by the build target that makes it, and binds
    /// it as `name` (or as the target's name); the crate is the
    /// dependency the build names by that target's label.
    pub fn chromium_import(&mut self, n: NodeId) -> R<bool> {
        if !self.is_chromium_import(n) {
            return Ok(false);
        }
        let t = self.t;
        let tokens = t
            .children(n)
            .into_iter()
            .find(|c| t.kind(*c) == "token_tree")
            .ok_or_else(|| self.error(n, "chromium::import! without its targets"))?;
        let text = t.text(tokens);
        let trees = super::macro_rules::tokenize(&text[1..text.len() - 1])
            .map_err(|e| self.error(n, &format!("chromium::import!: {e}")))?;
        use super::macro_rules::Tree;
        for entry in trees.split(|tree| matches!(tree, Tree::Punct(';', _))) {
            // Attributes and visibility before the target are the `use`'s.
            let Some(at) = entry
                .iter()
                .position(|tree| matches!(tree, Tree::Literal(l) if l.starts_with('"')))
            else {
                if entry.is_empty() {
                    continue;
                }
                return Err(self.error(n, "chromium::import! with an entry that names no target"));
            };
            let Tree::Literal(literal) = &entry[at] else {
                continue;
            };
            // `#[cfg(...)]` before the target: an entry configured out
            // binds nothing; `pub` makes the name the module's member too.
            let mut predicates = vec![];
            let mut public = false;
            for (k, tree) in entry[..at].iter().enumerate() {
                match tree {
                    Tree::Group('[', inner)
                        if k > 0 && matches!(entry[k - 1], Tree::Punct('#', _)) =>
                    {
                        if let [Tree::Ident(cfg), Tree::Group('(', predicate)] = inner.as_slice()
                            && cfg == "cfg"
                        {
                            predicates.push(super::macro_rules::render(predicate));
                        }
                    }
                    Tree::Ident(word) if word == "pub" => public = true,
                    _ => {}
                }
            }
            if self.configured_out(&predicates) {
                continue;
            }
            let label = literal.trim_matches('"').to_string();
            let alias = match &entry[at + 1..] {
                [Tree::Ident(r#as), Tree::Ident(alias)] if r#as == "as" => alias.clone(),
                [] => {
                    // `//dir/name` is `//dir/name:name`.
                    let target = label.rsplit(':').next().unwrap_or(&label);
                    target.rsplit('/').next().unwrap_or(target).to_string()
                }
                _ => return Err(self.error(n, "chromium::import! with an entry it cannot read")),
            };
            let outer = std::mem::replace(&mut self.s.reexports, public.then(Vec::new));
            self.bind_alias(&alias, vec![label]);
            if let Some(reexported) = std::mem::replace(&mut self.s.reexports, outer) {
                self.s.reexported.extend(reexported);
            }
        }
        Ok(true)
    }

    /// A macro invoked where items are: its expansion's items.
    pub fn item_macro(
        &mut self,
        n: NodeId,
        files: Option<&std::collections::HashMap<Vec<String>, crate::SourceFile>>,
        body: &mut Vec<Statement>,
    ) -> R<()> {
        let t = self.t;
        let macro_node = t.required(n, "macro")?;
        let segments = self.segments(macro_node)?;
        let name_ = segments.last().cloned().unwrap_or_default();
        let Some(rules) = self.find_macro(&segments, 0) else {
            return self.unsupported(n, "the macro");
        };
        let tokens = t
            .children(n)
            .into_iter()
            .find(|c| t.kind(*c) == "token_tree")
            .ok_or_else(|| self.error(n, "a macro without arguments"))?;
        let inner = {
            let text = t.text(tokens);
            text[1..text.len() - 1].to_string()
        };
        let expansion = rules
            .expand(&inner)
            .map_err(|e| self.error(n, &format!("{name_}!: {e}")))?;
        self.reread(n, &expansion, |l, root| {
            l.items_of(&l.t.children(root), files, body)
        })
    }
}
