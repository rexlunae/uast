use crate::bridge_step::BridgeStep;
use crate::{
    CFamilyLanguage, ConditionKind, Config, Directive, Error, Files, expr,
    file_state::FileState,
    lexer::{self, Kept, Kind, Origin, Token},
    macro_definition::{Arguments, Macro},
    position,
    syntax::{NodeKind, Reader, parse},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Component, Path, PathBuf},
    rc::Rc,
};
use uast_core::NodeId;

pub(crate) struct Preprocessor<'c, 'f> {
    pub(crate) config: &'c Config,
    pub(crate) files: &'f mut dyn Files,
    pub(crate) macros: HashMap<Rc<str>, Rc<Macro>>,
    /// Definitions `#pragma push_macro` saved, by name, latest last (none
    /// where the name was not defined).
    pub(crate) pushed: HashMap<Rc<str>, Vec<Option<Rc<Macro>>>>,
    pub(crate) stack: Vec<FileState>,
    /// Each file's syntax tree once read, by file index.
    pub(crate) parsed: Vec<Option<Rc<Reader>>>,
    /// Tokens to read before the files: macro expansions being rescanned.
    pub(crate) pending: VecDeque<Token>,
    /// While above 0, only `pending` is read (a macro argument is being
    /// expanded on its own).
    pub(crate) isolated: usize,
    pub(crate) read: Vec<(PathBuf, Rc<[u8]>)>,
    /// The spelling each file in [`Self::read`] was found by, in that
    /// order: what `__FILE__` and `__FILE_NAME__` expand to, while the
    /// read table holds the host's canonical identity.
    pub(crate) spellings: Vec<PathBuf>,
    pub(crate) once: HashSet<PathBuf>,
    /// Identifiers `#pragma GCC poison` forbids from here on.
    pub(crate) poisoned: HashSet<Rc<str>>,
    pub(crate) counter: u64,
    pub(crate) out: String,
    pub(crate) origins: Vec<(u32, Origin)>,
    pub(crate) last: Option<Token>,
    /// The tokens emitted, in order.
    pub(crate) emitted: Vec<Token>,
    /// Each `#define` read, in order.
    pub(crate) defined: Vec<crate::MacroDefined>,
    /// Whether the next token emitted starts a line, as the one after a
    /// `#pragma` passed on to the compiler must.
    pub(crate) break_line: bool,
    /// Each `#include` left as written, in order.
    pub(crate) unexpanded: Vec<crate::UnexpandedInclude>,
    /// Each include of a cxx bridge's header read as the bridge, in order.
    pub(crate) bridged: Vec<crate::BridgedInclude>,
    /// The Rust files whose bridges have been read, each once.
    pub(crate) bridges_read: HashSet<PathBuf>,
    /// While above 0, a directive's tokens are being expanded for their
    /// value (`#if`, a computed `#include`): no constant is kept.
    pub(crate) evaluating: usize,
    /// Constant macros not to keep: names the unit also uses otherwise.
    pub(crate) not_kept: HashSet<Rc<str>>,
    /// While above 0, a macro's value is being looked at to see whether it
    /// is a constant: `_Pragma` is left for when it is read in its place.
    pub(crate) probing: usize,
    /// Whether the value being looked at held a `_Pragma`.
    pub(crate) probed_pragma: bool,
    /// Each constant kept and emitted, in order.
    pub(crate) kept: Vec<crate::KeptConstant>,
    /// Constants kept with a different value at another use (one made from
    /// `__LINE__` or `__COUNTER__`, or from a macro redefined between).
    pub(crate) varying: HashSet<Rc<str>>,
    /// Each condition decided without a file the input does not hold.
    pub(crate) decided_without: Vec<crate::ConditionOnMissing>,
    /// Each `#line` directive and line marker read.
    pub(crate) line_marks: Vec<crate::LineMark>,
    /// Each emitted token a line mark gave a presumed position: its
    /// index in `emitted`, its presumed line, and the name a mark gave
    /// its file (`None`: its own path).
    pub(crate) presumed_lines: Vec<(u32, u32, Option<Rc<str>>)>,
    /// Where each line begins, for the files that have line marks.
    pub(crate) line_starts: HashMap<u32, Rc<[u32]>>,
    /// While a function-like macro's name looks for its `(`: how many
    /// files are open, the last of them the one it may not look past the
    /// end of; 0 otherwise.
    pub(crate) call_barrier: usize,
}

fn tok(kind: Kind, text: &str, like: &Token) -> Token {
    Token {
        kind,
        text: Rc::from(text),
        space: like.space,
        line_start: like.line_start,
        origin: like.origin,
        end: like.origin.offset,
        hide: None,
        from: None,
        comment: false,
        kept: None,
        presumed: like.presumed.clone(),
    }
}

impl Preprocessor<'_, '_> {
    pub(crate) fn error(&self, origin: Origin, message: &str) -> Error {
        let (path, bytes) = &self.read[origin.file as usize];
        let (line, column) = position(bytes, origin.offset as usize);
        Error {
            path: path.display().to_string(),
            line,
            column,
            message: message.to_string(),
        }
    }

    // ---- reading ----

    /// The next token of the files: their syntax trees walked in order,
    /// directives carried out, and of each conditional only the branch
    /// whose condition holds.
    pub(crate) fn source_token(&mut self) -> Result<Option<Token>, Error> {
        if self.isolated > 0 {
            return Ok(None);
        }
        loop {
            let Some(state) = self.stack.last_mut() else {
                return Ok(None);
            };
            if let Some(mut token) = state.ready.pop_front() {
                // Its presumed position now, while its reading's marks
                // are at hand: a lookahead past the end of its file must
                // not lose them.
                token.presumed = crate::lexer::Presumed::Physical;
                if !state.marks.is_empty() {
                    let line = self.physical_line(token.origin);
                    if let Some(state) = self.stack.last()
                        && let Some((line, name)) = crate::LineMark::moved(&state.marks, line)
                    {
                        token.presumed = crate::lexer::Presumed::Moved(line, name);
                    }
                }
                return Ok(Some(token));
            }
            if let Some(step) = state.bridge.pop_front() {
                match step {
                    BridgeStep::Marker(tokens) => state.ready.extend(tokens),
                    BridgeStep::Header {
                        name,
                        angled,
                        source,
                        origin,
                    } => self.bridge_header(&name, angled, &source, origin)?,
                }
                continue;
            }
            let reader = state.reader.clone();
            let Some((group, next)) = state.frames.last_mut() else {
                if self.stack.len() == self.call_barrier {
                    // A function-like macro's name looks for its `(`: not
                    // past the end of the file it was read in, as clang
                    // and gcc do not look.
                    return Ok(None);
                }
                self.stack.pop();
                continue;
            };
            let Some(&item) = reader.children(*group).get(*next) else {
                state.frames.pop();
                continue;
            };
            *next += 1;
            match reader.kind(item) {
                Some(NodeKind::Text) => state.ready.extend(reader.text_tokens(item)),
                Some(NodeKind::Directive) => self.directive(&reader.tokens(item))?,
                Some(NodeKind::Conditional) => self.conditional(&reader, item)?,
                other => {
                    let other = other.map_or("node of another language", NodeKind::name);
                    let at = reader.tokens(item).first().map_or(
                        Origin {
                            file: reader.file,
                            offset: 0,
                        },
                        |t| t.origin,
                    );
                    return Err(self.error(at, &format!("a `{other}` where a line was expected")));
                }
            }
        }
    }

    /// Takes the first branch of a conditional whose condition holds.
    fn conditional(&mut self, reader: &Rc<Reader>, item: NodeId) -> Result<(), Error> {
        let children = reader.children(item);
        let opening = reader.tokens(reader.children(children[0])[0]);
        if !reader.flag(item, "closed") {
            return Err(self.error(opening[0].origin, "a #if without #endif in its file"));
        }
        let branches: Vec<(NodeId, Vec<Token>)> = children
            .iter()
            .filter(|&&c| reader.kind(c) == Some(NodeKind::Branch))
            .map(|&branch| (branch, reader.tokens(reader.children(branch)[0])))
            .collect();
        // The branches' order is checked whichever is taken; nothing in
        // them is evaluated.
        let mut seen_else = false;
        for (_, head) in &branches {
            if seen_else {
                return Err(self.error(head[0].origin, &format!("#{} after #else", head[1].text)));
            }
            seen_else = Directive::from_name(&head[1].text) == Directive::Else;
        }
        for (branch, head) in branches {
            let (name, rest) = (&head[1], &head[2..]);
            let taken = match Directive::from_name(&name.text).condition() {
                None => true,
                Some(kind) => self.condition(kind, rest, name)?,
            };
            if taken {
                // Walked after the branch's opening directive.
                self.stack.last_mut().unwrap().frames.push((branch, 1));
                return Ok(());
            }
        }
        Ok(())
    }

