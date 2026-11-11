#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Ident,
    Number,
    Char,
    Str,
    Punct,
    /// `<...>` after `#include`.
    HeaderName,
    /// A byte no other kind takes, such as a lone `'` or `\`.
    Other,
    /// Stands for an empty macro argument around `##`; never emitted.
    Placemarker,
}
