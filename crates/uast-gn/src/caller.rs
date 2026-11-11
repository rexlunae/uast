/// Which running template's caller a scope value falls back to, for
/// `invoker`: in GN the invoker's containing scope is the scope the template
/// was called from. Other scope values have none. It is not part of the
/// value, so two scopes with the same members are equal whatever their
/// callers.
#[derive(Debug, Clone, Copy, Default, Eq)]
pub struct Caller(pub(crate) Option<u32>);

impl PartialEq for Caller {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