    fn raw_next(&mut self) -> Result<Option<Token>, Error> {
        match self.pending.pop_front() {
            Some(t) => Ok(Some(t)),
            None => self.source_token(),
        }
    }

    /// The next token with macros expanded.
    pub(crate) fn next_token(&mut self) -> Result<Option<Token>, Error> {
        loop {
            let Some(token) = self.raw_next()? else {
                return Ok(None);
            };
            if token.kind != Kind::Ident || token.comment || token.kept.is_some() {
                return Ok(Some(token));
            }
            // Expansions of macros defined before the poisoning may still
            // use the name; the source may not.
            self.check_poison(std::slice::from_ref(&token))?;
            if let Some(builtin) = self.builtin(&token)? {
                return Ok(Some(builtin));
            }
            if &*token.text == "_Pragma" {
                // A constant's value is looked at without acting on it: the
                // pragma is carried out when it is read in its place.
                if self.probing > 0 {
                    self.probed_pragma = true;
                    return Ok(Some(token));
                }
                self.pragma_operator(&token)?;
                continue;
            }
            let Some(m) = self.macros.get(&token.text).cloned() else {
                return Ok(Some(token));
            };
            if token.hidden(&token.text) {
                return Ok(Some(token));
            }
            if !m.function {
                let hide = add_hide(token.hide.as_ref(), &token.text);
                let expansion = self.substitute(&m, &[], &hide, &token)?;
                if self.keeps(&token.text)
                    && let Some(value) = self.constant_value(&expansion)
                {
                    let mut kept = token.clone();
                    kept.hide = Some(hide);
                    kept.kept = Some(Rc::new(Kept {
                        tokens: value,
                        definition: m.origin,
                    }));
                    return Ok(Some(kept));
                }
                self.keep_line_start(&token, &expansion);
                self.push_front(expansion);
                continue;
            }
            // A function-like macro's name is only a call when `(` follows,
            // across lines if need be.
            let barrier = std::mem::replace(&mut self.call_barrier, self.stack.len());
            let next = self.raw_next();
            self.call_barrier = barrier;
            match next? {
                Some(paren) if paren.punct("(") => {}
                other => {
                    if let Some(other) = other {
                        self.pending.push_front(other);
                    }
                    return Ok(Some(token));
                }
            }
            let Some((args, rparen)) = self.arguments(&m, &token)? else {
                return Ok(Some(token));
            };
            let common = intersect(token.hide.as_ref(), rparen.hide.as_ref());
            let hide = add_hide(common.as_ref(), &token.text);
            let expansion = self.substitute(&m, &args, &hide, &token)?;
            self.keep_line_start(&token, &expansion);
            self.push_front(expansion);
        }
    }

    /// What `expansion`, an object-like macro's replacement, expands to in
    /// full, when that is a constant to keep its name for. Expanding it is
    /// only a look: when it is no constant, nothing it did stays done (a
    /// `__COUNTER__` it counted, a `_Pragma` it held), and the replacement
    /// is read as usual, with what follows it.
    ///
    /// The macros it names are expanded in full as they are looked at, not
    /// looked at in turn: a chain of aliases is then read once for each of
    /// its names, not once for each way down it.
    fn constant_value(&mut self, expansion: &[Token]) -> Option<Vec<Token>> {
        let counter = self.counter;
        self.probing += 1;
        self.probed_pragma = false;
        let value = self.expand_list(expansion.to_vec());
        self.probing -= 1;
        // A `_Pragma` is carried out where it is read, even in an argument
        // a macro then leaves out, so a value that held one is read again.
        let pragma = std::mem::take(&mut self.probed_pragma);
        match value {
            Ok(value) if !pragma && constant(&value) => Some(value),
            _ => {
                self.counter = counter;
                None
            }
        }
    }

    /// Whether a use of the object-like macro `name` may be kept as its
    /// name, should it be a constant.
    fn keeps(&self, name: &str) -> bool {
        self.config.keep_constants
            && !self.config.assembler
            && self.evaluating == 0
            && self.probing == 0
            && !self.not_kept.contains(name)
    }

    /// In assembly, where each statement is a line, a macro that began a
    /// line and expanded to nothing leaves the line's start to what follows.
    fn keep_line_start(&mut self, name: &Token, expansion: &[Token]) {
        if self.config.assembler && name.line_start && expansion.is_empty() {
            self.break_line = true;
        }
    }

    fn push_front(&mut self, tokens: Vec<Token>) {
        for t in tokens.into_iter().rev() {
            self.pending.push_front(t);
        }
    }

    /// The arguments of a call whose `(` was read, and its `)`. `None` when
    /// the input ends first inside an argument being expanded on its own:
    /// the name is then not a call there.
    fn arguments(&mut self, m: &Macro, name: &Token) -> Result<Option<Arguments>, Error> {
        let mut args: Vec<Vec<Token>> = vec![vec![]];
        let mut depth = 0;
        let mut consumed = vec![];
        loop {
            let Some(mut t) = self.raw_next()? else {
                if self.isolated > 0 {
                    // Put back what was read; the caller emits the name.
                    let mut back = vec![tok(Kind::Punct, "(", name)];
                    back.extend(consumed);
                    self.push_front(back);
                    return Ok(None);
                }
                return Err(self.error(
                    name.origin,
                    &format!("the call of macro `{}` has no `)`", name.text),
                ));
            };
            consumed.push(t.clone());
            // A comment of assembly inside a call is no part of it: it
            // separates nothing and is not in any argument.
            if t.comment {
                continue;
            }
            self.check_poison(std::slice::from_ref(&t))?;
            if t.line_start {
                t.line_start = false;
                t.space = true;
            }
            if t.punct("(") {
                depth += 1;
            } else if t.punct(")") {
                if depth == 0 {
                    let given = if m.params.is_empty() && args.len() == 1 && args[0].is_empty() {
                        0
                    } else {
                        args.len()
                    };
                    if m.variadic && given == m.params.len() - 1 {
                        args.push(vec![]);
                    } else if given != m.params.len() {
                        return Err(self.error(
                            name.origin,
                            &format!(
                                "macro `{}` takes {} arguments, but {given} are given",
                                name.text,
                                m.params.len()
                            ),
                        ));
                    }
                    if m.params.is_empty() {
                        args.clear();
                    }
                    return Ok(Some((args, t)));
                }
                depth -= 1;
            } else if t.punct(",") && depth == 0 && !(m.variadic && args.len() == m.params.len()) {
                args.push(vec![]);
                continue;
            }
            args.last_mut().unwrap().push(t);
        }
    }

    /// `tokens` fully macro-expanded on their own.
    fn expand_list(&mut self, tokens: Vec<Token>) -> Result<Vec<Token>, Error> {
        let saved = std::mem::replace(&mut self.pending, tokens.into());
        self.isolated += 1;
        let mut out = vec![];
        let result = loop {
            match self.next_token() {
                Ok(Some(t)) => out.push(t),
                Ok(None) => break Ok(out),
                Err(e) => break Err(e),
            }
        };
        self.isolated -= 1;
        self.pending = saved;
        result
    }

    /// The replacement of a macro use: parameters replaced, `#` and `##`
    /// carried out, and `hide` added to every token.
    fn substitute(
        &mut self,
        m: &Macro,
        args: &[Vec<Token>],
        hide: &Rc<Vec<Rc<str>>>,
        at: &Token,
    ) -> Result<Vec<Token>, Error> {
        let mut cache = vec![None; args.len()];
        let mut out = self.replace(m, &m.body, args, &mut cache)?;
        out.retain(|t| t.kind != Kind::Placemarker);
        for (i, t) in out.iter_mut().enumerate() {
            let merged = match &t.hide {
                Some(own) => {
                    let mut set: Vec<Rc<str>> = own.to_vec();
                    for n in hide.iter() {
                        if !set.contains(n) {
                            set.push(n.clone());
                        }
                    }
                    Rc::new(set)
                }
                None => hide.clone(),
            };
            t.hide = Some(merged);
            // The outermost use: the one that made the macro's name, if a
            // macro did, else this one.
            t.from = Some(at.from.clone().unwrap_or_else(|| at.text.clone()));
            t.origin = at.origin;
            t.presumed = at.presumed.clone();
            t.line_start = false;
            if i == 0 {
                t.space = at.space;
                t.line_start = at.line_start;
            }
        }
        Ok(out)
    }

    fn param(&self, m: &Macro, t: &Token) -> Option<usize> {
        if !m.function || t.kind != Kind::Ident {
            return None;
        }
        m.params.iter().position(|p| *p == t.text)
    }

