use super::*;

/// A macro's rules: each a matcher and what it expands into.
#[derive(Debug, Clone)]
pub(crate) struct MacroRules {
    rules: Vec<(Vec<Tree>, Vec<Tree>)>,
    /// What `$crate` stands for: `crate` in the crate's own macros, the
    /// dependency's name in a dependency's.
    home: String,
}

impl MacroRules {
    /// The rules of `macro_rules! name { body }`, from the body's text
    /// (with its braces).
    pub(crate) fn parse(body: &str) -> Result<Self, String> {
        let trees = tokenize(body)?;
        let inner = match trees.as_slice() {
            [Tree::Group(_, inner)] => inner.clone(),
            _ => trees,
        };
        let mut rules = vec![];
        let mut at = 0;
        while at < inner.len() {
            let Tree::Group(_, matcher) = &inner[at] else {
                return Err("a macro rule without a matcher".into());
            };
            let arrow = matches!(
                (inner.get(at + 1), inner.get(at + 2)),
                (Some(Tree::Punct('=', _)), Some(Tree::Punct('>', _)))
            );
            let Some(Tree::Group(_, body)) = inner.get(at + 3).filter(|_| arrow) else {
                return Err("a macro rule without `=>` and its expansion".into());
            };
            rules.push((matcher.clone(), body.clone()));
            at += 4;
            if matches!(inner.get(at), Some(Tree::Punct(';', _))) {
                at += 1;
            }
        }
        Ok(Self {
            rules,
            home: "crate".into(),
        })
    }

    /// The rules, made in the crate `home` names (`None` for the crate
    /// itself).
    pub(crate) fn made_in(mut self, home: Option<&str>) -> Self {
        self.home = home.unwrap_or("crate").to_string();
        self
    }

    /// What `input` (the invocation's tokens, without their delimiters)
    /// expands into: the first rule that matches.
    pub(crate) fn expand(&self, input: &str) -> Result<String, String> {
        let input = tokenize(input)?;
        for (matcher, body) in &self.rules {
            let mut bindings = Bindings::new();
            if let Some(end) = match_seq(matcher, &input, 0, &mut bindings)
                && end == input.len()
            {
                let mut out = vec![];
                transcribe(body, &bindings, &[], &mut out)?;
                rename_crate(&mut out, &self.home);
                return Ok(render(&out));
            }
        }
        Err("no rule of the macro matches its arguments".into())
    }
}

/// Every `$crate` in `trees`, written as `home`.
fn rename_crate(trees: &mut [Tree], home: &str) {
    for tree in trees {
        match tree {
            Tree::Ident(name) if name == "$crate" => *name = home.to_string(),
            Tree::Group(_, inner) => rename_crate(inner, home),
            _ => {}
        }
    }
}
