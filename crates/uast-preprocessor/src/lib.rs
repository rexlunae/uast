//! The C and C++ preprocessor (C11 6.10, C++ [cpp]), as a language of its
//! own.
//!
//! [`parse`] reads a file into the preprocessor's syntax tree (language
//! `code:c-preprocessor`): its text lines, directives and conditionals, each
//! token a leaf with its span. [`preprocess`] then turns the trees of a
//! translation unit into the unit's tree of tokens, as the compiler would:
//! `#include` brings in the trees of the files it names, found in the
//! configured directories; `#define` and `#undef` keep the macro table; of
//! each conditional only the branch whose condition holds is walked; and
//! macros are expanded with the standard's rescanning rules (hide sets, `#`,
//! `##`, `__VA_ARGS__`, `__VA_OPT__`). Each token of the result remembers the
//! file and byte where it was written and the macro whose use made it.
//!
//! Nothing outside the input decides the result: the target's predefined
//! macros and the answers to `__has_feature` and the like come from the
//! [`Config`] and the [`Files`] host. A construct the preprocessor cannot
//! carry out faithfully, such as a `#pragma` that changes how code is
//! compiled, is an error.
mod expr;
mod lexer;
mod syntax;

pub use syntax::{LANGUAGE, parse};

use lexer::{Kind, Origin, Token};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fmt,
    path::{Component, Path, PathBuf},
    rc::Rc,
};
use syntax::Reader;
use uast_core::{AttributeValue, NodeId, NodeType, Span, Tree, TreeBuilder};

/// How a translation unit is preprocessed.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Macros defined before the first line, as on a command line: `NAME`
    /// (defined as 1) or `NAME=value`. The target's predefined macros
    /// (`__x86_64__`, `__cplusplus` and so on) go here too.
    pub defines: Vec<String>,
    /// Searched for `#include "..."` only, after the including file's own
    /// directory (`-iquote`).
    pub quote_dirs: Vec<PathBuf>,
    /// Searched for both forms (`-I`).
    pub include_dirs: Vec<PathBuf>,
    /// Searched last (`-isystem`, then the toolchain's own directories).
    pub system_dirs: Vec<PathBuf>,
    /// Whether this is C++: `true` and `false` are then 1 and 0 in `#if`.
    pub cplusplus: bool,
    /// Values of the compiler queries in `#if`, keyed as written with no
    /// spaces, e.g. `__has_feature(cxx_rtti)` or `__has_builtin(__builtin_expect)`.
    /// A query not listed is asked of [`Files::query`].
    pub queries: HashMap<String, i64>,
}

/// Where the preprocessor reads files from, and who answers the compiler
/// queries the configuration does not.
pub trait Files {
    /// The bytes of the file at `path`, or `None` when there is no such
    /// file (the next directory is then tried).
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>>;

    /// The value of a compiler query (see [`Config::queries`]), such as the
    /// answer of the compiler being stood in for. By default none is known:
    /// `__is_identifier` is then 1 and every other query 0.
    fn query(&mut self, key: &str) -> std::io::Result<Option<i64>> {
        let _ = key;
        Ok(None)
    }
}

/// Reads files from the file system.
pub struct FileSystem;

impl Files for FileSystem {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    || e.kind() == std::io::ErrorKind::IsADirectory =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

/// Something in the input the preprocessor cannot carry out, at a 1-based
/// line and column of the file it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}",
            self.path, self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Error {}

/// A preprocessed translation unit.
#[derive(Debug, Clone)]
pub struct Preprocessed {
    /// The translation unit as a tree of tokens: a `token_sequence` of
    /// `TOKEN` leaves, each with its `syntax_kind`, its `text`, and where it
    /// was written: the `file` (an index into [`Self::files`]) and byte
    /// offset `at`, and the outermost `macro` whose use made it, if any. The
    /// root's `language` is `code:c++` or `code:c`.
    pub tree: Tree,
    /// The token tree's text, as the C or C++ parser reads it: the tokens
    /// separated by a newline where a line of the input began and by a space
    /// where the input had whitespace or where two tokens would otherwise
    /// run together. Each token's place in it maps back with
    /// [`Self::locate`].
    pub text: String,
    /// Each file read, in the order first read: its path and contents.
    pub files: Vec<(PathBuf, Rc<[u8]>)>,
    /// For each token: its offset in `text`, and the file and offset it
    /// came from. In `text` order.
    origins: Vec<(u32, Origin)>,
}

impl Preprocessed {
    /// The file, 1-based line and column a byte of [`Self::text`] came from.
    pub fn locate(&self, offset: usize) -> Option<(&Path, usize, usize)> {
        let index = self
            .origins
            .partition_point(|(at, _)| *at as usize <= offset)
            .checked_sub(1)?;
        let (_, origin) = self.origins[index];
        let (path, bytes) = &self.files[origin.file as usize];
        let (line, column) = position(bytes, origin.offset as usize);
        Some((path, line, column))
    }