    /// Argument `p` macro-expanded, expanded once per macro use however
    /// often the body names it (so `__COUNTER__` in it counts once).
    fn expanded(
        &mut self,
        args: &[Vec<Token>],
        cache: &mut [Option<Vec<Token>>],
        p: usize,
    ) -> Result<Vec<Token>, Error> {
        if let Some(done) = &cache[p] {
            return Ok(done.clone());
        }
        let done = self.expand_list(args[p].clone())?;
        cache[p] = Some(done.clone());
        Ok(done)
    }

    /// The tokens a `__VA_OPT__(...)` at `body[i]` stands for, and the
    /// index after it: a placemarker when the variadic argument expands
    /// to nothing.
    fn va_opt(
        &mut self,
        m: &Macro,
        body: &[Token],
        i: usize,
        args: &[Vec<Token>],
        cache: &mut [Option<Vec<Token>>],
    ) -> Result<(Vec<Token>, usize), Error> {
        let t = &body[i];
        let (content, end) = self.parenthesized(body, i + 1, t)?;
        let last = args.len().checked_sub(1);
        let empty = match last {
            Some(p) => self.expanded(args, cache, p)?.is_empty(),
            None => true,
        };
        if empty {
            return Ok((vec![tok(Kind::Placemarker, "", t)], end));
        }
        let mut inner = self.replace(m, content, args, cache)?;
        if inner.is_empty() {
            inner.push(tok(Kind::Placemarker, "", t));
        }
        inner[0].space = t.space;
        Ok((inner, end))
    }

    fn replace(
        &mut self,
        m: &Macro,
        body: &[Token],
        args: &[Vec<Token>],
        cache: &mut [Option<Vec<Token>>],
    ) -> Result<Vec<Token>, Error> {
        let mut out: Vec<Token> = vec![];
        let mut i = 0;
        while i < body.len() {
            let t = &body[i];
            // `# param`
            if m.function && t.punct("#") {
                if let Some(p) = body.get(i + 1).and_then(|n| self.param(m, n)) {
                    out.push(stringize(&unkeep(args[p].clone()), t));
                    i += 2;
                    continue;
                }
                return Err(self.error(t.origin, "`#` is not followed by a macro parameter"));
            }
            // `__VA_OPT__(...)`
            if m.variadic && t.is(Kind::Ident, "__VA_OPT__") {
                let (tokens, end) = self.va_opt(m, body, i, args, cache)?;
                out.extend(tokens);
                i = end;
                continue;
            }
            if t.punct("##") {
                let Some(right) = body.get(i + 1) else {
                    return Err(self.error(t.origin, "`##` at the end of a macro"));
                };
                let Some(left) = out.pop() else {
                    return Err(self.error(t.origin, "`##` at the start of a macro"));
                };
                // `##` joins spellings: a kept constant joins as its value.
                let mut value = unkeep(vec![left]);
                let Some(left) = value.pop() else {
                    return Err(self.error(t.origin, "`##` after nothing"));
                };
                out.extend(value);
                i += 2;
                if m.variadic && right.is(Kind::Ident, "__VA_OPT__") {
                    let (tokens, end) = self.va_opt(m, body, i - 1, args, cache)?;
                    let mut tokens = unkeep(tokens);
                    i = end;
                    let first = tokens.remove(0);
                    out.push(self.paste(&left, &first)?);
                    out.extend(tokens);
                    continue;
                }
                let mut right_tokens = match self.param(m, right) {
                    Some(p) => {
                        // GNU `, ## __VA_ARGS__`: the comma goes when the
                        // variadic argument is empty.
                        if left.punct(",") && m.variadic && p == m.params.len() - 1 {
                            out.push(left);
                            if args[p].is_empty() {
                                out.pop();
                            } else {
                                out.extend(args[p].iter().cloned());
                            }
                            continue;
                        }
                        unkeep(args[p].clone())
                    }
                    None => vec![right.clone()],
                };
                let first = if right_tokens.is_empty() {
                    tok(Kind::Placemarker, "", right)
                } else {
                    right_tokens.remove(0)
                };
                out.push(self.paste(&left, &first)?);
                out.extend(right_tokens);
                continue;
            }
            if let Some(p) = self.param(m, t) {
                let pasted_after = body.get(i + 1).is_some_and(|n| n.punct("##"));
                let mut tokens = if pasted_after {
                    if args[p].is_empty() {
                        vec![tok(Kind::Placemarker, "", t)]
                    } else {
                        unkeep(args[p].clone())
                    }
                } else {
                    self.expanded(args, cache, p)?
                };
                if let Some(first) = tokens.first_mut() {
                    first.space = t.space;
                }
                out.extend(tokens);
                i += 1;
                continue;
            }
            out.push(t.clone());
            i += 1;
        }
        Ok(out)
    }

