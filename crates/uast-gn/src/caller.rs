use std::{
    fmt,
    hash::{Hash, Hasher},
};

/// Which running template's caller a scope value falls back to, for
/// `invoker`: in GN the invoker's containing scope is the scope the template
/// was called from. Other scope values have none. It is not part of the
/// value, so two scopes with the same members are equal whatever their
/// callers, and it hashes as nothing to match.
#[derive(Debug, Clone, Copy, Default, Eq)]
pub struct Caller(pub(crate) Option<u32>);

impl PartialEq for Caller {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Hash for Caller {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

impl fmt::Display for Caller {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(id) => write!(f, "the caller of template invocation {id}"),
            None => f.write_str("no caller"),
        }
    }
}