    /// The files read, by path.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(|(p, _)| p.as_path())
    }
}

fn position(bytes: &[u8], offset: usize) -> (usize, usize) {
    let before = &bytes[..offset.min(bytes.len())];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let column = before
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(offset, |n| offset - n - 1)
        + 1;
    (line, column)
}

/// Preprocesses the translation unit whose main file is `main`.
pub fn preprocess(
    main: &Path,
    config: &Config,
    files: &mut dyn Files,
) -> Result<Preprocessed, Error> {
    let mut p = Preprocessor {
        config,
        files,
        macros: HashMap::new(),
        stack: vec![],
        parsed: vec![],
        pending: VecDeque::new(),
        isolated: 0,
        read: vec![],
        once: HashSet::new(),
        counter: 0,
        out: String::new(),
        origins: vec![],
        last: None,
        emitted: vec![],
    };
    let mut command_line = String::new();
    for define in &config.defines {
        let (name, value) = define.split_once('=').unwrap_or((define, "1"));
        command_line.push_str(&format!("#define {name} {value}\n"));
    }
    p.read.push((
        PathBuf::from("<command line>"),
        Rc::from(command_line.as_bytes()),
    ));
    p.open(0, None)?;
    if p.source_token()?.is_some() {
        return Err(p.error(
            Origin { file: 0, offset: 0 },
            "a predefined macro is not a #define",
        ));
    }
    p.enter(main.to_path_buf(), None)?.ok_or_else(|| Error {
        path: main.display().to_string(),
        line: 1,
        column: 1,
        message: "no such file".into(),
    })?;
    while let Some(token) = p.next_token()? {
        p.emit(token);
    }
    let tree = token_tree(&p.emitted, config.cplusplus).map_err(|e| Error {
        path: main.display().to_string(),
        line: 1,
        column: 1,
        message: format!("the token tree is not well formed: {e}"),
    })?;
    Ok(Preprocessed {
        tree,
        text: p.out,
        files: p.read,
        origins: p.origins,
    })
}

/// The tree of a translation unit's tokens.
fn token_tree(
    tokens: &[(Token, Option<Rc<str>>)],
    cplusplus: bool,
) -> Result<Tree, uast_core::TreeError> {
    let mut b = TreeBuilder::new();
    let text = |k: &str, v: &str| (k.to_string(), AttributeValue::Text(v.to_string()));
    let mut leaves = Vec::with_capacity(tokens.len());
    for (t, from) in tokens {
        let mut attributes = vec![
            text("syntax_kind", syntax::kind_name(t.kind)),
            text("text", &t.text),
            ("file".into(), AttributeValue::Integer(t.origin.file as i64)),
            ("at".into(), AttributeValue::Integer(t.origin.offset as i64)),
        ];
        if let Some(name) = from {
            attributes.push(text("macro", name));
        }
        leaves.push(b.push_leaf(NodeType::TOKEN, Span::EMPTY, attributes)?);
    }
    let body = b.push(
        NodeType::GROUP,
        Span::EMPTY,
        vec![text("syntax_kind", "token_sequence")],
        &leaves,
    )?;
    let language = if cplusplus { "code:c++" } else { "code:c" };
    let root = b.push(
        NodeType::ROOT,
        Span::EMPTY,
        vec![text("language", language)],
        &[body],
    )?;
    b.finish(root)
}

/// A call's arguments, unexpanded, and its `)`.
type Arguments = (Vec<Vec<Token>>, Token);

#[derive(Debug)]
struct Macro {
    function: bool,
    params: Vec<Rc<str>>,
    /// The last parameter takes the rest of the arguments.
    variadic: bool,
    body: Vec<Token>,
}

/// A file being read: its syntax tree, walked item by item.
struct FileState {
    reader: Rc<Reader>,
    /// Which search directory it was found in, for `#include_next`.
    found_in: Option<usize>,
    /// The groups being walked, innermost last, and the next child of each.
    frames: Vec<(NodeId, usize)>,
    /// Tokens of the current text line not yet read.
    ready: VecDeque<Token>,
}