    /// The tokens inside the parentheses that start at `body[at]`, and the
    /// index after the `)`.
    fn parenthesized<'b>(
        &self,
        body: &'b [Token],
        at: usize,
        near: &Token,
    ) -> Result<(&'b [Token], usize), Error> {
        if !body.get(at).is_some_and(|t| t.punct("(")) {
            return Err(self.error(near.origin, &format!("`{}` without `(`", near.text)));
        }
        let mut depth = 0;
        for (j, t) in body.iter().enumerate().skip(at) {
            if t.punct("(") {
                depth += 1;
            } else if t.punct(")") {
                depth -= 1;
                if depth == 0 {
                    return Ok((&body[at + 1..j], j + 1));
                }
            }
        }
        Err(self.error(near.origin, &format!("`{}(` without `)`", near.text)))
    }

    fn paste(&self, left: &Token, right: &Token) -> Result<Token, Error> {
        if left.kind == Kind::Placemarker {
            let mut r = right.clone();
            r.space = left.space;
            return Ok(r);
        }
        if right.kind == Kind::Placemarker {
            return Ok(left.clone());
        }
        let text = format!("{}{}", left.text, right.text);
        match lexer::single(&text) {
            Some(kind) => {
                let mut t = tok(kind, &text, left);
                t.hide = left.hide.clone();
                Ok(t)
            }
            None => Err(self.error(
                left.origin,
                &format!(
                    "`##` of `{}` and `{}` does not make one token",
                    left.text, right.text
                ),
            )),
        }
    }

    /// `#line` (`expand`: its tokens macro-expanded unless they are
    /// already a number and perhaps a string) or a line marker, at
    /// `hash`: the lines after it are numbered from its number on and,
    /// if it names one, named by its string ([cpp.line]).
    fn line_mark(&mut self, hash: &Token, rest: &[Token], expand: bool) -> Result<(), Error> {
        let number = |t: Option<&Token>| t.is_some_and(|t| t.kind == Kind::Number);
        let literal =
            |t: Option<&Token>| t.is_some_and(|t| t.kind == Kind::Str && t.text.starts_with('"'));
        let written =
            number(rest.first()) && (rest.len() == 1 || (rest.len() == 2 && literal(rest.get(1))));
        let tokens = if expand && !written {
            self.evaluating += 1;
            let expanded = self.expand_list(rest.to_vec());
            self.evaluating -= 1;
            expanded?
        } else {
            rest.to_vec()
        };
        let presumed = tokens
            .first()
            .filter(|t| t.kind == Kind::Number && t.text.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|t| t.text.parse::<u32>().ok())
            .ok_or_else(|| self.error(hash.origin, "a line directive without a line number"))?;
        let name = match tokens.get(1) {
            t if literal(t) => t.map(|t| Rc::from(crate::line_mark::string_value(&t.text))),
            None => None,
            // A line marker's flags follow its name; `#line` takes nothing
            // more.
            Some(t) if expand => {
                return Err(self.error(t.origin, "a line directive's file name is not a string"));
            }
            Some(_) => None,
        };
        let file = hash.origin.file;
        let line = self.physical_line(hash.origin);
        let Some(state) = self.stack.iter_mut().rev().find(|s| s.reader.file == file) else {
            return Ok(());
        };
        // A mark without a name keeps the one an earlier mark gave.
        let name = name.or_else(|| crate::LineMark::presumed(&state.marks, line).1);
        let mark = crate::LineMark {
            file,
            line,
            presumed,
            name,
        };
        state.marks.push(mark.clone());
        self.line_marks.push(mark);
        Ok(())
    }

    /// The physical line, from 1, of the token at `origin`.
    fn physical_line(&mut self, origin: crate::lexer::Origin) -> u32 {
        let starts = self.line_starts.entry(origin.file).or_insert_with(|| {
            let (_, bytes) = &self.read[origin.file as usize];
            std::iter::once(0)
                .chain(
                    bytes
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| **b == b'\n')
                        .map(|(i, _)| i as u32 + 1),
                )
                .collect()
        });
        starts.partition_point(|s| *s <= origin.offset) as u32
    }

    /// The presumed line of the token `t`, and the name a line mark gave
    /// its file: from the reading it was read in, or for a token a
    /// directive made, never read as text, the reading under way; `None`
    /// when no mark did.
    fn presumed_of(&mut self, t: &Token) -> Option<(u32, Option<Rc<str>>)> {
        match &t.presumed {
            crate::lexer::Presumed::Moved(line, name) => Some((*line, name.clone())),
            crate::lexer::Presumed::Physical => None,
            crate::lexer::Presumed::Unread => self.presumed(t.origin),
        }
    }

    /// The presumed line of the token at `origin`, and the name a line
    /// mark of the reading of its file under way gave it; `None` when
    /// none did.
    fn presumed(&mut self, origin: crate::lexer::Origin) -> Option<(u32, Option<Rc<str>>)> {
        if self.line_marks.is_empty() {
            return None;
        }
        fn reading<'p>(p: &'p Preprocessor<'_, '_>, file: u32) -> Option<&'p FileState> {
            p.stack.iter().rev().find(|s| s.reader.file == file)
        }
        if reading(self, origin.file)?.marks.is_empty() {
            return None;
        }
        let line = self.physical_line(origin);
        crate::LineMark::moved(&reading(self, origin.file)?.marks, line)
    }

    fn builtin(&mut self, t: &Token) -> Result<Option<Token>, Error> {
        if self.macros.contains_key(&t.text) {
            return Ok(None);
        }
        let (kind, text) = match &*t.text {
            "__LINE__" => {
                let line = match self.presumed_of(t) {
                    Some((line, _)) => line,
                    None => self.physical_line(t.origin),
                };
                (Kind::Number, line.to_string())
            }
            "__FILE__" => {
                let path = match self.presumed_of(t).and_then(|p| p.1) {
                    Some(name) => name.to_string(),
                    None => self.spellings[t.origin.file as usize].display().to_string(),
                };
                (Kind::Str, quote(&path))
            }
            // Clang's: the file's name without its directories.
            "__FILE_NAME__" => {
                let path = match self.presumed_of(t).and_then(|p| p.1) {
                    Some(name) => PathBuf::from(&*name),
                    None => self.spellings[t.origin.file as usize].clone(),
                };
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                (Kind::Str, quote(&name))
            }
            "__COUNTER__" => {
                self.counter += 1;
                (Kind::Number, (self.counter - 1).to_string())
            }
            "__INCLUDE_LEVEL__" => (Kind::Number, self.stack.len().saturating_sub(2).to_string()),
            "__DATE__" | "__TIME__" | "__TIMESTAMP__" => {
                return Err(self.error(
                    t.origin,
                    &format!(
                        "`{}` depends on when it is built, which a translation cannot keep",
                        t.text
                    ),
                ));
            }
            _ => return Ok(None),
        };
        let mut out = tok(kind, &text, t);
        out.hide = t.hide.clone();
        out.from = t.from.clone();
        Ok(Some(out))
    }

    fn pragma_operator(&mut self, at: &Token) -> Result<(), Error> {
        let open = self.next_token()?;
        let text = self.next_token()?;
        let close = self.next_token()?;
        match (open, text, close) {
            (Some(o), Some(s), Some(c)) if o.punct("(") && s.kind == Kind::Str && c.punct(")") => {
                let inner = unquote(&s.text);
                let tokens = lexer::lex(inner.as_bytes(), at.origin.file)
                    .into_iter()
                    .map(|mut t| {
                        t.origin = at.origin;
                        t.presumed = at.presumed.clone();
                        t
                    })
                    .collect::<Vec<_>>();
                self.pragma(at, &tokens)
            }
            _ => Err(self.error(at.origin, "`_Pragma` without a string in parentheses")),
        }
    }

    // ---- output ----

    pub(crate) fn emit(&mut self, t: Token) {
        if t.kind == Kind::Placemarker {
            return;
        }
        let line_start = std::mem::take(&mut self.break_line) || t.line_start;
        if let Some(last) = &self.last {
            if line_start {
                self.out.push('\n');
            } else if t.space || (!self.config.assembler && run_together(&last.text, &t.text)) {
                // Assembly is not read again as C tokens, so it keeps the
                // spacing it was written with.
                self.out.push(' ');
            }
        }
        // A token read from a file has its position already; one a
        // directive made (a layout pragma) is looked up.
        if let Some((line, name)) = self.presumed_of(&t) {
            self.presumed_lines
                .push((self.emitted.len() as u32, line, name));
        }
        self.origins.push((self.out.len() as u32, t.origin));
        self.out.push_str(&t.text);
        if t.kept.is_some() {
            self.note_kept(&t);
        }
        self.emitted.push(t.clone());
        self.last = Some(t);
    }

    /// Lists the kept constant `t` once; one whose value differs from another
    /// use's is noted as varying. Its value is expanded in full, so a macro
    /// it names that was redefined between uses changes it.
    fn note_kept(&mut self, t: &Token) {
        let Some(kept) = &t.kept else {
            return;
        };
        let value = kept
            .tokens
            .iter()
            .map(|t| &*t.text)
            .collect::<Vec<_>>()
            .join(" ");
        match self.kept.iter().find(|c| c.name == *t.text) {
            Some(listed) if listed.value == value => return,
            Some(_) => {
                self.varying.insert(t.text.clone());
                return;
            }
            None => {}
        }
        self.kept.push(crate::KeptConstant {
            name: t.text.to_string(),
            value,
            file: kept.definition.file,
            offset: kept.definition.offset,
        });
    }

    // ---- directives ----

    fn directive(&mut self, line: &[Token]) -> Result<(), Error> {
        let hash = &line[0];
        let Some(name) = line.get(1) else {
            return Ok(()); // the null directive
        };
        let rest = &line[2..];
        // In assembly `#` begins a comment: a line that is no directive is
        // the assembler's, kept as written, not expanded and not checked
        // against poisoned names.
        if self.config.assembler && !is_directive(name) {
            // Read after the text before it, so it comes out where it was
            // written even when a macro's name before it is waiting to see
            // whether `(` follows. Each token keeps its kind, text, spacing
            // and where it was written, but is marked as a comment: never
            // expanded, and left out of a macro call it falls in.
            if let Some(state) = self.stack.last_mut() {
                for (i, t) in line.iter().enumerate() {
                    let mut t = t.clone();
                    t.line_start = i == 0;
                    t.comment = true;
                    state.ready.push_back(t);
                }
            }
            return Ok(());
        }
        let directive = Directive::from_name(&name.text);
        if directive != Directive::Pragma {
            self.check_poison(rest)?;
        }
        match directive {
            Directive::Elif
            | Directive::Elifdef
            | Directive::Elifndef
            | Directive::Else
            | Directive::Endif => {
                return Err(self.error(hash.origin, &format!("#{} without #if", name.text)));
            }
            Directive::Define => self.define(rest, name)?,
            Directive::Undef => {
                let Some(n) = rest.first().filter(|t| t.kind == Kind::Ident) else {
                    return Err(self.error(name.origin, "#undef without a name"));
                };
                self.macros.remove(&n.text);
            }
            Directive::Include | Directive::IncludeNext | Directive::Import => {
                self.include(directive, rest, hash)?
            }
            Directive::Pragma => self.pragma(name, rest)?,
            Directive::Error => {
                let text: Vec<&str> = rest.iter().map(|t| &*t.text).collect();
                return Err(self.error(hash.origin, &format!("#error {}", text.join(" "))));
            }
            // A warning or a comment for the object file: neither changes
            // the program.
            Directive::Warning | Directive::Ident | Directive::Sccs => {}
            Directive::Line => self.line_mark(hash, rest, true)?,
            // `# 12 "file" 1`, a line marker.
            _ if name.kind == Kind::Number => self.line_mark(hash, &line[1..], false)?,
            _ => {
                return Err(self.error(
                    name.origin,
                    &format!(
                        "cannot carry out the directive #{}: not supported yet",
                        name.text
                    ),
                ));
            }
        }
        Ok(())
    }

    /// An error for an identifier `#pragma GCC poison` forbids, written in
    /// the source. Tokens a macro's replacement made (with a hide set) may
    /// still use it: their macro was defined before the poisoning, since a
    /// later definition naming it is refused.
    fn check_poison(&self, tokens: &[Token]) -> Result<(), Error> {
        if self.poisoned.is_empty() {
            return Ok(());
        }
        for t in tokens {
            if t.kind == Kind::Ident && t.hide.is_none() && self.poisoned.contains(&t.text) {
                return Err(self.error(
                    t.origin,
                    &format!("`{}` is poisoned by `#pragma GCC poison`", t.text),
                ));
            }
        }
        Ok(())
    }

    fn condition(
        &mut self,
        kind: ConditionKind,
        rest: &[Token],
        name: &Token,
    ) -> Result<bool, Error> {
        self.check_poison(rest)?;
        if kind != ConditionKind::If {
            let Some(n) = rest.first().filter(|t| t.kind == Kind::Ident) else {
                return Err(self.error(name.origin, &format!("#{} without a name", name.text)));
            };
            let defined = self.is_defined(&n.text);
            if !defined {
                self.undefined_after_missing(n);
            }
            return Ok(if kind == ConditionKind::Ifdef {
                defined
            } else {
                !defined
            });
        }
        let resolved = self.queries(rest, false)?;
        self.evaluating += 1;
        let expanded = self.expand_list(resolved);
        self.evaluating -= 1;
        let resolved = self.queries(&expanded?, true)?;
        // A name left after expansion is read as 0: a macro not defined,
        // or one that is but was left as it is (a function-like macro not
        // called, or one in its own replacement), which no header changes.
        for t in &resolved {
            if t.kind == Kind::Ident
                && !(self.config.cplusplus && matches!(&*t.text, "true" | "false"))
                && !self.is_defined(&t.text)
            {
                self.undefined_after_missing(t);
            }
        }
        expr::evaluate(&resolved, self.config.cplusplus).map_err(|m| self.error(name.origin, &m))
    }

    /// Notes `name`, a macro a condition found undefined, when an
    /// `#include` has been left unexpanded before it: the header it names
    /// may define it.
    fn undefined_after_missing(&mut self, name: &Token) {
        if self.unexpanded.is_empty() {
            return;
        }
        self.decided_without.push(crate::ConditionOnMissing {
            name: name.text.to_string(),
            header: false,
            file: name.origin.file,
            offset: name.origin.offset,
        });
    }

    fn is_defined(&self, name: &str) -> bool {
        self.macros.contains_key(name)
            || matches!(
                name,
                "__LINE__"
                    | "__FILE__"
                    | "__FILE_NAME__"
                    | "__DATE__"
                    | "__TIME__"
                    | "__TIMESTAMP__"
                    | "__COUNTER__"
                    | "__INCLUDE_LEVEL__"
                    | "__has_include"
                    | "__has_include_next"
                    | "__has_feature"
                    | "__has_extension"
                    | "__has_builtin"
                    | "__has_attribute"
                    | "__has_cpp_attribute"
                    | "__has_c_attribute"
                    | "__has_declspec_attribute"
                    | "__has_warning"
                    | "__is_identifier"
            )
    }

    /// `defined`, `__has_include` and the compiler queries of a `#if` line
    /// replaced by their values.
    ///
    /// Before macro expansion (`last` false), a `__has_include` whose
    /// operand is not yet a header name is left for after it.
    fn queries(&mut self, tokens: &[Token], last: bool) -> Result<Vec<Token>, Error> {
        let mut out = vec![];
        let mut i = 0;
        let number = |v: i64, like: &Token| tok(Kind::Number, &v.to_string(), like);
        while i < tokens.len() {
            let t = &tokens[i];
            if t.kind != Kind::Ident {
                out.push(t.clone());
                i += 1;
                continue;
            }
            match &*t.text {
                "defined" => {
                    let (n, next) = if tokens.get(i + 1).is_some_and(|x| x.punct("(")) {
                        match (tokens.get(i + 2), tokens.get(i + 3)) {
                            (Some(n), Some(c)) if c.punct(")") => (n, i + 4),
                            _ => {
                                return Err(
                                    self.error(t.origin, "`defined(` without a name and `)`")
                                );
                            }
                        }
                    } else {
                        match tokens.get(i + 1) {
                            Some(n) => (n, i + 2),
                            None => return Err(self.error(t.origin, "`defined` without a name")),
                        }
                    };
                    let defined = self.is_defined(&n.text);
                    if !defined {
                        let n = n.clone();
                        self.undefined_after_missing(&n);
                    }
                    out.push(number(defined as i64, t));
                    i = next;
                }
                "__has_include" | "__has_include_next" => {
                    let (inner, end) = self.parenthesized(tokens, i + 1, t)?;
                    let Some((header, angled)) = header_name(inner) else {
                        if !last {
                            out.extend(tokens[i..end].iter().cloned());
                            i = end;
                            continue;
                        }
                        return Err(self.error(t.origin, "`__has_include` without a header name"));
                    };
                    let next = &*t.text == "__has_include_next";
                    // A cxx bridge's unwritten header is there when its
                    // bridge is.
                    let found = self.find(&header, angled, next)?.is_some()
                        || self.bridge_of(&header, angled, next, true)?.is_some();
                    if !found && self.config.keep_missing_includes {
                        // Where the header's name is written, from its
                        // `<` or `"`.
                        let at = inner.first().map_or(t.origin, |n| n.origin);
                        self.decided_without.push(crate::ConditionOnMissing {
                            name: header.to_string(),
                            header: true,
                            file: at.file,
                            offset: at.offset,
                        });
                    }
                    out.push(number(found as i64, t));
                    i = end;
                }
                query @ ("__has_feature"
                | "__has_extension"
                | "__has_builtin"
                | "__has_attribute"
                | "__has_cpp_attribute"
                | "__has_c_attribute"
                | "__has_declspec_attribute"
                | "__has_warning"
                | "__is_identifier"
                | "__building_module") => {
                    let (inner, end) = self.parenthesized(tokens, i + 1, t)?;
                    let written: String = inner.iter().map(|x| &*x.text).collect();
                    let key = format!("{query}({written})");
                    let value = match self.config.queries.get(&key) {
                        Some(&value) => value,
                        None => self
                            .files
                            .query(&key)
                            .map_err(|e| self.error(t.origin, &format!("{key}: {e}")))?
                            // An identifier that is not a keyword is one.
                            .unwrap_or((query == "__is_identifier") as i64),
                    };
                    out.push(number(value, t));
                    i = end;
                }
                _ => {
                    out.push(t.clone());
                    i += 1;
                }
            }
        }
        Ok(out)
    }

    fn define(&mut self, rest: &[Token], directive: &Token) -> Result<(), Error> {
        let Some(name) = rest.first().filter(|t| t.kind == Kind::Ident) else {
            return Err(self.error(directive.origin, "#define without a name"));
        };
        let mut i = 1;
        let mut params = vec![];
        let mut variadic = false;
        let function = rest.get(1).is_some_and(|t| t.punct("(") && !t.space);
        if function {
            i = 2;
            loop {
                let Some(t) = rest.get(i) else {
                    return Err(self.error(name.origin, "macro parameters without `)`"));
                };
                i += 1;
                if t.punct(")") && params.is_empty() && !variadic {
                    break;
                }
                if t.punct("...") {
                    params.push(Rc::from("__VA_ARGS__"));
                    variadic = true;
                } else if t.kind == Kind::Ident {
                    params.push(t.text.clone());
                    if rest.get(i).is_some_and(|n| n.punct("...")) {
                        variadic = true;
                        i += 1;
                    }
                } else {
                    return Err(self.error(t.origin, "a macro parameter that is not a name"));
                }
                match rest.get(i) {
                    Some(t) if t.punct(")") => {
                        i += 1;
                        break;
                    }
                    Some(t) if t.punct(",") && !variadic => i += 1,
                    _ => {
                        return Err(
                            self.error(name.origin, "macro parameters not separated by `,`")
                        );
                    }
                }
            }
        }
        let mut body = rest[i..].to_vec();
        if let Some(first) = body.first_mut() {
            first.space = false;
        }
        for t in &mut body {
            t.line_start = false;
        }
        self.defined.push(crate::MacroDefined {
            name: name.text.clone(),
            file: name.origin.file,
            offset: name.origin.offset,
        });
        self.macros.insert(
            name.text.clone(),
            Rc::new(Macro {
                function,
                params,
                variadic,
                body,
                origin: name.origin,
            }),
        );
        Ok(())
    }

    fn pragma(&mut self, at: &Token, rest: &[Token]) -> Result<(), Error> {
        let words: Vec<&str> = rest.iter().take(2).map(|t| &*t.text).collect();
        match words.as_slice() {
            ["once", ..] => {
                let file = self.stack.last().map_or(0, |s| s.reader.file);
                let path = self.read[file as usize].0.clone();
                self.once.insert(path);
            }
            // Diagnostics, messages and symbol visibility in the object file
            // do not change what the program does.
            ["push_macro" | "pop_macro", ..] => {
                let name = match rest {
                    [_, open, name, close]
                        if &*open.text == "("
                            && &*close.text == ")"
                            && name.kind == Kind::Str =>
                    {
                        Rc::<str>::from(unquote(&name.text))
                    }
                    _ => {
                        return Err(self.error(
                            at.origin,
                            "`#pragma push_macro` and `pop_macro` take a macro's name in quotes and parentheses",
                        ));
                    }
                };
                if words[0] == "push_macro" {
                    let saved = self.macros.get(&name).cloned();
                    self.pushed.entry(name).or_default().push(saved);
                } else if let Some(saved) = self.pushed.get_mut(&name).and_then(Vec::pop) {
                    // As a compiler does, a pop with nothing pushed leaves
                    // the macro as it is.
                    match saved {
                        Some(m) => self.macros.insert(name, m),
                        None => self.macros.remove(&name),
                    };
                }
            }
            // How the compiler lays out the records that follow: passed on
            // to it as a `#pragma` line of its own.
            ["pack", ..] => {
                if !pack_is_well_formed(&rest[1..]) {
                    return Err(self.error(at.origin, "malformed `#pragma pack`"));
                }
                // Each token keeps the macro use it came from, if any
                // (`_Pragma("pack(1)")` in a macro's expansion).
                let mut hash = tok(Kind::Punct, "#", at);
                hash.line_start = true;
                hash.from = at.from.clone();
                self.emit(hash);
                let mut name = tok(Kind::Ident, "pragma", at);
                name.space = false;
                name.line_start = false;
                name.from = at.from.clone();
                self.emit(name);
                for (i, t) in rest.iter().enumerate() {
                    let mut t = t.clone();
                    if t.from.is_none() {
                        t.from = at.from.clone();
                    }
                    t.line_start = false;
                    t.space = i == 0 || t.space;
                    self.emit(t);
                }
                self.break_line = true;
            }
            ["GCC", "poison"] => {
                for t in &rest[2..] {
                    if t.kind != Kind::Ident {
                        return Err(
                            self.error(t.origin, "`#pragma GCC poison` takes only identifiers")
                        );
                    }
                    self.poisoned.insert(t.text.clone());
                }
            }
            [
                "GCC" | "clang",
                "diagnostic" | "system_header" | "visibility" | "warning",
            ]
            | [
                "message" | "warning" | "comment" | "mark" | "region" | "endregion",
                ..,
            ]
            | ["clang", "deprecated" | "final" | "restrict_expansion"]
            // Regions where the compiler warns, or stops warning, about
            // pointer arithmetic and unchecked libc calls (clang's
            // `-Wunsafe-buffer-usage`, Chromium's own plugin), or about
            // how many tokens a file has.
            | ["clang", "unsafe_buffer_usage" | "max_tokens_here" | "max_tokens_total"]
            | ["allow_unsafe_buffers" | "allow_unsafe_libc_calls"]
            // Nullability assumed for the pointers declared in a region:
            // checked by the compiler's warnings, not by the program.
            | ["clang", "assume_nonnull"]
            // Hints for how loops are optimized.
            | [
                "unroll" | "nounroll" | "unroll_and_jam" | "nounroll_and_jam",
                ..,
            ]
            | ["clang", "loop"]
            | ["GCC", "unroll" | "ivdep"]
            | [] => {}
            // Attributes applied to the declarations that follow, of the
            // kinds that only change symbol names and visibility in the
            // object file.
            ["clang", "attribute"] if attribute_scope_is_inert(&rest[2..]) => {}
            _ => {
                let text: Vec<&str> = rest.iter().map(|t| &*t.text).collect();
                return Err(self.error(
                    at.origin,
                    &format!(
                        "cannot carry out `#pragma {}`: not supported yet",
                        text.join(" ")
                    ),
                ));
            }
        }
        Ok(())
    }

    fn include(&mut self, kind: Directive, rest: &[Token], directive: &Token) -> Result<(), Error> {
        let tokens = if rest
            .first()
            .is_some_and(|t| matches!(t.kind, Kind::HeaderName | Kind::Str))
        {
            rest.to_vec()
        } else {
            self.evaluating += 1;
            let expanded = self.expand_list(rest.to_vec());
            self.evaluating -= 1;
            expanded?
        };
        let (header, angled) = match tokens.first() {
            Some(t) if t.kind == Kind::HeaderName => {
                (t.text[1..t.text.len() - 1].to_string(), true)
            }
            Some(t) if t.kind == Kind::Str && t.text.starts_with('"') => {
                (t.text[1..t.text.len() - 1].to_string(), false)
            }
            _ => header_name(&tokens).ok_or_else(|| {
                self.error(
                    directive.origin,
                    &format!("#{} without a file name", kind.name()),
                )
            })?,
        };
        let next = kind == Directive::IncludeNext;
        let Some((path, found_in)) = self.find(&header, angled, next)? else {
            if let Some(library) = self.unmodeled(&header, angled) {
                return Err(self.error(
                    directive.origin,
                    &format!("uast has no model of the C++ library header {library} yet"),
                ));
            }
            if self.bridge(&header, angled, next, true, directive.origin)? {
                return Ok(());
            }
            if self.config.keep_missing_includes {
                self.unexpanded.push(crate::UnexpandedInclude {
                    header,
                    angled,
                    file: directive.origin.file,
                    offset: directive.origin.offset,
                });
                return Ok(());
            }
            return Err(self.error(
                directive.origin,
                &format!("cannot find the included file {header}"),
            ));
        };
        self.enter(path.clone(), found_in)?;
        // An imported file is read the first time only.
        if kind == Directive::Import {
            self.once.insert(path);
        }
        Ok(())
    }

    /// Where `#include` of `header` finds it, and in which search directory.
    /// The cxx bridge `header` stands for, when it is `x.rs.h` and `x.rs`
    /// is found and holds one: the Rust file, and the headers its
    /// declarations need. `x.rs` is looked for beside the file being read
    /// only when `here`, as [`Self::find_in`] does.
    pub(crate) fn bridge_of(
        &mut self,
        header: &str,
        angled: bool,
        next: bool,
        here: bool,
    ) -> Result<Option<(PathBuf, Vec<String>)>, Error> {
        let Some(source) = header.strip_suffix(".h").filter(|s| s.ends_with(".rs")) else {
            return Ok(None);
        };
        let Some((rust, _)) = self.find_in(source, angled, next, here)? else {
            return Ok(None);
        };
        let Some(bytes) = self
            .read
            .iter()
            .find(|(p, _)| *p == rust)
            .map(|(_, b)| b.clone())
        else {
            return Ok(None);
        };
        let needed = self
            .files
            .bridge_headers(&rust, &bytes)
            .map_err(|e| Error {
                path: rust.display().to_string(),
                line: 0,
                column: 0,
                message: e.to_string(),
            })?;
        Ok(needed.map(|needed| (rust, needed)))
    }

    /// Reads `header`, not found, as the cxx bridge it would have been
    /// generated from ([`Self::bridge_of`]): the headers the bridge needs
    /// are read in its place, one after another, then a
    /// `#pragma uast_bridge "x.rs"` line marks where its items are
    /// declared. A bridge already read is not read again, as its header's
    /// guard would have it. Whether it was a bridge.
    fn bridge(
        &mut self,
        header: &str,
        angled: bool,
        next: bool,
        here: bool,
        origin: Origin,
    ) -> Result<bool, Error> {
        let Some((rust, needed)) = self.bridge_of(header, angled, next, here)? else {
            return Ok(false);
        };
        if !self.bridges_read.insert(rust.clone()) {
            return Ok(true);
        }
        self.bridged.push(crate::BridgedInclude {
            header: header.to_string(),
            source: rust.clone(),
            file: origin.file,
            offset: origin.offset,
        });
        // The marker is passed on as written, as an assembly comment is,
        // so nothing in it expands.
        let quoted = format!("\"{}\"", rust.display().to_string().replace('\\', "\\\\"));
        let words = [
            (Kind::Punct, "#"),
            (Kind::Ident, "pragma"),
            (Kind::Ident, "uast_bridge"),
            (Kind::Str, quoted.as_str()),
        ];
        let marker = words
            .iter()
            .enumerate()
            .map(|(i, (kind, text))| Token {
                kind: *kind,
                text: Rc::from(*text),
                space: i > 1,
                line_start: i == 0,
                origin,
                end: origin.offset,
                hide: None,
                from: None,
                comment: true,
                kept: None,
                presumed: crate::lexer::Presumed::Unread,
            })
            .collect();
        let mut steps: Vec<BridgeStep> = needed
            .into_iter()
            .map(|h| {
                let (name, angled) = match h.strip_prefix('<').and_then(|h| h.strip_suffix('>')) {
                    Some(inner) => (inner.to_string(), true),
                    None => (h, false),
                };
                BridgeStep::Header {
                    name,
                    angled,
                    source: rust.clone(),
                    origin,
                }
            })
            .collect();
        steps.push(BridgeStep::Marker(marker));
        // Before whatever else is left to read here: a bridge one of
        // another bridge's headers names comes before that bridge's next.
        if let Some(state) = self.stack.last_mut() {
            for step in steps.into_iter().rev() {
                state.bridge.push_front(step);
            }
        }
        Ok(true)
    }

    /// Includes `name`, a header a bridge's declarations need, as the
    /// bridge's unwritten header would: searched for in the configured
    /// directories, or read as another bridge.
    fn bridge_header(
        &mut self,
        name: &str,
        angled: bool,
        source: &Path,
        origin: Origin,
    ) -> Result<(), Error> {
        if let Some((path, found_in)) = self.find_in(name, angled, false, false)? {
            self.enter(path, found_in)?;
            return Ok(());
        }
        if let Some(library) = self.unmodeled(name, angled) {
            return Err(self.error(
                origin,
                &format!(
                    "uast has no model of the C++ library header {library} yet, which the cxx bridge in {} includes",
                    source.display()
                ),
            ));
        }
        // Not beside the file being read, either: the bridge's generated
        // header would not have been there.
        if self.bridge(name, angled, false, false, origin)? {
            return Ok(());
        }
        if self.config.keep_missing_includes {
            self.unexpanded.push(crate::UnexpandedInclude {
                header: name.to_string(),
                angled,
                file: origin.file,
                offset: origin.offset,
            });
            return Ok(());
        }
        Err(self.error(
            origin,
            &format!(
                "cannot find {name}, which the cxx bridge in {} includes",
                source.display()
            ),
        ))
    }

    /// The C++ library header `header` names when the library comes from
    /// uast's models and there is no model of it: an include of it is
    /// refused by name, never kept as missing.
    fn unmodeled(&self, header: &str, angled: bool) -> Option<crate::CxxLibraryHeader> {
        if !angled || self.config.cxx_library != crate::CxxLibrary::Models {
            return None;
        }
        crate::CxxLibraryHeader::from_name(header).filter(|library| library.model().is_none())
    }

    pub(crate) fn find(
        &mut self,
        header: &str,
        angled: bool,
        next: bool,
    ) -> Result<Option<(PathBuf, Option<usize>)>, Error> {
        self.find_in(header, angled, next, true)
    }

    /// Finds `header` as [`Self::find`] does, looking first beside the
    /// file being read only when `here`.
    fn find_in(
        &mut self,
        header: &str,
        angled: bool,
        next: bool,
        here: bool,
    ) -> Result<Option<(PathBuf, Option<usize>)>, Error> {
        let config = self.config;
        let dirs: Vec<&PathBuf> = config
            .quote_dirs
            .iter()
            .chain(&config.include_dirs)
            .chain(&config.system_dirs)
            .collect();
        // The C++ library from uast's models: never from a directory, and
        // not at all where there is no model of the header yet.
        if angled
            && config.cxx_library == crate::CxxLibrary::Models
            && let Some(library) = crate::CxxLibraryHeader::from_name(header)
        {
            return Ok(library
                .model()
                .map(|model| self.model_path(model, dirs.len())));
        }
        let current = self.stack.last().map(|s| (s.reader.file, s.found_in));
        // A model's own includes are of other models: the models are read
        // together, never mixed with a directory's headers of the same
        // names (a C++ library's `<stdlib.h>` wrapper would include the
        // model of `<cstdlib>` back, and its guard would leave both empty).
        let models = config.standard_headers || config.cxx_library == crate::CxxLibrary::Models;
        if angled
            && models
            && current.is_some_and(|(file, _)| {
                crate::StandardHeader::is_model_path(&self.read[file as usize].0)
            })
            && let Some(model) = crate::StandardHeader::from_name(header)
        {
            return Ok(Some(self.model_path(model, dirs.len())));
        }
        let start = if next {
            current.and_then(|(_, found)| found).map_or(0, |i| i + 1)
        } else {
            0
        };
        if !angled
            && !next
            && here
            && Path::new(header).is_relative()
            && let Some((file, found_in)) = current
        {
            let dir = self.spellings[file as usize]
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let spelling = normalize(&dir.join(header));
            if self.exists(&spelling)? {
                let path = self.canonical(spelling);
                return Ok(Some((path, found_in)));
            }
        }
        if Path::new(header).is_absolute() {
            let spelling = normalize(Path::new(header));
            if !self.exists(&spelling)? {
                return Ok(None);
            }
            let path = self.canonical(spelling);
            return Ok(Some((path, None)));
        }
        for (index, dir) in dirs.iter().enumerate().skip(start) {
            if angled && index < config.quote_dirs.len() {
                continue;
            }
            let spelling = normalize(&dir.join(header));
            if self.exists(&spelling)? {
                let path = self.canonical(spelling);
                return Ok(Some((path, Some(index))));
            }
        }
        // No directory holds it: uast's own model of a standard header,
        // found after every directory, so a search from it goes no further.
        if angled
            && models
            && let Some(model) = crate::StandardHeader::from_name(header)
        {
            return Ok(Some(self.model_path(model, dirs.len())));
        }
        Ok(None)
    }

    /// Where `model` is read from, after the `searched` directories: its
    /// text is read the first time it is asked for.
    fn model_path(
        &mut self,
        model: crate::StandardHeader,
        searched: usize,
    ) -> (PathBuf, Option<usize>) {
        let path = model.path();
        if !self.read.iter().any(|(p, _)| *p == path) {
            // The models declare C++'s forms when the unit is read as
            // C++, whether or not `__cplusplus` is defined for it.
            let text = if self.config.cplusplus {
                format!(
                    "#ifndef __UAST_CXX\n#define __UAST_CXX 1\n#endif\n{}",
                    model.text()
                )
            } else {
                model.text().to_string()
            };
            self.read.push((path.clone(), Rc::from(text.as_bytes())));
            self.spellings.push(path.clone());
        }
        (path, Some(searched))
    }

    /// The identity the host gives `path`, so one file named two ways is
    /// read and kept once.
    fn canonical(&mut self, path: PathBuf) -> PathBuf {
        self.files.canonical(&path)
    }

    /// Reads the file at `path` unless it is already read, keeping `path`'s
    /// spelling for `__FILE__` and the host's canonical identity for the
    /// table and `#pragma once`. Whether the file exists.
    pub(crate) fn exists(&mut self, path: &Path) -> Result<bool, Error> {
        let spelling = path.to_path_buf();
        let path = self.files.canonical(path);
        if self.read.iter().any(|(p, _)| *p == path) {
            return Ok(true);
        }
        let bytes = self.files.read(&path).map_err(|e| Error {
            path: path.display().to_string(),
            line: 0,
            column: 0,
            message: e.to_string(),
        })?;
        Ok(match bytes {
            Some(bytes) => {
                self.read.push((path, Rc::from(bytes)));
                self.spellings.push(spelling);
                true
            }
            None => false,
        })
    }

    /// Starts reading `path`; `None` when there is no such file.
    pub(crate) fn enter(
        &mut self,
        path: PathBuf,
        found_in: Option<usize>,
    ) -> Result<Option<()>, Error> {
        let identity = self.files.canonical(&path);
        if self.once.contains(&identity) {
            return Ok(Some(()));
        }
        if !self.exists(&path)? {
            return Ok(None);
        }
        let index = self.read.iter().position(|(p, _)| *p == identity).unwrap();
        self.open(index, found_in)?;
        Ok(Some(()))
    }

    /// Starts walking file `index`, reading it into its syntax tree the
    /// first time.
    pub(crate) fn open(&mut self, index: usize, found_in: Option<usize>) -> Result<(), Error> {
        if self.parsed.len() <= index {
            self.parsed.resize(index + 1, None);
        }
        let reader = match &self.parsed[index] {
            Some(reader) => reader.clone(),
            None => {
                let source = self.read[index].1.clone();
                let language = if self.config.cplusplus {
                    CFamilyLanguage::Cpp
                } else {
                    CFamilyLanguage::C
                };
                let path = self.read[index].0.clone();
                // The command line differs between units; files do not.
                let kept = (index > 0)
                    .then(|| self.files.tree(&path, language))
                    .flatten()
                    .filter(|(bytes, _)| *bytes == source);
                let tree = match kept {
                    Some((_, tree)) => tree,
                    None => {
                        let tree = Rc::new(parse(&source, language).map_err(|e| {
                            self.error(
                                Origin {
                                    file: index as u32,
                                    offset: 0,
                                },
                                &format!("cannot read as the preprocessor's language: {e}"),
                            )
                        })?);
                        if index > 0 {
                            self.files
                                .keep_tree(&path, language, source.clone(), tree.clone());
                        }
                        tree
                    }
                };
                let reader = Rc::new(Reader {
                    tree,
                    source,
                    file: index as u32,
                });
                self.parsed[index] = Some(reader.clone());
                reader
            }
        };
        let body = reader.body();
        self.stack.push(FileState {
            reader,
            found_in,
            frames: vec![(body, 0)],
            ready: VecDeque::new(),
            bridge: VecDeque::new(),
            marks: vec![],
        });
        Ok(())
    }
}

