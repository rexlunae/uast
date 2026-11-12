/// `Default::default()` of a type the program does not name where it asks
/// (`env::var(..).unwrap_or_default()` bound to an unannotated name): made
/// concrete where it meets a place whose type is written, a struct's field.
pub struct UnknownDefault;