struct Preprocessor<'c, 'f> {
    config: &'c Config,
    files: &'f mut dyn Files,
    macros: HashMap<Rc<str>, Rc<Macro>>,
    stack: Vec<FileState>,
    /// Each file's syntax tree once read, by file index.
    parsed: Vec<Option<Rc<Reader>>>,
    /// Tokens to read before the files: macro expansions being rescanned.
    pending: VecDeque<Token>,
    /// While above 0, only `pending` is read (a macro argument is being
    /// expanded on its own).
    isolated: usize,
    read: Vec<(PathBuf, Rc<[u8]>)>,
    once: HashSet<PathBuf>,
    counter: u64,
    out: String,
    origins: Vec<(u32, Origin)>,
    last: Option<Token>,
    /// The tokens emitted, with the outermost macro that made each.
    emitted: Vec<(Token, Option<Rc<str>>)>,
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
    }
}

impl Preprocessor<'_, '_> {
    fn error(&self, origin: Origin, message: &str) -> Error {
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
    fn source_token(&mut self) -> Result<Option<Token>, Error> {
        if self.isolated > 0 {
            return Ok(None);
        }
        loop {
            let Some(state) = self.stack.last_mut() else {
                return Ok(None);
            };
            if let Some(token) = state.ready.pop_front() {
                return Ok(Some(token));
            }
            let reader = state.reader.clone();
            let Some((group, next)) = state.frames.last_mut() else {
                self.stack.pop();
                continue;
            };
            let Some(&item) = reader.children(*group).get(*next) else {
                state.frames.pop();
                continue;
            };
            *next += 1;
            match reader.kind(item) {
                "text_line" => state.ready.extend(reader.tokens(item)),
                "directive" => self.directive(&reader.tokens(item))?,
                "conditional" => self.conditional(&reader, item)?,
                other => {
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
        let mut seen_else = false;
        for &branch in children.iter().filter(|&&c| reader.kind(c) == "branch") {
            let head = reader.tokens(reader.children(branch)[0]);
            let (name, rest) = (&head[1], &head[2..]);
            if seen_else {
                return Err(self.error(head[0].origin, &format!("#{} after #else", name.text)));
            }
            let taken = match &*name.text {
                "else" => {
                    seen_else = true;
                    true
                }
                "if" | "elif" => self.condition("if", rest, name)?,
                "ifdef" | "elifdef" => self.condition("ifdef", rest, name)?,
                _ => self.condition("ifndef", rest, name)?,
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
    fn next_token(&mut self) -> Result<Option<Token>, Error> {
        loop {
            let Some(token) = self.raw_next()? else {
                return Ok(None);
            };
            if token.kind != Kind::Ident {
                return Ok(Some(token));
            }
            if let Some(builtin) = self.builtin(&token)? {
                return Ok(Some(builtin));
            }
            if &*token.text == "_Pragma" {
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
                self.push_front(expansion);
                continue;
            }
            // A function-like macro's name is only a call when `(` follows,
            // across lines if need be.
            let next = self.raw_next()?;
            match next {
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
            self.push_front(expansion);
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
        let mut out = self.replace(m, &m.body, args)?;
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
            t.origin = at.origin;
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

    fn replace(
        &mut self,
        m: &Macro,
        body: &[Token],
        args: &[Vec<Token>],
    ) -> Result<Vec<Token>, Error> {
        let mut out: Vec<Token> = vec![];
        let mut i = 0;
        while i < body.len() {
            let t = &body[i];
            // `# param`
            if m.function && t.punct("#") {
                if let Some(p) = body.get(i + 1).and_then(|n| self.param(m, n)) {
                    out.push(stringize(&args[p], t));
                    i += 2;
                    continue;
                }
                return Err(self.error(t.origin, "`#` is not followed by a macro parameter"));
            }
            // `__VA_OPT__(...)`
            if m.variadic && t.is(Kind::Ident, "__VA_OPT__") {
                let (content, end) = self.parenthesized(body, i + 1, t)?;
                let rest = self.expand_list(args.last().cloned().unwrap_or_default())?;
                if rest.is_empty() {
                    out.push(tok(Kind::Placemarker, "", t));
                } else {
                    let mut inner = self.replace(m, content, args)?;
                    if let Some(first) = inner.first_mut() {
                        first.space = t.space;
                    }
                    out.extend(inner);
                }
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
                i += 2;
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
                        args[p].clone()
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
                        args[p].clone()
                    }
                } else {
                    self.expand_list(args[p].clone())?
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

    fn builtin(&mut self, t: &Token) -> Result<Option<Token>, Error> {
        if self.macros.contains_key(&t.text) {
            return Ok(None);
        }
        let (kind, text) = match &*t.text {
            "__LINE__" => {
                let (_, bytes) = &self.read[t.origin.file as usize];
                (
                    Kind::Number,
                    position(bytes, t.origin.offset as usize).0.to_string(),
                )
            }
            "__FILE__" => {
                let path = self.read[t.origin.file as usize].0.display().to_string();
                (Kind::Str, quote(&path))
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
                        t
                    })
                    .collect::<Vec<_>>();
                self.pragma(at, &tokens)
            }
            _ => Err(self.error(at.origin, "`_Pragma` without a string in parentheses")),
        }
    }

    // ---- output ----

    fn emit(&mut self, t: Token) {
        if t.kind == Kind::Placemarker {
            return;
        }
        if let Some(last) = &self.last {
            if t.line_start {
                self.out.push('\n');
            } else if t.space || run_together(&last.text, &t.text) {
                self.out.push(' ');
            }
        }
        self.origins.push((self.out.len() as u32, t.origin));
        self.out.push_str(&t.text);
        let from = t.hide.as_ref().and_then(|set| set.first().cloned());
        self.emitted.push((t.clone(), from));
        self.last = Some(t);
    }

    // ---- directives ----

    fn directive(&mut self, line: &[Token]) -> Result<(), Error> {
        let hash = &line[0];
        let Some(name) = line.get(1) else {
            return Ok(()); // the null directive
        };
        let rest = &line[2..];
        match &*name.text {
            "elif" | "elifdef" | "elifndef" | "else" | "endif" => {
                return Err(self.error(hash.origin, &format!("#{} without #if", name.text)));
            }
            "define" => self.define(rest, name)?,
            "undef" => {
                let Some(n) = rest.first().filter(|t| t.kind == Kind::Ident) else {
                    return Err(self.error(name.origin, "#undef without a name"));
                };
                self.macros.remove(&n.text);
            }
            "include" | "include_next" | "import" => self.include(&name.text, rest, hash)?,
            "pragma" => self.pragma(name, rest)?,
            "error" => {
                let text: Vec<&str> = rest.iter().map(|t| &*t.text).collect();
                return Err(self.error(hash.origin, &format!("#error {}", text.join(" "))));
            }
            // A warning, a comment for the object file, or a line number
            // for diagnostics: none changes the program.
            "warning" | "ident" | "sccs" | "line" => {}
            _ if name.kind == Kind::Number => {} // `# 12 "file"`, a line marker
            other => {
                return Err(self.error(
                    name.origin,
                    &format!("cannot carry out the directive #{other}: not supported yet"),
                ));
            }
        }
        Ok(())
    }

    fn condition(&mut self, kind: &str, rest: &[Token], name: &Token) -> Result<bool, Error> {
        if kind != "if" {
            let Some(n) = rest.first().filter(|t| t.kind == Kind::Ident) else {
                return Err(self.error(name.origin, &format!("#{} without a name", name.text)));
            };
            let defined = self.is_defined(&n.text);
            return Ok(if kind == "ifdef" { defined } else { !defined });
        }
        let resolved = self.queries(rest)?;
        let expanded = self.expand_list(resolved)?;
        let resolved = self.queries(&expanded)?;
        expr::evaluate(&resolved, self.config.cplusplus).map_err(|m| self.error(name.origin, &m))
    }

    fn is_defined(&self, name: &str) -> bool {
        self.macros.contains_key(name)
            || matches!(
                name,
                "__LINE__"
                    | "__FILE__"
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
    fn queries(&mut self, tokens: &[Token]) -> Result<Vec<Token>, Error> {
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
                    out.push(number(self.is_defined(&n.text) as i64, t));
                    i = next;
                }
                "__has_include" | "__has_include_next" => {
                    let (inner, end) = self.parenthesized(tokens, i + 1, t)?;
                    let (header, angled) = header_name(inner).ok_or_else(|| {
                        self.error(t.origin, "`__has_include` without a header name")
                    })?;
                    let next = &*t.text == "__has_include_next";
                    let found = self.find(&header, angled, next)?.is_some();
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
        self.macros.insert(
            name.text.clone(),
            Rc::new(Macro {
                function,
                params,
                variadic,
                body,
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
            [
                "GCC" | "clang",
                "diagnostic" | "system_header" | "visibility" | "warning" | "poison",
            ]
            | [
                "message" | "warning" | "comment" | "mark" | "region" | "endregion",
                ..,
            ]
            | ["clang", "deprecated" | "final" | "restrict_expansion"]
            | [] => {}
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

    fn include(&mut self, kind: &str, rest: &[Token], directive: &Token) -> Result<(), Error> {
        let tokens = if rest
            .first()
            .is_some_and(|t| matches!(t.kind, Kind::HeaderName | Kind::Str))
        {
            rest.to_vec()
        } else {
            self.expand_list(rest.to_vec())?
        };
        let (header, angled) = match tokens.first() {
            Some(t) if t.kind == Kind::HeaderName => {
                (t.text[1..t.text.len() - 1].to_string(), true)
            }
            Some(t) if t.kind == Kind::Str && t.text.starts_with('"') => (unquote(&t.text), false),
            _ => header_name(&tokens).ok_or_else(|| {
                self.error(directive.origin, &format!("#{kind} without a file name"))
            })?,
        };
        let next = kind == "include_next";
        let Some((path, found_in)) = self.find(&header, angled, next)? else {
            return Err(self.error(
                directive.origin,
                &format!("cannot find the included file {header}"),
            ));
        };
        if kind == "import" {
            self.once.insert(path.clone());
        }
        self.enter(path, found_in)?;
        Ok(())
    }

    /// Where `#include` of `header` finds it, and in which search directory.
    fn find(
        &mut self,
        header: &str,
        angled: bool,
        next: bool,
    ) -> Result<Option<(PathBuf, Option<usize>)>, Error> {
        let config = self.config;
        let dirs: Vec<&PathBuf> = config
            .quote_dirs
            .iter()
            .chain(&config.include_dirs)
            .chain(&config.system_dirs)
            .collect();
        let current = self.stack.last().map(|s| (s.reader.file, s.found_in));
        let start = if next {
            current.and_then(|(_, found)| found).map_or(0, |i| i + 1)
        } else {
            0
        };
        if !angled
            && !next
            && Path::new(header).is_relative()
            && let Some((file, found_in)) = current
        {
            let dir = self.read[file as usize]
                .0
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let path = normalize(&dir.join(header));
            if self.exists(&path)? {
                return Ok(Some((path, found_in)));
            }
        }
        if Path::new(header).is_absolute() {
            let path = normalize(Path::new(header));
            return Ok(self.exists(&path)?.then_some((path, None)));
        }
        for (index, dir) in dirs.iter().enumerate().skip(start) {
            if angled && index < config.quote_dirs.len() {
                continue;
            }
            let path = normalize(&dir.join(header));
            if self.exists(&path)? {
                return Ok(Some((path, Some(index))));
            }
        }
        Ok(None)
    }

    fn exists(&mut self, path: &Path) -> Result<bool, Error> {
        if self.read.iter().any(|(p, _)| p == path) {
            return Ok(true);
        }
        let bytes = self.files.read(path).map_err(|e| Error {
            path: path.display().to_string(),
            line: 0,
            column: 0,
            message: e.to_string(),
        })?;
        Ok(match bytes {
            Some(bytes) => {
                self.read.push((path.to_path_buf(), Rc::from(bytes)));
                true
            }
            None => false,
        })
    }

    /// Starts reading `path`; `None` when there is no such file.
    fn enter(&mut self, path: PathBuf, found_in: Option<usize>) -> Result<Option<()>, Error> {
        if self.once.contains(&path) {
            return Ok(Some(()));
        }
        if !self.exists(&path)? {
            return Ok(None);
        }
        let index = self.read.iter().position(|(p, _)| *p == path).unwrap();
        self.open(index, found_in)?;
        Ok(Some(()))
    }

    /// Starts walking file `index`, reading it into its syntax tree the
    /// first time.
    fn open(&mut self, index: usize, found_in: Option<usize>) -> Result<(), Error> {
        if self.parsed.len() <= index {
            self.parsed.resize(index + 1, None);
        }
        let reader = match &self.parsed[index] {
            Some(reader) => reader.clone(),
            None => {
                let source = self.read[index].1.clone();
                let tree = parse(&source).map_err(|e| {
                    self.error(
                        Origin {
                            file: index as u32,
                            offset: 0,
                        },
                        &format!("cannot read as the preprocessor's language: {e}"),
                    )
                })?;
                let reader = Rc::new(Reader {
                    tree: Rc::new(tree),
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
        t if t.kind == Kind::Str && t.text.starts_with('"') => Some((unquote(&t.text), false)),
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

#[cfg(test)]
mod tests;