fn add_hide(set: Option<&Rc<Vec<Rc<str>>>>, name: &Rc<str>) -> Rc<Vec<Rc<str>>> {
    let mut out: Vec<Rc<str>> = set.map(|s| s.to_vec()).unwrap_or_default();
    if !out.contains(name) {
        out.push(name.clone());
    }
    Rc::new(out)
}

fn intersect(
    a: Option<&Rc<Vec<Rc<str>>>>,
    b: Option<&Rc<Vec<Rc<str>>>>,
) -> Option<Rc<Vec<Rc<str>>>> {
    let (a, b) = (a?, b?);
    Some(Rc::new(
        a.iter().filter(|n| b.contains(n)).cloned().collect(),
    ))
}

/// The operators a kept constant's parenthesized value may hold.
/// No `?:`: a conditional is a choice, not a value to name, and C's
/// translation lowers one only where a statement can hold it.
const OPERATORS: &[&str] = &[
    "(", ")", "+", "-", "*", "/", "%", "<<", ">>", "&", "|", "^", "~", "!", "&&", "||", "<", ">",
    "<=", ">=", "==", "!=",
];

/// Whether `tokens`, a macro's replacement fully expanded, is a constant to
/// keep by name: one literal (or kept constant), or an expression of them
/// wholly in parentheses, so that the name stands where the value did with
/// no change of meaning around it.
fn constant(tokens: &[Token]) -> bool {
    let atom = |t: &Token| t.kept.is_some() || matches!(t.kind, Kind::Number | Kind::Char);
    match tokens {
        [one] => atom(one),
        [open, inner @ .., close] if open.punct("(") && close.punct(")") => {
            let mut depth = 0usize;
            for t in inner {
                if t.punct("(") {
                    depth += 1;
                } else if t.punct(")") {
                    let Some(less) = depth.checked_sub(1) else {
                        return false;
                    };
                    depth = less;
                }
            }
            depth == 0
                && inner.iter().any(atom)
                && inner
                    .iter()
                    .all(|t| atom(t) || (t.kind == Kind::Punct && OPERATORS.contains(&&*t.text)))
        }
        _ => false,
    }
}

