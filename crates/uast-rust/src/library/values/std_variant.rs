/// A fieldless variant of one of the standard library's enums, such as
/// `io::ErrorKind::NotFound` or `atomic::Ordering::SeqCst`, by name: it
/// shows as its name and equals the same variant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StdVariant(pub String);
