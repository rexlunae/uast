//! How the functions of a named tuple type take what they are called
//! with. CPython writes them in Python (`__new__`, `_make`, `_replace`,
//! `_asdict`), so they take their arguments by place or by name and word
//! what they refuse as a Python function does.

use crate::library::helpers::fail;
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};

/// The parameters of one function of a named tuple type.
pub(crate) struct Signature<'a, N> {
    /// The type's name, which its functions are known by (`P.__new__`).
    pub(crate) of: &'a str,
    /// The function's own name.
    pub(crate) function: &'a str,
    /// How many parameters come before `names` and are already given: the
    /// class a `__new__` or `_make` is of, the tuple a method is read from.
    pub(crate) taken: usize,
    /// The parameters still to be given, by place or by name.
    pub(crate) names: &'a [N],
    /// What the last of `names` are when they are left out.
    pub(crate) defaults: &'a [Value],
}

impl<N: AsRef<str>> Signature<'_, N> {
    /// The values of `names` that `a` gives, with the defaults for the
    /// last it leaves out. As CPython does, a name it does not have or
    /// was already given by place is refused first, then too many values
    /// by place, then those it lacks.
    pub(crate) fn bind(&self, i: &mut Interpreter, a: Arguments) -> Result<Vec<Value>, Exception> {
        let (of, function, count) = (self.of, self.function, self.names.len());
        let first_default = count.saturating_sub(self.defaults.len());
        let given = a.positional.len();
        let mut items: Vec<Option<Value>> = a.positional.into_iter().map(Some).collect();
        items.resize(count.max(given), None);
        for (k, v) in a.keywords {
            let message = match self.names.iter().position(|n| n.as_ref() == &*k) {
                Some(at) if items[at].is_none() => {
                    items[at] = Some(v);
                    continue;
                }
                Some(_) => format!("{of}.{function}() got multiple values for argument '{k}'"),
                None => format!("{of}.{function}() got an unexpected keyword argument '{k}'"),
            };
            return Err(fail(i, ErrorKind::Type, message));
        }
        if given > count {
            let most = self.taken + count;
            let takes = if first_default == count {
                let plural = if most == 1 { "" } else { "s" };
                format!("{most} positional argument{plural}")
            } else {
                let least = self.taken + first_default;
                format!("from {least} to {most} positional arguments")
            };
            let given = self.taken + given;
            let message = format!("{of}.{function}() takes {takes} but {given} were given");
            return Err(fail(i, ErrorKind::Type, message));
        }
        let missing: Vec<&str> = (0..first_default)
            .filter(|&at| items[at].is_none())
            .map(|at| self.names[at].as_ref())
            .collect();
        if !missing.is_empty() {
            return Err(fail(i, ErrorKind::Type, self.lacking(&missing)));
        }
        let filled = |(at, item): (usize, Option<Value>)| match item {
            Some(value) => value,
            None => self.defaults[at - first_default].clone(),
        };
        Ok(items.into_iter().enumerate().map(filled).collect())
    }

    /// What the function says of the parameters `missing` that it needs
    /// and was not given.
    pub(crate) fn lacking(&self, missing: &[&str]) -> String {
        let quoted: Vec<String> = missing.iter().map(|m| format!("'{m}'")).collect();
        let listed = match quoted.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [one, other] => format!("{one} and {other}"),
            [first @ .., last] => format!("{}, and {last}", first.join(", ")),
        };
        let plural = if missing.len() == 1 { "" } else { "s" };
        let (of, function, count) = (self.of, self.function, missing.len());
        format!("{of}.{function}() missing {count} required positional argument{plural}: {listed}")
    }
}