/// `tokens` with each kept constant replaced by its value, for where C
/// needs the value's spelling (`#`, `##`).
fn unkeep(tokens: Vec<Token>) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    for t in tokens {
        match &t.kept {
            Some(kept) => {
                let mut value = unkeep(kept.tokens.clone());
                if let Some(first) = value.first_mut() {
                    first.space = t.space;
                    first.line_start = t.line_start;
                }
                out.extend(value);
            }
            None => out.push(t),
        }
    }
    out
}

/// `#param`: the argument's spelling as a string literal.
fn stringize(arg: &[Token], at: &Token) -> Token {
    let mut text = String::from("\"");
    for (i, t) in arg.iter().enumerate() {
        if i > 0 && (t.space || t.line_start) {
            text.push(' ');
        }
        if matches!(t.kind, Kind::Str | Kind::Char) {
            for c in t.text.chars() {
                if c == '"' || c == '\\' {
                    text.push('\\');
                }
                text.push(c);
            }
        } else {
            text.push_str(&t.text);
        }
    }
    text.push('"');
    tok(Kind::Str, &text, at)
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        } else if c.is_ascii_control() {
            // A control character, a line directive's name may hold, as
            // the escape it was written with or one like it.
            out.push_str(&format!("\\{:03o}", c as u32));
            continue;
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// The contents of a plain string literal, escapes of `"` and `\` undone.
fn unquote(text: &str) -> String {
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(n) = chars.next()
        {
            out.push(n);
            continue;
        }
        out.push(c);
    }
    out
}

/// A header name made by macro expansion: a string literal, or `<` tokens `>`.
fn header_name(tokens: &[Token]) -> Option<(String, bool)> {
    match tokens.first()? {
        // No escapes in a header name: `"a\b.h"` names `a\b.h`.
        t if t.kind == Kind::Str && t.text.starts_with('"') => {
            Some((t.text[1..t.text.len() - 1].to_string(), false))
        }
        t if t.kind == Kind::HeaderName => Some((t.text[1..t.text.len() - 1].to_string(), true)),
        t if t.punct("<") => {
            let mut name = String::new();
            for (i, t) in tokens[1..].iter().enumerate() {
                if t.punct(">") {
                    return Some((name, true));
                }
                if i > 0 && t.space {
                    name.push(' ');
                }
                name.push_str(&t.text);
            }
            None
        }
        _ => None,
    }
}

/// Whether two tokens written with nothing between them would be read as
/// different tokens.
fn run_together(left: &str, right: &str) -> bool {
    let (Some(a), Some(b)) = (left.bytes().last(), right.bytes().next()) else {
        return false;
    };
    let word = |c: u8| lexer::is_ident_continue(c) || c == b'.' || c == b'\'' || c == b'"';
    let punct = |c: u8| b"+-*/%<>=!&|^~#:.?".contains(&c);
    (word(a) && word(b)) || (punct(a) && punct(b))
}

/// `path` with `.` and `dir/..` taken out, without touching the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether `#pragma clang attribute` with these tokens (after `attribute`)
/// changes nothing the program does: a `pop`, or a `push` whose
/// attributes only name symbols (`abi_tag`), set their visibility or
/// linkage in the object file, or keep them out of explicit
/// instantiations. Any other attribute, or a form not understood, is not.
fn attribute_scope_is_inert(rest: &[Token]) -> bool {
    const INERT: &[&str] = &[
        "abi_tag",
        "__abi_tag__",
        "visibility",
        "__visibility__",
        "exclude_from_explicit_instantiation",
        "__exclude_from_explicit_instantiation__",
        "internal_linkage",
        "__internal_linkage__",
        "type_visibility",
        "__type_visibility__",
    ];
    // An optional namespace: `ns . push`.
    let rest = match rest {
        [ns, dot, tail @ ..] if ns.kind == Kind::Ident && &*dot.text == "." => tail,
        _ => rest,
    };
    match rest.first().map(|t| &*t.text) {
        Some("pop") => return true,
        Some("push") => {}
        _ => return false,
    }
    // `push ( __attribute__ ( ( a , b ( ... ) ) ) , apply_to = ... )`, read
    // whole: any other shape is not understood.
    let text = |i: usize| rest.get(i).map(|t| &*t.text);
    if (1..5).any(|i| text(i) != Some(["", "(", "__attribute__", "(", "("][i])) {
        return false;
    }
    let mut i = 5;
    // Inside the attribute's two parentheses.
    let mut depth = 2usize;
    let mut names = vec![];
    let mut expect_name = true;
    while depth > 0 {
        let Some(t) = rest.get(i) else {
            return false;
        };
        i += 1;
        match &*t.text {
            // Between the attribute's two closing parentheses.
            _ if depth == 1 && &*t.text != ")" => return false,
            "(" => depth += 1,
            ")" => depth -= 1,
            "," if depth == 2 => expect_name = true,
            _ if expect_name && depth == 2 => {
                if t.kind != Kind::Ident {
                    return false;
                }
                names.push(&*t.text);
                expect_name = false;
            }
            _ => {}
        }
    }
    // `, apply_to = ...`, then the `)` that closes `push (` and nothing more.
    if text(i) != Some(",") || text(i + 1) != Some("apply_to") || text(i + 2) != Some("=") {
        return false;
    }
    let mut i = i + 3;
    let mut depth = 1usize;
    let start = i;
    while depth > 0 {
        let Some(t) = rest.get(i) else {
            return false;
        };
        i += 1;
        match &*t.text {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
    }
    if i - 1 == start || i != rest.len() {
        return false;
    }
    !names.is_empty() && names.iter().all(|n| INERT.contains(n))
}

/// Whether the tokens after `#pragma pack` are one of its forms: `()`,
/// `(N)`, `(push)`, `(push, N)`, `(pop)` or `(show)`, where N is a power
/// of two up to 16.
fn pack_is_well_formed(args: &[Token]) -> bool {
    let n = |t: &Token| t.kind == Kind::Number && matches!(&*t.text, "1" | "2" | "4" | "8" | "16");
    let words: Vec<&str> = args.iter().map(|t| &*t.text).collect();
    match (args, words.as_slice()) {
        (_, ["(", ")"] | ["(", "push" | "pop" | "show", ")"]) => true,
        ([_, a, _], ["(", _, ")"]) => n(a),
        ([_, _, _, a, _], ["(", "push", ",", _, ")"]) => n(a),
        _ => false,
    }
}

/// Whether `name`, after a `#` at the start of a line, names a directive
/// this preprocessor carries out here (the conditionals are read with the
/// file's structure), or is a line marker's number.
fn is_directive(name: &Token) -> bool {
    name.kind == Kind::Number || Directive::from_name(&name.text).is_carried_out()
}
